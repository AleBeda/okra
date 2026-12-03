//! Straight lines in a drawing, found by direction (owner: a Hough-style search, so that a
//! scanned line with missing pixels, or a dashed one, still counts as a line). For each of a
//! set of directions, every scan line across the image in that direction is walked; a run
//! of ink that may skip short gaps, long enough and mostly ink, is a line piece, and its
//! pixels (gaps included) go into the mask. Letters have no long straight strokes and leave
//! only partial ink along any direction, so they drop out: what is left is the drawing's
//! lines, boxes and connectors, with their small gaps closed. Pure functions on a boolean
//! ink image (row-major, `w` × `h`).

/// Directions, in degrees from the x axis: every 7.5°, so a diamond's slanted sides (any
/// aspect) fall close to one of them.
const STEP_DEG: f32 = 7.5;

/// What counts as a line piece.
#[derive(Debug, Clone, Copy)]
pub struct Params {
    /// Shortest piece, pixels (letters are shorter).
    pub min_len: usize,
    /// Longest gap a piece may skip, pixels (a broken scan line).
    pub max_gap: usize,
    /// Share of a piece's pixels that must be ink (a text row crossing letters has less).
    pub min_fill: f32,
    /// How far beside a piece its sides are looked at, pixels, and the largest share of
    /// its length with ink on both sides there (a line has white beside it; a stroke
    /// through dense bold text has ink).
    pub side: f32,
    pub max_crowded: f32,
}

impl Default for Params {
    /// At 300 dpi: pieces from 60 px (about 5 mm), gaps up to 6 px, 90 % ink, white beside
    /// them (6 px away) along at least 80 % of their length.
    fn default() -> Self {
        Params {
            min_len: 60,
            max_gap: 6,
            min_fill: 0.9,
            side: 6.0,
            max_crowded: 0.2,
        }
    }
}

/// The pixels of `ink` that lie on straight line pieces, with the pieces' small gaps filled.
pub fn line_mask(ink: &[bool], w: usize, h: usize, p: Params) -> Vec<bool> {
    let mut out = vec![false; ink.len()];
    let steps = (180.0 / STEP_DEG).round() as usize;
    let angles: Vec<f32> = (0..steps).map(|k| k as f32 * STEP_DEG).collect();
    scan(ink, w, h, p, &angles, |line, start, end, _| {
        for &px in &line[start..=end] {
            out[px] = true;
        }
    });
    out
}

/// A straight piece of line: its two ends (pixels; `a` the one first along its direction)
/// and its direction in degrees from the x axis (y down: under 90° it runs down to the right).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Segment {
    pub a: (f32, f32),
    pub b: (f32, f32),
    pub deg: f32,
}

impl Segment {
    pub fn len(&self) -> f32 {
        (self.b.0 - self.a.0).hypot(self.b.1 - self.a.1)
    }
}

/// The straight pieces of `ink` in the directions `angles` (degrees), with their ends.
pub fn segments(ink: &[bool], w: usize, h: usize, p: Params, angles: &[f32]) -> Vec<Segment> {
    let mut out = Vec::new();
    scan(ink, w, h, p, angles, |line, start, end, deg| {
        let at = |i: usize| ((line[i] % w) as f32, (line[i] / w) as f32);
        out.push(Segment {
            a: at(start),
            b: at(end),
            deg,
        });
    });
    out
}

/// Walks every scan line across the image in each of the directions `angles` and calls
/// `piece(line, start, end, angle)` for each run that is a line piece.
fn scan(
    ink: &[bool],
    w: usize,
    h: usize,
    p: Params,
    angles: &[f32],
    mut piece: impl FnMut(&[usize], usize, usize, f32),
) {
    let mut line = Vec::with_capacity(w.max(h));
    for &deg in angles {
        let a = deg.to_radians();
        let (dx, dy) = (a.cos(), a.sin());
        let mostly_x = dx.abs() >= dy.abs();
        let slope = if mostly_x { dy / dx } else { dx / dy };
        let (along, across) = if mostly_x { (w, h) } else { (h, w) };
        let extra = (slope.abs() * along as f32).ceil() as i64;
        for c0 in -extra..across as i64 + extra {
            // The scan line through (0, c0) in (along, across) coordinates.
            line.clear();
            for t in 0..along {
                let c = c0 as f32 + slope * t as f32;
                if c >= 0.0 && c < across as f32 {
                    let c = c as usize;
                    line.push(if mostly_x { c * w + t } else { t * w + c });
                }
            }
            // The pixel offsets of the two sides, perpendicular to the direction.
            let (nx, ny) = ((-dy * p.side).round() as i64, (dx * p.side).round() as i64);
            for (start, end) in runs(ink, &line, w, h, (nx, ny), p) {
                piece(&line, start, end, deg);
            }
        }
    }
}

/// The runs of `line` (start and end indices) that are line pieces.
fn runs(
    ink: &[bool],
    line: &[usize],
    w: usize,
    h: usize,
    normal: (i64, i64),
    p: Params,
) -> Vec<(usize, usize)> {
    let beside = |px: usize, sign: i64| {
        let (x, y) = (
            (px % w) as i64 + sign * normal.0,
            (px / w) as i64 + sign * normal.1,
        );
        x >= 0 && y >= 0 && x < w as i64 && y < h as i64 && ink[y as usize * w + x as usize]
    };
    let mut out = Vec::new();
    let n = line.len();
    let mut i = 0;
    while i < n {
        if !ink[line[i]] {
            i += 1;
            continue;
        }
        // A run from i: ink, possibly with gaps of up to max_gap, ending on ink.
        let (start, mut end, mut filled, mut gap) = (i, i, 0usize, 0usize);
        let mut j = i;
        while j < n {
            if ink[line[j]] {
                filled += 1;
                end = j;
                gap = 0;
            } else {
                gap += 1;
                if gap > p.max_gap {
                    break;
                }
            }
            j += 1;
        }
        let len = end - start + 1;
        let crowded = line[start..=end]
            .iter()
            .filter(|&&px| beside(px, 1) && beside(px, -1))
            .count();
        if len >= p.min_len
            && filled as f32 >= p.min_fill * len as f32
            && (crowded as f32) <= p.max_crowded * len as f32
        {
            out.push((start, end));
        }
        i = end + 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn canvas(w: usize, h: usize) -> Vec<bool> {
        vec![false; w * h]
    }

    #[test]
    fn a_broken_horizontal_line_is_one_line_with_its_gap_closed() {
        let (w, h) = (120, 20);
        let mut ink = canvas(w, h);
        for x in 10..110 {
            if !(50..54).contains(&x) {
                ink[10 * w + x] = true;
            }
        }
        let m = line_mask(&ink, w, h, Params::default());
        assert!((10..110).all(|x| m[10 * w + x]), "gap closed");
    }

    #[test]
    fn letters_drop_out() {
        // A row of short strokes (letters' stems) 20 px tall, 6 px apart: no line.
        let (w, h) = (200, 40);
        let mut ink = canvas(w, h);
        for k in 0..20 {
            let x = 10 + k * 9;
            for y in 10..30 {
                ink[y * w + x] = true;
            }
        }
        let m = line_mask(&ink, w, h, Params::default());
        assert!(!m.iter().any(|&b| b), "no line in a row of letters");
    }

    #[test]
    fn a_stroke_through_dense_text_drops_out() {
        // A solid 80 × 30 block (bold letters packed together): long full runs, but ink on
        // both sides of every one of them.
        let (w, h) = (120, 60);
        let mut ink = canvas(w, h);
        for y in 15..45 {
            for x in 20..100 {
                ink[y * w + x] = true;
            }
        }
        let m = line_mask(&ink, w, h, Params::default());
        assert!(!m[30 * w + 60], "the block's middle is no line");
    }

    #[test]
    fn a_slanted_diamond_side_is_found() {
        // A line from (10, 10) to (150, 90): about 30°, between two of the directions.
        let (w, h) = (170, 110);
        let mut ink = canvas(w, h);
        for x in 10..=150 {
            let y = 10 + (x - 10) * 80 / 140;
            ink[y * w + x] = true;
            ink[(y + 1) * w + x] = true;
        }
        let m = line_mask(&ink, w, h, Params::default());
        let on = (10..=150)
            .filter(|&x| m[(10 + (x - 10) * 80 / 140) * w + x])
            .count();
        assert!(on > 100, "{on} of 141 pixels on the line");
    }
}
