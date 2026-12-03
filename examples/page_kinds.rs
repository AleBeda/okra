//! Per page: visible text characters, the largest image's and all images' share of the page area, to
//! tell born-digital pages from scans with a text overlay (ADR-0037).
//! Usage: cargo run --release --example page_kinds -- FILE.pdf
use okra::pipeline::imaging::raster;

fn main() -> anyhow::Result<()> {
    let path = std::env::args().nth(1).unwrap();
    let pdfium = raster::bind_pdfium()?;
    let doc = raster::open(&pdfium, path.as_ref())?;
    for (i, page) in doc.pages().iter().enumerate() {
        let area = page.width().value * page.height().value;
        let (chars, image, images) = raster::page_content(&page);
        println!(
            "p{:03} chars={chars:5} image={:.2} images={:.2}",
            i + 1,
            image / area,
            images / area
        );
    }
    Ok(())
}
