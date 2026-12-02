//! Writes the straight-line mask of a page (`content::lines`, ADR-0079 step 4) as an image,
//! to check by eye what the chart reader would see without the text.
//! Usage: cargo run --release --example line_mask_dump -- FILE.pdf PAGE OUT.png

use okra::pipeline::content::lines::{Params, line_mask};
use okra::pipeline::{DPI, imaging::raster};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [input, page, out] = &args[..] else {
        anyhow::bail!("usage: line_mask_dump FILE.pdf PAGE OUT.png");
    };
    let pdfium = raster::bind_pdfium()?;
    let doc = raster::open(&pdfium, input.as_ref())?;
    let img = raster::render_gray(&doc.pages().get(page.parse::<i32>()? - 1)?, DPI)?;
    let (w, h) = (img.width() as usize, img.height() as usize);
    let ink: Vec<bool> = img.pixels().map(|p| p.0[0] < 128).collect();
    let t = std::time::Instant::now();
    let mask = line_mask(&ink, w, h, Params::default());
    eprintln!("{w}x{h}: {:.2} s", t.elapsed().as_secs_f32());
    // Black: line pixels; light grey: other ink (text).
    let im = image::GrayImage::from_fn(w as u32, h as u32, |x, y| {
        let i = y as usize * w + x as usize;
        image::Luma([if mask[i] {
            0
        } else if ink[i] {
            200
        } else {
            255
        }])
    });
    im.save(out)?;
    Ok(())
}
