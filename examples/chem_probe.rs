//! Trial tool for finding chemical structures on scanned pages (PLAN item 12, spike): the
//! owner's idea of a Hough transform. Structures are drawn with uniform bonds at 120°
//! (regular hexagons, zigzag chains), so their lines run in three directions 60° apart:
//! 30°/90°/150° or 0°/60°/120° from horizontal. Text, tables and block diagrams run at 0°
//! and 90°. For each page: OCR'd words blanked (text-sized boxes only: Tesseract reads bonds
//! as garbage words too), the ink at 150 dpi put through a Hough transform; the weight of
//! long lines in each oblique direction pair; segments in those directions grouped where
//! their ends meet; each group's box a structure candidate. Writes OUT_DIR/pPPP.png with
//! the candidates boxed for pages that have any.
//!
//! Usage: cargo run --release --example chem_probe -- FILE.pdf OUT_DIR [FIRST_PAGE LAST_PAGE]

use image::{GrayImage, Luma};
use okra::pipeline::ocr::{OcrEngine, tesseract::Tesseract};
use okra::pipeline::{DPI, imaging::raster};
use std::path::PathBuf;

/// Working resolution: half of `DPI`.
const SCALE: u32 = 2;
/// Ink below this grey value.
const INK: u8 = 128;
/// Shortest bond counted, pixels at 150 dpi (about 0.1 inch).
const MIN_LEN: usize = 14;
/// Largest gap inside a segment, pixels.
const GAP: usize = 2;
/// Directions within this many degrees of a hexagonal direction count for it.
const TOL: i32 = 5;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (input, out) = match &args[..] {
        [i, o, ..] => (i, o),
        _ => anyhow::bail!("usage: chem_probe FILE.pdf OUT_DIR [FIRST_PAGE LAST_PAGE]"),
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
        let t0 = std::time::Instant::now();
        let img = raster::render_gray(&page, DPI)?;
        let text = tess.recognize(&img, DPI)?;
        let ocr = t0.elapsed();
        let t1 = std::time::Instant::now();
        let (blanked, all_ink) = blank_text(&img, &text);
        let comps = components(&all_ink);
        // Two passes: the strict thin-stroke limit loses double bonds, the lenient one keeps
        // ink that joins other strokes; each finds rings the other misses (25 ms a pass).
        let mut found: Vec<Cand> = Vec::new();
        let mut weight = Vec::new();
        for limit in [24, 32] {
            let ink = thin_only(&blanked, limit);
            let (segs, w) = segments(&ink);
            if weight.is_empty() {
                weight = w;
            }
            for g in merge(group(&segs)) {
                // The hexagonal-direction filter (CHEM_HEXFILTER) misses rings of five; the
                // ring test alone decides otherwise.
                if g.b[2] - g.b[0] < 20
                    || g.b[3] - g.b[1] < 20
                    || (std::env::var_os("CHEM_HEXFILTER").is_some()
                        && !(g.hex >= 4 && 10 * g.hex >= 7 * g.oblique))
                {
                    continue;
                }
                let rings = rings(&segs, &g.members);
                if rings.0 + rings.1 == 0 {
                    continue;
                }
                let grown = grow(g.b, &comps);
                if found.iter().any(|c| overlap(c.grown, grown)) {
                    continue;
                }
                found.push(Cand {
                    rings,
                    hex: g.hex,
                    oblique: g.oblique,
                    segs: g.segs,
                    b: g.b,
                    grown,
                });
            }
        }
        let probe = t1.elapsed();
        // Weight near each hexagonal pair against the other oblique directions.
        let near = |d: i32, tol: i32| {
            (-tol..=tol)
                .map(|k| weight[(d + k).rem_euclid(180) as usize])
                .sum::<u64>()
        };
        let hex = (near(30, 2) + near(150, 2)).max(near(60, 2) + near(120, 2));
        let other: u64 = (0..180i32)
            .filter(|&d| {
                let off = |c: i32| ((d - c + 90).rem_euclid(180) - 90).abs();
                off(0) > 8 && off(90) > 8 && [30, 60, 120, 150].iter().all(|&c| off(c) > 3)
            })
            .map(|d| weight[d as usize])
            .sum();
        println!(
            "p{p:03} hex {:>6} other {:>6} ratio {:>5.1}  candidates {:>2} {}  ({} ms; OCR {} ms)",
            hex / 1000,
            other / 1000,
            hex as f64 / (other as f64 + 1000.0),
            found.len(),
            found
                .iter()
                .map(|g| format!(
                    "[rings {}+{} {}/{}/{} segs {}x{} at {},{}]",
                    g.rings.0,
                    g.rings.1,
                    g.hex,
                    g.oblique,
                    g.segs,
                    g.b[2] - g.b[0],
                    g.b[3] - g.b[1],
                    g.b[0],
                    g.b[1]
                ))
                .collect::<Vec<_>>()
                .join(" "),
            probe.as_millis(),
            ocr.as_millis()
        );
        if !found.is_empty() {
            let mut shown =
                image::RgbImage::from_fn(all_ink[0].len() as u32, all_ink.len() as u32, |x, y| {
                    let v = if all_ink[y as usize][x as usize] {
                        0
                    } else {
                        255
                    };
                    image::Rgb([v, v, v])
                });
            for c in &found {
                draw_box(&mut shown, c.grown);
            }
            shown.save(PathBuf::from(out).join(format!("p{p:03}.png")))?;
        }
    }
    Ok(())
}

/// The page at 150 dpi as ink (true) or paper, with text-sized OCR'd words blanked, and
/// without blanking.
type Ink = Vec<Vec<bool>>;
fn blank_text(img: &GrayImage, text: &okra::pipeline::ocr::PageText) -> (Ink, Ink) {
    let all = downscale(img);
    let words: Vec<_> = text
        .paragraphs
        .iter()
        .flat_map(|p| &p.lines)
        .flat_map(|l| &l.words)
        .collect();
    let mut heights: Vec<f32> = words.iter().map(|w| w.y1 - w.y0).collect();
    heights.sort_by(f32::total_cmp);
    let median = heights.get(heights.len() / 2).copied().unwrap_or(40.0);
    let mut img = img.clone();
    for w in &words {
        let alnum = w.text.chars().any(char::is_alphanumeric);
        if !alnum || w.y1 - w.y0 > 1.6 * median {
            continue;
        }
        for y in w.y0.max(0.0) as u32..(w.y1 as u32).min(img.height()) {
            for x in w.x0.max(0.0) as u32..(w.x1 as u32).min(img.width()) {
                img.put_pixel(x, y, Luma([255]));
            }
        }
    }
    (downscale(&img), all)
}

/// `SCALE` × `SCALE` cells: ink if any pixel is.
fn downscale(img: &GrayImage) -> Ink {
    let (w, h) = (img.width() / SCALE, img.height() / SCALE);
    (0..h)
        .map(|y| {
            (0..w)
                .map(|x| {
                    (0..SCALE).any(|dy| {
                        (0..SCALE)
                            .any(|dx| img.get_pixel(x * SCALE + dx, y * SCALE + dy).0[0] < INK)
                    })
                })
                .collect()
        })
        .collect()
}

/// Ink pixels in thin strokes only: those with at most `limit` of their 7 × 7
/// neighbourhood inked (filled shapes, photographs and barcodes produce lines at every
/// angle; a double bond's two strokes fill about 28 of the 49).
fn thin_only(ink: &[Vec<bool>], limit: u32) -> Vec<Vec<bool>> {
    let h = ink.len();
    let w = ink.first().map_or(0, Vec::len);
    let mut sum = vec![vec![0u32; w + 1]; h + 1];
    for y in 0..h {
        for x in 0..w {
            sum[y + 1][x + 1] = sum[y][x + 1] + sum[y + 1][x] - sum[y][x] + u32::from(ink[y][x]);
        }
    }
    (0..h)
        .map(|y| {
            (0..w)
                .map(|x| {
                    if !ink[y][x] {
                        return false;
                    }
                    let (x0, y0, x1, y1) = (
                        x.saturating_sub(3),
                        y.saturating_sub(3),
                        (x + 4).min(w),
                        (y + 4).min(h),
                    );
                    let n = sum[y1][x1] + sum[y0][x0] - sum[y0][x1] - sum[y1][x0];
                    n <= limit
                })
                .collect()
        })
        .collect()
}

#[derive(Debug, Clone, Copy)]
struct Seg {
    oblique: bool,
    /// In a hexagonal direction (else another oblique one).
    hex: bool,
    a: (f32, f32),
    b: (f32, f32),
}

/// Segments of at least `MIN_LEN` along the Hough transform's strong lines in the
/// hexagonal directions, and each direction's weight (summed squared lengths of all
/// segments at that direction, degrees from horizontal, 0–179).
fn segments(ink: &[Vec<bool>]) -> (Vec<Seg>, Vec<u64>) {
    let h = ink.len();
    let w = ink.first().map_or(0, Vec::len);
    let diag = ((w * w + h * h) as f32).sqrt() as i32 + 1;
    let pts: Vec<(i32, i32)> = (0..h)
        .flat_map(|y| {
            (0..w)
                .filter(move |&x| ink[y][x])
                .map(move |x| (x as i32, y as i32))
        })
        .collect();
    let trig: Vec<(f32, f32)> = (0..180)
        .map(|t| (t as f32).to_radians())
        .map(|a| (a.cos(), a.sin()))
        .collect();
    // Accumulator over the normal angle t (0–179) and rho.
    let rows = (2 * diag) as usize;
    let mut acc = vec![0u32; 180 * rows];
    for &(x, y) in &pts {
        for (t, (c, s)) in trig.iter().enumerate() {
            let rho = (x as f32 * c + y as f32 * s).round() as i32 + diag;
            acc[t * rows + rho as usize] += 1;
        }
    }
    let mut weight = vec![0u64; 180];
    let mut segs = Vec::new();
    for t in 0..180usize {
        // A line's direction is its normal's plus 90°; image y runs down, so a direction d
        // here is -d on the page: fold to the page's angle.
        let dir = (270 - t as i32).rem_euclid(180) as usize;
        let off = |d: i32| ((dir as i32 - d + 90).rem_euclid(180) - 90).abs();
        let hex = [30, 90, 150, 0, 60, 120].iter().any(|&d| off(d) <= TOL);
        // Another oblique direction: well away from the axes and the hexagonal ones.
        let other = [0, 90, 30, 60, 120, 150].iter().all(|&d| off(d) > 8);
        let (c, s) = trig[t];
        for r in 0..rows {
            let v = acc[t * rows + r];
            if (v as usize) < MIN_LEN {
                continue;
            }
            // Peaks only: a thick line also fills the cells a few degrees and pixels off its
            // own; keep a cell only if no neighbour within 6° and 3 pixels is higher (ties:
            // the first).
            let peak = (-6i32..=6).all(|dt| {
                (-3i32..=3).all(|dr| {
                    let (tt, rr) = (t as i32 + dt, r as i32 + dr);
                    if (dt, dr) == (0, 0) || rr < 0 || rr >= rows as i32 {
                        return true;
                    }
                    // The angle wraps around: 180° is 0° with rho negated.
                    let (tt, rr) = if tt < 0 {
                        (tt + 180, rows as i32 - 1 - rr)
                    } else if tt >= 180 {
                        (tt - 180, rows as i32 - 1 - rr)
                    } else {
                        (tt, rr)
                    };
                    if rr < 0 || rr >= rows as i32 {
                        return true;
                    }
                    let u = acc[tt as usize * rows + rr as usize];
                    u < v || (u == v && (dt, dr) > (0, 0))
                })
            });
            if !peak {
                continue;
            }
            let rho = r as f32 - diag as f32;
            // Walk the line, collect runs of ink.
            let (x0, y0) = (rho * c, rho * s);
            let (dx, dy) = (-s, c);
            let mut run: Option<(f32, f32)> = None;
            let mut gap = 0;
            let mut k = -(diag as f32);
            while k <= diag as f32 {
                let (x, y) = (x0 + k * dx, y0 + k * dy);
                let on = x >= 0.0
                    && y >= 0.0
                    && (x as usize) < w
                    && (y as usize) < h
                    && ink[y as usize][x as usize];
                match (on, run) {
                    (true, None) => {
                        run = Some((k, k));
                        gap = 0;
                    }
                    (true, Some((a, _))) => {
                        run = Some((a, k));
                        gap = 0;
                    }
                    (false, Some((a, b))) => {
                        gap += 1;
                        if gap > GAP {
                            let len = (b - a) as usize;
                            if len >= MIN_LEN {
                                weight[dir] += (len * len) as u64;
                                let axis = dir <= 1 || dir >= 179 || (89..=91).contains(&dir);
                                // Every direction: a pentagon's sides run at 36° and 144°,
                                // between the hexagonal and the other directions.
                                segs.push(Seg {
                                    oblique: !axis && (hex || other),
                                    hex: hex && !axis,
                                    a: (x0 + a * dx, y0 + a * dy),
                                    b: (x0 + b * dx, y0 + b * dy),
                                });
                            }
                            run = None;
                        }
                    }
                    (false, None) => {}
                }
                k += 1.0;
            }
        }
    }
    (segs, weight)
}

struct Cand {
    rings: (usize, usize),
    hex: usize,
    oblique: usize,
    segs: usize,
    b: [u32; 4],
    grown: [u32; 4],
}

/// Boxes sharing over half of the smaller one.
fn overlap(a: [u32; 4], b: [u32; 4]) -> bool {
    let iw = a[2].min(b[2]).saturating_sub(a[0].max(b[0]));
    let ih = a[3].min(b[3]).saturating_sub(a[1].max(b[1]));
    let area = |c: [u32; 4]| (c[2] - c[0]) * (c[3] - c[1]);
    2 * iw * ih > area(a).min(area(b))
}

struct Group {
    segs: usize,
    /// The segments' indices.
    members: Vec<usize>,
    /// Distinct oblique segments (a thick line is found on several neighbouring lines).
    oblique: usize,
    /// Of those, in a hexagonal direction.
    hex: usize,
    b: [u32; 4],
}

/// Groups whose boxes lie within a letter's width of each other merged (bonds broken by an
/// atom label, `N`, `O`), until none are.
fn merge(mut v: Vec<Group>) -> Vec<Group> {
    const NEAR: u32 = 12;
    loop {
        let mut merged = false;
        'outer: for i in 0..v.len() {
            for j in i + 1..v.len() {
                let (a, b) = (v[i].b, v[j].b);
                if a[0] <= b[2] + NEAR
                    && b[0] <= a[2] + NEAR
                    && a[1] <= b[3] + NEAR
                    && b[1] <= a[3] + NEAR
                {
                    let g = v.remove(j);
                    let f = &mut v[i];
                    f.segs += g.segs;
                    f.members.extend(g.members);
                    f.oblique += g.oblique;
                    f.hex += g.hex;
                    f.b = [
                        f.b[0].min(g.b[0]),
                        f.b[1].min(g.b[1]),
                        f.b[2].max(g.b[2]),
                        f.b[3].max(g.b[3]),
                    ];
                    merged = true;
                    break 'outer;
                }
            }
        }
        if !merged {
            return v;
        }
    }
}

/// Segments whose ends lie within a few pixels of another's, grouped (union-find).
fn group(segs: &[Seg]) -> Vec<Group> {
    let n = segs.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(p: &mut [usize], i: usize) -> usize {
        let mut i = i;
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    let near = |p: (f32, f32), q: (f32, f32)| (p.0 - q.0).abs() <= 5.0 && (p.1 - q.1).abs() <= 5.0;
    for i in 0..n {
        for j in i + 1..n {
            let (a, b) = (segs[i], segs[j]);
            if near(a.a, b.a) || near(a.a, b.b) || near(a.b, b.a) || near(a.b, b.b) {
                let (ri, rj) = (find(&mut parent, i), find(&mut parent, j));
                parent[ri] = rj;
            }
        }
    }
    let mut groups: std::collections::HashMap<usize, Group> = Default::default();
    for (i, s) in segs.iter().enumerate() {
        let r = find(&mut parent, i);
        let g = groups.entry(r).or_insert(Group {
            segs: 0,
            members: Vec::new(),
            oblique: 0,
            hex: 0,
            b: [u32::MAX, u32::MAX, 0, 0],
        });
        g.segs += 1;
        g.members.push(i);
        for (x, y) in [s.a, s.b] {
            let (x, y) = (x.max(0.0) as u32, y.max(0.0) as u32);
            g.b = [g.b[0].min(x), g.b[1].min(y), g.b[2].max(x), g.b[3].max(y)];
        }
    }
    // Distinct oblique segments per group: midpoints on a 6-pixel grid.
    let mut seen: std::collections::HashSet<(usize, i32, i32)> = Default::default();
    for (i, s) in segs.iter().enumerate().filter(|(_, s)| s.oblique) {
        let r = find(&mut parent, i);
        let m = (
            ((s.a.0 + s.b.0) / 12.0) as i32,
            ((s.a.1 + s.b.1) / 12.0) as i32,
        );
        if seen.insert((r, m.0, m.1))
            && let Some(g) = groups.get_mut(&r)
        {
            g.oblique += 1;
            g.hex += usize::from(s.hex);
        }
    }
    let mut v: Vec<Group> = groups.into_values().collect();
    v.sort_by_key(|g| std::cmp::Reverse(g.segs));
    v
}

/// Rings of the group's bonds: (six-membered, five-membered). Segment ends within a few
/// pixels are one atom; a thick bond's parallel segments collapse to one edge. A cycle of five
/// or six edges is a ring when its sides are of about one length and its corners turn the
/// same way at about a regular polygon's angle (120°, 108°): a grid's 2 × 1 rectangle (angles
/// of 90° and 180°) is not one. One edge may be virtual: two loose bond ends within an atom
/// label's width (the label `N`, `O` was blanked with the text).
fn rings(segs: &[Seg], members: &[usize]) -> (usize, usize) {
    const JOIN: f32 = 6.0;
    const CORNER: f32 = 12.0;
    const LABEL: f32 = 20.0;
    // Atoms: union-find over the members' end points.
    let ends: Vec<(f32, f32)> = members
        .iter()
        .flat_map(|&i| [segs[i].a, segs[i].b])
        .collect();
    let n = ends.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(p: &mut [usize], i: usize) -> usize {
        let mut i = i;
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    let d = |p: (f32, f32), q: (f32, f32)| ((p.0 - q.0).powi(2) + (p.1 - q.1).powi(2)).sqrt();
    for i in 0..n {
        for j in i + 1..n {
            if d(ends[i], ends[j]) <= JOIN {
                let (a, b) = (find(&mut parent, i), find(&mut parent, j));
                parent[a] = b;
            }
        }
    }
    // A corner whose ink the thin-stroke filter thinned (a double bond's inner line crowds
    // it): two bonds meet where their lines cross, near an end of each.
    let mut corner: Vec<Option<(f32, f32)>> = vec![None; n];
    for (ki, &i) in members.iter().enumerate() {
        for (kj, &j) in members.iter().enumerate().skip(ki + 1) {
            let (s, t) = (segs[i], segs[j]);
            let (u, v) = (
                (s.b.0 - s.a.0, s.b.1 - s.a.1),
                (t.b.0 - t.a.0, t.b.1 - t.a.1),
            );
            let cross = u.0 * v.1 - u.1 * v.0;
            let (lu, lv) = (
                (u.0 * u.0 + u.1 * u.1).sqrt(),
                (v.0 * v.0 + v.1 * v.1).sqrt(),
            );
            // Lines at least 30° apart.
            if cross.abs() < 0.5 * lu * lv {
                continue;
            }
            let w = (t.a.0 - s.a.0, t.a.1 - s.a.1);
            let k = (w.0 * v.1 - w.1 * v.0) / cross;
            let x = (s.a.0 + k * u.0, s.a.1 + k * u.1);
            let ei = if d(x, s.a) <= d(x, s.b) {
                2 * ki
            } else {
                2 * ki + 1
            };
            let ej = if d(x, t.a) <= d(x, t.b) {
                2 * kj
            } else {
                2 * kj + 1
            };
            if d(x, ends[ei]) <= CORNER && d(x, ends[ej]) <= CORNER {
                let (a, b) = (find(&mut parent, ei), find(&mut parent, ej));
                parent[a] = b;
                corner[ei] = Some(x);
                corner[ej] = Some(x);
            }
        }
    }
    let mut id: std::collections::HashMap<usize, usize> = Default::default();
    let mut pos: Vec<((f32, f32), usize)> = Vec::new();
    for i in 0..n {
        let r = find(&mut parent, i);
        let k = *id.entry(r).or_insert_with(|| {
            pos.push(((0.0, 0.0), 0));
            pos.len() - 1
        });
        let e = corner[i].unwrap_or(ends[i]);
        pos[k].0.0 += e.0;
        pos[k].0.1 += e.1;
        pos[k].1 += 1;
    }
    let at: Vec<(f32, f32)> = pos
        .iter()
        .map(|&((x, y), c)| (x / c as f32, y / c as f32))
        .collect();
    let m = at.len();
    let mut adj: Vec<Vec<(usize, bool)>> = vec![Vec::new(); m];
    let add = |a: usize, b: usize, virt: bool, adj: &mut Vec<Vec<(usize, bool)>>| {
        if a != b && !adj[a].iter().any(|&(c, _)| c == b) {
            adj[a].push((b, virt));
            adj[b].push((a, virt));
        }
    };
    for k in 0..members.len() {
        let (a, b) = (
            id[&find(&mut parent, 2 * k)],
            id[&find(&mut parent, 2 * k + 1)],
        );
        add(a, b, false, &mut adj);
    }
    let loose: Vec<usize> = (0..m).filter(|&a| adj[a].len() == 1).collect();
    for (i, &a) in loose.iter().enumerate() {
        for &b in &loose[i + 1..] {
            if d(at[a], at[b]) <= LABEL {
                add(a, b, true, &mut adj);
            }
        }
    }
    // Simple cycles of 5 and 6 atoms, each found once (from its smallest atom, one direction).
    let mut found: std::collections::HashSet<Vec<usize>> = Default::default();
    let (mut six, mut five) = (0, 0);
    let mut path = Vec::new();
    fn walk(
        adj: &[Vec<(usize, bool)>],
        path: &mut Vec<usize>,
        virt: usize,
        out: &mut Vec<Vec<usize>>,
    ) {
        let (start, last) = (path[0], *path.last().unwrap());
        for &(next, v) in &adj[last] {
            let virt = virt + usize::from(v);
            if virt > 1 {
                continue;
            }
            if next == start && path.len() >= 5 {
                out.push(path.clone());
            } else if next > start && !path.contains(&next) && path.len() < 8 {
                path.push(next);
                walk(adj, path, virt, out);
                path.pop();
            }
        }
    }
    let mut cycles = Vec::new();
    for s in 0..m {
        path.clear();
        path.push(s);
        walk(&adj, &mut path, 0, &mut cycles);
    }
    if let Some(dir) = std::env::var_os("CHEM_GRAPH")
        && members.len() >= 50
    {
        let (w, h) = (1300u32, 1700u32);
        let mut img = image::RgbImage::from_pixel(w, h, image::Rgb([255, 255, 255]));
        for (a, list) in adj.iter().enumerate() {
            for &(b, v) in list {
                let (p, q) = (at[a], at[b]);
                for t in 0..=100 {
                    let t = t as f32 / 100.0;
                    let (x, y) = (p.0 + t * (q.0 - p.0), p.1 + t * (q.1 - p.1));
                    if (x as u32) < w && (y as u32) < h {
                        img.put_pixel(
                            x as u32,
                            y as u32,
                            image::Rgb(if v { [0, 160, 0] } else { [0, 0, 220] }),
                        );
                    }
                }
            }
        }
        for p in &at {
            for dx in 0..3 {
                for dy in 0..3 {
                    let (x, y) = (p.0 as u32 + dx, p.1 as u32 + dy);
                    if x < w && y < h {
                        img.put_pixel(x, y, image::Rgb([220, 0, 0]));
                    }
                }
            }
        }
        let n = std::fs::read_dir(&dir).map_or(0, |d| d.count());
        let _ = img.save(std::path::Path::new(&dir).join(format!("g{n}.png")));
    }
    if std::env::var_os("CHEM_DEBUG").is_some() {
        eprintln!(
            "  group: {} segs, {} atoms, {} edges, {} cycles",
            members.len(),
            m,
            adj.iter().map(Vec::len).sum::<usize>() / 2,
            cycles.len()
        );
    }
    for c in cycles {
        let mut key = c.clone();
        key.sort_unstable();
        let corners = straightened(&c.iter().map(|&a| at[a]).collect::<Vec<_>>());
        if found.contains(&key) || !(5..=6).contains(&corners.len()) || !ring_shaped(&corners) {
            continue;
        }
        found.insert(key);
        if corners.len() == 6 {
            six += 1;
        } else {
            five += 1;
        }
    }
    (six, five)
}

/// The polygon without its straight corners (turning under 20°): a ring side split by an
/// extra atom where a double bond's inner line ends is one side again.
fn straightened(p: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let mut p = p.to_vec();
    loop {
        let k = p.len();
        let straight = (0..k).find(|&i| {
            let (a, b, c) = (p[(i + k - 1) % k], p[i], p[(i + 1) % k]);
            let (u, v) = ((b.0 - a.0, b.1 - a.1), (c.0 - b.0, c.1 - b.1));
            let turn = (u.0 * v.1 - u.1 * v.0)
                .atan2(u.0 * v.0 + u.1 * v.1)
                .to_degrees();
            turn.abs() < 20.0
        });
        match straight {
            Some(i) if k > 3 => {
                p.remove(i);
            }
            _ => return p,
        }
    }
}

/// A polygon with sides within 0.6–1.5 times their median and every corner turning the same
/// way by about a regular polygon's exterior angle (60° for six, 72° for five; ±20°).
fn ring_shaped(p: &[(f32, f32)]) -> bool {
    let k = p.len();
    let side = |i: usize| {
        let (a, b) = (p[i], p[(i + 1) % k]);
        ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
    };
    let mut sides: Vec<f32> = (0..k).map(side).collect();
    let all = sides.clone();
    sides.sort_by(f32::total_cmp);
    let med = sides[k / 2];
    if med < 8.0 || all.iter().any(|&s| s < 0.6 * med || s > 1.5 * med) {
        return false;
    }
    let ext = 360.0 / k as f32;
    let mut sign = 0.0f32;
    (0..k).all(|i| {
        let (a, b, c) = (p[i], p[(i + 1) % k], p[(i + 2) % k]);
        let (u, v) = ((b.0 - a.0, b.1 - a.1), (c.0 - b.0, c.1 - b.1));
        let turn = (u.0 * v.1 - u.1 * v.0)
            .atan2(u.0 * v.0 + u.1 * v.1)
            .to_degrees();
        if sign == 0.0 {
            sign = turn.signum();
        }
        turn.signum() == sign && (turn.abs() - ext).abs() <= 20.0
    })
}

/// Connected ink (8-neighbour) of the page: each component's box.
fn components(ink: &[Vec<bool>]) -> Vec<[u32; 4]> {
    let h = ink.len();
    let w = ink.first().map_or(0, Vec::len);
    let mut seen = vec![vec![false; w]; h];
    let mut out = Vec::new();
    let mut stack = Vec::new();
    for y0 in 0..h {
        for x0 in 0..w {
            if !ink[y0][x0] || seen[y0][x0] {
                continue;
            }
            seen[y0][x0] = true;
            stack.push((x0, y0));
            let mut b = [x0 as u32, y0 as u32, x0 as u32, y0 as u32];
            while let Some((x, y)) = stack.pop() {
                b = [
                    b[0].min(x as u32),
                    b[1].min(y as u32),
                    b[2].max(x as u32),
                    b[3].max(y as u32),
                ];
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                        if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                            continue;
                        }
                        let (nx, ny) = (nx as usize, ny as usize);
                        if ink[ny][nx] && !seen[ny][nx] {
                            seen[ny][nx] = true;
                            stack.push((nx, ny));
                        }
                    }
                }
            }
            out.push(b);
        }
    }
    out
}

/// A candidate's box grown over the ink connected to it: components touching the box (a
/// bond to a substituent, a chain) unless much larger than it (a frame, a table's rules),
/// and atom labels and small marks within a bond's length, twice (labels on substituents).
fn grow(b: [u32; 4], comps: &[[u32; 4]]) -> [u32; 4] {
    const NEAR: u32 = 14;
    let mut b = b;
    for _ in 0..3 {
        let (w, h) = (b[2] - b[0] + 1, b[3] - b[1] + 1);
        let mut next = b;
        for c in comps {
            let (cw, ch) = (c[2] - c[0] + 1, c[3] - c[1] + 1);
            let small = cw <= 30 && ch <= 30;
            let near = if small { NEAR } else { 2 };
            let touches = c[0] <= b[2] + near
                && b[0] <= c[2] + near
                && c[1] <= b[3] + near
                && b[1] <= c[3] + near;
            if touches && (small || (cw <= 3 * w && ch <= 3 * h)) {
                next = [
                    next[0].min(c[0]),
                    next[1].min(c[1]),
                    next[2].max(c[2]),
                    next[3].max(c[3]),
                ];
            }
        }
        if next == b {
            break;
        }
        b = next;
    }
    b
}

fn draw_box(img: &mut image::RgbImage, b: [u32; 4]) {
    let red = image::Rgb([220, 0, 0]);
    let (w, h) = img.dimensions();
    let [x0, y0, x1, y1] = [
        b[0].min(w - 1),
        b[1].min(h - 1),
        b[2].min(w - 1),
        b[3].min(h - 1),
    ];
    for x in x0..=x1 {
        for y in [y0, y1] {
            img.put_pixel(x, y, red);
        }
    }
    for y in y0..=y1 {
        for x in [x0, x1] {
            img.put_pixel(x, y, red);
        }
    }
}
