//! Trial tool for PLAN 10 (d), "ink without words": OCRs each page with Tesseract and finds
//! letter-sized ink that no OCR'd word covers, grouped into runs along a line (text OCR left
//! out). Prints per page the letters covered and the runs left, and writes OUT_DIR/pPPP.png
//! (the page at 100 dpi, the runs boxed) for pages with any run of four letters or more.
//!
//! Usage: cargo run --release --example ink_probe -- FILE.pdf OUT_DIR [FIRST_PAGE LAST_PAGE]

use image::{GrayImage, Rgb};
use okra::pipeline::ocr::{OcrEngine, tesseract::Tesseract};
use okra::pipeline::{DPI, imaging::raster};
use std::path::PathBuf;

/// A connected component of ink: its box.
type Bx = [u32; 4];

fn components(img: &GrayImage) -> Vec<Bx> {
    let (w, h) = img.dimensions();
    let ink = |x: u32, y: u32| img.get_pixel(x, y).0[0] < 128;
    let mut seen = vec![false; (w * h) as usize];
    let mut out = Vec::new();
    let mut stack = Vec::new();
    for y in 0..h {
        for x in 0..w {
            if seen[(y * w + x) as usize] || !ink(x, y) {
                continue;
            }
            let mut b = [x, y, x, y];
            seen[(y * w + x) as usize] = true;
            stack.push((x, y));
            while let Some((cx, cy)) = stack.pop() {
                b = [b[0].min(cx), b[1].min(cy), b[2].max(cx), b[3].max(cy)];
                for (dx, dy) in [
                    (-1i32, 0i32),
                    (1, 0),
                    (0, -1),
                    (0, 1),
                    (-1, -1),
                    (1, 1),
                    (-1, 1),
                    (1, -1),
                ] {
                    let (nx, ny) = (cx as i32 + dx, cy as i32 + dy);
                    if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                        continue;
                    }
                    let (nx, ny) = (nx as u32, ny as u32);
                    let k = (ny * w + nx) as usize;
                    if !seen[k] && ink(nx, ny) {
                        seen[k] = true;
                        stack.push((nx, ny));
                    }
                }
            }
            out.push(b);
        }
    }
    out
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (input, out) = match &args[..] {
        [i, o, ..] => (i, o),
        _ => anyhow::bail!("usage: ink_probe FILE.pdf OUT_DIR [FIRST_PAGE LAST_PAGE]"),
    };
    let first: usize = args.get(2).map_or(Ok(1), |s| s.parse())?;
    let last: usize = args.get(3).map_or(Ok(usize::MAX), |s| s.parse())?;
    let tessdata = std::env::var_os("TESSDATA_PREFIX")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/opt/homebrew/share/tessdata"));
    let mut tess = Tesseract::new(&tessdata, "eng")?;
    std::fs::create_dir_all(out)?;
    let pdfium = raster::bind_pdfium()?;
    let doc = raster::open(&pdfium, input.as_ref())?;
    for (i, page) in doc.pages().iter().enumerate() {
        let p = i + 1;
        if p < first || p > last {
            continue;
        }
        let img = raster::render_gray(&page, DPI)?;
        let text = tess.recognize(&img, DPI)?;
        let words: Vec<[f32; 4]> = text
            .paragraphs
            .iter()
            .flat_map(|p| &p.lines)
            .flat_map(|l| &l.words)
            .map(|w| [w.x0 - 4.0, w.y0 - 4.0, w.x1 + 4.0, w.y1 + 4.0])
            .collect();
        // Letter-sized: 12–60 px high at 300 dpi (about 4–20 pt), not much wider than high.
        let letters: Vec<Bx> = components(&img)
            .into_iter()
            .filter(|b| {
                let (bw, bh) = (b[2] - b[0] + 1, b[3] - b[1] + 1);
                (12..=60).contains(&bh) && bw <= 2 * bh && bw >= 2
            })
            .collect();
        let covered = |b: &Bx| {
            let (cx, cy) = ((b[0] + b[2]) as f32 / 2.0, (b[1] + b[3]) as f32 / 2.0);
            words
                .iter()
                .any(|w| cx >= w[0] && cx <= w[2] && cy >= w[1] && cy <= w[3])
        };
        let mut free: Vec<Bx> = letters.iter().filter(|b| !covered(b)).copied().collect();
        free.sort_by_key(|b| (b[0], b[1]));
        // Runs: letters in one line band, each within two of its heights of the run's end.
        let mut runs: Vec<(Bx, usize)> = Vec::new();
        for b in &free {
            let h = b[3] - b[1] + 1;
            let mid = (b[1] + b[3]) / 2;
            if let Some(r) = runs.iter_mut().find(|(r, _)| {
                let rh = r[3] - r[1] + 1;
                mid >= r[1] && mid <= r[3] && b[0] <= r[2] + 2 * h.max(rh / 2) && b[0] + 2 >= r[0]
            }) {
                r.0 = [
                    r.0[0].min(b[0]),
                    r.0[1].min(b[1]),
                    r.0[2].max(b[2]),
                    r.0[3].max(b[3]),
                ];
                r.1 += 1;
            } else {
                runs.push((*b, 1));
            }
        }
        runs.retain(|(_, n)| *n >= 4);
        let left: usize = runs.iter().map(|(_, n)| n).sum();
        println!(
            "p{p:03} words {:>4} letters {:>5} uncovered {:>4} runs {:>2} ({} letters)",
            words.len(),
            letters.len(),
            free.len(),
            runs.len(),
            left
        );
        if !runs.is_empty() {
            let small = image::imageops::resize(
                &img,
                img.width() / 3,
                img.height() / 3,
                image::imageops::FilterType::Triangle,
            );
            let mut shown = image::DynamicImage::ImageLuma8(small).to_rgb8();
            for (b, _) in &runs {
                let b = b.map(|v| v / 3);
                let (w, h) = shown.dimensions();
                for x in b[0]..=b[2].min(w - 1) {
                    for y in [b[1], b[3].min(h - 1)] {
                        shown.put_pixel(x, y, Rgb([220, 0, 0]));
                    }
                }
                for y in b[1]..=b[3].min(h - 1) {
                    for x in [b[0], b[2].min(w - 1)] {
                        shown.put_pixel(x, y, Rgb([220, 0, 0]));
                    }
                }
            }
            shown.save(PathBuf::from(out).join(format!("p{p:03}.png")))?;
        }
    }
    Ok(())
}
