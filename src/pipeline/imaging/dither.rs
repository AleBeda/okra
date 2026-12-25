//! Image preprocessing for dithered scans (`docs/DITHERING.md`, ADR-0038): thin type whose
//! strokes are full of white pinholes. The pipeline thickens the ink of pages detected as
//! dithered (`is_dithered`, `thicken`); the other methods are kept for the benchmark
//! (`examples/dither_eval.rs`). Pure functions on the rendered grey page.

use image::GrayImage;
use image::imageops::{self, FilterType};

/// A preprocessing method.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Method {
    None,
    /// Fill white specks of at most this many pixels that are enclosed by ink.
    FillHoles(u32),
    /// Morphological closing (dilate the ink, then erode) with a 3×3 square.
    Close,
    /// Closing with a 2×2 square.
    Close2,
    /// Dilation only (3×3): thickens the ink.
    Dilate,
    /// Dilation with a 2×2 square.
    Dilate2,
    /// Dilation (3×3) if the page is dithered (`is_dithered`), else nothing.
    Auto,
    /// 3×3 median.
    Median,
    /// Gaussian blur with this sigma (pixels); Tesseract binarizes the grey result.
    Blur(f32),
    /// Scale up by 2 (Catmull-Rom), then blur with this sigma.
    Up2Blur(f32),
}

impl Method {
    /// Parses `none`, `fill:N`, `close`, `median`, `blur:S`, `up2:S`.
    pub fn parse(s: &str) -> Option<Method> {
        let (name, arg) = s.split_once(':').unwrap_or((s, ""));
        Some(match name {
            "none" => Method::None,
            "fill" => Method::FillHoles(arg.parse().ok()?),
            "close" => Method::Close,
            "close2" => Method::Close2,
            "dilate" => Method::Dilate,
            "dilate2" => Method::Dilate2,
            "auto" => Method::Auto,
            "median" => Method::Median,
            "blur" => Method::Blur(arg.parse().ok()?),
            "up2" => Method::Up2Blur(arg.parse().ok()?),
            _ => return None,
        })
    }

    /// How much the method scales the image (the OCR resolution changes with it).
    pub fn scale(self) -> u32 {
        if matches!(self, Method::Up2Blur(_)) {
            2
        } else {
            1
        }
    }
}

/// Grey value below which a pixel counts as ink.
const INK: u8 = 128;

pub fn apply(img: &GrayImage, method: Method) -> GrayImage {
    match method {
        Method::None => img.clone(),
        Method::FillHoles(max) => fill_holes(img, max),
        Method::Close => erode_ink(&dilate_ink(img)),
        Method::Close2 => filter2(&filter2(img, true), false),
        Method::Dilate => dilate_ink(img),
        Method::Dilate2 => filter2(img, true),
        Method::Auto => {
            if is_dithered(img) {
                dilate_ink(img)
            } else {
                img.clone()
            }
        }
        Method::Median => median3(img),
        Method::Blur(sigma) => imageops::blur(img, sigma),
        Method::Up2Blur(sigma) => {
            let up = imageops::resize(
                img,
                img.width() * 2,
                img.height() * 2,
                FilterType::CatmullRom,
            );
            if sigma > 0.0 {
                imageops::blur(&up, sigma)
            } else {
                up
            }
        }
    }
}

/// Mean length (pixels) of the horizontal runs of ink: dither breaks strokes into short
/// runs and leaves isolated ink pixels, clean strokes give runs about as long as the
/// stroke is wide. `None` without ink.
pub fn mean_ink_run(img: &GrayImage) -> Option<f32> {
    let (mut runs, mut ink) = (0u64, 0u64);
    for row in img.rows() {
        let mut inside = false;
        for p in row {
            let dark = p.0[0] < INK;
            if dark {
                ink += 1;
                if !inside {
                    runs += 1;
                }
            }
            inside = dark;
        }
    }
    (runs > 0).then_some(ink as f32 / runs as f32)
}

/// Pinholes per ink pixel from which a page counts as dithered: dithered text pages
/// measured 23–32 per thousand, clean scans 1–7.5 (`examples/dither_probe.rs`).
const DITHERED: f32 = 0.015;

pub fn is_dithered(img: &GrayImage) -> bool {
    pinhole_ratio(img).is_some_and(|r| r >= DITHERED)
}

/// Pinholes per ink pixel: white pixels with at least 3 of their 4 neighbours ink. Clean
/// strokes have almost none; dithered strokes are full of them. `None` without ink.
pub fn pinhole_ratio(img: &GrayImage) -> Option<f32> {
    let (w, h) = img.dimensions();
    let dark = |x: u32, y: u32| img.get_pixel(x, y).0[0] < INK;
    let (mut ink, mut holes) = (0u64, 0u64);
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            if dark(x, y) {
                ink += 1;
                continue;
            }
            let n = [
                dark(x - 1, y),
                dark(x + 1, y),
                dark(x, y - 1),
                dark(x, y + 1),
            ]
            .iter()
            .filter(|&&d| d)
            .count();
            if n >= 3 {
                holes += 1;
            }
        }
    }
    (ink > 0).then_some(holes as f32 / ink as f32)
}

/// Paints black every 4-connected region of non-ink pixels of at most `max` pixels that
/// doesn't touch the image border (a pinhole inside a stroke; letter counters are larger).
pub fn fill_holes(img: &GrayImage, max: u32) -> GrayImage {
    let (w, h) = img.dimensions();
    let (wu, hu) = (w as usize, h as usize);
    let ink: Vec<bool> = img.pixels().map(|p| p.0[0] < INK).collect();
    let mut seen = vec![false; wu * hu];
    let mut out = img.clone();
    let mut stack = Vec::new();
    let mut region = Vec::new();
    for start in 0..wu * hu {
        if ink[start] || seen[start] {
            continue;
        }
        // Flood the region, but stop collecting once it is too big to be a pinhole.
        seen[start] = true;
        stack.push(start);
        region.clear();
        let mut border = false;
        let mut size = 0u32;
        while let Some(i) = stack.pop() {
            size += 1;
            if size <= max {
                region.push(i);
            }
            let (x, y) = (i % wu, i / wu);
            if x == 0 || y == 0 || x + 1 == wu || y + 1 == hu {
                border = true;
            }
            let mut visit = |j: usize| {
                if !ink[j] && !seen[j] {
                    seen[j] = true;
                    stack.push(j);
                }
            };
            if x > 0 {
                visit(i - 1);
            }
            if x + 1 < wu {
                visit(i + 1);
            }
            if y > 0 {
                visit(i - wu);
            }
            if y + 1 < hu {
                visit(i + wu);
            }
        }
        if !border && size <= max {
            for &i in &region {
                out.put_pixel((i % wu) as u32, (i / wu) as u32, image::Luma([0]));
            }
        }
    }
    out
}

/// Thickens the ink by one pixel (3×3 dilation): closes the pinholes of dithered strokes.
/// Chosen by the benchmark in `docs/BENCHMARK.md` ("Dithered scans").
pub fn thicken(img: &GrayImage) -> GrayImage {
    dilate_ink(img)
}

/// 3×3 minimum (ink grows).
fn dilate_ink(img: &GrayImage) -> GrayImage {
    filter3(img, |v| *v.iter().min().unwrap())
}

/// 3×3 maximum (ink shrinks).
fn erode_ink(img: &GrayImage) -> GrayImage {
    filter3(img, |v| *v.iter().max().unwrap())
}

fn median3(img: &GrayImage) -> GrayImage {
    filter3(img, |v| {
        let mut v = *v;
        v.sort_unstable();
        v[4]
    })
}

/// 2×2 minimum (ink grows; `!grow`: maximum, ink shrinks), anchored so that a dilation
/// followed by an erosion puts the ink back in place.
fn filter2(img: &GrayImage, grow: bool) -> GrayImage {
    let (w, h) = img.dimensions();
    // Dilation looks right/down, erosion left/up.
    let d: i32 = if grow { 1 } else { -1 };
    GrayImage::from_fn(w, h, |x, y| {
        let mut v = [0u8; 4];
        for (k, (dx, dy)) in [(0, 0), (d, 0), (0, d), (d, d)].into_iter().enumerate() {
            let xx = (x as i32 + dx).clamp(0, w as i32 - 1) as u32;
            let yy = (y as i32 + dy).clamp(0, h as i32 - 1) as u32;
            v[k] = img.get_pixel(xx, yy).0[0];
        }
        image::Luma([if grow {
            *v.iter().min().unwrap()
        } else {
            *v.iter().max().unwrap()
        }])
    })
}

/// Applies `f` to each pixel's 3×3 neighbourhood (edges clamped).
fn filter3(img: &GrayImage, f: impl Fn(&[u8; 9]) -> u8) -> GrayImage {
    let (w, h) = img.dimensions();
    GrayImage::from_fn(w, h, |x, y| {
        let mut v = [0u8; 9];
        let mut k = 0;
        for dy in -1i32..=1 {
            for dx in -1i32..=1 {
                let xx = (x as i32 + dx).clamp(0, w as i32 - 1) as u32;
                let yy = (y as i32 + dy).clamp(0, h as i32 - 1) as u32;
                v[k] = img.get_pixel(xx, yy).0[0];
                k += 1;
            }
        }
        image::Luma([f(&v)])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A black 7×7 square with a one-pixel hole, and a 3×3 hole elsewhere, on white.
    fn sample() -> GrayImage {
        let mut img = GrayImage::from_pixel(20, 12, image::Luma([255]));
        for y in 2..9 {
            for x in 2..9 {
                img.put_pixel(x, y, image::Luma([0]));
            }
            for x in 10..17 {
                img.put_pixel(x, y, image::Luma([0]));
            }
        }
        img.put_pixel(5, 5, image::Luma([255])); // pinhole
        for y in 4..7 {
            for x in 12..15 {
                img.put_pixel(x, y, image::Luma([255])); // a counter (9 px)
            }
        }
        img
    }

    #[test]
    fn small_holes_are_filled_larger_ones_and_the_background_kept() {
        let out = fill_holes(&sample(), 4);
        assert_eq!(out.get_pixel(5, 5).0[0], 0);
        assert_eq!(out.get_pixel(13, 5).0[0], 255);
        assert_eq!(out.get_pixel(0, 0).0[0], 255);
        let out = fill_holes(&sample(), 9);
        assert_eq!(out.get_pixel(13, 5).0[0], 0);
    }

    #[test]
    fn methods_parse() {
        assert_eq!(Method::parse("fill:8"), Some(Method::FillHoles(8)));
        assert_eq!(Method::parse("up2:0.8"), Some(Method::Up2Blur(0.8)));
        assert_eq!(Method::parse("close"), Some(Method::Close));
        assert_eq!(Method::parse("nope"), None);
    }
}
