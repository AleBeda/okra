//! Arrowheads found by template matching (owner: drawing programs use a few head styles —
//! a near-equilateral triangle, a narrow isosceles one, the same with concave sides, an open
//! head of two strokes — so correlate kernels of those styles, in the line's orientation and
//! a few sizes, with the small area at a line's end, and accept the best match above a
//! threshold). Each kernel is a head with a stub of its shaft behind it: cells that must be
//! ink, cells that must be white (beside the head and the shaft), and cells that don't
//! matter. The shaft makes it specific: a letter `V` or `A`, or a diamond's corner, has none.
//! Pure functions on a boolean ink image (row-major, `w` × `h`).

/// The direction a head points (its tip), in image coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Down,
    Up,
    Right,
    Left,
}

/// The head styles (owner).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Equilateral,
    Narrow,
    Concave,
    Open,
}

/// A head kernel: `cells` row-major, 2 the head's ink, 1 the shaft's ink, -1 white, 0
/// either; `tip` the tip's cell.
#[derive(Debug, Clone)]
pub struct Kernel {
    pub w: usize,
    pub h: usize,
    pub cells: Vec<i8>,
    pub tip: (usize, usize),
    pub style: Style,
}

/// Share of a kernel's head ink, shaft ink and white cells that must each agree with the
/// page for a head (each on its own: a plain line agrees with most white and shaft cells).
pub const ACCEPT: f32 = 0.88;
/// Smallest head, pixels across and long.
const MIN_WIDTH: usize = 10;
const MIN_LENGTH: usize = 8;
/// Length of the shaft stub behind a head, pixels.
const SHAFT: usize = 10;
/// Width of the white band around a head and its shaft, pixels.
const MARGIN: usize = 3;

/// The kernels for a line `line` px wide whose head points `dir`: the four styles, heads 4
/// to 8 times the line's width across (10 px at least), each slimmer and broader.
pub fn kernels(line: usize, dir: Dir) -> Vec<Kernel> {
    let line = line.clamp(1, 8);
    let mut out = Vec::new();
    for style in [
        Style::Equilateral,
        Style::Narrow,
        Style::Concave,
        Style::Open,
    ] {
        for k in [4usize, 5, 6, 7, 8] {
            // At least 10 px across: smaller "heads" fit inside a thick box outline, all
            // ink, where a line leaves the box (US8867847 Fig. 20).
            let width = (k * line + 2).max(MIN_WIDTH);
            // Each style a little slimmer and a little broader: scanned and redrawn heads
            // vary.
            let lengths: [usize; 2] = match style {
                Style::Equilateral => [width, width * 3 / 4],
                Style::Narrow | Style::Concave => [width * 7 / 4, width * 5 / 4],
                Style::Open => [width * 3 / 4, width / 2],
            };
            for length in lengths {
                out.push(rotate(
                    &down_kernel(style, width, length.max(MIN_LENGTH), line),
                    dir,
                ));
            }
        }
    }
    out
}

/// A head pointing down: tip at the bottom middle, base `width` px wide, `length` px long,
/// with the shaft stub above it.
fn down_kernel(style: Style, width: usize, length: usize, line: usize) -> Kernel {
    let w = width + 2 * MARGIN;
    let h = SHAFT + length + MARGIN;
    let cx = (w as f32 - 1.0) / 2.0;
    let half = width as f32 / 2.0;
    let half_line = line as f32 / 2.0;
    // Half-width of the head at row `t` from its base (0) to its tip (`length`).
    let half_at = |t: f32| -> f32 {
        let f = (1.0 - t / length as f32).clamp(0.0, 1.0);
        match style {
            // Concave sides: narrower than straight ones in the middle.
            Style::Concave => half * f * f.sqrt(),
            _ => half * f,
        }
    };
    let mut cells = vec![0i8; w * h];
    let mut put = |x: usize, y: usize, v: i8| {
        let c = &mut cells[y * w + x];
        // Ink wins over white where both are asked; the head over the shaft.
        if v > *c || *c == 0 {
            *c = v;
        }
    };
    for y in 0..h {
        for x in 0..w {
            let dx = (x as f32 - cx).abs();
            let in_shaft = y < SHAFT && dx <= half_line;
            let t = y as f32 - SHAFT as f32;
            let in_head = (0.0..=length as f32).contains(&t) && {
                let hw = half_at(t);
                match style {
                    // Two strokes along the sides.
                    Style::Open => dx <= hw && dx >= hw - line as f32 - 1.0,
                    _ => dx <= hw.max(0.5),
                }
            };
            if in_head {
                put(x, y, 2);
            } else if in_shaft {
                put(x, y, 1);
            } else {
                // White beside the shaft and around the head, at some distance.
                let near_shaft =
                    y < SHAFT && dx > half_line + 1.0 && dx <= half_line + 1.0 + MARGIN as f32;
                // Not near the tip: on a chart the tip touches the box's outline, which runs
                // across there.
                let near_head = (0.0..length as f32 - (MARGIN + 3) as f32).contains(&t) && {
                    let hw = half_at(t);
                    dx > hw + 1.5 && dx <= hw + 1.5 + MARGIN as f32
                };
                // An open head is white inside, between its strokes, near the shaft line.
                let inside_open = style == Style::Open
                    && (1.0..length as f32 - 2.0).contains(&t)
                    && dx < half_at(t) - line as f32 - 2.0
                    && dx > half_line + 1.0;
                if near_shaft || near_head || inside_open {
                    put(x, y, -1);
                }
            }
        }
    }
    Kernel {
        w,
        h,
        cells,
        tip: (cx.round() as usize, SHAFT + length),
        style,
    }
}

/// The kernel turned to point `dir` (it is made pointing down).
fn rotate(k: &Kernel, dir: Dir) -> Kernel {
    let (w, h) = (k.w, k.h);
    let at = |x: usize, y: usize| k.cells[y * w + x];
    match dir {
        Dir::Down => k.clone(),
        Dir::Up => {
            let cells = (0..h)
                .flat_map(|y| (0..w).map(move |x| (x, y)))
                .map(|(x, y)| at(w - 1 - x, h - 1 - y))
                .collect();
            Kernel {
                cells,
                tip: (w - 1 - k.tip.0, h - 1 - k.tip.1),
                ..k.clone()
            }
        }
        // Pointing right: rows become columns.
        Dir::Right => {
            let cells = (0..w)
                .flat_map(|y| (0..h).map(move |x| (x, y)))
                .map(|(x, y)| at(w - 1 - y, x))
                .collect();
            Kernel {
                w: h,
                h: w,
                cells,
                tip: (k.tip.1, w - 1 - k.tip.0),
                ..k.clone()
            }
        }
        Dir::Left => {
            let cells = (0..w)
                .flat_map(|y| (0..h).map(move |x| (x, y)))
                .map(|(x, y)| at(y, h - 1 - x))
                .collect();
            Kernel {
                w: h,
                h: w,
                cells,
                tip: (h - 1 - k.tip.1, k.tip.0),
                ..k.clone()
            }
        }
    }
}

/// A kernel's cells that matter, as offsets from its tip with their category (0 head ink,
/// 1 shaft ink, 2 white), head ink first (it rules out most placements soonest), and how
/// many cells each category has.
struct Cells {
    cells: Vec<(i64, i64, usize)>,
    totals: [usize; 3],
}

impl Cells {
    fn of(k: &Kernel) -> Cells {
        let mut cells = Vec::new();
        let mut totals = [0usize; 3];
        for ky in 0..k.h {
            for kx in 0..k.w {
                let slot = match k.cells[ky * k.w + kx] {
                    2 => 0,
                    1 => 1,
                    -1 => 2,
                    _ => continue,
                };
                totals[slot] += 1;
                cells.push((kx as i64 - k.tip.0 as i64, ky as i64 - k.tip.1 as i64, slot));
            }
        }
        cells.sort_by_key(|c| match c.2 {
            0 => 0,
            2 => 1,
            _ => 2,
        });
        Cells { cells, totals }
    }

    /// `agreement`, when it is at least `floor`; `None` as soon as one category has more
    /// cells disagreeing than that allows.
    fn agreement_at_least(&self, page: impl Fn(i64, i64) -> bool, floor: f32) -> Option<f32> {
        let allowed: Vec<f32> = self
            .totals
            .iter()
            .map(|&n| n as f32 * (1.0 - floor))
            .collect();
        let mut misses = [0usize; 3];
        for &(dx, dy, slot) in &self.cells {
            if page(dx, dy) != (slot < 2) {
                misses[slot] += 1;
                if misses[slot] as f32 > allowed[slot] + 1e-4 {
                    return None;
                }
            }
        }
        Some(
            (0..3)
                .filter(|&i| self.totals[i] > 0)
                .map(|i| (self.totals[i] - misses[i]) as f32 / self.totals[i] as f32)
                .fold(1.0, f32::min),
        )
    }
}

/// The lowest of the shares of kernel `k`'s head ink, shaft ink and white cells that agree
/// with the page; `page(dx, dy)` is the page's ink at that offset from the tip.
fn agreement(k: &Kernel, page: impl Fn(i64, i64) -> bool) -> f32 {
    // (agree, total) for head ink, shaft ink, white.
    let mut tally = [(0usize, 0usize); 3];
    for ky in 0..k.h {
        for kx in 0..k.w {
            let c = k.cells[ky * k.w + kx];
            let slot = match c {
                2 => 0,
                1 => 1,
                -1 => 2,
                _ => continue,
            };
            tally[slot].1 += 1;
            if page(kx as i64 - k.tip.0 as i64, ky as i64 - k.tip.1 as i64) == (c > 0) {
                tally[slot].0 += 1;
            }
        }
    }
    tally
        .iter()
        .filter(|(_, n)| *n > 0)
        .map(|(a, n)| *a as f32 / *n as f32)
        .fold(1.0, f32::min)
}

/// Where to look for a head: the line's end, the direction the head would point (toward the
/// box), the line's width, how far ahead and to either side the tip may be.
#[derive(Debug, Clone, Copy)]
pub struct Probe {
    pub end: (u32, u32),
    pub dir: Dir,
    pub line: usize,
    pub reach: i64,
    pub across: i64,
}

/// A head found: its score and style, where its tip is, the direction it points and the
/// kernel that matched (pointing down).
#[derive(Debug, Clone)]
pub struct Match {
    pub score: f32,
    pub style: Style,
    pub tip: (i64, i64),
    pub dir: Dir,
    kernel: Kernel,
}

/// The best head for `probe`: its tip searched from 4 px behind the line's end to `reach`
/// px ahead of it and `across` px to either side. `None` if no kernel scores at least
/// `ACCEPT`.
pub fn find(ink: &[bool], w: usize, h: usize, probe: Probe) -> Option<Match> {
    let mut best: Option<(f32, usize, (i64, i64))> = None;
    let turned = kernels(probe.line, probe.dir);
    for (i, k) in turned.iter().enumerate() {
        let cells = Cells::of(k);
        for tip in tips(probe) {
            // Only a placement that can still win is scored to the end: at least ACCEPT,
            // and better than the best so far (most placements are given up after a few
            // cells; the result is the same as scoring them all).
            let floor = best.map_or(ACCEPT, |(b, _, _)| b.max(ACCEPT));
            let page = |dx: i64, dy: i64| inked(ink, w, h, (tip.0 + dx, tip.1 + dy));
            let Some(s) = cells.agreement_at_least(page, floor) else {
                continue;
            };
            if best.is_none_or(|(b, _, _)| s > b) {
                best = Some((s, i, tip));
            }
        }
    }
    let (score, i, tip) = best.filter(|(s, _, _)| *s >= ACCEPT)?;
    let kernel = kernels(probe.line, Dir::Down).swap_remove(i);
    Some(Match {
        score,
        style: kernel.style,
        tip,
        dir: probe.dir,
        kernel,
    })
}

/// The tip positions to try for `probe`.
fn tips(probe: Probe) -> impl Iterator<Item = (i64, i64)> {
    let (ux, uy) = unit(probe.dir);
    let (nx, ny) = (-uy, ux);
    let (ex, ey) = (probe.end.0 as i64, probe.end.1 as i64);
    (-4..=probe.reach).flat_map(move |t| {
        (-probe.across..=probe.across).map(move |o| (ex + ux * t + nx * o, ey + uy * t + ny * o))
    })
}

fn unit(dir: Dir) -> (i64, i64) {
    match dir {
        Dir::Down => (0, 1),
        Dir::Up => (0, -1),
        Dir::Right => (1, 0),
        Dir::Left => (-1, 0),
    }
}

/// The page pixel for cell offset (`dx` across, `dy` along) from the tip of a kernel made
/// pointing down, turned to point `dir`.
fn turn(dir: Dir, tip: (i64, i64), dx: i64, dy: i64) -> (i64, i64) {
    let (ox, oy) = match dir {
        Dir::Down => (dx, dy),
        Dir::Up => (-dx, -dy),
        Dir::Right => (dy, dx),
        Dir::Left => (-dy, -dx),
    };
    (tip.0 + ox, tip.1 + oy)
}

fn inked(ink: &[bool], w: usize, h: usize, (x, y): (i64, i64)) -> bool {
    x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h && ink[y as usize * w + x as usize]
}

/// A head matched at least this well is a sample of the sheet's own head.
pub const LEARN: f32 = 0.9;
/// Samples needed to learn a sheet's head.
const MIN_SAMPLES: usize = 2;
/// Cells added on each side of the matched kernel, and behind it, for the learned one: a
/// head matched loosely may be bigger than its kernel.
const PAD: usize = 3;
/// A learned cell is ink where at least this share of the samples has ink, white where at
/// most `1 - INK_SHARE` has.
const INK_SHARE: f32 = 0.8;
/// Share of a learned kernel's head ink, shaft ink and white cells that must each agree.
pub const ACCEPT_LEARNED: f32 = 0.9;

/// The sheet's own head (owner: a chart uses one head style throughout), learned from the
/// heads the generic kernels matched well: their ink, turned to point down, cell by cell.
/// Cells beyond the tip don't matter (the box's outline, or a gap before it). `None` with
/// fewer than two good samples, or when they don't agree on a head.
pub fn learn(ink: &[bool], w: usize, h: usize, found: &[Match]) -> Option<Kernel> {
    let sure: Vec<&Match> = found.iter().filter(|m| m.score >= LEARN).collect();
    // The most common kernel size among them: one style, one size on a sheet.
    let size = |m: &Match| (m.kernel.w, m.kernel.h);
    let base = sure
        .iter()
        .max_by_key(|m| sure.iter().filter(|n| size(n) == size(m)).count())?;
    let samples: Vec<&&Match> = sure.iter().filter(|m| size(m) == size(base)).collect();
    if samples.len() < MIN_SAMPLES {
        return None;
    }
    let k = &base.kernel;
    let (kw, kh) = (k.w + 2 * PAD, k.tip.1 + PAD + 1);
    let tip = (k.tip.0 + PAD, k.tip.1 + PAD);
    let mut cells = vec![0i8; kw * kh];
    for ky in 0..kh {
        for kx in 0..kw {
            let (dx, dy) = (kx as i64 - tip.0 as i64, ky as i64 - tip.1 as i64);
            let share = samples
                .iter()
                .filter(|m| inked(ink, w, h, turn(m.dir, m.tip, dx, dy)))
                .count() as f32
                / samples.len() as f32;
            // The generic kernel's shaft cell, if this is one.
            let shaft = kx >= PAD
                && ky >= PAD
                && kx - PAD < k.w
                && k.cells[(ky - PAD) * k.w + kx - PAD] == 1;
            cells[ky * kw + kx] = if share >= INK_SHARE {
                if shaft { 1 } else { 2 }
            } else if share <= 1.0 - INK_SHARE {
                -1
            } else {
                0
            };
        }
    }
    // A head: more ink than the shaft, and white beside it.
    let count = |v: i8| cells.iter().filter(|&&c| c == v).count();
    if count(2) < 6 || count(-1) < 6 {
        return None;
    }
    Some(Kernel {
        w: kw,
        h: kh,
        cells,
        tip,
        style: k.style,
    })
}

/// The learned head `k` (pointing down) for `probe`: its best score (a head if at least
/// `ACCEPT_LEARNED`).
pub fn score_learned(ink: &[bool], w: usize, h: usize, probe: Probe, k: &Kernel) -> f32 {
    tips(probe)
        .map(|tip| agreement(k, |dx, dy| inked(ink, w, h, turn(probe.dir, tip, dx, dy))))
        .fold(0.0, f32::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probe(end: (u32, u32), dir: Dir) -> Probe {
        Probe {
            end,
            dir,
            line: 3,
            reach: 20,
            across: 3,
        }
    }

    /// A canvas with a vertical line from `top` down to y = 60 at x = 40, `line` px wide.
    fn shaft(line: usize, top: usize) -> (Vec<bool>, usize, usize) {
        let (w, h) = (80, 90);
        let mut ink = vec![false; w * h];
        for y in top..60 {
            for x in 40 - line / 2..40 - line / 2 + line {
                ink[y * w + x] = true;
            }
        }
        (ink, w, h)
    }

    /// Draws kernel `k`'s ink cells with its tip at (`tx`, `ty`).
    fn stamp(ink: &mut [bool], w: usize, k: &Kernel, tx: usize, ty: usize) {
        for ky in 0..k.h {
            for kx in 0..k.w {
                if k.cells[ky * k.w + kx] > 0 {
                    let (x, y) = (tx + kx - k.tip.0, ty + ky - k.tip.1);
                    ink[y * w + x] = true;
                }
            }
        }
    }

    #[test]
    fn every_style_is_found_at_the_end_of_its_line() {
        for (i, style) in [
            Style::Equilateral,
            Style::Narrow,
            Style::Concave,
            Style::Open,
        ]
        .into_iter()
        .enumerate()
        {
            let (mut ink, w, h) = shaft(3, 10);
            let k = &kernels(3, Dir::Down)[i * 10 + 2];
            assert_eq!(k.style, style);
            stamp(&mut ink, w, k, 40, 70);
            let found = find(&ink, w, h, probe((40, 58), Dir::Down));
            assert!(found.is_some(), "{style:?} not found");
        }
    }

    #[test]
    fn a_plain_line_end_has_no_head() {
        let (ink, w, h) = shaft(3, 10);
        assert!(find(&ink, w, h, probe((40, 58), Dir::Down)).is_none());
    }

    #[test]
    fn a_head_pointing_the_other_way_is_not_taken() {
        let (mut ink, w, h) = shaft(3, 10);
        let k = &kernels(3, Dir::Down)[1];
        stamp(&mut ink, w, k, 40, 70);
        assert!(find(&ink, w, h, probe((40, 58), Dir::Up)).is_none());
    }

    #[test]
    fn a_corner_without_a_shaft_is_no_head() {
        // A diamond's bottom corner: two strokes meeting at a point, white inside, no shaft.
        let (w, h) = (80, 90);
        let mut ink = vec![false; w * h];
        for d in 0..25usize {
            for t in 0..3 {
                ink[(40 + d) * w + 15 + d + t] = true;
                ink[(40 + d) * w + 65 - d - t] = true;
            }
        }
        assert!(find(&ink, w, h, probe((40, 66), Dir::Down)).is_none());
    }

    #[test]
    fn the_sheets_own_head_is_learned_and_found_again() {
        // Four lines down to y = 60, at x = 30, 80, 130, 180; heads on all but x = 130.
        let (w, h) = (210, 90);
        let mut ink = vec![false; w * h];
        let k = &kernels(3, Dir::Down)[2];
        for x0 in [30usize, 80, 130, 180] {
            for y in 10..60 {
                for x in x0 - 1..x0 + 2 {
                    ink[y * w + x] = true;
                }
            }
            if x0 != 130 {
                stamp(&mut ink, w, k, x0, 70);
            }
        }
        let found: Vec<Match> = [30u32, 80]
            .iter()
            .filter_map(|&x| find(&ink, w, h, probe((x, 58), Dir::Down)))
            .collect();
        let learned = learn(&ink, w, h, &found).expect("a head learned from two samples");
        let reach = |x: u32| Probe {
            reach: 40,
            ..probe((x, 58), Dir::Down)
        };
        assert!(score_learned(&ink, w, h, reach(180), &learned) >= ACCEPT_LEARNED);
        assert!(score_learned(&ink, w, h, reach(130), &learned) < ACCEPT_LEARNED);
        // Nor one sample alone.
        assert!(learn(&ink, w, h, &found[..1]).is_none());
    }

    #[test]
    fn scoring_with_a_floor_gives_the_full_score_or_nothing_below_it() {
        // Every placement of every kernel over a drawn head and its surroundings: where the
        // full score reaches the floor, the early-stopping score is the same; below it, none.
        let (mut ink, w, h) = shaft(3, 10);
        stamp(&mut ink, w, &kernels(3, Dir::Down)[12], 40, 70);
        for k in kernels(3, Dir::Down).iter().step_by(3) {
            let cells = Cells::of(k);
            for ty in 50..80i64 {
                for tx in 34..46i64 {
                    let page = |dx: i64, dy: i64| inked(&ink, w, h, (tx + dx, ty + dy));
                    let full = agreement(k, page);
                    for floor in [0.5, ACCEPT, 0.95] {
                        let fast = cells.agreement_at_least(page, floor);
                        if full >= floor {
                            assert_eq!(fast, Some(full));
                        } else {
                            assert!(fast.is_none_or(|f| f == full));
                        }
                    }
                }
            }
        }
    }
}
