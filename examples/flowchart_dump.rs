//! Debug view: one page through the flowchart detector (ADR-0042): the boxes found and the
//! mermaid result. Usage: cargo run --release --example flowchart_dump -- FILE.pdf PAGE [TESSDATA]
use okra::pipeline::imaging::raster::PageKind;
use okra::pipeline::ocr::{OcrEngine, tesseract::Tesseract};
use okra::pipeline::{DPI, content::flowchart, imaging::dither, imaging::render::Render};
use std::path::{Path, PathBuf};

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let path = Path::new(&a[0]);
    let index: usize = a[1].parse::<usize>()? - 1;
    let tessdata = a
        .get(2)
        .map_or_else(|| PathBuf::from("target/debug/tessdata"), PathBuf::from);
    let render = Render::start()?;
    let kind = render.info(path)?.kinds[index];
    let img = if kind == PageKind::Overlay {
        render.scan_image(path, index)?
    } else {
        render.image(path, index)?
    };
    let img = if dither::is_dithered(&img) {
        dither::thicken(&img)
    } else {
        img
    };
    let text = Tesseract::new(&tessdata, "eng")?.recognize(&img, DPI)?;
    let boxes = flowchart::find_boxes(&img);
    println!("{kind:?}, {} boxes", boxes.len());
    for (b, s) in &boxes {
        println!("  {s:?} {b:?}");
    }
    match flowchart::detect(&img, &text) {
        Some(f) => println!("{}", f.to_mermaid()),
        None => println!("no flowchart"),
    }
    Ok(())
}
