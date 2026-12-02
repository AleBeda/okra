//! Debug view: the vector flowchart reader (ADR-0068) on pages of a born-digital PDF: the
//! closed shapes and diagrams found, with their figure and mermaid.
//! Usage: cargo run --release --example vflow_dump -- FILE.pdf FIRST [LAST]
use okra::pipeline::layout::digital;
use okra::pipeline::ocr::Word;
use okra::pipeline::{content::vflow, imaging::render::Render};
use std::path::Path;

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let path = Path::new(&a[0]);
    let first: usize = a[1].parse()?;
    let last: usize = a.get(2).map_or(Ok(first), |s| s.parse())?;
    let render = Render::start()?;
    for page in first..=last {
        let index = page - 1;
        let (glyphs, w, h) = render.glyphs(path, index)?;
        let text = digital::page_text_oriented(&glyphs, w, h);
        let words: Vec<Word> = text
            .paragraphs
            .iter()
            .flat_map(|p| &p.lines)
            .flat_map(|l| l.words.clone())
            .collect();
        let paths = render.paths(path, index)?;
        let closed = paths.iter().filter(|p| p.closed).count();
        println!(
            "== page {page}: {} subpaths ({closed} closed), {} words",
            paths.len(),
            words.len()
        );
        if std::env::var_os("SHAPES").is_some() {
            for p in &paths {
                let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                for &(x, y) in &p.pts {
                    (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
                }
                let probe = std::env::var("PROBE").ok().and_then(|v| {
                    let n: Vec<f32> = v.split(',').filter_map(|t| t.parse().ok()).collect();
                    (n.len() == 4).then(|| [n[0], n[1], n[2], n[3]])
                });
                let shown = match probe {
                    Some(b) => x1 >= b[0] && x0 <= b[2] && y1 >= b[1] && y0 <= b[3],
                    None => x1 - x0 >= 30.0 || y1 - y0 >= 30.0,
                };
                if shown {
                    if probe.is_some() {
                        println!("    pts {:?}", p.pts);
                    }
                    println!(
                        "  {} pts {:>3} closed {} curved {} filled {}  [{x0:.0},{y0:.0},{x1:.0},{y1:.0}]",
                        if p.closed { "C" } else { "o" },
                        p.pts.len(),
                        p.closed,
                        p.curved,
                        p.filled
                    );
                }
            }
            for w in words
                .iter()
                .filter(|w| w.text.starts_with('S') || w.text.starts_with("FIG"))
            {
                println!(
                    "  word {:?} at [{:.0},{:.0},{:.0},{:.0}]",
                    w.text, w.x0, w.y0, w.x1, w.y1
                );
            }
        }
        for (fig, f) in vflow::detect(&paths, &words) {
            println!("-- {}", fig.as_deref().unwrap_or("(no figure label)"));
            print!("{}", f.to_mermaid());
        }
    }
    Ok(())
}
