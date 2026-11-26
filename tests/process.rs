//! End-to-end: `ocrauto process` on the synthetic sample. Needs the runtime files next to the
//! test binary (`scripts/fetch-runtime.sh`); skipped with a message when they're missing.

use std::path::Path;
use std::process::Command;

#[test]
fn process_writes_text_layer_and_txt() {
    let exe = Path::new(env!("CARGO_BIN_EXE_ocrauto"));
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
    let out = std::env::temp_dir().join(format!("ocrauto-test-{}", std::process::id()));
    std::fs::create_dir_all(&out).unwrap();
    let pdf = out.join("sample.pdf");
    let status = Command::new(exe)
        .args(["process", "tests/data/sample.pdf", "-o"])
        .arg(&pdf)
        .status()
        .unwrap();
    assert!(status.success());

    let txt = std::fs::read_to_string(pdf.with_extension("txt")).unwrap();
    assert!(txt.starts_with("[page 1]\n"), "{txt}");
    assert!(
        txt.contains("[0012] In one embodiment, the sensing unit detects a sequence of taps"),
        "{txt}"
    );
    let doc = lopdf::Document::load(&pdf).unwrap();
    let page = *doc.get_pages().get(&1).unwrap();
    let content = String::from_utf8_lossy(&doc.get_page_content(page)).into_owned();
    assert!(content.contains("3 Tr"), "no invisible text layer");
    std::fs::remove_dir_all(&out).unwrap();
}
