//! End-to-end: `okra process` on the synthetic sample. Needs the runtime files next to the
//! test binary (`scripts/fetch-runtime.sh`); skipped with a message when they're missing.

use std::path::Path;
use std::process::Command;

#[test]
fn process_writes_text_layer_txt_and_md() {
    let exe = Path::new(env!("CARGO_BIN_EXE_okra"));
    let dir = exe.parent().unwrap();
    let has_pdfium = ["libpdfium.dylib", "pdfium.dll", "libpdfium.so"]
        .iter()
        .any(|lib| dir.join(lib).exists());
    if !has_pdfium || !dir.join("tessdata/eng.traineddata").exists() {
        eprintln!(
            "skipped: runtime files missing in {} (run scripts/fetch-runtime.sh)",
            dir.display()
        );
        return;
    }
    let out = std::env::temp_dir().join(format!("okra-test-{}", std::process::id()));
    std::fs::create_dir_all(&out).unwrap();
    let pdf = out.join("sample.pdf");
    let status = Command::new(exe)
        .args(["process", "tests/data/sample.pdf", "-o"])
        .arg(&pdf)
        .args(["--text", "txt,md", "--md-name", "_md.txt"])
        .status()
        .unwrap();
    assert!(status.success());

    let txt = std::fs::read_to_string(pdf.with_extension("txt")).unwrap();
    let (first, rest) = txt.split_once("\n\n").unwrap();
    assert!(
        first.starts_with("<!-- sample.pdf as text, by okra "),
        "{txt}"
    );
    assert!(rest.starts_with("[[page 1]] "), "{txt}");
    assert!(
        txt.contains("[0012] In one embodiment, the sensing unit detects a sequence of taps"),
        "{txt}"
    );
    let md = std::fs::read_to_string(out.join("sample_md.txt")).unwrap();
    assert!(
        md.contains("\n\n`[[page 1]]` [0012] In one embodiment"),
        "{md}"
    );
    let doc = lopdf::Document::load(&pdf).unwrap();
    let page = *doc.get_pages().get(&1).unwrap();
    let content = String::from_utf8_lossy(&doc.get_page_content(page)).into_owned();
    assert!(content.contains("3 Tr"), "no invisible text layer");

    // Without --text: both text files, the Markdown as X.md (PLAN 50).
    let plain = out.join("plain.pdf");
    let status = Command::new(exe)
        .args(["process", "tests/data/sample.pdf", "-o"])
        .arg(&plain)
        .status()
        .unwrap();
    assert!(status.success());
    assert!(plain.with_extension("txt").exists(), "no X.txt by default");
    assert!(plain.with_extension("md").exists(), "no X.md by default");
    std::fs::remove_dir_all(&out).unwrap();
}

#[test]
fn options_before_the_command_apply_to_it() {
    let exe = Path::new(env!("CARGO_BIN_EXE_okra"));
    let dir = exe.parent().unwrap();
    let has_pdfium = ["libpdfium.dylib", "pdfium.dll", "libpdfium.so"]
        .iter()
        .any(|lib| dir.join(lib).exists());
    if !has_pdfium || !dir.join("tessdata/eng.traineddata").exists() {
        eprintln!("skipped: runtime files missing in {}", dir.display());
        return;
    }
    let out = std::env::temp_dir().join(format!("okra-test-before-{}", std::process::id()));
    std::fs::create_dir_all(&out).unwrap();
    let pdf = out.join("sample.pdf");
    let status = Command::new(exe)
        .args(["--text", "md", "--md-name", "md.txt", "process"])
        .args(["tests/data/sample.pdf", "--no-progress", "-o"])
        .arg(&pdf)
        .status()
        .unwrap();
    assert!(status.success());
    assert!(out.join("sample.md.txt").exists());
    assert!(!out.join("sample.txt").exists());
    // `--dir` is for the terminal UI only: an error, not silently ignored.
    let o = Command::new(exe)
        .args(["--dir", "x", "process", "tests/data/sample.pdf"])
        .output()
        .unwrap();
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("for the terminal UI"));
    let _ = std::fs::remove_dir_all(&out);
}
