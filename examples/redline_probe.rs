//! Debug view: the struck and underlined words of one page (PLAN phase 16,
//! `content::redline`), as OCR reads the page rendered at 300 dpi.
//! Usage: cargo run --example redline_probe -- FILE.pdf PAGE [TESSDATA] [MODELS]
use okra::pipeline::{
    self, content::redline, engines::Engines, imaging::render::Render, lang::Lang, ocr::Word,
};
use std::path::PathBuf;

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let path = PathBuf::from(&a[0]);
    let index: usize = a[1].parse::<usize>()? - 1;
    let arg = |i: usize, d: &str| PathBuf::from(a.get(i).map_or(d, |s| s.as_str()));
    let mut engines = Engines::new(arg(2, "target/debug/tessdata"), arg(3, "tests/models"));
    let render = Render::start()?;
    let image = render.image(&path, index)?;
    let image = redline::darkened(&image).unwrap_or(image);
    let rules = redline::rules(&image);
    let text = engines.recognize(Lang::Eng, &redline::erased(&image, &rules), pipeline::DPI)?;
    for l in text.paragraphs.iter().flat_map(|p| &p.lines) {
        let words: Vec<&Word> = l.words.iter().collect();
        let marks = redline::marks(&rules, &words);
        let shown: Vec<String> = words
            .iter()
            .zip(&marks)
            .map(|(w, m)| match m {
                redline::Mark::Plain => w.text.clone(),
                redline::Mark::Struck => format!("~~{}~~", w.text),
                redline::Mark::Underlined => format!("_{}_", w.text),
            })
            .collect();
        println!("{}", shown.join(" "));
    }
    Ok(())
}
