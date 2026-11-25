//! Compare an OCR output with a reference text.
//!
//! Usage: cargo run --example ocr_eval -- REFERENCE.txt HYPOTHESIS.txt [--cjk]
//! Prints one tab-separated line: cer, bag precision, recall, f1, paragraph-number recall.

use ocrauto::eval;
use std::{env, fs};

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let cjk = args.iter().any(|a| a == "--cjk");
    let files: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    let [r, h] = files[..] else {
        eprintln!("usage: ocr_eval REFERENCE HYPOTHESIS [--cjk]");
        std::process::exit(2);
    };
    let reference = fs::read_to_string(r).expect("read reference");
    let hypothesis = fs::read_to_string(h).expect("read hypothesis");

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
    let para = eval::paragraph_number_prf(&reference, &hypothesis);
    println!(
        "cer={cer:.4}\tP={:.4}\tR={:.4}\tF1={:.4}\tpara_R={:.4}",
        prf.precision, prf.recall, prf.f1, para.recall
    );
}
