//! The picture that the PL makes (rtl/panel/), in the simulation of
//! tb/panel/tb_panel.cpp, against the picture of this crate. `make
//! cosim-panel` gives the program in `KS10_PANEL_MODEL`.

use std::path::PathBuf;
use std::process::Command;

use ks10_panel::Picture;
use ks10_panel::table::{LAMPS, SWEEP, WIDTH};

/// Lamp n is on for the first `on` clocks of each `period` clocks.
fn lamps() -> Vec<(u32, u32)> {
    (0..LAMPS as u32)
        .map(|n| match n {
            // Loops of a few clocks, as those of a program.
            0..=19 => (n + 2, 1),
            20..=39 => (n - 18, n - 19),
            // Long times.
            40..=59 => (1009, 50 * (n - 40)),
            // Each brightness, also the first and the last one.
            _ => (LAMPS as u32 - 61, n - 60),
        })
        .collect()
}

#[test]
fn the_picture_of_the_pl_is_the_picture_of_the_host() {
    let Some(model) = std::env::var_os("KS10_PANEL_MODEL") else {
        eprintln!("SKIPPED: KS10_PANEL_MODEL is not set (make cosim-panel)");
        return;
    };
    let dir =
        PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("panel-pl-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = |n: &str| dir.join(n);
    let lamps = lamps();
    assert!(lamps.iter().all(|&(p, _)| p % SWEEP as u32 != 0));
    let text: String = lamps.iter().map(|(p, n)| format!("{p} {n}\n")).collect();
    std::fs::write(file("lamps.txt"), text).unwrap();
    let run = Command::new(model)
        .args(["lamps.txt", "bright.txt", "picture.ppm"].map(file))
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );

    // The brightness is the share of time, with an error of the filter: its
    // step in the simulation is 1/256.
    let text = std::fs::read_to_string(file("bright.txt")).unwrap();
    let bright: Vec<u8> = text.lines().map(|l| l.parse().unwrap()).collect();
    assert_eq!(bright.len(), LAMPS);
    for (n, (&b, (period, on))) in bright.iter().zip(lamps).enumerate() {
        let want = 255.0 * f64::from(on) / f64::from(period);
        assert!(
            (f64::from(b) - want).abs() <= 4.0,
            "lamp {n}: {b}, not {want}"
        );
        assert!(on != 0 || b == 0, "lamp {n} is off");
        assert!(on != period || b == 255, "lamp {n} is on");
    }

    let mut host = Picture::new();
    host.show(bright.as_slice().try_into().unwrap());
    let (host, pl) = (host.ppm(), std::fs::read(file("picture.ppm")).unwrap());
    assert_eq!(host.len(), pl.len());
    if let Some(k) = (0..host.len()).find(|&k| host[k] != pl[k]) {
        let k = (k - 16) / 3;
        panic!(
            "the first difference is at x {}, y {}",
            k % WIDTH,
            k / WIDTH
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
