//! Regression on public documents (Phase 9, ADR-0064): the owner's own patents in
//! `tests/public/`, cleared for publication, run through `okra process` on every CI machine
//! (macOS and Windows) and compared with the expected text files in `tests/public/expected/`
//! (all but the first line, which names okra's version). After an intended change:
//! `OKRA_BLESS=1 cargo test --release --test public` rewrites the expected files; review the
//! diff before committing. Needs the runtime files (`scripts/fetch-runtime.sh`).

use std::path::{Path, PathBuf};
use std::process::Command;

fn body(text: &str) -> String {
    let text = text.replace("\r\n", "\n");
    text.split_once('\n')
        .map_or(String::new(), |(_, rest)| rest.to_string())
}

#[test]
fn public_documents_match_their_expected_text() {
    let exe = Path::new(env!("CARGO_BIN_EXE_okra"));
    let dir = exe.parent().unwrap();
    let has_pdfium = ["libpdfium.dylib", "pdfium.dll", "libpdfium.so"]
        .iter()
        .any(|lib| dir.join(lib).exists());
    if !has_pdfium || !dir.join("tessdata/eng.traineddata").exists() {
        eprintln!("skipped: runtime files missing in {}", dir.display());
        return;
    }
    let bless = std::env::var_os("OKRA_BLESS").is_some();
    let public = Path::new("tests/public");
    let out = std::env::temp_dir().join(format!("okra-public-{}", std::process::id()));
    std::fs::create_dir_all(&out).unwrap();
    let mut pdfs: Vec<PathBuf> = std::fs::read_dir(public)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "pdf"))
        .collect();
    pdfs.sort();
    assert!(!pdfs.is_empty(), "no PDFs in {}", public.display());
    let mut failures = Vec::new();
    for pdf in &pdfs {
        let stem = pdf.file_stem().unwrap().to_string_lossy().to_string();
        let dest = out.join(format!("{stem}.pdf"));
        let o = Command::new(exe)
            .arg("process")
            .arg(pdf)
            .args(["--text", "txt,md", "--mermaid", "--no-progress", "-o"])
            .arg(&dest)
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "{stem}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        for ext in ["txt", "md"] {
            let got = std::fs::read_to_string(out.join(format!("{stem}.{ext}"))).unwrap();
            let expected_path = public.join("expected").join(format!("{stem}.{ext}"));
            if bless {
                std::fs::write(&expected_path, &got).unwrap();
                continue;
            }
            let expected = std::fs::read_to_string(&expected_path)
                .unwrap_or_else(|_| panic!("missing {}", expected_path.display()));
            let (got, expected) = (body(&got), body(&expected));
            if got != expected {
                let line = got
                    .lines()
                    .zip(expected.lines())
                    .position(|(a, b)| a != b)
                    .unwrap_or(got.lines().count().min(expected.lines().count()));
                let show = |t: &str| {
                    t.lines()
                        .nth(line)
                        .unwrap_or("(end)")
                        .chars()
                        .take(200)
                        .collect::<String>()
                };
                failures.push(format!(
                    "{stem}.{ext}: first difference at line {}\n  expected: {}\n  got:      {}\n  (output kept in {})",
                    line + 2,
                    show(&expected),
                    show(&got),
                    out.display()
                ));
            }
        }
    }
    if failures.is_empty() {
        let _ = std::fs::remove_dir_all(&out);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
