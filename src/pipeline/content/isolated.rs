//! Lone display formulas on a scanned page (PLAN 41, ADR-0203): a formula region
//! (`formulas::regions`) whose ink white space sets apart from the text above and below, and
//! indents from its column's left edge, is cropped from the page image for the formula model
//! (`content::latex`). The crop takes in the ink rows close to the region (a fraction's
//! numerator and denominator, a sum's limits), without the equation number at the right.
//! A formula first or last in its column counts the margin as its white space (a running
//! header or page number past the margin is no neighbour). Pure: the page image's ink and
//! the region's box; the evidence is returned.

use image::GrayImage;

/// A pixel darker than this is ink.
const INK: u8 = 140;
/// The padding around the crop, in pixels.
const PAD: u32 = 12;

/// A region looked at: where to crop it, and why it is not a lone formula (empty: it is).
#[derive(Debug, Clone, PartialEq)]
pub struct Isolated {
    /// The crop, `[x0, y0, x1, y1)`, with its padding.
    pub crop: [u32; 4],
    /// Why the region is not cropped for the model: `tight above`, `tight below`, `not
    /// indented`, `tall`, `left piece`; `no ink`.
    pub reasons: Vec<&'static str>,
    /// The region is first (`top`) or last (`bottom`) in its column.
    pub edges: Vec<&'static str>,
}

impl Isolated {
    pub fn lone(&self) -> bool {
        self.reasons.is_empty()
    }
}

/// Runs of `true` rows: `(start, end)`, inclusive.
fn bands(rows: &[bool]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = None;
    for (y, &v) in rows.iter().enumerate() {
        match (v, start) {
            (true, None) => start = Some(y),
            (false, Some(s)) => {
                out.push((s, y - 1));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        out.push((s, rows.len() - 1));
    }
    out
}

fn median(mut v: Vec<f32>) -> Option<f32> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(f32::total_cmp);
    Some(v[v.len() / 2])
}

/// The page's ink as a boolean grid, with its column sums.
struct Ink {
    w: usize,
    h: usize,
    ink: Vec<bool>,
}

impl Ink {
    fn new(page: &GrayImage) -> Ink {
        let (w, h) = (page.width() as usize, page.height() as usize);
        let ink = page.as_raw().iter().map(|&p| p < INK).collect();
        Ink { w, h, ink }
    }

    fn at(&self, x: usize, y: usize) -> bool {
        self.ink[y * self.w + x]
    }

    /// Rows with at least two ink pixels between columns `a..=b`.
    fn rows(&self, a: usize, b: usize) -> Vec<bool> {
        (0..self.h)
            .map(|y| {
                let row = &self.ink[y * self.w + a..=y * self.w + b];
                row.iter().filter(|&&v| v).take(2).count() >= 2
            })
            .collect()
    }

    /// The text's columns, `(left, right)`: the inked extent split at gutters (runs of
    /// nearly blank pixel columns at least 0.5% of the width); columns narrower than 15% of
    /// the page are none.
    fn columns(&self) -> Vec<(usize, usize)> {
        let (w, h) = (self.w, self.h);
        let mut sums = vec![0usize; w];
        for y in 0..h {
            for (x, s) in sums.iter_mut().enumerate() {
                *s += usize::from(self.at(x, y));
            }
        }
        let inked: Vec<usize> = (0..w)
            .filter(|&x| sums[x] as f32 > 0.002 * h as f32)
            .collect();
        let (Some(&l), Some(&r)) = (inked.first(), inked.last()) else {
            return vec![(0, w.saturating_sub(1))];
        };
        let body: Vec<f32> = sums[l..=r]
            .iter()
            .filter(|&&s| s > 0)
            .map(|&s| s as f32)
            .collect();
        let quiet_below = (0.004 * h as f32).max(0.25 * median(body).unwrap_or(0.0));
        let quiet = |x: usize| (sums[x] as f32) < quiet_below;
        let mut columns = Vec::new();
        let (mut start, mut x) = (l, l);
        while x <= r {
            if quiet(x) {
                let mut e = x;
                while e <= r && quiet(e) {
                    e += 1;
                }
                if (e - x) as f32 >= 0.005 * w as f32 && x > l && e <= r {
                    columns.push((start, x - 1));
                    start = e;
                }
                x = e;
            } else {
                x += 1;
            }
        }
        columns.push((start, r));
        columns.retain(|c| (c.1 - c.0) as f32 > 0.15 * w as f32);
        if columns.is_empty() {
            columns.push((l, r));
        }
        columns
    }
}

/// A column's ink bands, its median line height and median gap between lines.
type Column = (Vec<(usize, usize)>, f32, f32);

/// Each region's box on `page` (`[x0, y0, x1, y1]`, the page image's pixels) looked at.
pub fn isolate(page: &GrayImage, boxes: &[[u32; 4]]) -> Vec<Isolated> {
    if boxes.is_empty() {
        return Vec::new();
    }
    let ink = Ink::new(page);
    let columns = ink.columns();
    // Each column's rows with ink, and their bands, made once.
    let mut per_column: Vec<Option<Column>> = vec![None; columns.len()];
    boxes
        .iter()
        .map(|b| {
            let cx = (b[0] + b[2]) as f32 / 2.0;
            let ci = (0..columns.len())
                .min_by(|&i, &j| {
                    let d = |(a, z): (usize, usize)| {
                        if a as f32 <= cx && cx <= z as f32 {
                            0.0
                        } else {
                            (cx - a as f32).abs().min((cx - z as f32).abs())
                        }
                    };
                    d(columns[i]).total_cmp(&d(columns[j]))
                })
                .unwrap_or(0);
            let (l, r) = columns[ci];
            let (bs, line_h, med_gap) = per_column[ci]
                .get_or_insert_with(|| {
                    let bs = bands(&ink.rows(l, r));
                    let line_h = median(
                        bs.iter()
                            .map(|(a, z)| (z - a + 1) as f32)
                            .filter(|&h| h >= 8.0)
                            .collect(),
                    )
                    .unwrap_or(30.0);
                    let med_gap = median(
                        bs.windows(2)
                            .map(|p| (p[1].0 - p[0].1 - 1) as f32)
                            .filter(|&g| g >= 0.15 * line_h)
                            .collect(),
                    )
                    .unwrap_or(line_h);
                    (bs, line_h, med_gap)
                })
                .clone();
            look(&ink, (l, r), &bs, line_h, med_gap, b)
        })
        .collect()
}

/// One region in its column `(l, r)`, whose ink bands are `bs`.
fn look(
    ink: &Ink,
    (l, r): (usize, usize),
    bs: &[(usize, usize)],
    line_h: f32,
    med_gap: f32,
    b: &[u32; 4],
) -> Isolated {
    let (h, page_w) = (ink.h as f32, ink.w as u32);
    let (y0, y1) = (b[1] as usize, b[3] as usize);
    let idx: Vec<usize> = (0..bs.len())
        .filter(|&i| bs[i].1 >= y0 && bs[i].0 <= y1)
        .collect();
    let (Some(&lo0), Some(&hi0)) = (idx.first(), idx.last()) else {
        return Isolated {
            crop: *b,
            reasons: vec!["no ink"],
            edges: Vec::new(),
        };
    };
    let width = (r - l) as f32;
    // The leftmost ink of rows `a..=z` in the column, from its left edge.
    let left_of = |a: usize, z: usize| {
        (l..=r)
            .find(|&x| (a..=z).any(|y| ink.at(x, y)))
            .map(|x| x - l)
    };
    // A neighbouring band joins the region when close (a fraction's spacing) and itself
    // short and indented (no line of text).
    let tight = (0.45 * med_gap).max(0.3 * line_h);
    let joins = |i: usize| {
        let (a, z) = bs[i];
        ((z - a) as f32) < 2.5 * line_h && left_of(a, z).is_some_and(|x| x as f32 >= 0.05 * width)
    };
    let (mut lo, mut hi) = (lo0, hi0);
    while lo > 0 && ((bs[lo].0 - bs[lo - 1].1 - 1) as f32) < tight && joins(lo - 1) {
        lo -= 1;
    }
    while hi + 1 < bs.len() && ((bs[hi + 1].0 - bs[hi].1 - 1) as f32) < tight && joins(hi + 1) {
        hi += 1;
    }
    // First or last in the column: the neighbour is the page's furniture (a running header,
    // a page number) or nothing, and the margin counts as white space.
    let mut edges = Vec::new();
    if lo == 0 || (lo == 1 && (bs[0].1 as f32) < 0.08 * h) {
        edges.push("top");
    }
    let last = bs.len() - 1;
    if hi == last || (hi + 1 == last && (bs[last].0 as f32) > 0.92 * h) {
        edges.push("bottom");
    }
    let (top, bot) = (bs[lo].0, bs[hi].1);
    let above = if lo > 0 { top - bs[lo - 1].1 - 1 } else { top } as f32;
    let below = if hi < last {
        bs[hi + 1].0 - bot - 1
    } else {
        ink.h - bot
    } as f32;
    // The region's inked pixel columns.
    let filled: Vec<usize> = (l..=r)
        .filter(|&x| (top..=bot).any(|y| ink.at(x, y)))
        .collect();
    let (Some(&first), Some(&end)) = (filled.first(), filled.last()) else {
        return Isolated {
            crop: *b,
            reasons: vec!["no ink"],
            edges,
        };
    };
    let indent = (first - l) as f32 / width;
    let mut reasons = Vec::new();
    if above < 0.5 * med_gap && !edges.contains(&"top") {
        reasons.push("tight above");
    }
    if below < 0.5 * med_gap && !edges.contains(&"bottom") {
        reasons.push("tight below");
    }
    if indent < 0.05 {
        reasons.push("not indented");
    }
    if (bot - top) as f32 > 6.0 * line_h {
        reasons.push("tall");
    }
    // Pieces of ink across, split at gaps wider than 4% of the column.
    let mut pieces: Vec<(usize, usize)> = Vec::new();
    let mut s = first;
    for p in filled.windows(2) {
        if (p[1] - p[0]) as f32 > 0.04 * width {
            pieces.push((s, p[0]));
            s = p[1];
        }
    }
    pieces.push((s, end));
    let mut right = end;
    // The equation number at the right: the last piece, narrow, in the right part.
    if let [.., before, number] = pieces[..]
        && ((number.1 - number.0) as f32) < 0.12 * width
        && (number.0 - l) as f32 > 0.6 * width
    {
        right = before.1;
    }
    // A word at the left after a wide gap (`where`, `and`): prose around the formula.
    if pieces.len() >= 2 && ((pieces[0].1 - pieces[0].0) as f32) < 0.12 * width && indent < 0.1 {
        reasons.push("left piece");
    }
    let crop = [
        (first as u32).saturating_sub(PAD),
        (top as u32).saturating_sub(PAD),
        (right as u32 + PAD + 1).min(page_w),
        (bot as u32 + PAD + 1).min(ink.h as u32),
    ];
    Isolated {
        crop,
        reasons,
        edges,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Luma;

    /// A page of `w × h` with ink rectangles `[x0, y0, x1, y1)`.
    fn page(w: u32, h: u32, ink: &[[u32; 4]]) -> GrayImage {
        let mut img = GrayImage::from_pixel(w, h, Luma([255]));
        for r in ink {
            for y in r[1]..r[3] {
                for x in r[0]..r[2] {
                    img.put_pixel(x, y, Luma([0]));
                }
            }
        }
        img
    }

    /// Lines of text 30 px high, 20 px apart, from `y` on, full column width.
    fn text(from: u32, n: u32) -> Vec<[u32; 4]> {
        (0..n)
            .map(|i| [100, from + i * 50, 900, from + i * 50 + 30])
            .collect()
    }

    #[test]
    fn a_formula_set_apart_is_cropped_without_its_number() {
        let mut ink = text(100, 6); // to y 380
        // The formula: indented, 60 px of white above and below, a fraction's two rows.
        ink.push([350, 440, 650, 470]);
        ink.push([380, 478, 620, 482]); // the bar
        ink.push([360, 490, 640, 520]);
        ink.push([850, 465, 890, 495]); // (3) at the right
        ink.extend(text(580, 6));
        let p = page(1000, 1200, &ink);
        let got = isolate(&p, &[[350, 440, 650, 470]]);
        assert!(got[0].lone(), "{got:?}");
        // The whole fraction, not the number.
        assert_eq!(got[0].crop, [338, 428, 662, 532]);
    }

    #[test]
    fn a_line_inside_a_paragraph_is_no_lone_formula() {
        let mut ink = text(100, 4); // 100..280
        ink.push([350, 284, 650, 314]); // 4 px under the text: no white space
        ink.extend(text(350, 4));
        let p = page(1000, 1000, &ink);
        let got = isolate(&p, &[[350, 284, 650, 314]]);
        assert!(got[0].reasons.contains(&"tight above"), "{got:?}");
    }

    #[test]
    fn a_formula_at_the_top_of_the_page_counts_the_margin() {
        // Only a running header above, in the top 8%, then the formula, then text.
        let mut ink = vec![[100, 30, 400, 50], [350, 120, 650, 150]];
        ink.extend(text(220, 8));
        let p = page(1000, 1200, &ink);
        let got = isolate(&p, &[[350, 120, 650, 150]]);
        assert!(got[0].edges.contains(&"top"), "{got:?}");
        assert!(got[0].lone(), "{got:?}");
    }

    #[test]
    fn a_formula_at_the_bottom_of_the_page_counts_the_margin() {
        // Text, the formula last, then only a page number in the bottom 8%.
        let mut ink = text(100, 10); // to y 580
        ink.push([350, 660, 650, 690]);
        ink.push([480, 1140, 520, 1160]);
        let p = page(1000, 1200, &ink);
        let got = isolate(&p, &[[350, 660, 650, 690]]);
        assert!(got[0].edges.contains(&"bottom"), "{got:?}");
        assert!(got[0].lone(), "{got:?}");
    }

    #[test]
    fn a_text_line_at_the_margin_is_not_indented() {
        let mut ink = text(100, 6);
        ink.push([100, 440, 600, 470]);
        ink.extend(text(560, 6));
        let p = page(1000, 1200, &ink);
        let got = isolate(&p, &[[100, 440, 600, 470]]);
        assert!(got[0].reasons.contains(&"not indented"), "{got:?}");
    }

    #[test]
    fn a_formula_in_the_right_column_is_measured_in_that_column() {
        // Two columns (100..450, 550..900); text in both; a formula in the right one only.
        let mut ink = Vec::new();
        for i in 0..14 {
            let y = 100 + i * 50;
            ink.push([100, y, 450, y + 30]);
            if !(6..=7).contains(&i) {
                ink.push([550, y, 900, y + 30]);
            }
        }
        ink.push([650, 420, 820, 450]);
        let p = page(1000, 1000, &ink);
        let got = isolate(&p, &[[650, 420, 820, 450]]);
        assert!(got[0].lone(), "{got:?}");
        assert!(got[0].crop[0] >= 550, "{got:?}");
    }
}
