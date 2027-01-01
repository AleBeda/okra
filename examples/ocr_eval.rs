//! Compare an OCR output with a reference text.
//!
//! Usage: cargo run --example ocr_eval -- REFERENCE.txt HYPOTHESIS.txt [--cjk]
//! Line-end hyphenation is joined, typographic quotes are folded to ASCII, and with `--cjk`
//! full-width letters and digits too, in both texts first.
//! Prints one tab-separated line: cer, bag precision, recall, f1, paragraph-number recall.

use okra::eval;
use std::{env, fs};

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let cjk = args.iter().any(|a| a == "--cjk");
    let files: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    let [r, h] = files[..] else {
        eprintln!("usage: ocr_eval REFERENCE HYPOTHESIS [--cjk]");
        std::process::exit(2);
    };
    let prep = |path: &str| {
        let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("read {path}: {e}"));
        let text = eval::fold_quotes(&eval::dehyphenate(&text));
        // OCR writes `0` for a full-width `０`.
        if cjk { eval::fold_width(&text) } else { text }
    };
    let (reference, hypothesis) = (prep(r), prep(h));

    let (cer, prf) = if cjk {
        (
            eval::cer(
                &eval::strip_whitespace(&reference),
                &eval::strip_whitespace(&hypothesis),
            ),
            eval::char_prf(&reference, &hypothesis),
        )
    } else {
        (
            eval::cer(&eval::normalize(&reference), &eval::normalize(&hypothesis)),
            eval::word_prf(&reference, &hypothesis),
        )
    };
    let para = if eval::paragraph_numbers(&reference).is_empty() {
        "n/a".to_string()
    } else {
        format!(
            "{:.4}",
            eval::paragraph_number_prf(&reference, &hypothesis).recall
        )
    };
    println!(
        "cer={cer:.4}\tP={:.4}\tR={:.4}\tF1={:.4}\tpara_R={para}",
        prf.precision, prf.recall, prf.f1
    );
}
