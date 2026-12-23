//! A sample to try (PLAN 48, ADR-0196): two of the owner's own patents, cleared for
//! publication (`tests/public`), bundled in `samples/` beside the executable: a scanned US
//! grant and a born-digital German patent. `okra demo` copies them into a folder of their
//! own, converts them and opens the folder; in the terminal UI, `T` on an empty
//! Directories pane copies them and watches the folder.

use std::path::{Path, PathBuf};

/// The sample files.
pub const SAMPLES: [&str; 2] = ["US5937170.pdf", "DE10313645B4.pdf"];
/// The folder made for them, in the home folder.
pub const FOLDER: &str = "okra-demo";

/// Where the samples are: `samples/` beside the executable, or in a build from the
/// repository, `tests/public`.
pub fn samples() -> Option<PathBuf> {
    let beside = std::env::current_exe().ok()?.parent()?.join("samples");
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/public");
    [beside, repo]
        .into_iter()
        .find(|d| SAMPLES.iter().all(|s| d.join(s).is_file()))
}

/// The folder for the samples: `okra-demo` in the home folder.
pub fn folder() -> Option<PathBuf> {
    crate::dirspec::home().map(|h| h.join(FOLDER))
}

/// The samples copied into `dir` (those already there are left as they are: okra may have
/// converted them); their paths there.
pub fn prepare(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let from = samples().ok_or("the sample files are not installed (samples/ beside okra)")?;
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let mut out = Vec::new();
    for s in SAMPLES {
        let to = dir.join(s);
        if !to.exists() {
            std::fs::copy(from.join(s), &to)
                .map_err(|e| format!("cannot copy {s} to {}: {e}", dir.display()))?;
        }
        out.push(to);
    }
    Ok(out)
}

/// Opens a link in the default browser.
pub fn open_link(url: &str) -> std::io::Result<()> {
    if cfg!(windows) {
        // Not through `cmd /C start`: the shell would split the link at its `&`.
        return std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn()
            .map(|_| ());
    }
    open(Path::new(url))
}

/// Opens a folder in the system's file manager (Finder, Explorer, the desktop's).
pub fn open(dir: &Path) -> std::io::Result<()> {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program)
        .arg(dir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_samples_are_found_and_copied_once() {
        assert!(samples().is_some());
        let dir = std::env::temp_dir().join(format!("okra-demo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let files = prepare(&dir).unwrap();
        assert_eq!(files.len(), 2);
        std::fs::write(&files[0], "converted").unwrap();
        prepare(&dir).unwrap();
        assert_eq!(std::fs::read_to_string(&files[0]).unwrap(), "converted");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
