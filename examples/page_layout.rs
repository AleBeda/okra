//! Debug view: one page through the real pipeline (kind, OCR or overlay merge, layout):
//! its body blocks with flags and the layout evidence.
//! Usage: [DESKEW=1 [SAVE=page.png]] cargo run --example page_layout -- FILE.pdf PAGE [TESSDATA] [MODELS]
use okra::pipeline::imaging::{deskew, render::Render};
use okra::pipeline::{self, Page, engines::Engines};
use std::path::PathBuf;

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let path = PathBuf::from(&a[0]);
    let index: usize = a[1].parse::<usize>()? - 1;
    let arg = |i: usize, d: &str| PathBuf::from(a.get(i).map_or(d, |s| s.as_str()));
    let mut engines = Engines::new(arg(2, "target/debug/tessdata"), arg(3, "tests/models"));
    let render = Render::start()?;
    let mut plan = pipeline::plan(&render, &path, &mut engines, None)?;
    // DESKEW=1: straighten scanned pages as `okra` does by default.
    plan.options.deskew = std::env::var_os("DESKEW").is_some();
    println!("kind {:?}", plan.info.kinds[index]);
    if plan.options.deskew {
        let img = render.image(&path, index)?;
        println!("skew angle {:.2}°", deskew::skew_angle(&img));
        // SAVE=file.png: the straightened page.
        let sheet = plan.sheet.oriented(img.width(), img.height());
        if let Some(out) = std::env::var_os("SAVE")
            && let Some(straight) = deskew::normalize(&img, sheet)
        {
            straight.save(out)?;
        }
    }
    let layout = match pipeline::page(&render, &plan, index, &mut engines)? {
        Page::Ocr(l, ..) | Page::Digital(l) => l,
        Page::Extracted(t) => {
            println!("{t}");
            return Ok(());
        }
    };
    if let Some(d) = &layout.drawing {
        println!(
            "drawing sheet: label {:?}, figures {:?}",
            d.label, d.figures
        );
    }
    println!("turned {}°", layout.evidence.rotated);
    let removed: Vec<String> = layout.removed.iter().map(|l| l.text()).collect();
    println!("removed: {removed:?}");
    println!("line-number bands: {}", layout.evidence.line_numbers.len());
    let e = &layout.evidence;
    println!(
        "header={:?} footer={:?} cont={}",
        e.header, e.footer, e.continuations
    );
    for t in &layout.tables {
        println!(
            "table {:?} {} rows, first {:?}",
            t.bbox,
            t.rows.len(),
            t.rows.first()
        );
    }
    for (i, b) in layout.body.iter().enumerate() {
        let (y0, y1) = (b.lines[0].words[0].y0, b.lines.last().unwrap().words[0].y1);
        let text: Vec<String> = b.lines.iter().map(|l| l.text()).collect();
        println!(
            "{i:2} y{y0:.0}-{y1:.0} cont={} | {}",
            b.continues,
            text.join(" ⏎ ")
        );
        // WORDS=1: each line's words with their boxes.
        if std::env::var_os("WORDS").is_some() {
            for l in &b.lines {
                let ws: Vec<String> = l
                    .words
                    .iter()
                    .map(|w| format!("{}@{:.0},{:.0}-{:.0},{:.0}", w.text, w.x0, w.y0, w.x1, w.y1))
                    .collect();
                println!("     {}", ws.join(" "));
            }
        }
    }
    Ok(())
}
