//! Benchmark of the dither preprocessing methods (`docs/DITHERING.md`): renders a page
//! range, applies each method, OCRs with Tesseract (eng), runs the layout analysis and
//! scores the text against a reference like `layout_eval` (word F1, word 4-gram F1,
//! paragraph-number recall), with the time per page for the preprocessing and the OCR.
//! Pages run in parallel; times are per page and summed over threads.
//!
//! Usage: cargo run --release --example dither_eval -- FILE.pdf REFERENCE.txt FIRST-LAST
//!        METHOD... [--tessdata DIR] [--save DIR]
//! Methods: none, fill:N, close, median, blur:SIGMA, up2:SIGMA (`pipeline::dither`).
//! --save writes each method's text as DIR/<method>.txt.

use okra::eval;
use okra::pipeline::DPI;
use okra::pipeline::imaging::dither::{self, Method};
use okra::pipeline::imaging::render::Render;
use okra::pipeline::layout::{self, PageLayout};
use okra::pipeline::ocr::{OcrEngine, tesseract::Tesseract};
use okra::pipeline::repair::fixups;
use okra::pipeline::txt::{self, PageContent};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

/// Body text: the declaration line and the page and column markers removed.
fn body(text: &str) -> String {
    let mut out = String::new();
    for line in text
        .lines()
        .filter(|l| !l.starts_with("<!--") && !l.starts_with("[[claim tree]]"))
    {
        let mut rest = line;
        while let Some(i) = [
            "[[page ",
            "[[cover page ",
            "[[col. ",
            "[[claim ",
            "[[drawing sheet",
            "[[formula",
            "[[section",
            "[[abstract]]",
            "[[keywords]]",
            "[[references]]",
            "[[contents]]",
            "[[epo stamp]]",
            "[[footnote]]",
            "[[code]]",
            "[[end code]]",
            "[[table]]",
            "[[end table]]",
        ]
        .iter()
        .filter_map(|m| rest.find(m))
        .min()
        {
            out += &rest[..i];
            rest = rest[i..]
                .split_once("]]")
                .map_or("", |(_, r)| r.trim_start());
        }
        out += rest;
        out.push('\n');
    }
    out
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .map(PathBuf::from)
    };
    let tessdata = flag("--tessdata").unwrap_or_else(|| PathBuf::from("target/debug/tessdata"));
    let save = flag("--save");
    let pos: Vec<&String> = args
        .iter()
        .enumerate()
        .filter(|(i, a)| !(a.starts_with("--") || *i > 0 && args[i - 1].starts_with("--")))
        .map(|(_, a)| a)
        .collect();
    let (pdf, reference) = (Path::new(pos[0]), Path::new(pos[1]));
    let (first, last) = pos[2].split_once('-').unwrap();
    let (first, last): (usize, usize) = (first.parse()?, last.parse()?);
    let methods: Vec<Method> = pos[3..]
        .iter()
        .map(|m| Method::parse(m).unwrap_or_else(|| panic!("unknown method {m}")))
        .collect();
    let reference = std::fs::read_to_string(reference)?;
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let render = Render::start()?;
    let pages: Vec<usize> = (first - 1..last).collect();

    let prep = |t: &str| eval::fold_width(&eval::fold_quotes(&eval::dehyphenate(t)));
    let r = prep(&reference);
    for method in methods {
        let next = AtomicUsize::new(0);
        let results: Mutex<Vec<Option<(PageLayout, f64, f64)>>> =
            Mutex::new(pages.iter().map(|_| None).collect());
        let wall = Instant::now();
        std::thread::scope(|scope| {
            for _ in 0..threads.min(pages.len()) {
                scope.spawn(|| {
                    let mut tess = Tesseract::new(&tessdata, "eng").unwrap();
                    loop {
                        let k = next.fetch_add(1, Ordering::Relaxed);
                        let Some(&index) = pages.get(k) else { break };
                        let img = render.image(pdf, index).unwrap();
                        let t0 = Instant::now();
                        let img = dither::apply(&img, method);
                        let t1 = Instant::now();
                        let mut text = tess.recognize(&img, DPI * method.scale()).unwrap();
                        let t2 = Instant::now();
                        fixups::ocr(&mut text);
                        let layout = layout::analyze(&text);
                        let ms = |a: Instant, b: Instant| (b - a).as_secs_f64() * 1000.0;
                        results.lock().unwrap()[k] = Some((layout, ms(t0, t1), ms(t1, t2)));
                    }
                });
            }
        });
        let results: Vec<(PageLayout, f64, f64)> = results
            .into_inner()
            .unwrap()
            .into_iter()
            .map(Option::unwrap)
            .collect();
        let n = results.len() as f64;
        let prep_ms = results.iter().map(|r| r.1).sum::<f64>() / n;
        let ocr_ms = results.iter().map(|r| r.2).sum::<f64>() / n;
        let mut layouts: Vec<PageLayout> = results.into_iter().map(|r| r.0).collect();
        let mut refs: Vec<Option<&mut PageLayout>> = layouts.iter_mut().map(Some).collect();
        layout::reconcile(&mut refs);
        let contents: Vec<PageContent> = layouts.iter().map(PageContent::Layout).collect();
        let out = txt::render(
            &contents,
            "dither.pdf",
            &txt::Options {
                mermaid: false,
                kind: okra::pipeline::kind::Kind::Patent,
                ..Default::default()
            },
        );
        let name = format!("{method:?}");
        if let Some(dir) = &save {
            std::fs::create_dir_all(dir)?;
            std::fs::write(dir.join(format!("{name}.txt")), &out)?;
        }
        let h = prep(&body(&out));
        let words = eval::word_prf(&r, &h);
        let grams = eval::ngram_prf(&r, &h, 4);
        let para = eval::paragraph_number_prf(&r, &h);
        println!(
            "{name:<16} wordF1={:.4} 4gramF1={:.4} paraR={:.4} prep={prep_ms:6.0} ms/page ocr={ocr_ms:6.0} ms/page wall={:.1} s",
            words.f1,
            grams.f1,
            para.recall,
            wall.elapsed().as_secs_f64()
        );
    }
    Ok(())
}
