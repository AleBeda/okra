//! Deskew for scanned pages (owner, 2026-11-29; setting `deskew`, on by default): the page
//! is straightened, dark borders and shadows along its edges are removed, and its content —
//! text area with running headers and footers — is laid out on a standard sheet (US Letter
//! for US documents, A4 otherwise) at the scan's resolution, centred, with real-page white
//! margins. The output PDF gets this image instead of the scan (the original is in the
//! backup), and the text layer is made on it. Pure: images in, image out.

use image::{GrayImage, Luma};

/// Sheets at 300 dpi, in pixels and points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sheet {
    pub px: (u32, u32),
    pub pt: (f32, f32),
}

impl Sheet {
    /// The sheet turned to the page's orientation: landscape for a page (`w` × `h`) wider
    /// than tall (PLAN 28: a landscape drawing sheet laid out on a portrait sheet was shrunk
    /// to its short side).
    pub fn oriented(self, w: u32, h: u32) -> Sheet {
        if w > h {
            Sheet {
                px: (self.px.1, self.px.0),
                pt: (self.pt.1, self.pt.0),
            }
        } else {
            self
        }
    }
}

pub const LETTER: Sheet = Sheet {
    px: (2550, 3300),
    pt: (612.0, 792.0),
};
pub const A4: Sheet = Sheet {
    px: (2480, 3508),
    pt: (595.28, 841.89),
};

/// Ink below this grey value.
const INK: u8 = 128;
/// Largest angle tried, degrees.
const MAX_ANGLE: f32 = 5.0;
/// Straightening must sharpen the line profile by this factor over 0°, or the page stays
/// as it is (a drawing sheet without text lines); small angles sharpen dense text only a
/// little (−0.25° on a two-column front page: +0.9%).
const GAIN: f32 = 1.005;
/// Smaller angles are left alone.
const MIN_ANGLE: f32 = 0.1;
/// Smallest margin left on the sheet, pixels (≈ 0.4 inch).
const MIN_MARGIN: u32 = 120;
/// Where the content's top (the running header) goes, pixels from the top (0.6 inch): the
/// same on every page, so headers line up.
const TOP: u32 = 180;

/// The page's skew in degrees (positive: lines run down to the right in the image), from the
/// sharpness of the row profile of ink pixels: text lines give sharp peaks when the
/// projection follows them. Searched on a quarter-size copy, then confirmed and refined on a
/// half-size one: at quarter size a small angle moves the far edge by a row or two, and on a
/// page with few lines a false −0.2° could score higher than the straight page (US6049854
/// p. 20, which then merged its columns for OCR). 0 when no angle clearly beats the page as
/// it is.
pub fn skew_angle(img: &GrayImage) -> f32 {
    let Some(coarse) = Profile::new(img, 4) else {
        return 0.0;
    };
    let base = coarse.score(0.0);
    let mut best = (0.0f32, base);
    // Coarse, then fine around the best.
    let mut deg = -MAX_ANGLE;
    while deg <= MAX_ANGLE {
        let s = coarse.score(deg);
        if s > best.1 {
            best = (deg, s);
        }
        deg += 0.5;
    }
    let centre = best.0;
    let mut deg = centre - 0.5;
    while deg <= centre + 0.5 {
        let s = coarse.score(deg);
        if s > best.1 {
            best = (deg, s);
        }
        deg += 0.05;
    }
    if best.1 < GAIN as f64 * base || best.0.abs() < MIN_ANGLE {
        return 0.0;
    }
    // Confirm on the half-size copy, around the candidate.
    let Some(fine) = Profile::new(img, 2) else {
        return 0.0;
    };
    let base = fine.score(0.0);
    let centre = best.0;
    let mut best = (0.0f32, base);
    let mut deg = centre - 0.3;
    while deg <= centre + 0.3 {
        let s = fine.score(deg);
        if s > best.1 {
            best = (deg, s);
        }
        deg += 0.02;
    }
    if best.1 >= GAIN as f64 * base && best.0.abs() >= MIN_ANGLE {
        best.0
    } else {
        0.0
    }
}

/// Ink pixels of a copy `cell` times smaller (any ink in each cell × cell square).
struct Profile {
    pts: Vec<(f32, f32)>,
    w: u32,
    h: u32,
}

impl Profile {
    /// `None` for too little or too much ink (an empty page, a photo): left as it is.
    fn new(img: &GrayImage, cell: u32) -> Option<Profile> {
        let (w, h) = (img.width() / cell, img.height() / cell);
        let mut pts = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let ink = (0..cell).any(|dy| {
                    (0..cell).any(|dx| img.get_pixel(x * cell + dx, y * cell + dy).0[0] < INK)
                });
                if ink {
                    pts.push((x as f32, y as f32));
                }
            }
        }
        // Thresholds as at quarter size, scaled by the cell area.
        let min = 500 * 16 / (cell * cell) as usize;
        (pts.len() >= min && pts.len() <= (w * h / 3) as usize).then_some(Profile { pts, w, h })
    }

    /// Sharpness of the row profile at `deg`: the sum of squared row counts.
    fn score(&self, deg: f32) -> f64 {
        let (s, c) = deg.to_radians().sin_cos();
        let mut rows = vec![0u32; (self.h + self.w) as usize * 2];
        let off = self.w as f32;
        for &(x, y) in &self.pts {
            let r = (y * c - x * s + off) as usize;
            if let Some(v) = rows.get_mut(r) {
                *v += 1;
            }
        }
        rows.iter().map(|&v| (v as f64) * (v as f64)).sum::<f64>()
    }
}

/// The image turned about its centre so that a skew of `deg` (as `skew_angle` measures it)
/// is undone (bilinear), white where nothing was.
pub fn rotate(img: &GrayImage, deg: f32) -> GrayImage {
    if deg == 0.0 {
        return img.clone();
    }
    let (w, h) = img.dimensions();
    let (s, c) = deg.to_radians().sin_cos();
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let mut out = GrayImage::from_pixel(w, h, Luma([255]));
    for y in 0..h {
        for x in 0..w {
            // Source of the output pixel (inverse rotation).
            let (dx, dy) = (x as f32 - cx, y as f32 - cy);
            let sx = c * dx - s * dy + cx;
            let sy = s * dx + c * dy + cy;
            if sx < 0.0 || sy < 0.0 || sx >= (w - 1) as f32 || sy >= (h - 1) as f32 {
                continue;
            }
            let (x0, y0) = (sx as u32, sy as u32);
            let (fx, fy) = (sx - x0 as f32, sy - y0 as f32);
            let p = |x: u32, y: u32| img.get_pixel(x, y).0[0] as f32;
            let v = p(x0, y0) * (1.0 - fx) * (1.0 - fy)
                + p(x0 + 1, y0) * fx * (1.0 - fy)
                + p(x0, y0 + 1) * (1.0 - fx) * fy
                + p(x0 + 1, y0 + 1) * fx * fy;
            out.put_pixel(x, y, Luma([v.round() as u8]));
        }
    }
    out
}

/// Whitens dark borders and shadows along the edges: from each edge inwards, rows
/// (columns) that are more than half ink, or darker than mid-grey on average, are border;
/// then, within 3% of each edge, long thin dark streaks (a scanner lid's edge) go too.
pub fn clean_borders(img: &mut GrayImage) {
    let (w, h) = img.dimensions();
    let dark_row = |img: &GrayImage, y: u32| {
        let ink = (0..w).filter(|&x| img.get_pixel(x, y).0[0] < INK).count() as u32;
        let mean: u64 = (0..w).map(|x| img.get_pixel(x, y).0[0] as u64).sum::<u64>() / w as u64;
        2 * ink > w || mean < 128
    };
    let dark_col = |img: &GrayImage, x: u32| {
        let ink = (0..h).filter(|&y| img.get_pixel(x, y).0[0] < INK).count() as u32;
        let mean: u64 = (0..h).map(|y| img.get_pixel(x, y).0[0] as u64).sum::<u64>() / h as u64;
        2 * ink > h || mean < 128
    };
    let reach_y = h / 8;
    let reach_x = w / 8;
    let top = (0..reach_y).take_while(|&y| dark_row(img, y)).count() as u32;
    let bottom = (0..reach_y)
        .take_while(|&y| dark_row(img, h - 1 - y))
        .count() as u32;
    let left = (0..reach_x).take_while(|&x| dark_col(img, x)).count() as u32;
    let right = (0..reach_x)
        .take_while(|&x| dark_col(img, w - 1 - x))
        .count() as u32;
    let white = Luma([255u8]);
    for y in 0..h {
        for x in 0..w {
            if y < top || y >= h - bottom || x < left || x >= w - right {
                img.put_pixel(x, y, white);
            }
        }
    }
    // Streaks: columns (rows) near an edge whose ink runs over a fifth of the page.
    let band_x = w * 3 / 100;
    for x in (0..band_x).chain(w - band_x..w) {
        let ink = (0..h).filter(|&y| img.get_pixel(x, y).0[0] < INK).count() as u32;
        if ink * 5 > h {
            for y in 0..h {
                img.put_pixel(x, y, white);
            }
        }
    }
    let band_y = h * 3 / 100;
    for y in (0..band_y).chain(h - band_y..h) {
        let ink = (0..w).filter(|&x| img.get_pixel(x, y).0[0] < INK).count() as u32;
        if ink * 5 > w {
            for x in 0..w {
                img.put_pixel(x, y, white);
            }
        }
    }
}

/// Share of each side, at the edges, where nothing counts as content: scanner edges leave
/// specks and broken lines there; real content keeps clear of it.
const FRAME: f32 = 0.02;

/// The box (x0, y0, x1, y1) of the page's content: rows and columns with at least a few ink
/// pixels (specks don't count), inside the frame. `None` for an empty page.
pub fn content_box(img: &GrayImage) -> Option<[u32; 4]> {
    let (w, h) = img.dimensions();
    let (fx, fy) = ((FRAME * w as f32) as u32, (FRAME * h as f32) as u32);
    let mut framed = img.clone();
    for y in 0..h {
        for x in 0..w {
            if x < fx || x >= w - fx || y < fy || y >= h - fy {
                framed.put_pixel(x, y, Luma([255]));
            }
        }
    }
    let raw = framed.as_raw();
    let row_ink: Vec<u32> = (0..h)
        .map(|y| {
            raw[(y * w) as usize..((y + 1) * w) as usize]
                .iter()
                .filter(|&&v| v < INK)
                .count() as u32
        })
        .collect();
    let mut col_ink = vec![0u32; w as usize];
    for y in 0..h {
        for x in 0..w {
            if raw[(y * w + x) as usize] < INK {
                col_ink[x as usize] += 1;
            }
        }
    }
    const SPECK: u32 = 3;
    let y0 = row_ink.iter().position(|&n| n >= SPECK)? as u32;
    let y1 = h - row_ink.iter().rev().position(|&n| n >= SPECK)? as u32;
    let x0 = col_ink.iter().position(|&n| n >= SPECK)? as u32;
    let x1 = w - col_ink.iter().rev().position(|&n| n >= SPECK)? as u32;
    (x1 > x0 && y1 > y0).then_some([x0, y0, x1, y1])
}

/// The page laid out on `sheet`: across, where it was on the page (the page centred on the
/// sheet, kept within the margins), its top (the running header) at `TOP` — or centred down the page if it would not fit below `TOP` — scaled down
/// only if it would leave less than `MIN_MARGIN` on a side; white elsewhere.
pub fn place(img: &GrayImage, content: [u32; 4], sheet: Sheet) -> GrayImage {
    let (sw, sh) = sheet.px;
    let (cw, ch) = (content[2] - content[0], content[3] - content[1]);
    let room = (sw - 2 * MIN_MARGIN, sh - 2 * MIN_MARGIN);
    let scale = (room.0 as f32 / cw as f32)
        .min(room.1 as f32 / ch as f32)
        .min(1.0);
    let (tw, th) = ((cw as f32 * scale) as u32, (ch as f32 * scale) as u32);
    // Across: the page's own layout kept, the page centred on the sheet (centring each
    // page's content box would shift pages differently — a line-number column on some
    // pages only — and break what lines up from page to page); clamped to the margins.
    let shift = (sw as i64 - img.width() as i64) / 2;
    let ox = (content[0] as i64 + shift).clamp(
        MIN_MARGIN as i64,
        (sw - tw).saturating_sub(MIN_MARGIN).max(MIN_MARGIN) as i64,
    ) as u32;
    let oy = if TOP + th + MIN_MARGIN <= sh {
        TOP
    } else {
        (sh - th) / 2
    };
    let mut out = GrayImage::from_pixel(sw, sh, Luma([255]));
    for y in 0..th {
        for x in 0..tw {
            let sx = content[0] + (x as f32 / scale) as u32;
            let sy = content[1] + (y as f32 / scale) as u32;
            if sx < img.width() && sy < img.height() {
                out.put_pixel(ox + x, oy + y, *img.get_pixel(sx, sy));
            }
        }
    }
    out
}

/// A scanned page straightened, cleaned and laid out on `sheet`; `None` for a page without
/// content (left as it is).
pub fn normalize(img: &GrayImage, sheet: Sheet) -> Option<GrayImage> {
    let angle = skew_angle(img);
    let mut straight = rotate(img, angle);
    clean_borders(&mut straight);
    let content = content_box(&straight)?;
    Some(place(&straight, content, sheet))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page with text-like lines (dashes) tilted by `deg`.
    fn page(deg: f32) -> GrayImage {
        let mut img = GrayImage::from_pixel(1200, 1600, Luma([255]));
        let (s, c) = deg.to_radians().sin_cos();
        for line in 0..20 {
            let y0 = 300.0 + line as f32 * 50.0;
            for x in 200..1000u32 {
                if x % 40 < 30 {
                    for t in 0..8 {
                        let (dx, dy) = (x as f32 - 600.0, y0 + t as f32 - 800.0);
                        let (px, py) = (c * dx - s * dy + 600.0, s * dx + c * dy + 800.0);
                        img.put_pixel(px as u32, py as u32, Luma([0]));
                    }
                }
            }
        }
        img
    }

    /// A last claims page (US6049854 p. 20): two short columns whose lines don't line up
    /// (different spacing), tilted by `deg`.
    fn short_columns(deg: f32) -> GrayImage {
        let mut img = GrayImage::from_pixel(2550, 3300, Luma([255]));
        let (s, c) = deg.to_radians().sin_cos();
        let mut dash = |x: u32, y0: f32| {
            for t in 0..9 {
                let (dx, dy) = (x as f32 - 1275.0, y0 + t as f32 - 1650.0);
                let (px, py) = (c * dx - s * dy + 1275.0, s * dx + c * dy + 1650.0);
                img.put_pixel(px as u32, py as u32, Luma([0]));
            }
        };
        for (x0, x1, top, pitch, lines) in
            [(150, 1200, 350.0, 50.0, 7), (1350, 2400, 362.0, 57.0, 5)]
        {
            for line in 0..lines {
                for x in x0..x1 {
                    if x % 36 < 28 {
                        dash(x, top + line as f32 * pitch);
                    }
                }
            }
        }
        img
    }

    #[test]
    fn short_columns_with_different_spacing_are_not_tilted() {
        assert_eq!(skew_angle(&short_columns(0.0)), 0.0);
        for deg in [1.0f32, -0.6] {
            let found = skew_angle(&short_columns(deg));
            assert!((found - deg).abs() <= 0.1, "{deg}: {found}");
        }
    }

    #[test]
    fn finds_and_undoes_the_skew() {
        for deg in [0.0f32, 1.2, -2.0] {
            let found = skew_angle(&page(deg));
            assert!((found - deg).abs() <= 0.15, "{deg}: {found}");
        }
        let straight = rotate(&page(1.5), skew_angle(&page(1.5)));
        assert!(skew_angle(&straight).abs() <= 0.15);
    }

    #[test]
    fn borders_go_and_layout_is_kept() {
        let mut img = page(0.0);
        for y in 0..1600 {
            for x in 0..40 {
                img.put_pixel(x, y, Luma([0])); // a black band on the left
            }
        }
        clean_borders(&mut img);
        let b = content_box(&img).unwrap();
        assert!(b[0] >= 190, "{b:?}");
        let placed = place(&img, b, A4);
        assert_eq!(placed.dimensions(), A4.px);
        let c = content_box(&placed).unwrap();
        // Where it was on its page, the page centred on the sheet; the top at TOP.
        assert_eq!(c[0], b[0] + (A4.px.0 - 1200) / 2, "{c:?}");
        assert_eq!(c[1], TOP, "{c:?}");
    }
}
