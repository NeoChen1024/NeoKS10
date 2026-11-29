//! SIMH tape images for the tests that boot from a tape: each record has
//! its length before and after the frames, and a tape mark is a length
//! of 0 (docs/emulator.md, "Image formats in step 0").

use pdp10::W36;

/// A tape mark.
pub const MARK: [u8; 4] = [0; 4];

/// A record of the image. Each word is five frames in the core dump
/// format: bits 0 to 31 in four bytes, bits 32 to 35 in the low half of
/// the fifth. A record of odd length has a pad byte after its frames.
pub fn record(words: &[W36]) -> Vec<u8> {
    let mut frames = Vec::new();
    for w in words {
        let v = w.get();
        frames.extend_from_slice(&[
            (v >> 28) as u8,
            (v >> 20) as u8,
            (v >> 12) as u8,
            (v >> 4) as u8,
        ]);
        frames.push((v & 0o17) as u8);
    }
    let n = (frames.len() as u32).to_le_bytes();
    let mut b = n.to_vec();
    b.extend_from_slice(&frames);
    if frames.len() % 2 == 1 {
        b.push(0);
    }
    b.extend_from_slice(&n);
    b
}

/// A tape file: the words in records of at most 512 words, then a tape
/// mark.
pub fn file(words: &[W36]) -> Vec<u8> {
    let mut b: Vec<u8> = words.chunks(0o1000).flat_map(record).collect();
    b.extend_from_slice(&MARK);
    b
}
