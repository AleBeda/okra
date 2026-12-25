//! Shared by the tests that run okra whole.

use std::path::{Path, PathBuf};

/// The folder of the test build, with pdfium and `tessdata` beside okra
/// (`scripts/fetch-runtime.sh`). Without them `None`: the test is skipped, with a message.
/// CI fetches them, so there a missing file is a failure, not a test that passed.
pub fn runtime() -> Option<PathBuf> {
    let dir = Path::new(env!("CARGO_BIN_EXE_okra")).parent()?;
    let lib = ["libpdfium.dylib", "pdfium.dll", "libpdfium.so"];
    if lib.iter().any(|l| dir.join(l).exists()) && dir.join("tessdata/eng.traineddata").exists() {
        return Some(dir.to_path_buf());
    }
    let missing = format!(
        "runtime files missing in {} (run scripts/fetch-runtime.sh)",
        dir.display()
    );
    assert!(std::env::var_os("CI").is_none(), "{missing}");
    eprintln!("skipped: {missing}");
    None
}
