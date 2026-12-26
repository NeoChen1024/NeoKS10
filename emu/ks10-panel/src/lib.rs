//! The front panel (docs/front-panel.md): a sample of its lamps, the share
//! of time that each one is on, its brightness, and the picture.
//!
//! The lamps, their places and the cells of the picture come from
//! `spec/panel.toml`. The picture has only cells, as the one that the PL
//! makes.

pub mod table;

use std::time::Duration;

use table::{
    COLS, HEIGHT, LAMP_OFF, LAMP_ON, LAMPS, LEVEL, PALETTE, ROWS, SHAPE, SIGNALS, TILES, WIDTH,
};

/// The lamps of one signal: `count` lamps from lamp `first`, the most
/// significant bit first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Signal {
    pub first: usize,
    pub count: usize,
}

/// One bit for each lamp.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sample([u64; LAMPS.div_ceil(64)]);

impl Sample {
    /// Show the low `count` bits of `value` on the lamps of `s`.
    pub fn set(&mut self, s: Signal, value: u64) {
        for k in 0..s.count {
            let n = s.first + k;
            let bit = value >> (s.count - 1 - k) & 1;
            self.0[n / 64] = self.0[n / 64] & !(1 << (n % 64)) | bit << (n % 64);
        }
    }

    pub fn get(&self, s: Signal) -> u64 {
        (s.first..s.first + s.count).fold(0, |v, n| v << 1 | u64::from(self.lamp(n)))
    }

    pub fn lamp(&self, n: usize) -> bool {
        self.0[n / 64] >> (n % 64) & 1 != 0
    }
}

/// The share of time that each lamp is on: 0 is never, 255 is always.
pub type Shares = [u8; LAMPS];

/// The names and the sizes of the signals. Two programs with the same text
/// have the same lamps.
pub fn signals() -> String {
    let v: Vec<String> = SIGNALS
        .iter()
        .map(|(n, s)| format!("{n}:{}", s.count))
        .collect();
    v.join(" ")
}

/// A frame as text: two hexadecimal digits for each lamp.
pub fn frame_text(f: &Shares) -> String {
    f.iter().map(|b| format!("{b:02x}")).collect()
}

/// The frame of a text of [`frame_text`].
pub fn frame_of(text: &str) -> Option<Shares> {
    if text.len() != 2 * LAMPS || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut f = [0; LAMPS];
    for (k, b) in f.iter_mut().enumerate() {
        *b = u8::from_str_radix(&text[2 * k..2 * k + 2], 16).ok()?;
    }
    Some(f)
}

/// The time that each lamp is on, since the last [`Meter::take`].
#[derive(Debug)]
pub struct Meter {
    on: [u64; LAMPS],
    total: u64,
}

impl Default for Meter {
    fn default() -> Self {
        Meter {
            on: [0; LAMPS],
            total: 0,
        }
    }
}

impl Meter {
    /// The lamps had the state `s` for the time `t`.
    pub fn add(&mut self, s: &Sample, t: Duration) {
        let ns = u64::try_from(t.as_nanos()).unwrap_or(u64::MAX) >> 8;
        self.total = self.total.saturating_add(ns);
        for (k, w) in s.0.iter().enumerate() {
            let mut w = *w;
            while w != 0 {
                let on = &mut self.on[64 * k + w.trailing_zeros() as usize];
                *on = on.saturating_add(ns);
                w &= w - 1;
            }
        }
    }

    /// The shares of the time so far; the next time starts here.
    pub fn take(&mut self) -> Shares {
        let m = std::mem::take(self);
        let total = u128::from(m.total.max(1));
        m.on.map(|on| ((u128::from(on) * 255 + total / 2) / total) as u8)
    }
}

/// The brightness of the lamps: an exponential moving average of the shares,
/// for the lag of a filament.
#[derive(Clone, Debug)]
pub struct Brightness {
    tau: Duration,
    now: [f32; LAMPS],
}

impl Brightness {
    pub fn new(tau: Duration) -> Brightness {
        Brightness {
            tau,
            now: [0.0; LAMPS],
        }
    }

    /// The lamps have the shares `s` for the time `t`.
    pub fn step(&mut self, s: &Shares, t: Duration) {
        let k = if self.tau.is_zero() {
            1.0
        } else {
            1.0 - (-t.as_secs_f32() / self.tau.as_secs_f32()).exp()
        };
        for (b, &s) in self.now.iter_mut().zip(s) {
            *b += (f32::from(s) - *b) * k;
        }
    }

    pub fn get(&self) -> Shares {
        self.now.map(|b| b.round() as u8)
    }
}

/// The picture, as 0x00RRGGBB for each pixel, line by line.
pub struct Picture {
    pixels: Vec<u32>,
    /// The place of the left upper pixel of each lamp.
    lamps: Vec<usize>,
    /// The level that each lamp shows.
    shown: Vec<Option<u8>>,
}

/// The numbers of a file in the form of `$readmemh`.
fn hex(text: &str) -> impl Iterator<Item = usize> + '_ {
    text.split_ascii_whitespace()
        .map(|w| usize::from_str_radix(w, 16).expect("a generated file"))
}

/// The colour at `level` between two colours.
fn mix(off: u32, on: u32, level: u8) -> u32 {
    [16, 8, 0].iter().fold(0, |v, &s| {
        let (a, b, l) = (off >> s & 0xff, on >> s & 0xff, u32::from(level));
        v | ((a * (255 - l) + b * l + 127) / 255) << s
    })
}

impl Default for Picture {
    fn default() -> Self {
        Self::new()
    }
}

impl Picture {
    /// The picture with all lamps off.
    pub fn new() -> Picture {
        let map: Vec<usize> = hex(include_str!("../../../rtl/gen/panel_map.hex")).collect();
        let tiles: Vec<usize> = hex(include_str!("../../../rtl/gen/panel_tiles.hex")).collect();
        assert_eq!((map.len(), tiles.len()), (COLS * ROWS, TILES * 16));
        let mut pixels = vec![0; WIDTH * HEIGHT];
        let mut lamps = vec![0; LAMPS];
        for (k, &c) in map.iter().enumerate() {
            let at = (k / COLS) * 16 * WIDTH + (k % COLS) * 8;
            if c & 0x8000 != 0 {
                if c & 0x4000 == 0 {
                    lamps[c & 0xff] = at;
                }
                continue;
            }
            let (fore, back) = (PALETTE[c >> 12 & 7], PALETTE[c >> 9 & 7]);
            for y in 0..16 {
                let line = tiles[(c & 0x1ff) * 16 + y];
                for x in 0..8 {
                    let one = line >> (7 - x) & 1 != 0;
                    pixels[at + y * WIDTH + x] = if one { fore } else { back };
                }
            }
        }
        let mut p = Picture {
            pixels,
            lamps,
            shown: vec![None; LAMPS],
        };
        p.show(&[0; LAMPS]);
        p
    }

    /// Draw the lamps. Returns true if a pixel changed.
    pub fn show(&mut self, b: &Shares) -> bool {
        let mut changed = false;
        for (n, &b) in b.iter().enumerate() {
            let level = LEVEL[usize::from(b)];
            if self.shown[n].replace(level) == Some(level) {
                continue;
            }
            changed = true;
            let colours: [u32; 4] = std::array::from_fn(|k| mix(LAMP_OFF[k], LAMP_ON[k], level));
            for (k, &part) in SHAPE.iter().enumerate() {
                self.pixels[self.lamps[n] + k / 16 * WIDTH + k % 16] = colours[usize::from(part)];
            }
        }
        changed
    }

    pub fn pixels(&self) -> &[u32] {
        &self.pixels
    }

    /// The picture as a PPM file.
    pub fn ppm(&self) -> Vec<u8> {
        let mut out = format!("P6\n{WIDTH} {HEIGHT}\n255\n").into_bytes();
        out.extend(
            self.pixels
                .iter()
                .flat_map(|p| [16, 8, 0].map(|s| (p >> s) as u8)),
        );
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use table::{ADDRESS, INDIRECT, MEMORY_DATA, PC, POWER};

    #[test]
    fn the_signals_cover_the_lamps_once() {
        let mut next = 0;
        for (name, s) in SIGNALS {
            assert_eq!(s.first, next, "{name}");
            next += s.count;
        }
        assert_eq!(next, LAMPS);
    }

    #[test]
    fn a_sample_has_the_most_significant_bit_first() {
        let mut s = Sample::default();
        s.set(MEMORY_DATA, 0o400000_000001);
        s.set(PC, 0o777777);
        s.set(PC, 0o123456);
        assert!(s.lamp(MEMORY_DATA.first) && s.lamp(MEMORY_DATA.first + 35));
        assert_eq!(s.get(MEMORY_DATA), 0o400000_000001);
        assert_eq!(s.get(PC), 0o123456);
        assert_eq!((s.get(ADDRESS), s.get(INDIRECT)), (0, 0));
    }

    #[test]
    fn a_frame_as_text() {
        let mut f = [0; LAMPS];
        (f[0], f[LAMPS - 1]) = (255, 10);
        let t = frame_text(&f);
        assert!(t.starts_with("ff00") && t.ends_with("000a"));
        assert_eq!(frame_of(&t), Some(f));
        assert_eq!(frame_of(&t[2..]), None);
        assert_eq!(frame_of(&t.replace("ff", "+f")), None);
    }

    #[test]
    fn the_meter_weighs_the_states_by_their_time() {
        let mut m = Meter::default();
        let mut s = Sample::default();
        s.set(POWER, 1);
        s.set(INDIRECT, 1);
        m.add(&s, Duration::from_millis(1));
        s.set(INDIRECT, 0);
        m.add(&s, Duration::from_millis(3));
        let t = m.take();
        assert_eq!(
            (t[POWER.first], t[INDIRECT.first], t[PC.first]),
            (255, 64, 0)
        );
        assert_eq!(m.take(), [0; LAMPS], "no time, no light");
    }

    #[test]
    fn the_brightness_goes_to_the_share_with_the_time_constant() {
        let mut on = [0; LAMPS];
        on[3] = 255;
        // One step of tau, and tau in ten steps, give 1 - 1/e.
        for n in [1, 10] {
            let mut b = Brightness::new(Duration::from_millis(100));
            for _ in 0..n {
                b.step(&on, Duration::from_millis(100 / n));
            }
            assert_eq!((b.get()[3], b.get()[4]), (161, 0), "{n} steps");
        }
        let mut b = Brightness::new(Duration::ZERO);
        b.step(&on, Duration::from_millis(1));
        assert_eq!(b.get(), on);
    }

    #[test]
    fn a_lamp_changes_only_its_own_pixels() {
        let dark = Picture::new();
        let mut p = Picture::new();
        assert!(!p.show(&[0; LAMPS]), "nothing changes");
        let mut on = [0; LAMPS];
        on[PC.first] = 255;
        assert!(p.show(&on));
        // PC is group column 18 of the row of cells 22: the lamp is at cell
        // 8 + 4 × 18 + 1 of the row 24.
        let (x0, y0) = ((8 + 4 * 18 + 1) * 8, 24 * 16);
        let changed: Vec<usize> = (0..WIDTH * HEIGHT)
            .filter(|&k| p.pixels()[k] != dark.pixels()[k])
            .collect();
        assert!(changed.iter().all(|k| {
            (x0..x0 + 16).contains(&(k % WIDTH)) && (y0..y0 + 16).contains(&(k / WIDTH))
        }));
        assert_eq!(p.pixels()[(y0 + 8) * WIDTH + x0 + 8], LAMP_ON[3]);
        assert_eq!(p.ppm().len(), 16 + 3 * WIDTH * HEIGHT);
    }
}
