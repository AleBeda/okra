//! Line art: a drawing sheet's connected ink, told from its labels by size, so that OCR reads
//! the labels alone (ADR-0219).

use image::imageops::crop_imm;
use image::{GrayImage, Luma};

/// Ink darker than this.
const DARK: u8 = 128;
/// Larger than any label's letter at 300 dpi (13 × 10 mm): a line of the drawing.
const LETTER: (u32, u32) = (160, 120);
/// Smaller than any label's letter (1.2 × 0.6 mm): a speck, a dot, a dash.
const SMALLEST: (u32, u32) = (7, 14);
/// The most height of letters joined to a word (5 mm).
const JOINED: u32 = 60;

/// A sheet's labels alone: `image` without its line art, hatching and dashes, if its ink looks
/// like a drawing sheet's (at least `ART` of it in lines, fewer than `TEXT_LINES` lines of
/// text). `None` for a page of text, told by a look at one row in 16 (0.2 ms).
pub fn labels(image: &GrayImage) -> Option<GrayImage> {
    if busy_rows(image) >= BUSY {
        return None;
    }
    let ink = Ink::of(image);
    (ink.line_art() >= ART && ink.text_lines() < TEXT_LINES).then(|| ink.letters(image))
}

/// `image` without its line art, whatever page it is.
pub fn letters(image: &GrayImage) -> GrayImage {
    Ink::of(image).letters(image)
}

/// The groups of letters that look like a reference sign and lie under none of the words `read`
/// (their boxes): two to five letters side by side, of about one height; each with its picture.
pub fn signs(image: &GrayImage, read: &[[f32; 4]]) -> Vec<([f32; 4], GrayImage)> {
    let ink = Ink::of(image);
    let alone = ink.letters(image);
    let mut letters: Vec<&Piece> = ink.pieces.iter().filter(|p| p.letter()).collect();
    letters.sort_by_key(|p| p.x0);
    let mut groups: Vec<(Piece, [u32; 4], usize)> = Vec::new();
    for p in letters {
        let next = groups.iter_mut().rev().find(|(l, _, _)| {
            let (a, b) = (l.h().min(p.h()), l.h().max(p.h()));
            let level = p.y1.min(l.y1).saturating_sub(p.y0.max(l.y0));
            3 * level >= 2 * a && 3 * a >= 2 * b && p.x0 + a / 4 >= l.x1 && p.x0 <= l.x1 + b / 2
        });
        match next {
            Some((l, g, n)) => {
                *l = *p;
                *g = [g[0], g[1].min(p.y0), g[2].max(p.x1), g[3].max(p.y1)];
                *n += 1;
            }
            None => groups.push((*p, [p.x0, p.y0, p.x1, p.y1], 1)),
        }
    }
    let covered = |[x0, y0, x1, y1]: [f32; 4]| {
        read.iter().any(|r| {
            let x = (r[2].min(x1) - r[0].max(x0)).max(0.0);
            let y = (r[3].min(y1) - r[1].max(y0)).max(0.0);
            x * y > 0.5 * (x1 - x0) * (y1 - y0)
        })
    };
    let picture = |[x0, y0, x1, y1]: [u32; 4]| {
        let m = (y1 - y0) / 5;
        let (x, y) = (x0.saturating_sub(m), y0.saturating_sub(m));
        let (w, h) = (x1 + m - x, y1 + m - y);
        crop_imm(&alone, x, y, w, h).to_image()
    };
    groups
        .into_iter()
        .filter(|(_, _, n)| (2..=5).contains(n))
        .map(|(_, g, _)| (g.map(|v| v as f32), g))
        .filter(|(b, _)| !covered(*b))
        .map(|(b, g)| (b, picture(g)))
        .collect()
}

/// The share of a drawing sheet's ink in its lines.
const ART: f32 = 0.2;
/// Lines of text of at least `LINE` letters: a drawing sheet has a header, a caption or two.
const TEXT_LINES: usize = 5;
const LINE: usize = 16;
/// Rows (of one in 16) crossed by at least `STROKES` strokes: lines of text.
const BUSY: usize = 35;
const STROKES: usize = 30;

fn busy_rows(image: &GrayImage) -> usize {
    let w = (image.width() as usize).max(1);
    let strokes = |row: &[u8]| {
        row.windows(2)
            .filter(|p| p[0] >= DARK && p[1] < DARK)
            .count()
    };
    let rows = image.as_raw().chunks_exact(w).step_by(16);
    rows.filter(|r| strokes(r) >= STROKES).count()
}

/// Connected ink (8 neighbours): its box and its number of pixels.
#[derive(Debug, Clone, Copy)]
struct Piece {
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
    ink: u32,
}

impl Piece {
    fn w(&self) -> u32 {
        self.x1 - self.x0
    }
    fn h(&self) -> u32 {
        self.y1 - self.y0
    }
    fn line_art(&self) -> bool {
        (self.w() > LETTER.0 || self.h() > LETTER.1) && !self.joined_letters()
    }
    /// Letters of one word that touch (`communication` in a bold or coarse scan): as high as
    /// letters, long, and a quarter to four fifths full of ink, which a line, an arrow, a frame
    /// or a bar is not.
    fn joined_letters(&self) -> bool {
        let (w, h) = (self.w(), self.h());
        (SMALLEST.1..=JOINED).contains(&h)
            && w > 3 * h
            && w <= 14 * h
            && self.ink * 4 > w * h
            && self.ink * 5 < w * h * 4
    }
    /// The size and shape of a letter or digit: no dash, no long stroke, no thin frame.
    fn letter(&self) -> bool {
        let (w, h) = (self.w(), self.h());
        !self.line_art()
            && w >= SMALLEST.0
            && h >= SMALLEST.1
            && w <= 3 * h
            && h <= 7 * w
            && self.ink * 12 > w * h
    }
}

/// A row's stretch of ink `x0..x1` and the piece it belongs to.
#[derive(Debug, Clone, Copy)]
struct Run {
    y: u32,
    x0: u32,
    x1: u32,
    piece: u32,
}

/// The page's ink in pieces.
struct Ink {
    runs: Vec<Run>,
    pieces: Vec<Piece>,
}

fn find(parent: &mut [u32], mut a: u32) -> u32 {
    while parent[a as usize] != a {
        parent[a as usize] = parent[parent[a as usize] as usize];
        a = parent[a as usize];
    }
    a
}

impl Ink {
    /// By runs: a few milliseconds a page, where a pixel at a time takes a hundred.
    fn of(image: &GrayImage) -> Ink {
        let w = image.width() as usize;
        let mut runs: Vec<Run> = Vec::new();
        let mut parent: Vec<u32> = Vec::new();
        let mut above = 0..0;
        for (y, row) in image.as_raw().chunks_exact(w.max(1)).enumerate() {
            let start = runs.len();
            let mut x = 0;
            loop {
                // White, eight pixels at a time.
                while row[x..]
                    .first_chunk::<8>()
                    .is_some_and(|c| u64::from_ne_bytes(*c) == u64::MAX)
                {
                    x += 8;
                }
                while x < w && row[x] >= DARK {
                    x += 1;
                }
                if x >= w {
                    break;
                }
                let x0 = x;
                while x < w && row[x] < DARK {
                    x += 1;
                }
                let piece = parent.len() as u32;
                parent.push(piece);
                runs.push(Run {
                    y: y as u32,
                    x0: x0 as u32,
                    x1: x as u32,
                    piece,
                });
            }
            // Joined with the runs they touch in the row above.
            let mut first = above.start;
            for i in start..runs.len() {
                let r = runs[i];
                while first < above.end && runs[first].x1 < r.x0 {
                    first += 1;
                }
                for up in runs[first..above.end].iter().take_while(|u| u.x0 <= r.x1) {
                    let (a, b) = (find(&mut parent, up.piece), find(&mut parent, r.piece));
                    parent[a.max(b) as usize] = a.min(b);
                }
            }
            above = start..runs.len();
        }
        let mut index = vec![u32::MAX; parent.len()];
        let mut pieces: Vec<Piece> = Vec::new();
        for r in &mut runs {
            let root = find(&mut parent, r.piece) as usize;
            if index[root] == u32::MAX {
                index[root] = pieces.len() as u32;
                pieces.push(Piece {
                    x0: r.x0,
                    y0: r.y,
                    x1: r.x1,
                    y1: r.y + 1,
                    ink: 0,
                });
            }
            r.piece = index[root];
            let p = &mut pieces[r.piece as usize];
            p.x0 = p.x0.min(r.x0);
            p.x1 = p.x1.max(r.x1);
            p.y1 = r.y + 1;
            p.ink += r.x1 - r.x0;
        }
        Ink { runs, pieces }
    }

    /// The share of the ink in line art.
    fn line_art(&self) -> f32 {
        let ink = |p: &Piece| u64::from(p.ink);
        let art: u64 = self.pieces.iter().filter(|p| p.line_art()).map(ink).sum();
        art as f32 / self.pieces.iter().map(ink).sum::<u64>().max(1) as f32
    }

    /// The lines of at least `LINE` letters, each letter joined to the next on its right, up to a
    /// wide space away.
    fn text_lines(&self) -> usize {
        let mut letters: Vec<&Piece> = self.pieces.iter().filter(|p| p.letter()).collect();
        letters.sort_by_key(|p| p.x0);
        // Open lines: the last letter and the count.
        let mut lines: Vec<(Piece, usize)> = Vec::new();
        for p in letters {
            let next = lines.iter_mut().rev().find(|(l, _)| {
                let (a, b) = (l.h().min(p.h()), l.h().max(p.h()));
                let level = p.y1.min(l.y1).saturating_sub(p.y0.max(l.y0));
                2 * level >= a && 5 * a >= 2 * b && p.x0 + a >= l.x1 && p.x0 <= l.x1 + 3 * b / 2
            });
            match next {
                Some(l) => *l = (*p, l.1 + 1),
                None => lines.push((*p, 1)),
            }
        }
        lines.iter().filter(|l| l.1 >= LINE).count()
    }

    /// `image` with the letters only, and what stands close to one (a dot, a hyphen, a prime).
    fn letters(&self, image: &GrayImage) -> GrayImage {
        let keep = self.kept();
        let (w, h) = image.dimensions();
        let mut out = GrayImage::from_pixel(w, h, Luma([255]));
        for r in self.runs.iter().filter(|r| keep[r.piece as usize]) {
            // With the grey edges around the ink.
            let (x0, x1) = (r.x0.saturating_sub(1), (r.x1 + 1).min(w));
            for y in r.y.saturating_sub(1)..=(r.y + 1).min(h - 1) {
                let at = (y * w + x0) as usize..(y * w + x1) as usize;
                out.as_mut()[at.clone()].copy_from_slice(&image.as_raw()[at]);
            }
        }
        out
    }

    fn kept(&self) -> Vec<bool> {
        const BAND: u32 = 64;
        let kept = |p: &Piece| p.letter() || p.joined_letters();
        let mut keep: Vec<bool> = self.pieces.iter().map(kept).collect();
        let mut bands: Vec<Vec<Piece>> = Vec::new();
        for p in self.pieces.iter().filter(|p| kept(p)) {
            for b in (p.y0.saturating_sub(p.h() / 2) / BAND) as usize..=(p.y1 / BAND) as usize {
                if bands.len() <= b {
                    bands.resize(b + 1, Vec::new());
                }
                bands[b].push(*p);
            }
        }
        for (p, k) in self.pieces.iter().zip(&mut keep) {
            if *k || p.line_art() || p.w() < 3 && p.h() < 3 {
                continue;
            }
            *k = (p.y0 / BAND..=p.y1 / BAND)
                .filter_map(|b| bands.get(b as usize))
                .flatten()
                .any(|l| {
                    let gap = p.x0.max(l.x0).saturating_sub(p.x1.min(l.x1));
                    // Beside it, or a dot above it (`ı` read for `i`).
                    let level = p.y1 + l.h() / 2 > l.y0 && p.y0 < l.y1;
                    level && 2 * gap <= l.h() && 10 * p.h() <= 13 * l.h() && p.w() <= 2 * l.h()
                });
        }
        keep
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page with filled boxes `[x, y, w, h]`.
    fn page(boxes: &[[u32; 4]]) -> GrayImage {
        let mut img = GrayImage::from_pixel(1000, 1000, Luma([255]));
        for &[x, y, w, h] in boxes {
            for yy in y..y + h {
                for xx in x..x + w {
                    img.put_pixel(xx, yy, Luma([0]));
                }
            }
        }
        img
    }

    /// A frame, a dash, a speck, and `12` with a lead line touching nothing.
    const SHEET: [[u32; 4]; 8] = [
        [100, 100, 600, 6],
        [100, 700, 600, 6],
        [100, 100, 6, 606],
        [694, 100, 6, 606],
        [300, 300, 30, 6],
        [500, 500, 2, 2],
        [800, 400, 16, 40],
        [824, 400, 22, 40],
    ];

    #[test]
    fn line_art_goes_labels_stay() {
        let img = page(&SHEET);
        let labels = labels(&img).expect("a drawing sheet");
        let dark = |x, y| labels.get_pixel(x, y).0[0] < DARK;
        assert!(dark(808, 420) && dark(830, 420));
        assert!(!dark(400, 103), "the frame");
        assert!(!dark(310, 303), "a dash");
        assert!(!dark(501, 501), "a speck");
    }

    #[test]
    fn letters_that_touch_stay() {
        // A word of ten strokes joined by a thin line, 200 wide, and a dot above it; a black bar
        // of its size.
        let mut boxes = SHEET.to_vec();
        boxes.extend((0..10).map(|i| [300 + 20 * i, 800, 10, 40]));
        boxes.push([300, 818, 190, 4]);
        boxes.push([321, 786, 8, 8]);
        boxes.push([300, 900, 190, 40]);
        let labels = labels(&page(&boxes)).expect("a drawing sheet");
        assert!(labels.get_pixel(305, 810).0[0] < DARK, "the word");
        assert!(labels.get_pixel(325, 790).0[0] < DARK, "the dot");
        assert!(labels.get_pixel(305, 910).0[0] >= DARK, "the bar");
    }

    #[test]
    fn a_text_page_is_left_alone() {
        // Forty lines of sixty letters under a rule.
        let mut boxes = vec![[50, 20, 900, 6]];
        for line in 0..40 {
            boxes.extend((0..60).map(|i| [50 + 15 * i, 40 + 24 * line, 9, 16]));
        }
        assert!(labels(&page(&boxes)).is_none());
        // Six lines: few strokes, but lines of text all the same.
        assert!(labels(&page(&boxes[..361])).is_none());
    }

    #[test]
    fn unread_signs() {
        let img = page(&SHEET);
        let found = signs(&img, &[]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, [800.0, 400.0, 846.0, 440.0]);
        // Read already.
        assert!(signs(&img, &[[798.0, 398.0, 850.0, 442.0]]).is_empty());
    }
}
