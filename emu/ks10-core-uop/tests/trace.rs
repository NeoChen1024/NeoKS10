//! The trace of the main memory cycles (`Machine::trace`;
//! docs/mem-path-experiment.md, Part A).
//!
//! A program reads a word, writes a word and loops. The trace must have
//! the fetch of each instruction from memory, the read, the write, and the
//! write of the 8080 into word 32 (CTY input) with the kind of a device
//! write. The address of each entry is the physical address of the cycle.

mod common;

use common::{FILLS, label, machine};
use ks10_core_uop::machine::{
    TRACE_DEVICE_WRITE, TRACE_FETCH, TRACE_READ, TRACE_WRITE, trace_entry,
};
use ks10_machine::boot::Processor;
use pdp10::W36;

#[test]
fn the_trace_has_the_cycles_of_the_bus() {
    let _ = label("HALTLP");
    for fill in FILLS {
        let mut m = machine(fill);
        m.master_reset();
        for (a, w) in [
            (0o1000, 0o200_040_004_000), // MOVE 1,4000
            (0o1001, 0o202_040_004_001), // MOVEM 1,4001
            (0o1002, 0o254_000_001_002), // JRST 1002
            (0o32, 0),                   // CTY input: free
        ] {
            m.memory.set(a, W36::wrap(w));
        }
        m.start_at(0o1000);
        m.trace = Some(Vec::new());
        m.memory.log_device_writes(true);
        m.cty.input.push_back(b'x');
        m.run_until(200_000, |m| m.instructions >= 3000).unwrap();
        let t = m.trace.take().unwrap();
        let kind_addr = |e: u64| (e >> 22 & 3, e & 0o17777777);
        let has = |k: u64, a: u64| t.iter().any(|&e| kind_addr(e) == (k, a));
        assert!(has(TRACE_FETCH, 0o1000), "fetch of 1000");
        assert!(has(TRACE_READ, 0o4000), "read of 4000");
        assert!(has(TRACE_WRITE, 0o4001), "write of 4001");
        assert_eq!(m.memory[0o32].get(), 0o400 | u64::from(b'x'), "word 32");
        assert!(has(TRACE_DEVICE_WRITE, 0o32), "the 8080 writes word 32");
        assert!(!has(TRACE_READ, 0o1), "no AC reference");
        // The counts do not go back.
        assert!(t.windows(2).all(|p| p[0] >> 24 <= p[1] >> 24));
        assert_eq!(
            trace_entry(5, TRACE_WRITE, 0o4001),
            5 << 24 | 2 << 22 | 0o4001
        );
    }
}
