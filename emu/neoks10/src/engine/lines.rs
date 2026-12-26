//! The DZ11 lines, the Chaosnet and the IMP on the side of the host.

use std::collections::BTreeMap;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::Sender;

use serde_json::{Value, json};

use super::input::Input;
use super::{Engine, Reply};
use crate::nat::Nat;
use crate::{chaos, dz};

/// The host side of one DZ11 line.
#[derive(Default)]
pub(super) struct DzLine {
    pub(super) listener: Option<dz::Listener>,
    /// The connection: its number, the address of the host, the channel
    /// to its writer.
    pub(super) conn: Option<Conn>,
}

pub(super) struct Conn {
    pub(super) id: u64,
    pub(super) peer: SocketAddr,
    pub(super) out: Sender<Vec<u8>>,
    /// The bytes that the writer has not yet given to the socket.
    pub(super) pending: Arc<AtomicUsize>,
}

/// The output that `neoks10` holds for a DZ11 client: above HOLD_HIGH
/// bytes the line is held (`Input::DzHold`), at HOLD_LOW or less it goes
/// on. The socket buffer of the host comes on top.
pub const HOLD_HIGH: usize = 64 * 1024;

pub const HOLD_LOW: usize = 32 * 1024;

impl Engine {
    /// Hold or release the output of each DZ11 line by the bytes that
    /// its client has not taken.
    pub(super) fn dz_flow(&mut self) {
        for k in 0..8 {
            let Some(c) = &self.dz[k].conn else { continue };
            let pending = c.pending.load(Ordering::SeqCst);
            let held = self.m.io_ref().dz.lines[k].hold;
            if !held && pending > HOLD_HIGH {
                let _ = self.input(Input::DzHold { line: k, on: true });
            } else if held && pending <= HOLD_LOW {
                let _ = self.input(Input::DzHold { line: k, on: false });
            }
        }
    }

    /// Listen on `addr` for DZ11 line `line`.
    pub fn dz_listen(&mut self, line: usize, addr: &str) -> Result<String, String> {
        if self.replaying() {
            return Err("a replay takes no connections".into());
        }
        let Some(tx) = self.requests.clone() else {
            return Err("this run takes no requests".into());
        };
        // The old listener stops first, so that the same address works.
        self.dz[line].listener = None;
        let l = dz::listen(line, addr, tx)?;
        let t = format!("dz line {line}: listens on {}", l.addr);
        self.dz[line].listener = Some(l);
        Ok(t)
    }

    /// Connect the CH11 to the hosts of its cable. A replay has no
    /// connection: its record has the messages.
    pub fn chaos_open(
        &mut self,
        listen: Option<&str>,
        hosts: &BTreeMap<u16, String>,
        time: bool,
    ) -> Result<String, String> {
        let tx = self.requests.clone().ok_or("this run takes no requests")?;
        let net = chaos::open(listen, hosts, time, tx)?;
        let mut t = format!("chaosnet: {} hosts", net.hosts.len());
        if let Some(a) = net.addr {
            t += &format!(", on {a}");
        }
        if time {
            t += ", with a time server";
        }
        self.chaos = Some(net);
        Ok(t)
    }

    pub(super) fn chaos_show(&self) -> Reply {
        let address = self.m.io_ref().chaos.address;
        let mut text = format!("chaosnet: address {address:o}\n");
        let Some(net) = &self.chaos else {
            text += "no connection\n";
            return Reply::ok(text, json!({"address": address}));
        };
        let n = |c: &AtomicU64| c.load(Ordering::SeqCst);
        let c = &net.counts;
        if let Some(a) = net.addr {
            text += &format!("listens on {a}\n");
        }
        for (k, a) in &net.hosts {
            text += &format!("host {k:o}: {a}\n");
        }
        text += &format!(
            "messages: {} sent, {} not sent, {} received, {} refused; {} answers to TIME\n",
            n(&c.sent),
            n(&c.not_sent),
            n(&c.received),
            n(&c.refused),
            n(&c.time)
        );
        Reply::ok(
            text,
            json!({
                "address": address,
                "listen": net.addr,
                "hosts": net.hosts,
                "sent": n(&c.sent),
                "not_sent": n(&c.not_sent),
                "received": n(&c.received),
                "refused": n(&c.refused),
                "time": n(&c.time),
            }),
        )
    }

    /// Connect the IMP to the sockets of the host. A replay has no connection:
    /// its record has the datagrams.
    pub fn imp_open(&mut self, forwards: &[(String, u16)]) -> Result<String, String> {
        let tx = self.requests.clone().ok_or("this run takes no requests")?;
        let address = self.m.io_ref().imp.address.ok_or("imp: no address")?;
        let nat = Nat::open(address, forwards, tx)?;
        let mut t = format!("imp: ITS is {}", Ipv4Addr::from(address.ip));
        for (a, port) in &nat.forwards {
            t += &format!(", {a} is its port {port}");
        }
        self.nat = Some(nat);
        Ok(t)
    }

    pub(super) fn imp_show(&self) -> Reply {
        let Some(address) = self.m.io_ref().imp.address else {
            return Reply::ok("imp: not connected\n", Value::Null);
        };
        let (ip, gateway) = (
            Ipv4Addr::from(address.ip),
            Ipv4Addr::from(address.gateway()),
        );
        let mut text = format!(
            "imp: address {ip}/{}, the host is {gateway}\n",
            address.prefix
        );
        let Some(nat) = &self.nat else {
            text += "no connection\n";
            return Reply::ok(text, json!({"address": ip, "gateway": gateway}));
        };
        for (a, port) in &nat.forwards {
            text += &format!("{a}: port {port} of ITS\n");
        }
        let n = |c: &AtomicU64| c.load(Ordering::SeqCst);
        let c = &nat.counts;
        let connections = c.connections.load(Ordering::SeqCst);
        text += &format!(
            "datagrams: {} from ITS, {} refused, {} to ITS; {connections} TCP connections\n",
            n(&c.from_its),
            n(&c.refused),
            n(&c.to_its)
        );
        Reply::ok(
            text,
            json!({
                "address": ip,
                "gateway": gateway,
                "forwards": nat.forwards,
                "from_its": n(&c.from_its),
                "refused": n(&c.refused),
                "to_its": n(&c.to_its),
                "connections": connections,
            }),
        )
    }

    pub(super) fn dz_show(&self) -> Reply {
        let mut text = String::new();
        let mut list = Vec::new();
        for (k, d) in self.dz.iter().enumerate() {
            let listen = d.listener.as_ref().map(|l| l.addr.to_string());
            let peer = d.conn.as_ref().map(|c| c.peer.to_string());
            text += &format!(
                "dz line {k}: {}, {}\n",
                listen
                    .as_ref()
                    .map_or("no listener".to_string(), |a| format!("listens on {a}")),
                peer.as_ref()
                    .map_or("no connection".to_string(), |p| format!(
                        "connected from {p}"
                    ))
            );
            list.push(json!({"line": k, "listen": listen, "peer": peer}));
        }
        Reply::ok(text, json!({"lines": list}))
    }
}
