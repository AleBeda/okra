//! Debug view: page PAGE rendered without its text and editing marks (what okra OCRs on an
//! overlay page, ADR-0037), saved as PNG (default 100 dpi).
//! Usage: cargo run --example scan_image -- FILE.pdf PAGE OUT.png [DPI]
use okra::pipeline::imaging::raster;

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let pdfium = raster::bind_pdfium()?;
    let dpi = a.get(3).map_or(Ok(100), |d| d.parse())?;
    let img = raster::render_scan_only(&pdfium, a[0].as_ref(), a[1].parse::<usize>()? - 1, dpi)?;
    img.save(&a[2])?;
    Ok(())
}
