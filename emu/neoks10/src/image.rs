//! New images (docs/emulator.md, "Image formats in step 0"): the program
//! `neoks10 image create` and the flag `--create` of `disk attach` and
//! `tape mount`.

use std::fs::OpenOptions;
use std::path::Path;

use crate::engine::Kind;

/// Make a new empty image at `path`. The file must not exist, so that
/// an image is never written over. A disk image has the full size of an
/// RP06, as a sparse file of zero words; a tape image is empty, a tape
/// at its load point with no data.
pub fn create(kind: Kind, path: &Path) -> Result<(), String> {
    let f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if kind == Kind::Disk {
        f.set_len(ks10_machine::rh11::IMAGE_BYTES)
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

/// `neoks10 image create rp06|tape FILE`.
pub fn cli(args: &[String]) -> Result<i32, String> {
    let usage = "usage: neoks10 image create rp06|tape FILE";
    let [verb, kind, file] = args else {
        return Err(usage.into());
    };
    let kind = match (verb.as_str(), kind.as_str()) {
        ("create", "rp06") => Kind::Disk,
        ("create", "tape") => Kind::Tape,
        _ => return Err(usage.into()),
    };
    create(kind, Path::new(file))?;
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("neoks10-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    // An RP06 image has 815 cylinders of 19 tracks of 20 sectors of 128
    // words, 8 bytes each (devregs::rp06); a tape image is empty. A second
    // create of the same file fails and leaves the image as it was.
    #[test]
    fn create_makes_new_images_only() {
        let d = dir("create");
        let disk = d.join("rp0.dsk");
        let tape = d.join("out.tape");
        let arg = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            cli(&arg(&["create", "rp06", disk.to_str().unwrap()])),
            Ok(0)
        );
        assert_eq!(
            std::fs::metadata(&disk).unwrap().len(),
            815 * 19 * 20 * 128 * 8
        );
        assert_eq!(
            cli(&arg(&["create", "tape", tape.to_str().unwrap()])),
            Ok(0)
        );
        assert_eq!(std::fs::metadata(&tape).unwrap().len(), 0);
        std::fs::write(&tape, b"data").unwrap();
        assert!(create(Kind::Tape, &tape).unwrap_err().contains("exists"));
        assert_eq!(std::fs::read(&tape).unwrap(), b"data");
        assert!(cli(&arg(&["create", "rp07", "x"])).is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
