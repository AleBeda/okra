//! Decisions found by their geometry (owner, 2026-12-03): a diamond's four sides are straight
//! pieces sloping between about 20° and 50° up or down, in opposite slopes meeting at four
//! corners in order (top, right, bottom, left). Found on the ink, so a decision whose white
//! inside is cut by its text, or whose loop encloses white beside it, is still found.
//! Pure functions on a boolean ink image (row-major, `w` × `h`).

use super::lines::{self, Params, Segment};

/// A diamond's corners, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Diamond {
    pub top: (f32, f32),
    pub right: (f32, f32),
    pub bottom: (f32, f32),
    pub left: (f32, f32),
}

impl Diamond {
    /// The bounding box (x0, y0, x1, y1), exclusive ends.
    pub fn bbox(&self) -> [u32; 4] {
        [
            self.left.0.max(0.0) as u32,
            self.top.1.max(0.0) as u32,
            self.right.0.max(0.0) as u32 + 1,
            self.bottom.1.max(0.0) as u32 + 1,
        ]
    }

    /// Whether (x, y) lies inside the diamond.
    pub fn contains(&self, x: f32, y: f32) -> bool {
        let corners = [self.top, self.right, self.bottom, self.left];
        (0..4).all(|i| {
            let (a, b) = (corners[i], corners[(i + 1) % 4]);
            (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0) >= 0.0
        })
    }

    fn perimeter(&self) -> f32 {
        let d = |a: (f32, f32), b: (f32, f32)| (b.0 - a.0).hypot(b.1 - a.1);
        d(self.top, self.right)
            + d(self.right, self.bottom)
            + d(self.bottom, self.left)
            + d(self.left, self.top)
    }
}

/// Slopes looked at: 20° to 50° every 2.5° (owner), each way.
const FROM_DEG: f32 = 20.0;
const TO_DEG: f32 = 50.0;
const STEP_DEG: f32 = 2.5;
/// How far a corner (where two sides' lines cross) may lie from the sides' ends, pixels.
const CORNER: f32 = 25.0;
/// Smallest diamond, pixels wide and tall (a decision holds a question; strokes of letters
/// meet in smaller shapes).
const MIN_W: f32 = 200.0;
const MIN_H: f32 = 100.0;
/// Share of each side, corner to corner, its straight piece must cover (a decision's sides
/// are long strokes; letters' strokes only meet near corners).
const COVER: f32 = 0.6;

/// What counts as a side: shorter than a box's straight lines (a small decision's sides),
/// gaps a little longer (corners and arrow stems cut them).
const SIDE: Params = Params {
    min_len: 35,
    max_gap: 8,
    min_fill: 0.8,
    side: 6.0,
    max_crowded: 0.3,
};

/// The diamonds drawn on `ink`.
pub fn find(ink: &[bool], w: usize, h: usize) -> Vec<Diamond> {
    let n = ((TO_DEG - FROM_DEG) / STEP_DEG).round() as usize + 1;
    let down: Vec<f32> = (0..n).map(|k| FROM_DEG + k as f32 * STEP_DEG).collect();
    let up: Vec<f32> = down.iter().map(|d| 180.0 - d).collect();
    // Every side with `a` its upper end: `\` sides run down to the right, `/` sides down to
    // the left.
    let upper_first = |s: Segment| {
        if s.a.1 <= s.b.1 {
            s
        } else {
            Segment {
                a: s.b,
                b: s.a,
                ..s
            }
        }
    };
    let back = dedup(
        lines::segments(ink, w, h, SIDE, &down)
            .into_iter()
            .map(upper_first)
            .collect(),
    );
    let fwd = dedup(
        lines::segments(ink, w, h, SIDE, &up)
            .into_iter()
            .map(upper_first)
            .collect(),
    );
    let mut found = closed(&back, &fwd);
    // Of overlapping ones (a thick outline's inner and outer edges, the same side found at
    // neighbouring slopes), the biggest.
    found.sort_by(|a, b| b.perimeter().total_cmp(&a.perimeter()));
    let mut out: Vec<Diamond> = Vec::new();
    for d in found {
        if !out.iter().any(|o| overlap(&o.bbox(), &d.bbox()) > 0.5) {
            out.push(d);
        }
    }
    out
}

/// Four sides that close, by their corners: which sides meet at the right, left and bottom is
/// found once, not again for every other side (a sheet of hatching has thousands of strokes
/// and took over a minute).
fn closed(back: &[Segment], fwd: &[Segment]) -> Vec<Diamond> {
    type Met<'a> = Vec<(usize, &'a Segment, (f32, f32))>;
    let covered =
        |s: &Segment, p: (f32, f32), q: (f32, f32)| s.len() >= COVER * (p.0 - q.0).hypot(p.1 - q.1);
    // By their index, in order: for each `f` the `k` it meets on the left, for each `g` the
    // `k` it meets at the bottom.
    let lefts: Vec<Met> = fwd.iter().map(|f| meeting(f, f.b, back, |k| k.a)).collect();
    let bottoms: Vec<Met> = fwd.iter().map(|g| meeting(g, g.b, back, |k| k.b)).collect();
    let mut found = Vec::new();
    for e in back {
        // e: the top right side, from the top corner to the right one.
        // g: the bottom right side, from the right corner down to the bottom one.
        let rights = meeting(e, e.b, fwd, |g| g.a);
        if rights.is_empty() {
            continue;
        }
        // f: the top left side, from the top corner down to the left one.
        for (fi, f, top) in meeting(e, e.a, fwd, |f| f.a) {
            for &(gi, g, right) in &rights {
                if gi == fi || !covered(e, top, right) {
                    continue;
                }
                // k: the bottom left side, from the left corner down to the bottom one.
                for &(ki, k, left) in &lefts[fi] {
                    let Ok(b) = bottoms[gi].binary_search_by_key(&ki, |m| m.0) else {
                        continue;
                    };
                    let bottom = bottoms[gi][b].2;
                    let d = Diamond {
                        top,
                        right,
                        bottom,
                        left,
                    };
                    if k != e
                        && plausible(&d)
                        && covered(g, right, bottom)
                        && covered(k, left, bottom)
                        && covered(f, top, left)
                    {
                        found.push(d);
                    }
                }
            }
        }
    }
    found
}

/// The `sides` whose end `q` meets the end `p` of side `s`: index, side, corner.
fn meeting<'a>(
    s: &Segment,
    p: (f32, f32),
    sides: &'a [Segment],
    q: impl Fn(&Segment) -> (f32, f32),
) -> Vec<(usize, &'a Segment, (f32, f32))> {
    let met = |(i, t): (usize, &'a Segment)| Some((i, t, corner(s, p, t, q(t))?));
    sides.iter().enumerate().filter_map(met).collect()
}

/// Where the lines of sides `s` and `t` cross, if that is within `CORNER` of their ends `p`
/// and `q`.
fn corner(s: &Segment, p: (f32, f32), t: &Segment, q: (f32, f32)) -> Option<(f32, f32)> {
    if (p.0 - q.0).hypot(p.1 - q.1) > 3.0 * CORNER {
        return None;
    }
    let (d1, d2) = (
        (s.b.0 - s.a.0, s.b.1 - s.a.1),
        (t.b.0 - t.a.0, t.b.1 - t.a.1),
    );
    let den = d1.0 * d2.1 - d1.1 * d2.0;
    if den.abs() < 1e-3 {
        return None;
    }
    let u = ((t.a.0 - s.a.0) * d2.1 - (t.a.1 - s.a.1) * d2.0) / den;
    let x = (s.a.0 + u * d1.0, s.a.1 + u * d1.1);
    let near = |e: (f32, f32)| (x.0 - e.0).hypot(x.1 - e.1) <= CORNER;
    (near(p) && near(q)).then_some(x)
}

/// Corners in order, big enough, and roughly symmetric (top above bottom, left level with
/// right).
fn plausible(d: &Diamond) -> bool {
    let (wd, ht) = (d.right.0 - d.left.0, d.bottom.1 - d.top.1);
    wd >= MIN_W
        && ht >= MIN_H
        && d.top.1 < d.left.1.min(d.right.1)
        && d.bottom.1 > d.left.1.max(d.right.1)
        && d.left.0 < d.top.0.min(d.bottom.0)
        && d.right.0 > d.top.0.max(d.bottom.0)
        && (d.top.0 - d.bottom.0).abs() <= 0.2 * wd
        && (d.left.1 - d.right.1).abs() <= 0.2 * ht
}

/// Near-duplicate pieces (the same stroke at neighbouring slopes and offsets): the longest.
fn dedup(mut segs: Vec<Segment>) -> Vec<Segment> {
    segs.sort_by(|a, b| b.len().total_cmp(&a.len()));
    let mut out: Vec<Segment> = Vec::new();
    for s in segs {
        let close = |p: (f32, f32), q: (f32, f32)| (p.0 - q.0).hypot(p.1 - q.1) < 6.0;
        if !out.iter().any(|o| close(o.a, s.a) && close(o.b, s.b)) {
            out.push(s);
        }
    }
    out
}

fn overlap(a: &[u32; 4], b: &[u32; 4]) -> f32 {
    let (x0, y0) = (a[0].max(b[0]), a[1].max(b[1]));
    let (x1, y1) = (a[2].min(b[2]), a[3].min(b[3]));
    if x1 <= x0 || y1 <= y0 {
        return 0.0;
    }
    let area = |r: &[u32; 4]| ((r[2] - r[0]) * (r[3] - r[1])) as f32;
    ((x1 - x0) * (y1 - y0)) as f32 / area(a).min(area(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A diamond outline 3 px thick: corners at (cx, cy ± hh) and (cx ± hw, cy).
    fn draw(ink: &mut [bool], w: usize, cx: f32, cy: f32, hw: f32, hh: f32) {
        let corners = [(cx, cy - hh), (cx + hw, cy), (cx, cy + hh), (cx - hw, cy)];
        for i in 0..4 {
            let (a, b) = (corners[i], corners[(i + 1) % 4]);
            let n = (b.0 - a.0).abs().max((b.1 - a.1).abs()) as usize;
            for t in 0..=n {
                let f = t as f32 / n as f32;
                let (x, y) = (a.0 + f * (b.0 - a.0), a.1 + f * (b.1 - a.1));
                for dy in -1..=1 {
                    let (px, py) = (x as i64, y as i64 + dy);
                    ink[py as usize * w + px as usize] = true;
                }
            }
        }
    }

    #[test]
    fn a_diamond_is_found_with_its_corners() {
        let (w, h) = (400, 300);
        let mut ink = vec![false; w * h];
        draw(&mut ink, w, 200.0, 150.0, 150.0, 90.0);
        let found = find(&ink, w, h);
        assert_eq!(found.len(), 1, "{found:?}");
        let d = found[0];
        assert!(
            (d.top.1 - 60.0).abs() < 6.0 && (d.left.0 - 50.0).abs() < 6.0,
            "{d:?}"
        );
        assert!(d.contains(200.0, 150.0) && !d.contains(60.0, 70.0));
    }

    #[test]
    fn a_rectangle_and_a_lone_slanted_line_are_no_diamonds() {
        let (w, h) = (400, 300);
        let mut ink = vec![false; w * h];
        for x in 50..350 {
            ink[50 * w + x] = true;
            ink[250 * w + x] = true;
        }
        for y in 50..250 {
            ink[y * w + 50] = true;
            ink[y * w + 350] = true;
        }
        for t in 0..150usize {
            ink[(60 + t / 2) * w + 100 + t] = true;
        }
        assert!(find(&ink, w, h).is_empty());
    }
}
