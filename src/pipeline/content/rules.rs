//! Ruling lines in a page image (PLAN 15, owner): the borders of tables on scanned pages,
//! where the PDF has no vector paths to read them from (`raster::rules`). A rule is a run of
//! dark pixels at least 1 cm long, across or down the page, at most about 0.7 mm thick;
//! breaks of a few pixels (a scanned line is often broken) are bridged, so letter strokes
//! and dot leaders, far shorter, never count. The boxes are in the image's pixels, like the
//! OCR's words, for `tables::detect`. Pure.

use image::GrayImage;

/// Darker than this is ink.
const INK: u8 = 140;
/// A rule's shortest length and greatest thickness, and the break bridged in it, at 300 dpi
/// (scaled for other resolutions).
const MIN_LENGTH_MM: f32 = 10.0;
const MAX_THICK_MM: f32 = 0.7;
const GAP_PX_300: u32 = 4;

/// The ruling lines of a page image at `dpi`: boxes `[x0, y0, x1, y1]`.
pub fn from_image(img: &GrayImage, dpi: u32) -> Vec<[f32; 4]> {
    let px = |mm: f32| (mm / 25.4 * dpi as f32).round() as u32;
    let (min_len, max_thick) = (px(MIN_LENGTH_MM), px(MAX_THICK_MM).max(2));
    let gap = (GAP_PX_300 * dpi / 300).max(1);
    let (w, h) = img.dimensions();
    let dark = |x: u32, y: u32| img.get_pixel(x, y).0[0] < INK;
    let mut out = runs(w, h, dark, min_len, max_thick, gap);
    // Down the page: the same with the axes swapped.
    out.extend(
        runs(h, w, |a, b| dark(b, a), min_len, max_thick, gap)
            .into_iter()
            .map(|[y0, x0, y1, x1]| [x0, y0, x1, y1]),
    );
    out
}

/// Runs along the first axis (length `len`, `across` lines of them): each line's dark runs
/// of at least `min_len` (breaks up to `gap` bridged), joined over neighbouring lines into
/// rules at most `max_thick` thick.
fn runs(
    len: u32,
    across: u32,
    dark: impl Fn(u32, u32) -> bool,
    min_len: u32,
    max_thick: u32,
    gap: u32,
) -> Vec<[f32; 4]> {
    // Open rules: (start, end, first line, last line).
    let mut open: Vec<(u32, u32, u32, u32)> = Vec::new();
    let mut done: Vec<[f32; 4]> = Vec::new();
    let close = |r: (u32, u32, u32, u32), done: &mut Vec<[f32; 4]>| {
        if r.3 - r.2 < max_thick {
            done.push([r.0 as f32, r.2 as f32, r.1 as f32, r.3 as f32 + 1.0]);
        }
    };
    for y in 0..across {
        let mut line: Vec<(u32, u32)> = Vec::new();
        let mut start: Option<u32> = None;
        let mut last_dark = 0;
        for x in 0..len {
            if dark(x, y) {
                if start.is_none() {
                    start = Some(x);
                }
                last_dark = x;
            } else if let Some(s) = start
                && x - last_dark > gap
            {
                if last_dark + 1 - s >= min_len {
                    line.push((s, last_dark + 1));
                }
                start = None;
            }
        }
        if let Some(s) = start
            && last_dark + 1 - s >= min_len
        {
            line.push((s, last_dark + 1));
        }
        // Extend the open rules on the line before with the runs overlapping them.
        let mut next: Vec<(u32, u32, u32, u32)> = Vec::new();
        for r in open.drain(..) {
            let joined = line.iter().position(|&(s, e)| s < r.1 && e > r.0);
            match joined {
                Some(i) if r.3 + 1 == y => {
                    let (s, e) = line.remove(i);
                    next.push((r.0.min(s), r.1.max(e), r.2, y));
                }
                _ => close(r, &mut done),
            }
        }
        next.extend(line.into_iter().map(|(s, e)| (s, e, y, y)));
        open = next;
    }
    for r in open {
        close(r, &mut done);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Luma;

    #[test]
    fn rules_not_letters() {
        // 300 dpi: a 2 cm rule 3 px thick with a 3 px break, a 1.5 cm vertical one, a
        // short stroke (a letter) and a thick block (a filled area).
        let mut img = GrayImage::from_pixel(600, 600, Luma([255]));
        let mut ink = |x0: u32, y0: u32, x1: u32, y1: u32| {
            for y in y0..y1 {
                for x in x0..x1 {
                    img.put_pixel(x, y, Luma([0]));
                }
            }
        };
        ink(50, 100, 150, 103);
        ink(153, 100, 286, 103);
        ink(400, 200, 402, 377);
        ink(50, 300, 70, 302);
        ink(100, 400, 400, 450);
        let found = from_image(&img, 300);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found.contains(&[50.0, 100.0, 286.0, 103.0]));
        assert!(found.contains(&[400.0, 200.0, 402.0, 377.0]));
    }
}
