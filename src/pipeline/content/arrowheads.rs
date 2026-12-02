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

/// How well kernel `k` placed with its tip at (`tx`, `ty`) agrees with the page: the lowest
/// of the shares of its head ink, shaft ink and white cells that agree.
fn score(ink: &[bool], w: usize, h: usize, k: &Kernel, tx: i64, ty: i64) -> f32 {
    let (x0, y0) = (tx - k.tip.0 as i64, ty - k.tip.1 as i64);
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
            let (x, y) = (x0 + kx as i64, y0 + ky as i64);
            let page = x >= 0
                && y >= 0
                && (x as usize) < w
                && (y as usize) < h
                && ink[y as usize * w + x as usize];
            tally[slot].1 += 1;
            if page == (c > 0) {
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

/// The best head for `probe`: its tip searched from 4 px behind the line's end to `reach`
/// px ahead of it and `across` px to either side. Returns the score and the style; `None`
/// if no kernel scores at least `ACCEPT`.
pub fn find(ink: &[bool], w: usize, h: usize, probe: Probe) -> Option<(f32, Style)> {
    let Probe {
        end,
        dir,
        line,
        reach,
        across,
    } = probe;
    let (ux, uy) = match dir {
        Dir::Down => (0, 1),
        Dir::Up => (0, -1),
        Dir::Right => (1, 0),
        Dir::Left => (-1, 0),
    };
    let (nx, ny) = (-uy, ux);
    let mut best: Option<(f32, Style)> = None;
    for k in kernels(line, dir) {
        for t in -4..=reach {
            for o in -across..=across {
                let (tx, ty) = (
                    end.0 as i64 + ux * t + nx * o,
                    end.1 as i64 + uy * t + ny * o,
                );
                let s = score(ink, w, h, &k, tx, ty);
                if best.is_none_or(|(b, _)| s > b) {
                    best = Some((s, k.style));
                }
            }
        }
    }
    best.filter(|(s, _)| *s >= ACCEPT)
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
        assert_eq!(find(&ink, w, h, probe((40, 58), Dir::Down)), None);
    }

    #[test]
    fn a_head_pointing_the_other_way_is_not_taken() {
        let (mut ink, w, h) = shaft(3, 10);
        let k = &kernels(3, Dir::Down)[1];
        stamp(&mut ink, w, k, 40, 70);
        assert_eq!(find(&ink, w, h, probe((40, 58), Dir::Up)), None);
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
        assert_eq!(find(&ink, w, h, probe((40, 66), Dir::Down)), None);
    }
}
