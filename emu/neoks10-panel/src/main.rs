//! The front panel of a running `neoks10` (docs/front-panel.md). It is a
//! client of the control socket.

mod window;

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ks10_panel::table::{LAMPS, TAU_MS};
use ks10_panel::{Brightness, Picture, Shares};

const USAGE: &str = "\
Usage: neoks10-panel [options]

Show the front panel of a running neoks10 in a window. F11 changes to the
full screen and back, + and - change the size.

  --control PATH   the control socket (default: NEOKS10_CONTROL, else neoks10.sock)
  --command TEXT   in place of the socket, a shell command that prints what
                   \"neoks10 ctl panel\" prints, for example through ssh
  --scale N        N x N screen pixels for each pixel of the picture (default: the
                   scale of the desktop)
  --tau MS         the time constant of the brightness
  --picture FILE   write one picture as a PPM file, and end
  --after MS       the time before the picture (default 500)
";

struct Options {
    control: PathBuf,
    command: Option<String>,
    scale: Option<u32>,
    tau: Duration,
    picture: Option<PathBuf>,
    after: Duration,
}

fn options(args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut o = Options {
        control: std::env::var_os("NEOKS10_CONTROL")
            .map_or_else(|| "neoks10.sock".into(), PathBuf::from),
        command: None,
        scale: None,
        tau: Duration::from_millis(TAU_MS.into()),
        picture: None,
        after: Duration::from_millis(500),
    };
    let mut args = args;
    while let Some(a) = args.next() {
        let v = args
            .next()
            .ok_or_else(|| format!("{a}: no value, or not an option"))?;
        let ms = |v: &str| {
            v.parse()
                .map(Duration::from_millis)
                .map_err(|_| format!("{a} {v}: not a number of milliseconds"))
        };
        match a.as_str() {
            "--control" => o.control = v.into(),
            "--command" => o.command = Some(v),
            "--scale" => match v.parse() {
                Ok(n @ 1..=16) => o.scale = Some(n),
                _ => return Err(format!("{a} {v}: not a number from 1 to 16")),
            },
            "--tau" => o.tau = ms(&v)?,
            "--picture" => o.picture = Some(v.into()),
            "--after" => o.after = ms(&v)?,
            _ => return Err(format!("{a}: not an option")),
        }
    }
    Ok(o)
}

/// The last frame of the connection; `None` after its end.
#[derive(Clone)]
struct Last(Arc<Mutex<Option<Shares>>>);

impl Last {
    fn get(&self) -> Option<Shares> {
        *self.0.lock().unwrap()
    }

    fn set(&self, f: Option<Shares>) {
        *self.0.lock().unwrap() = f;
    }
}

/// The lines of the control socket at `path` after the command `panel`.
fn socket(path: &Path) -> std::io::Result<Box<dyn Read + Send>> {
    let mut s = UnixStream::connect(path)?;
    s.write_all(b"panel\n")?;
    Ok(Box::new(s))
}

/// The output of a command of the shell. The command ends when it writes
/// after the end of this program.
fn shell(command: &str) -> std::io::Result<Box<dyn Read + Send>> {
    let mut c = Command::new("sh")
        .args(["-c", command])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()?;
    Ok(Box::new(c.stdout.take().expect("a pipe")))
}

/// Connect to `neoks10`. A thread keeps the last frame. The result has the
/// time constant of the brightness: 0 if the frames have the filter already.
fn connect(o: &Options) -> Result<(Last, Duration), String> {
    let (name, from) = match &o.command {
        Some(c) => (c.clone(), shell(c)),
        None => (o.control.display().to_string(), socket(&o.control)),
    };
    let at = |e: &dyn std::fmt::Display| format!("{name}: {e}");
    let mut lines = BufReader::new(from.map_err(|e| at(&e))?).lines();
    let first = lines
        .next()
        .unwrap_or_else(|| Err(std::io::ErrorKind::UnexpectedEof.into()))
        .map_err(|e| at(&e))?;
    let v: serde_json::Value = serde_json::from_str(&first).map_err(|e| at(&e))?;
    if let Some(e) = v["error"].as_str() {
        return Err(at(&e));
    }
    if v["result"]["signals"].as_str() != Some(&ks10_panel::signals()) {
        return Err(at(
            &"this neoks10 has other lamps: use programs of the same version",
        ));
    }
    let last = Last(Arc::new(Mutex::new(Some([0; LAMPS]))));
    let to = last.clone();
    std::thread::spawn(move || {
        let frames = lines.map_while(|l| l.ok().and_then(|l| ks10_panel::frame_of(&l)));
        for f in frames {
            to.set(Some(f));
        }
        to.set(None);
    });
    let filtered = v["result"]["filtered"].as_bool() == Some(true);
    Ok((last, if filtered { Duration::ZERO } else { o.tau }))
}

fn run(o: &Options) -> Result<(), String> {
    let (last, tau) = connect(o)?;
    match &o.picture {
        Some(p) => write_picture(&last, tau, o.after, p),
        None => window::run(last, tau, o.scale),
    }
}

/// Write the picture after the time `after`.
fn write_picture(last: &Last, tau: Duration, after: Duration, file: &Path) -> Result<(), String> {
    let mut lamps = Brightness::new(tau);
    let mut picture = Picture::new();
    let start = Instant::now();
    let mut then = start;
    while let Some(f) = last.get() {
        let now = Instant::now();
        lamps.step(&f, now - then);
        then = now;
        if now - start >= after {
            picture.show(&lamps.get());
            return std::fs::write(file, picture.ppm())
                .map_err(|e| format!("{}: {e}", file.display()));
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    Err("neoks10 ended".into())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    match options(args.into_iter()).and_then(|o| run(&o)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("neoks10-panel: {e}");
            ExitCode::FAILURE
        }
    }
}
