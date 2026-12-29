//! The bundle: a folder that Macs show as one file, with the whole app in it. Updates replace all of it.

use std::ffi::OsStr;
use std::io::{Error, Result};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The bundle that a program is in, if it is.
pub fn of(program: &Path) -> Option<&Path> {
    let bundle = program.ancestors().nth(3)?;
    let inside = program.parent()?.ends_with("Contents/MacOS");
    (inside && bundle.extension().is_some_and(|e| e == "app")).then_some(bundle)
}

/// A neighbour that Finder doesn't show.
fn beside(bundle: &Path, end: &str) -> PathBuf {
    let name = bundle.file_name().unwrap_or_default().to_string_lossy();
    bundle.with_file_name(format!(".{name}{end}"))
}

/// Whether there can be anything new where it is. In a disk image there can't, nor where macOS
/// puts an app that was opened right after downloading it, without moving it.
pub fn has_room(bundle: &Path) -> Result<()> {
    let fresh = beside(bundle, ".new");
    // of an update that didn't get to its end
    let _ = std::fs::remove_dir_all(&fresh);
    std::fs::create_dir(&fresh)?;
    std::fs::remove_dir(&fresh)
}

/// Runs a program of the system's until it ends.
fn run<A: AsRef<OsStr>>(name: impl AsRef<OsStr>, args: impl IntoIterator<Item = A>) -> Result<()> {
    let name = name.as_ref();
    let out = Command::new(name).args(args).stdin(Stdio::null()).output()?;
    if out.status.success() {
        return Ok(());
    }
    let why = String::from_utf8_lossy(&out.stderr);
    let why = why.lines().last().map_or(out.status.to_string(), str::to_string);
    let name = Path::new(name).file_name().unwrap_or_default().to_string_lossy();
    Err(Error::other(format!("{name}: {why}")))
}

/// Puts the app in a disk image in the place of the one that `program` is in. What runs keeps the old
/// one, which goes away at the next start.
pub fn replace(image: &[u8], program: &Path) -> Result<()> {
    let bundle = of(program).ok_or_else(|| Error::other("not in an app"))?;
    let fresh = beside(bundle, ".new");
    let dir = std::env::temp_dir().join(format!("excalidraw-rs-image-{}", crate::model::new_id()));
    let made = std::fs::create_dir(&dir).and_then(|()| {
        copy(image, &dir, &fresh)?;
        // whole, and nothing that this Mac can't run, such as one for a later macOS
        run("/usr/bin/codesign", [OsStr::new("--verify"), "--deep".as_ref(), "--strict".as_ref(), fresh.as_ref()])?;
        let inside = program.strip_prefix(bundle).map_err(Error::other)?;
        // it ends at once, as it's asked nothing
        run(fresh.join(inside), ["--mcp"])
    });
    let _ = std::fs::remove_dir_all(&dir);
    made.and_then(|()| swap(bundle, &fresh)).inspect_err(|_| {
        let _ = std::fs::remove_dir_all(&fresh);
    })
}

/// Copies the app out of a disk image.
fn copy(image: &[u8], dir: &Path, to: &Path) -> Result<()> {
    let (file, open) = (dir.join("new.dmg"), dir.join("image"));
    std::fs::write(&file, image)?;
    let _ = std::fs::remove_dir_all(to);
    let hdiutil = |args: &[&OsStr]| run("/usr/bin/hdiutil", args);
    let options = ["attach", "-nobrowse", "-noautoopen", "-readonly", "-mountpoint"].map(OsStr::new);
    hdiutil(&[&options[..], &[open.as_ref(), file.as_ref()]].concat())?;
    let copied = open.read_dir().and_then(|files| {
        let app = files.flatten().map(|f| f.path()).find(|p| p.extension().is_some_and(|e| e == "app"));
        run("/usr/bin/ditto", [app.ok_or_else(|| Error::other("no app in the disk image"))?.as_path(), to])
    });
    // the system may still be looking at it
    for _ in 0..5 {
        if hdiutil(&["detach".as_ref(), "-force".as_ref(), open.as_ref()]).is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    copied
}

/// Both are only renamed, so there's never half an app.
fn swap(bundle: &Path, fresh: &Path) -> Result<()> {
    let old = (1..).map(|n| beside(bundle, &format!(".old{n}"))).find(|p| !p.exists()).expect("some are free");
    std::fs::rename(bundle, &old)?;
    std::fs::rename(fresh, bundle).inspect_err(|_| {
        let _ = std::fs::rename(&old, bundle);
    })
}

/// Removes what earlier updates left.
pub fn clean_up(bundle: &Path) {
    let old = beside(bundle, ".old").file_name().unwrap_or_default().to_string_lossy().into_owned();
    for f in bundle.parent().and_then(|d| d.read_dir().ok()).into_iter().flatten().flatten() {
        let name = f.file_name().to_string_lossy().into_owned();
        if name.strip_prefix(&old).is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())) {
            let _ = std::fs::remove_dir_all(f.path());
        }
    }
}

/// Starts the app that `program` is in, though this one hasn't ended yet.
pub fn start(program: &Path) -> Result<()> {
    let bundle = of(program).ok_or_else(|| Error::other("not in an app"))?;
    run("/usr/bin/open", ["-n".as_ref(), bundle.as_os_str()])
}
