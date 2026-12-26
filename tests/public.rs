//! Regression on public documents (Phase 9, ADR-0064): the documents in `tests/public/` (its
//! README: publications cleared for this, and made-up documents), run through `okra process` on every CI machine
//! (macOS and Windows) and compared with the expected text files in `tests/public/expected/`
//! (all but the first line, which names okra's version). After an intended change:
//! `OKRA_BLESS=1 cargo test --release --test public` rewrites the expected files; review the
//! diff before committing. Needs the runtime files (`scripts/fetch-runtime.sh`).
//!
//! The expected files come from macOS on Apple silicon, where the comparison is exact. On
//! other machines Tesseract's network computes with other SIMD instructions and reads a few
//! characters differently (barcode noise, dot leaders), so there okra's markers and the
//! mermaid charts must be the same and the words must agree to 99 % (ADR-0064). On Linux
//! (experimental) a document's chart count may differ by one: a borderline drawing read
//! slightly differently there passes or fails the chart test (ADR-0096). Needs PaddleOCR's
//! Latin line model for the non-prose spots (ADR-0105) and its models for Chinese, Japanese
//! and Korean (PLAN 56); `fetch-runtime.sh` gets them.

/// The comparison is exact where the expected files were made.
const EXACT: bool = cfg!(all(target_os = "macos", target_arch = "aarch64"));
const MIN_WORD_F1: f64 = 0.99;
/// How far a document's number of mermaid charts may differ from the expected one.
const CHART_SLACK: usize = if cfg!(target_os = "linux") { 1 } else { 0 };

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

/// Up to `max` passages where the words differ, with two words of context each:
/// `expected … → got …`.
fn differences(got: &str, expected: &str, max: usize) -> String {
    let (g, e): (Vec<&str>, Vec<&str>) = (
        got.split_whitespace().collect(),
        expected.split_whitespace().collect(),
    );
    let ops = similar::capture_diff_slices(similar::Algorithm::Patience, &e, &g);
    let mut out = Vec::new();
    for op in ops.iter().filter(|o| o.tag() != similar::DiffTag::Equal) {
        let (a, b) = (op.old_range(), op.new_range());
        let ctx = |w: &[&str], r: std::ops::Range<usize>| {
            let lo = r.start.saturating_sub(2);
            let hi = (r.end + 2).min(w.len());
            w[lo..hi].join(" ")
        };
        out.push(format!("  `{}` → `{}`", ctx(&e, a), ctx(&g, b)));
    }
    let n = out.len();
    out.truncate(max);
    if n > max {
        out.push(format!("  … {} more", n - max));
    }
    out.join("\n")
}

/// okra's markers in order (`[[page 3]]`, `[[claim 2]]` …) and the number of mermaid charts.
fn structure(text: &str) -> (Vec<String>, usize) {
    let mut markers = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find("[[") {
        let Some(j) = rest[i..].find("]]") else { break };
        markers.push(rest[i..i + j + 2].to_string());
        rest = &rest[i + j + 2..];
    }
    (markers, text.matches("```mermaid").count())
}

/// Word F1 of `got` against `expected` (bags of words). A Chinese, Japanese or Korean character
/// is a word of its own (PLAN 56): sentences there have no spaces, or spaces OCR gets wrong.
fn word_f1(got: &str, expected: &str) -> f64 {
    use okra::pipeline::layout::digital::cjk;
    use std::collections::HashMap;
    fn bag(t: &str) -> HashMap<&str, usize> {
        let mut m = HashMap::new();
        for w in t.split_whitespace() {
            for part in w.split_inclusive(cjk) {
                // The characters before a CJK one, then that one.
                let at = part.char_indices().next_back().filter(|&(_, c)| cjk(c));
                let (before, own) = part.split_at(at.map_or(part.len(), |(i, _)| i));
                for x in [before, own].into_iter().filter(|x| !x.is_empty()) {
                    *m.entry(x).or_default() += 1;
                }
            }
        }
        m
    }
    let (g, e) = (bag(got), bag(expected));
    let common: usize = g
        .iter()
        .map(|(w, n)| (*n).min(*e.get(w).unwrap_or(&0)))
        .sum();
    let (ng, ne): (usize, usize) = (g.values().sum(), e.values().sum());
    if ng + ne == 0 {
        return 1.0;
    }
    2.0 * common as f64 / (ng + ne) as f64
}

fn body(text: &str) -> String {
    let text = text.replace("\r\n", "\n");
    text.split_once('\n')
        .map_or(String::new(), |(_, rest)| rest.to_string())
}

#[test]
fn structure_and_word_f1() {
    let (m, c) = structure("a [[page 1]] b [[claim 2]] ```mermaid\nx```");
    assert_eq!(m, ["[[page 1]]", "[[claim 2]]"]);
    assert_eq!(c, 1);
    assert_eq!(word_f1("a b c", "a b c"), 1.0);
    assert!((word_f1("a b c d", "a b c e") - 0.75).abs() < 1e-9);
    // By character: one of four differs; a space more or less is no difference.
    assert!((word_f1("水位検知", "水位検出") - 0.75).abs() < 1e-9);
    assert_eq!(word_f1("ポンプ５を 動かす", "ポンプ５を動かす"), 1.0);
    assert_eq!(word_f1("(22)出願日2097.7.1", "(22) 出願日 2097.7.1"), 1.0);
}

#[test]
fn public_documents_match_their_expected_text() {
    let exe = Path::new(env!("CARGO_BIN_EXE_okra"));
    if common::runtime().is_none() {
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
    let mut notes: Vec<String> = Vec::new();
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
            if got != expected && EXACT {
                failures.push(format!(
                    "{stem}.{ext}: not identical\n{}",
                    differences(&got, &expected, 20)
                ));
            } else if got != expected {
                let f1 = word_f1(&got, &expected);
                let (sg, se) = (structure(&got), structure(&expected));
                if sg.1.abs_diff(se.1) > CHART_SLACK {
                    failures.push(format!(
                        "{stem}.{ext}: {} mermaid charts, expected {}",
                        sg.1, se.1
                    ));
                }
                if sg.0 != se.0 {
                    let k = sg.0.iter().zip(&se.0).position(|(a, b)| a != b);
                    let at = k.unwrap_or(sg.0.len().min(se.0.len()));
                    failures.push(format!(
                        "{stem}.{ext}: markers differ at #{at}: got {:?}, expected {:?} ({} vs {} markers)",
                        sg.0.get(at),
                        se.0.get(at),
                        sg.0.len(),
                        se.0.len()
                    ));
                }
                if f1 < MIN_WORD_F1 {
                    failures.push(format!("{stem}.{ext}: word F1 {f1:.4} < {MIN_WORD_F1}"));
                }
                let note = format!(
                    "{stem}.{ext}: not identical; word F1 {f1:.4}\n{}",
                    differences(&got, &expected, 20)
                );
                eprintln!("{note}");
                notes.push(note);
            }
        }
    }
    // The notes also go to `target/public-notes.txt` (CI prints it into the log) and on
    // GitHub to the run's summary page: a passing test's output is hidden from the log.
    let _ = std::fs::write("target/public-notes.txt", notes.join("\n"));
    if let Some(summary) = std::env::var_os("GITHUB_STEP_SUMMARY")
        && !notes.is_empty()
    {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(summary)
        {
            let _ = writeln!(
                f,
                "### Public set on {}\n\n```\n{}\n```\n",
                std::env::consts::OS,
                notes.join("\n")
            );
        }
    }
    if failures.is_empty() {
        let _ = std::fs::remove_dir_all(&out);
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
