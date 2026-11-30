//! The processor state of a checkpoint (spec/state.toml).

use ks10_machine::state::{FIELDS, ProcState};
use pdp10::{Half, W36};

// The expected hash comes from a separate computation in Python from
// spec/state.toml: FNV-1a 64 over the 163 values of the state in the
// order of the file and two memory words, each as 8 bytes, least
// significant first.
#[test]
fn the_state_hash_follows_the_spec() {
    let mut s = ProcState::default();
    s.ac[0] = W36::wrap(1);
    s.pc = Half::wrap(0o1000);
    s.count = 5;
    assert_eq!(s.values().len(), 163);
    assert_eq!(FIELDS.iter().map(|f| f.1).sum::<usize>(), 163);
    let mem = [W36::wrap(0o777777_777777), W36::wrap(2)];
    assert_eq!(s.hash(&mem), 0x6a3a_3edf_a691_f886);
}

// The serialized form has guest words as numbers and refuses a value
// out of its range and an unknown field.
#[test]
fn the_serialized_form_checks_the_values() {
    let s = ProcState {
        ebr: W36::wrap(0o777777_777777),
        ..ProcState::default()
    };
    let text = serde_json::to_string(&s).unwrap();
    assert!(text.contains("\"ebr\":68719476735"), "{text}");
    let back: ProcState = serde_json::from_str(&text).unwrap();
    assert_eq!(back, s);
    let big = text.replace("\"ebr\":68719476735", "\"ebr\":68719476736");
    assert!(serde_json::from_str::<ProcState>(&big).is_err());
    let extra = text.replacen('{', "{\"spare\":0,", 1);
    assert!(serde_json::from_str::<ProcState>(&extra).is_err());
}
