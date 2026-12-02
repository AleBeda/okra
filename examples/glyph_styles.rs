//! Debug view: a born-digital page's lines with their font style (size of the first word,
//! bold words / words, monospace), as `layout::digital` builds them (NPL headings, ADR-0047).
//! Usage: cargo run --release --example glyph_styles -- FILE.pdf PAGE
use okra::pipeline::imaging::render::Render;
use std::path::PathBuf;
fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let path = PathBuf::from(&a[0]);
    let index: usize = a[1].parse::<usize>()? - 1;
    let render = Render::start()?;
    let (glyphs, w, h) = render.glyphs(&path, index)?;
    let text = okra::pipeline::layout::digital::page_text(&glyphs, w, h);
    for l in text.paragraphs.iter().flat_map(|p| &p.lines) {
        let s = l.words[0].style;
        let bold = l.words.iter().filter(|w| w.style.bold).count();
        let t = l.text();
        println!(
            "{:5.1} b{}/{} m{} y{:5.0} | {}",
            s.size,
            bold,
            l.words.len(),
            s.mono as u8,
            l.words[0].y0,
            t.chars().take(80).collect::<String>()
        );
    }
    Ok(())
}
