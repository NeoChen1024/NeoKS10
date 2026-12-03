//! The tests of `ks10-pl lockstep` on the model of the block (`FakeKs10`),
//! with small images that the tests write: no third-party words.

use ks10_core_uop::cases::FILLS;
use ks10_pl::core::PlCore;
use ks10_pl::diag::{self, Options, PERIOD, parse_image};
use ks10_pl::fake::FakeKs10;
use ks10_pl::session::Outcome;

/// A session of the images `texts`.
fn session(texts: &[&str]) -> (Outcome, String) {
    let o = Options {
        images: texts.iter().map(|t| parse_image(t).unwrap()).collect(),
        cram: None,
        period: PERIOD,
        switches: None,
        build: None,
        ucycle_ns: None,
    };
    let mut core = PlCore::new(FakeKs10::new(FILLS[0]));
    let mut out = Vec::new();
    let outcome = diag::run(&mut core, &o, &mut out, &mut Vec::new()).unwrap();
    (outcome, String::from_utf8(out).unwrap())
}

/// AOS 30047 and JRST 30000: PASCNT counts up at each pass.
const COUNT: &str = "diag COUNT 3 30000\nword 30000 350000030047\nword 30001 254000030000\n";
/// HALT 30000 at the start: the program halts before PASCNT counts.
const HALT: &str = "diag HALT 3 30000\nword 30000 254200030000\n";

// A program that counts PASCNT to its iterations passes; a program that
// halts fails with the halt.
#[test]
fn pass_and_halt() {
    let (o, out) = session(&[COUNT]);
    assert!(o.passed(), "{out}");
    assert!(out.contains("pass [COUNT] PASCNT 3 at microcycle"), "{out}");
    let (o, out) = session(&[HALT]);
    assert!(!o.passed() && o.differ == 1, "{out}");
    assert!(out.contains("FAIL [HALT] a halt: code 1 PC 30000"), "{out}");
}

// Each image starts with a guest memory of 0, as each program of
// tests/diag.rs and of tb_ks10 --diag: the PASCNT of the first image does
// not end the second at once (decision 56, "Start").
#[test]
fn each_image_starts_with_a_memory_of_0() {
    let (o, out) = session(&[COUNT, HALT]);
    assert_eq!((o.equal, o.differ, o.not_run), (1, 1, 0), "{out}");
    assert!(out.contains("FAIL [HALT] a halt"), "{out}");
}
