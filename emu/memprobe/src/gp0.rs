//! `memprobe gp0`: the time of a register access on M_AXI_GP0 and of the
//! interrupt of the PL through UIO (docs/pl-core.md, "Stop cost";
//! docs/unknowns.md).
//!
//! The clock is FCLK_COUNT, a free-running counter of FCLK_CLK0 in the
//! design. One cycle is 10 ns at 100 MHz.
//!
//! - Read: two reads of FCLK_COUNT, one after the other. The difference
//!   is the time from the sample of the first read to the sample of the
//!   second, thus one read, because the mapping of the window is strongly
//!   ordered (docs/pl-interface.md of the board repository).
//! - Write: a read of FCLK_COUNT, N writes of SEED, a read of FCLK_COUNT.
//!   The difference less one read is the time of N writes.
//! - Interrupt: a run of one read on HP0 with IRQ_EN.DONE. The program
//!   reads FCLK_COUNT (f0), writes CTRL.START, and waits in `read` of the
//!   UIO device. After the wake it reads FCLK_COUNT (f1). DONE comes at
//!   f0 + one read + one write + the run, so the latency is f1 - f0 - the
//!   run - two reads - one write. The run is the change of RUN_CYCLES (clk_m
//!   cycles), which counts on over the runs until CTRL.CLEAR
//!   [measured]. The same with a loop that reads STATUS until DONE gives the
//!   latency of a poll.

use std::fs::OpenOptions;
use std::io::{self, Read, Write};

use plio::regmap::memprobe as mp;

use crate::device::{Error, Memprobe, Op, RunConfig};

/// Percentiles of a sample, in FCLK cycles.
fn summary(name: &str, v: &mut [u64], out: &mut impl Write) -> io::Result<()> {
    v.sort_unstable();
    let p = |q: f64| v[((v.len() - 1) as f64 * q).round() as usize];
    writeln!(
        out,
        "{name},{},{},{},{},{},{},{}",
        v.len(),
        v[0],
        p(0.5),
        p(0.9),
        p(0.99),
        p(0.999),
        v[v.len() - 1]
    )
}

pub const HEADER: &str = "# fclk cycles of 10 ns\nmeasure,n,min,median,p90,p99,p999,max";

fn fclk(dev: &Memprobe) -> u64 {
    u64::from(dev.rd(mp::FCLK_COUNT))
}

fn io_err(e: io::Error) -> Error {
    Error::Device(e.to_string())
}

pub fn measure(dev: &Memprobe, count: u32, irqs: u32, out: &mut impl Write) -> Result<(), Error> {
    let w = |e: io::Error| Error::Device(e.to_string());
    writeln!(out, "{HEADER}").map_err(w)?;
    // Reads.
    let mut reads = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let a = fclk(dev);
        let b = fclk(dev);
        reads.push(b.wrapping_sub(a) & 0xFFFF_FFFF);
    }
    let read_median = {
        let mut r = reads.clone();
        r.sort_unstable();
        r[r.len() / 2]
    };
    summary("read", &mut reads, out).map_err(w)?;
    // Writes, 1 and 16 for each sample.
    for n in [1u32, 16] {
        let mut v = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let a = fclk(dev);
            for k in 0..n {
                dev.wr(mp::SEED, k);
            }
            let b = fclk(dev);
            v.push((b.wrapping_sub(a) & 0xFFFF_FFFF).saturating_sub(read_median));
        }
        summary(&format!("write x{n}"), &mut v, out).map_err(w)?;
    }
    // The interrupt and the poll.
    let mut write_one = {
        let mut v = Vec::new();
        for _ in 0..1000 {
            let a = fclk(dev);
            dev.wr(mp::SEED, 0);
            let b = fclk(dev);
            v.push((b.wrapping_sub(a) & 0xFFFF_FFFF).saturating_sub(read_median));
        }
        v.sort_unstable();
        v[v.len() / 2]
    };
    write_one = write_one.max(1);
    let clk_ratio = 100.0 / f64::from(dev.caps.clk_mhz.max(1));
    let cfg = RunConfig::simple(Op::Read, 1, 12, 1, 0, 1);
    let mut uio = OpenOptions::new()
        .read(true)
        .write(true)
        .open(dev.uio_path())
        .map_err(io_err)?;
    let w1c = mp::status::DONE.mask()
        | mp::status::RESP_ERR.mask()
        | mp::status::CFG_ERR.mask()
        | mp::status::HIST_DROP.mask()
        | mp::status::DATA_ERR.mask();
    for irq in [true, false] {
        let mut v = Vec::with_capacity(irqs as usize);
        dev.wr(mp::IRQ_EN, if irq { mp::irq_en::DONE.mask() } else { 0 });
        for _ in 0..irqs {
            dev.prepare(&cfg)?;
            dev.wr(mp::STATUS, w1c);
            let r0 = dev.rd(mp::RUN_CYCLES_LO);
            if irq {
                // Enable the interrupt of the UIO device; the driver
                // disables it at each interrupt.
                uio.write_all(&1u32.to_ne_bytes()).map_err(io_err)?;
            }
            let f0 = fclk(dev);
            dev.wr(mp::CTRL, mp::ctrl::START.mask());
            if irq {
                let mut b = [0u8; 4];
                uio.read_exact(&mut b).map_err(io_err)?;
            } else {
                while mp::status::DONE.get(dev.rd(mp::STATUS)) == 0 {}
            }
            let f1 = fclk(dev);
            let st = dev.rd(mp::STATUS);
            if mp::status::DONE.get(st) == 0 || mp::status::CFG_ERR.get(st) != 0 {
                dev.wr(mp::IRQ_EN, 0);
                return Err(Error::Device(format!("STATUS {st:#010x} after the run")));
            }
            let r1 = dev.rd(mp::RUN_CYCLES_LO);
            let run = (f64::from(r1.wrapping_sub(r0)) * clk_ratio).round() as u64;
            let total = f1.wrapping_sub(f0) & 0xFFFF_FFFF;
            v.push(total.saturating_sub(run + 2 * read_median + write_one));
        }
        dev.wr(mp::IRQ_EN, 0);
        dev.wr(mp::STATUS, w1c);
        summary(if irq { "interrupt" } else { "poll" }, &mut v, out).map_err(w)?;
    }
    writeln!(
        out,
        "# read median {read_median}, one write {write_one}; clk_m {} MHz",
        dev.caps.clk_mhz
    )
    .map_err(w)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_gives_the_percentiles_of_the_sorted_sample() {
        let mut v: Vec<u64> = (1..=1000).rev().collect();
        let mut out = Vec::new();
        summary("x", &mut v, &mut out).unwrap();
        // Index round(999 q): 0.5 -> 500 (value 501), 0.9 -> 899 (900),
        // 0.99 -> 989 (990), 0.999 -> 998 (999).
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "x,1000,1,501,900,990,999,1000\n"
        );
    }
}
