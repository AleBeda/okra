//! Chemical structures on scanned pages (PLAN 12, ADR-0163): the owner's idea of a Hough
//! transform, then closed rings. The OCR'd words are blanked (text-sized ones only: Tesseract
//! reads bonds as garbage words too), thin strokes kept (filled shapes, photographs and
//! barcodes give lines at every angle), the ink at 150 dpi put through a Hough transform;
//! segments grouped where their ends meet, groups merged across an atom label's gap; a group
//! is a structure if its bonds close a ring: five or six corners, sides of about one length,
//! every corner turning one way by about the regular polygon's angle (a grid's rectangles and
//! a perspective view's parallelograms are not rings). Its box is grown over the ink connected
//! to it (substituents, chains, atom labels). Pure: page image and OCR words in, boxes out.
//! The trial tool `examples/chem_probe.rs` draws them.

use crate::pipeline::layout::digital::cjk;
use crate::pipeline::ocr::{Line, PageText, Word};
use image::{GrayImage, Luma};

/// Working resolution: the page image's divided by this (300 dpi → 150).
const SCALE: u32 = 2;
/// Ink below this grey value.
const INK: u8 = 128;
/// Shortest bond counted, pixels at 150 dpi (about 0.1 inch).
const MIN_LEN: usize = 14;
/// Largest gap inside a segment, pixels.
const GAP: usize = 2;
/// Largest share of the page a structure's box covers.
const MAX_SHARE: f32 = 0.15;
/// Directions within this many degrees of a hexagonal direction count for it.
const TOL: i32 = 5;

/// A structure found: its box in the page image's pixels, its rings (six- and
/// five-membered) and, with `--smiles`, its SMILES as read (`content::smiles`).
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq)]
pub struct Structure {
    pub bbox: [f32; 4],
    pub rings: (usize, usize),
    pub smiles: Option<String>,
}

/// The chemical structures on a scanned page, top to bottom.
pub fn find(img: &GrayImage, text: &PageText) -> Vec<Structure> {
    let (blanked, all_ink) = blank_text(img, text);
    // The box does not grow over the words of a line of prose (FR 2 418 222 A2 p. 3: the
    // sentence above a scheme, within reach of its `O`): its lowercase words only, as OCR may
    // run a structure's atom labels into the prose beside it (US 12 116 349 p. 14: `KN F
    // NSCLC, which method …`).
    let prose: Vec<[f32; 4]> = text
        .paragraphs
        .iter()
        .flat_map(|p| &p.lines)
        .filter(|l| prose(l))
        .flat_map(|l| &l.words)
        .filter(|w| w.text.chars().all(char::is_lowercase))
        .map(|w| [w.x0, w.y0, w.x1, w.y1])
        .collect();
    let s = SCALE as f32;
    let comps: Vec<_> = components(&all_ink)
        .into_iter()
        .filter(|c| {
            !prose.iter().any(|e| {
                c[0] as f32 * s >= e[0] - s
                    && c[1] as f32 * s >= e[1] - s
                    && (c[2] + 1) as f32 * s <= e[2] + s
                    && (c[3] + 1) as f32 * s <= e[3] + s
            })
        })
        .collect();
    // Two passes: the strict thin-stroke limit loses double bonds, the lenient one keeps ink
    // that joins other strokes; each finds rings the other misses.
    let mut found: Vec<([u32; 4], (usize, usize))> = Vec::new();
    for limit in [24, 32] {
        let ink = thin_only(&blanked, limit);
        let segs = segments(&ink);
        for g in merge(group(&segs)) {
            if g.b[2] - g.b[0] < 20 || g.b[3] - g.b[1] < 20 {
                continue;
            }
            let mut rings = rings(&segs, &g.members);
            if rings.0 + rings.1 == 0 {
                rings = rings_alone(&ink, g.b);
            }
            if rings.0 + rings.1 == 0 {
                continue;
            }
            let grown = grow(g.b, &comps);
            // Found again (the other pass) or part of a structure already boxed: one box.
            if let Some(c) = found.iter_mut().find(|c| overlap(c.0, grown)) {
                c.0 = [
                    c.0[0].min(grown[0]),
                    c.0[1].min(grown[1]),
                    c.0[2].max(grown[2]),
                    c.0[3].max(grown[3]),
                ];
                continue;
            }
            found.push((grown, rings));
        }
    }
    let mut out: Vec<Structure> = found
        .into_iter()
        .map(|(b, rings)| Structure {
            bbox: [
                b[0] as f32 * s,
                b[1] as f32 * s,
                (b[2] + 1) as f32 * s,
                (b[3] + 1) as f32 * s,
            ],
            rings,
            smiles: None,
        })
        .collect();
    // Boxes that overlap are one structure (a ring system and a substituent's ring, found
    // apart).
    let mut k = 0;
    while k < out.len() {
        let b = out[k].bbox;
        let other = (k + 1..out.len()).find(|&j| {
            let c = out[j].bbox;
            c[0] < b[2] && b[0] < c[2] && c[1] < b[3] && b[1] < c[3]
        });
        match other {
            Some(j) => {
                let c = out.remove(j);
                let s = &mut out[k];
                s.bbox = [
                    b[0].min(c.bbox[0]),
                    b[1].min(c.bbox[1]),
                    b[2].max(c.bbox[2]),
                    b[3].max(c.bbox[3]),
                ];
                s.rings = (s.rings.0 + c.rings.0, s.rings.1 + c.rings.1);
            }
            None => k += 1,
        }
    }
    // No structure covers a large part of the page (at most 5 % on the five samples' 130):
    // a box grown over a drawing's frame is a figure (DE 10 2023 107 060 A1's sideways block
    // diagram, a pentagon in its cross-hatching: 42 %).
    let page = img.width() as f32 * img.height() as f32;
    out.retain(|s| (s.bbox[2] - s.bbox[0]) * (s.bbox[3] - s.bbox[1]) <= MAX_SHARE * page);
    out.sort_by(|a, b| a.bbox[1].total_cmp(&b.bbox[1]));
    out
}

/// The page at 150 dpi as ink (true) or paper, with text-sized OCR'd words blanked, and
/// without blanking.
type Ink = Vec<Vec<bool>>;
fn blank_text(img: &GrayImage, text: &PageText) -> (Ink, Ink) {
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
        // A heading in CJK script is blanked however tall: the boxes of its strokes close
        // rings (`【新型說明書】`, TW M670463 U p. 4).
        let tall = w.y1 - w.y0 > 1.6 * median && !w.text.chars().any(cjk);
        if !alnum || tall {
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

/// Segments of at least `MIN_LEN` along the Hough transform's strong lines, every direction.
fn segments(ink: &[Vec<bool>]) -> Vec<Seg> {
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
    segs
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
    let members = &along_longer(segs, members);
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

/// Rings of the group found again with the box's ink alone (and a few pixels around it). The
/// page-wide transform keeps one line among near neighbours (within 6° and 3 pixels), and a
/// line that runs on through a column of text collects the stray pixels of every line of it:
/// it hid a short bond beside it (a pyrrolidine's upright side, US 12 116 349 p. 19).
fn rings_alone(ink: &[Vec<bool>], b: [u32; 4]) -> (usize, usize) {
    const PAD: u32 = 4;
    let h = ink.len() as u32;
    let w = ink.first().map_or(0, Vec::len) as u32;
    let (x0, y0) = (b[0].saturating_sub(PAD), b[1].saturating_sub(PAD));
    let (x1, y1) = ((b[2] + PAD + 1).min(w), (b[3] + PAD + 1).min(h));
    let crop: Vec<Vec<bool>> = (y0..y1)
        .map(|y| ink[y as usize][x0 as usize..x1 as usize].to_vec())
        .collect();
    let segs = segments(&crop);
    let all: Vec<usize> = (0..segs.len()).collect();
    rings(&segs, &all)
}

/// The members without the segments that lie along a longer one (both ends within 2.5 px of
/// its line and inside its extent): the Hough transform finds a bond also in pieces, and the
/// ends of the pieces, mid-bond, chained the corners at both ends of it into one atom (a small
/// pyrrolidine collapsed to three atoms, US 12 116 349 p. 19).
fn along_longer(segs: &[Seg], members: &[usize]) -> Vec<usize> {
    let len = |s: &Seg| ((s.b.0 - s.a.0).powi(2) + (s.b.1 - s.a.1).powi(2)).sqrt();
    let on = |p: (f32, f32), t: &Seg| {
        let (dx, dy) = (t.b.0 - t.a.0, t.b.1 - t.a.1);
        let l = len(t);
        let k = ((p.0 - t.a.0) * dx + (p.1 - t.a.1) * dy) / l;
        let off = ((p.0 - t.a.0) * dy - (p.1 - t.a.1) * dx).abs() / l;
        off <= 2.5 && (-2.0..=l + 2.0).contains(&k)
    };
    members
        .iter()
        .copied()
        .filter(|&i| {
            let s = &segs[i];
            !members.iter().any(|&j| {
                let t = &segs[j];
                j != i
                    && (len(t) > len(s) || (len(t) == len(s) && j < i))
                    && on(s.a, t)
                    && on(s.b, t)
            })
        })
        .collect()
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
/// "Touching" is within 4 pixels (0.7 mm): a bond stops short of an atom label taken in
/// (`O`, `NH`) by up to 3 on a deskewed page, and with 2 the rest of the molecule beyond the
/// label was left out (US 12 128 039 p. 16's malate salt read without its quinoline; four
/// molecules of WO 2005/011681 A1 found as two halves each).
fn grow(b: [u32; 4], comps: &[[u32; 4]]) -> [u32; 4] {
    const NEAR: u32 = 14;
    let mut b = b;
    for _ in 0..6 {
        let (w, h) = (b[2] - b[0] + 1, b[3] - b[1] + 1);
        let mut next = b;
        for c in comps {
            let (cw, ch) = (c[2] - c[0] + 1, c[3] - c[1] + 1);
            let small = cw <= 30 && ch <= 30;
            // A reaction arrow or a rule (long, straight across or down) leads to the next
            // structure, not to a substituent.
            if cw.min(ch) <= 8 && cw.max(ch) >= 45 {
                continue;
            }
            let near = if small { NEAR } else { 4 };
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

/// A structure's printed label (`(I)`, `(Ia)`, `(II-a)`, `(IV')`, `(12)`), without its brackets;
/// a compound's letter in a scheme (`f(1)`, `g(1)`) with them.
pub fn label(token: &str) -> Option<String> {
    let mut c = token.chars();
    if let (Some(l), Some('(')) = (c.next(), c.next())
        && l.is_ascii_lowercase()
    {
        return label(&token[1..]).map(|_| token.to_string());
    }
    let inner = token.strip_prefix('(')?.strip_suffix(')')?;
    let core = inner.trim_end_matches(['\'', '′']);
    let (head, tail) = match core.split_once('-') {
        Some((h, t)) => (h, Some(t)),
        None => (core, None),
    };
    let numeral = head.trim_end_matches(|c: char| c.is_ascii_lowercase());
    let roman = !numeral.is_empty() && numeral.chars().all(|c| "IVXL".contains(c));
    let arabic = (1..=3).contains(&numeral.len()) && numeral.chars().all(|c| c.is_ascii_digit());
    let suffix = head.len() - numeral.len() <= 1;
    let tail_ok =
        tail.is_none_or(|t| (1..=3).contains(&t.len()) && t.chars().all(char::is_alphanumeric));
    ((roman || arabic) && suffix && tail_ok).then(|| inner.to_string())
}

/// The label a sentence ending in `formula (Ia)` names (`… compound of formula (Ia).`,
/// `formulae (II):`), for the structure drawn after it.
pub fn named(text: &str) -> Option<String> {
    let t = text.trim_end().trim_end_matches(['.', ':', ',', ';']);
    let mut words = t.split_whitespace().rev();
    let last = label(words.next()?)?;
    let before = words.next()?.to_lowercase();
    matches!(before.as_str(), "formula" | "formulae" | "formulas").then_some(last)
}

/// The structure a word is a label of: under it or in its lower part (within three of the
/// word's heights of its bottom edge), the word's middle within its width. Two compounds of a
/// scheme side by side have their labels read as one line (`e(1) f(1)`).
pub fn under(structures: &[Structure], w: &Word) -> Option<usize> {
    let h = w.y1 - w.y0;
    let cx = (w.x0 + w.x1) / 2.0;
    structures.iter().position(|s| {
        let b = s.bbox;
        cx > b[0] && cx < b[2] && w.y0 >= b[3] - 3.0 * h && w.y0 <= b[3] + 3.0 * h
    })
}

/// A word that may be a scheme's compound label read without its letter (`f(1)` read `(1)`:
/// OCR dropped the letter under the drawing, US 12 128 039 p. 9), with the page region to
/// read again: a plain label under a structure (`under`); the region reaches a letter's width
/// and a half to its left (the word's box may or may not take in the letter OCR dropped).
pub fn clipped_label(structures: &[Structure], w: &Word) -> Option<[f32; 4]> {
    if !w.text.starts_with('(') || label(&w.text).is_none() {
        return None;
    }
    let h = w.y1 - w.y0;
    under(structures, w).map(|_| {
        [
            w.x0 - 1.5 * h,
            w.y0 - 0.25 * h,
            w.x1 + 0.25 * h,
            w.y1 + 0.25 * h,
        ]
    })
}

/// The letter of a label read again (`clipped_labels`): the reading starts with one lowercase
/// letter and a bracket (`f(1)`, `f()`: Tesseract reads the letter but not always the rest).
pub fn letter(reread: &str) -> Option<char> {
    let mut c = reread.trim_start().chars();
    match (c.next(), c.next()) {
        (Some(l), Some('(')) if l.is_ascii_lowercase() => Some(l),
        _ => None,
    }
}

fn extent(l: &Line) -> Option<[f32; 4]> {
    let (a, z) = (l.words.first()?, l.words.last()?);
    let y0 = l.words.iter().map(|w| w.y0).fold(f32::MAX, f32::min);
    let y1 = l.words.iter().map(|w| w.y1).fold(f32::MIN, f32::max);
    Some([a.x0, y0, z.x1, y1])
}

/// A line of prose: three or more words of three or more letters each (`selon le schéma
/// réactionnel suivant`); atom labels and conditions have digits, brackets or short words
/// (`Hal(CH2)nCN`, `Et OH`, `(acide de Lewis)`).
fn prose(l: &Line) -> bool {
    let word = |w: &Word| w.text.chars().count() >= 3 && w.text.chars().all(char::is_alphabetic);
    l.words.iter().filter(|w| word(w)).count() >= 3
}

/// A line drawn in the structure (atom labels, bonds read as letters): its middle inside the
/// box's height and at least 60 % of its width inside the box's. The structure's printed
/// caption (`[Chem. 7]`, `[Formula 3]`, `[化 1]`), often set inside its box, stays text.
pub fn holds(s: &Structure, l: &Line) -> bool {
    let Some(e) = extent(l) else {
        return false;
    };
    if caption(l) {
        return false;
    }
    let b = s.bbox;
    let cy = (e[1] + e[3]) / 2.0;
    let inside = e[2].min(b[2]) - e[0].max(b[0]);
    cy >= b[1] && cy <= b[3] && inside >= 0.6 * (e[2] - e[0]).max(1.0)
}

/// A structure's caption: at most three words, the first `[Chem`, `[Formula`, `[化` or `【化`.
fn caption(l: &Line) -> bool {
    let first = l.words[0].text.to_lowercase();
    l.words.len() <= 3
        && ["[chem", "[formula", "[化", "【化"]
            .iter()
            .any(|p| first.starts_with(p))
}

/// The structure a line of junk goes with: a line no single structure holds (a scheme's
/// row read across several) whose words all lie in drawings' boxes and are atom labels or
/// bonds read as letters (two letters or digits at most: `OH cl`, `o 0 0 OH`). Not a caption
/// (`[Chem. 1]` stays text), nor a line with a longer word: conditions printed by an arrow
/// may lie in a grown box (`DMF, rt, 1h`, US 12 116 349).
pub fn junk_in(structures: &[Structure], l: &Line) -> Option<usize> {
    let inside = |s: &Structure, w: &Word| {
        let (cx, cy) = ((w.x0 + w.x1) / 2.0, (w.y0 + w.y1) / 2.0);
        let b = s.bbox;
        cx >= b[0] && cx <= b[2] && cy >= b[1] && cy <= b[3]
    };
    if l.words.is_empty() || caption(l) {
        return None;
    }
    let short = |w: &Word| w.text.chars().filter(|c| c.is_alphanumeric()).count() <= 2;
    if !l
        .words
        .iter()
        .all(|w| short(w) && structures.iter().any(|s| inside(s, w)))
    {
        return None;
    }
    structures.iter().position(|s| inside(s, &l.words[0]))
}

/// Whether a structure with no line of its own goes before `l`: a line below the structure's
/// top in its column (its middle within the box widened by its width each side: OCR may run
/// a drawing's atom labels into the other column's lines, US 12 116 349 p. 14). OCR may leave
/// a drawing no line at all, and the structure is still written where it stands.
pub fn before(s: &Structure, l: &Line) -> bool {
    let b = s.bbox;
    let w = b[2] - b[0];
    extent(l).is_some_and(|e| {
        let mid = (e[0] + e[2]) / 2.0;
        e[1] >= b[1] && mid >= b[0] - w && mid <= b[2] + w
    })
}

/// A line alone beside the structure (right of it, within half its width, overlapping its
/// height) that is its label: `Some(Some(label))`; one too short to be text that OCR made of a
/// label it could not read (`(4)` read `@`, `®)`, `Q)`): `Some(None)`, junk going with the
/// structure. Also a label above the box's top right, within one and a half of its heights:
/// US grants set a formula's number flush with the column's right edge, level with the
/// drawing's top, where the box may start lower (US 12 304 903 B2 p. 5: three structures
/// with no other line, so left out of the text).
pub fn beside(s: &Structure, l: &Line) -> Option<Option<String>> {
    let e = extent(l)?;
    let [w] = &l.words[..] else {
        return None;
    };
    let b = s.bbox;
    let width = b[2] - b[0];
    let right = e[0] >= b[2] - 2.0 && e[0] - b[2] <= 0.5 * width;
    let level = e[3] > b[1] && e[1] < b[3];
    let top_right = e[0] >= b[0] + 0.5 * width
        && e[0] - b[2] <= width
        && e[3] <= b[1] + 2.0
        && b[1] - e[3] <= 1.5 * (e[3] - e[1]);
    if !(right && level || top_right) {
        return None;
    }
    let n = w.text.chars().count();
    match label(&w.text) {
        Some(t) => Some(Some(t)),
        None if n <= 2 || (n <= 4 && w.text.chars().any(|c| !c.is_alphanumeric())) => Some(None),
        None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::ocr::{Paragraph, Word};

    fn line(words: &[(&str, f32, f32)], y: f32) -> Line {
        Line {
            words: words
                .iter()
                .map(|&(t, x0, x1)| Word {
                    text: t.into(),
                    x0,
                    y0: y,
                    x1,
                    y1: y + 40.0,
                    style: Default::default(),
                })
                .collect(),
        }
    }

    #[test]
    fn pieces_along_a_bond_are_not_atoms() {
        let seg = |a: (f32, f32), b: (f32, f32)| Seg {
            oblique: true,
            hex: false,
            a,
            b,
        };
        // A bond, a piece of it found on its own, and another bond from its end.
        let segs = [
            seg((0.0, 0.0), (30.0, 10.0)),
            seg((12.0, 5.0), (27.0, 10.0)),
            seg((30.0, 10.0), (40.0, 35.0)),
        ];
        assert_eq!(along_longer(&segs, &[0, 1, 2]), vec![0, 2]);
    }

    #[test]
    fn a_ring_found_in_its_box_alone() {
        // A regular pentagon of radius 30 at (60, 60), its sides drawn 2 pixels thick.
        let mut ink = vec![vec![false; 120]; 120];
        let corner = |k: usize| {
            let a = (k as f32 * 72.0 - 90.0).to_radians();
            (60.0 + 30.0 * a.cos(), 60.0 + 30.0 * a.sin())
        };
        for k in 0..5 {
            let (p, q) = (corner(k), corner(k + 1));
            for i in 0..=100 {
                let t = i as f32 / 100.0;
                let (x, y) = (p.0 + t * (q.0 - p.0), p.1 + t * (q.1 - p.1));
                for (dx, dy) in [(0, 0), (1, 0), (0, 1)] {
                    ink[(y as usize) + dy][(x as usize) + dx] = true;
                }
            }
        }
        assert_eq!(rings_alone(&ink, [30, 30, 90, 90]), (0, 1));
    }

    #[test]
    fn tall_words_kept_unless_cjk() {
        let img = GrayImage::from_pixel(400, 400, Luma([0]));
        let mut text = PageText::default();
        let words = [
            ("a", 0.0, 50.0),
            ("b", 60.0, 110.0),
            ("c", 120.0, 170.0),
            ("d", 180.0, 230.0),
        ];
        let mut lines = vec![line(&words, 0.0)];
        lines.push(line(&[("CH3", 0.0, 100.0)], 100.0));
        lines.push(line(&[("【新型說明書】", 0.0, 100.0)], 200.0));
        for l in &mut lines[1..] {
            l.words[0].y1 += 60.0;
        }
        text.paragraphs.push(Paragraph { lines });
        let (ink, _) = blank_text(&img, &text);
        let inked = |y: u32| ink[(y / SCALE) as usize][10];
        assert!(!inked(20) && inked(120) && !inked(220));
    }

    #[test]
    fn labels_under_their_structures() {
        let s = |x0: f32| Structure {
            bbox: [x0, 1000.0, x0 + 400.0, 1400.0],
            rings: (1, 0),
            smiles: None,
        };
        let structures = [s(400.0), s(1000.0)];
        let w = |x0: f32, y0: f32| Word {
            text: "(1)".into(),
            x0,
            y0,
            x1: x0 + 40.0,
            y1: y0 + 26.0,
            style: Default::default(),
        };
        assert_eq!(under(&structures, &w(560.0, 1420.0)), Some(0));
        assert_eq!(under(&structures, &w(1160.0, 1380.0)), Some(1));
        assert_eq!(under(&structures, &w(560.0, 1600.0)), None);
        assert_eq!(under(&structures, &w(860.0, 1420.0)), None);
        let r = clipped_label(&structures, &w(560.0, 1420.0)).unwrap();
        assert_eq!(r[0], 560.0 - 39.0);
        let mut f = w(560.0, 1420.0);
        f.text = "f(1)".into();
        assert_eq!(clipped_label(&structures, &f), None);
    }

    #[test]
    fn grown_over_a_label_to_the_rest_of_the_molecule() {
        // A ring system, an `O` label 6 pixels below it, and a second ring system whose bond
        // stops 3 pixels short of the label: one box over all three.
        let rings = [100, 100, 200, 160];
        let o = [140, 166, 150, 176];
        let rest = [60, 179, 180, 260];
        assert_eq!(grow(rings, &[rings, o, rest]), [60, 100, 200, 260]);
        // A second structure 10 pixels away stays apart.
        let other = [210, 100, 300, 160];
        assert_eq!(grow(rings, &[rings, other]), rings);
    }

    #[test]
    fn labels_and_lines_of_a_structure() {
        for (t, l) in [
            ("(I)", "I"),
            ("(Ia)", "Ia"),
            ("(II-a)", "II-a"),
            ("(IV')", "IV'"),
            ("(12)", "12"),
        ] {
            assert_eq!(label(t).as_deref(), Some(l), "{t}");
        }
        assert_eq!(label("f(1)").as_deref(), Some("f(1)"));
        assert_eq!(letter("f(1)\n"), Some('f'));
        assert_eq!(letter("g()"), Some('g'));
        assert_eq!(letter("(1)"), None);
        assert_eq!(letter("fd)"), None);
        assert_eq!(letter("— f(1)"), None);
        for t in [
            "(the)", "(a)", "(1234)", "I", "(Iab)", "(2008)", "f(x)", "ab(1)", "F(1)",
        ] {
            assert_eq!(label(t), None, "{t}");
        }
        let s = Structure {
            bbox: [400.0, 1000.0, 1200.0, 1500.0],
            rings: (1, 0),
            smiles: None,
        };
        // Atom labels inside; prose beside it reaching past the box; the label at its right.
        assert!(holds(
            &s,
            &line(&[("HO", 500.0, 560.0), ("N", 900.0, 930.0)], 1200.0)
        ));
        assert!(!holds(
            &s,
            &line(&[("which", 1100.0, 1250.0), ("is", 1260.0, 1300.0)], 1200.0)
        ));
        assert!(!holds(&s, &line(&[("HO", 500.0, 560.0)], 1600.0)));
        assert!(!holds(
            &s,
            &line(&[("[Chem.", 500.0, 600.0), ("7]", 610.0, 650.0)], 1200.0)
        ));
        let at = |t: &str, x: f32| beside(&s, &line(&[(t, x, x + 60.0)], 1230.0));
        assert_eq!(at("(I)", 1500.0), Some(Some("I".into())));
        assert_eq!(at("®)", 1500.0), Some(None));
        assert_eq!(at("(I)", 2000.0), None);
        assert_eq!(at("wherein", 1500.0), None);
        // Above the box's top right, as US grants set a formula's number.
        let above = |x: f32, y: f32| beside(&s, &line(&[("(4)", x, x + 60.0)], y));
        assert_eq!(above(1500.0, 960.0), Some(Some("4".into())));
        assert_eq!(above(1100.0, 960.0), Some(Some("4".into())));
        assert_eq!(above(1500.0, 880.0), None); // too far above
        assert_eq!(above(500.0, 960.0), None); // above its left half
        // A line of junk in drawings' boxes goes with them; conditions and captions stay.
        let two = [
            s.clone(),
            Structure {
                bbox: [1600.0, 1000.0, 2200.0, 1500.0],
                rings: (1, 0),
                smiles: None,
            },
        ];
        let row = |ws: &[(&str, f32)]| {
            let ws: Vec<_> = ws.iter().map(|&(t, x)| (t, x, x + 40.0)).collect();
            line(&ws, 1200.0)
        };
        assert_eq!(
            junk_in(&two, &row(&[("OH", 500.0), ("cl", 1700.0)])),
            Some(0)
        );
        assert_eq!(
            junk_in(&two, &row(&[("OH", 500.0), ("DMF,", 1700.0)])),
            None
        );
        assert_eq!(junk_in(&two, &row(&[("OH", 500.0), ("N", 1400.0)])), None);
        assert_eq!(
            junk_in(&two, &row(&[("[Chem.", 500.0), ("1]", 560.0)])),
            None
        );
        // A structure without a line of its own goes before the first line below its top in
        // its column, not before a line of the other column.
        let text = |x0: f32, x1: f32, y: f32| line(&[("text", x0, x1)], y);
        assert!(before(&s, &text(400.0, 1200.0, 1600.0)));
        assert!(!before(&s, &text(400.0, 1200.0, 900.0)));
        assert!(!before(&s, &text(2400.0, 3000.0, 1600.0)));
        assert_eq!(
            named("the compound according to formula (Ia).").as_deref(),
            Some("Ia")
        );
        assert_eq!(named("a compound of formulae (II):").as_deref(), Some("II"));
        assert_eq!(named("as shown in FIG. (2)."), None);
        let words = |t: &str| {
            let ws: Vec<_> = t.split(' ').map(|w| (w, 0.0, 10.0)).collect();
            line(&ws, 0.0)
        };
        assert!(prose(&words("selon le schéma réactionnel suivant")));
        assert!(!prose(&words("Hal(CH2)nCN + N - K")));
        assert!(!prose(&words("(acide de Lewis)")));
    }
}
