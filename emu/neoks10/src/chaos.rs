//! The host side of the CH11 (docs/emulator.md, "Chaosnet"): each message
//! is a UDP datagram in the format CHUDP.
//!
//! The thread here only moves datagrams. The machine thread gives a message
//! to the interface as an input of the host layer with an instruction count, and
//! `--record` writes it.

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::net::{SocketAddr, ToSocketAddrs, UdpSocket};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::time::Duration;

use crate::engine::Request;

/// The header of CHUDP: version 1, function 1 (a packet), two arguments
/// that are 0. Then the words of the message, the high byte first, with the
/// destination, the source and the checksum at the end.
const HEADER: [u8; 4] = [1, 1, 0, 0];

/// The longest datagram: the header, 8 words of the Chaosnet header, 488
/// bytes of data, 3 words of the interface.
const DATAGRAM: usize = 4 + 16 + 488 + 6;

pub fn encode(msg: &[u16]) -> Vec<u8> {
    let words = msg.iter().flat_map(|w| w.to_be_bytes());
    HEADER.into_iter().chain(words).collect()
}

/// The words of a datagram, or `None` if it is not a packet of CHUDP.
pub fn decode(b: &[u8]) -> Option<Vec<u16>> {
    let words = b.strip_prefix(&HEADER[..2])?.get(2..)?;
    (words.len() >= 6 && words.len().is_multiple_of(2)).then(|| {
        let (words, _) = words.as_chunks();
        words.iter().map(|&w| u16::from_be_bytes(w)).collect()
    })
}

#[derive(Default)]
pub struct Counts {
    pub sent: AtomicU64,
    pub received: AtomicU64,
    /// Messages to a Chaosnet address that has no host, or that the socket
    /// did not take.
    pub not_sent: AtomicU64,
    /// Datagrams that are not from one of the hosts, or not CHUDP.
    pub refused: AtomicU64,
}

/// The connection of the interface to the hosts of its cable.
pub struct Net {
    pub addr: SocketAddr,
    /// The hosts by their Chaosnet address.
    pub hosts: BTreeMap<u16, SocketAddr>,
    pub counts: Arc<Counts>,
    socket: UdpSocket,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Net {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Open the UDP socket on `listen` for the hosts `hosts`.
pub fn open(
    listen: &str,
    hosts: &BTreeMap<u16, String>,
    tx: Sender<Request>,
) -> Result<Net, String> {
    let socket = UdpSocket::bind(listen).map_err(|e| format!("chaosnet: {listen}: {e}"))?;
    let addr = socket.local_addr().map_err(|e| e.to_string())?;
    let hosts = hosts
        .iter()
        .map(|(&k, name)| {
            let e = |why: String| format!("chaosnet: host {k:o}: {name}: {why}");
            let mut all = name.to_socket_addrs().map_err(|x| e(x.to_string()))?;
            let same = all.find(|a| a.is_ipv4() == addr.is_ipv4());
            Ok((k, same.ok_or_else(|| e("no address".into()))?))
        })
        .collect::<Result<BTreeMap<u16, SocketAddr>, String>>()?;
    let counts = Arc::new(Counts::default());
    let stop = Arc::new(AtomicBool::new(false));
    let reader = socket.try_clone().map_err(|e| e.to_string())?;
    // The thread looks at `stop` after this time.
    reader
        .set_read_timeout(Some(Duration::from_millis(100)))
        .map_err(|e| e.to_string())?;
    let (from, seen, end) = (hosts.clone(), counts.clone(), stop.clone());
    let thread = std::thread::spawn(move || {
        let mut buf = [0; DATAGRAM + 1];
        while !end.load(Ordering::SeqCst) {
            let (n, peer) = match reader.recv_from(&mut buf) {
                Ok(r) => r,
                // On some systems, the error of an earlier `send_to` comes here.
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                    continue;
                }
                Err(_) => {
                    std::thread::sleep(Duration::from_millis(1));
                    continue;
                }
            };
            let known = from.values().any(|a| *a == peer);
            match decode(&buf[..n]).filter(|_| known && n <= DATAGRAM) {
                Some(msg) => {
                    seen.received.fetch_add(1, Ordering::SeqCst);
                    if tx.send(Request::Chaos(msg)).is_err() {
                        return;
                    }
                }
                None => {
                    seen.refused.fetch_add(1, Ordering::SeqCst);
                }
            }
        }
    });
    Ok(Net {
        addr,
        hosts,
        counts,
        socket,
        stop,
        thread: Some(thread),
    })
}

impl Net {
    /// Send a message to its destination, the third word from the end. The
    /// destination 0 is all hosts.
    pub fn send(&self, msg: &[u16]) {
        let dest = msg.len().checked_sub(3).map_or(0, |k| msg[k]);
        let b = encode(msg);
        let mut sent = false;
        for (&k, a) in &self.hosts {
            if dest == 0 || dest == k {
                sent |= self.socket.send_to(&b, a).is_ok();
            }
        }
        let c = if sent {
            &self.counts.sent
        } else {
            &self.counts.not_sent
        };
        c.fetch_add(1, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    // The header and the order of the bytes: KLH10 (dpchaos) and SIMH
    // (ks10_ch11.c) send the same.
    #[test]
    fn chudp() {
        let msg = [0o400, 0x1234, 0o177003, 0o177002, 0xabcd];
        let b = encode(&msg);
        assert_eq!(b[..8], [1, 1, 0, 0, 1, 0, 0x12, 0x34]);
        assert_eq!(b[8..], [0xfe, 3, 0xfe, 2, 0xab, 0xcd]);
        assert_eq!(decode(&b).unwrap(), msg);
        assert_eq!(decode(&b[..13]), None, "an odd length");
        assert_eq!(decode(&b[..8]), None, "too short");
        assert_eq!(decode(&[2, 1, 0, 0, 1, 2, 3, 4, 5, 6]), None, "version 2");
        assert_eq!(decode(&[]), None);
    }

    #[test]
    fn send_and_receive() {
        let (tx, rx) = channel();
        let peer = UdpSocket::bind("127.0.0.1:0").unwrap();
        peer.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let other = UdpSocket::bind("127.0.0.1:0").unwrap();
        let at = |s: &UdpSocket| s.local_addr().unwrap();
        let hosts = BTreeMap::from([(0o177003, at(&peer).to_string())]);
        let net = open("127.0.0.1:0", &hosts, tx).unwrap();
        let mut buf = [0; 600];
        for dest in [0o177003, 0o177004, 0] {
            net.send(&[dest ^ 1, dest, 0o177002, 5]);
        }
        for dest in [0o177003, 0] {
            let (n, a) = peer.recv_from(&mut buf).unwrap();
            assert_eq!(a, net.addr);
            assert_eq!(decode(&buf[..n]).unwrap(), [dest ^ 1, dest, 0o177002, 5]);
        }
        // Not from a host, not CHUDP, then a message.
        let good = encode(&[1, 0o177002, 0o177003, 9]);
        other.send_to(&good, net.addr).unwrap();
        peer.send_to(b"hello", net.addr).unwrap();
        peer.send_to(&good, net.addr).unwrap();
        match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            Request::Chaos(m) => assert_eq!(m, [1, 0o177002, 0o177003, 9]),
            _ => panic!(),
        }
        let c = |n: &AtomicU64| n.load(Ordering::SeqCst);
        let n = &net.counts;
        assert_eq!((c(&n.sent), c(&n.not_sent), c(&n.received)), (2, 1, 1));
        assert_eq!(c(&n.refused), 2);
    }
}
