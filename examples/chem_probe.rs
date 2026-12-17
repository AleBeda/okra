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
        let ink = thin_only(&blank_text(&img, &text));
        let (segs, weight) = segments(&ink);
        let groups = merge(group(&segs));
        let found: Vec<&Group> = groups
            .iter()
            .filter(|g| {
                g.hex >= 4
                    && 10 * g.hex >= 7 * g.oblique
                    && g.b[2] - g.b[0] >= 20
                    && g.b[3] - g.b[1] >= 20
            })
            .collect();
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
                    "[{}/{}/{} segs {}x{} at {},{}]",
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
                image::RgbImage::from_fn(ink[0].len() as u32, ink.len() as u32, |x, y| {
                    let v = if ink[y as usize][x as usize] { 0 } else { 255 };
                    image::Rgb([v, v, v])
                });
            for g in &found {
                draw_box(&mut shown, g.b);
            }
            shown.save(PathBuf::from(out).join(format!("p{p:03}.png")))?;
        }
    }
    Ok(())
}

/// The page at 150 dpi as ink (true) or paper, with text-sized OCR'd words blanked.
fn blank_text(img: &GrayImage, text: &okra::pipeline::ocr::PageText) -> Vec<Vec<bool>> {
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

/// Ink pixels in thin strokes only: those with at most half of their 7 × 7 neighbourhood
/// inked (filled shapes, photographs and barcodes produce lines at every angle).
fn thin_only(ink: &[Vec<bool>]) -> Vec<Vec<bool>> {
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
                    n <= 24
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
                                if hex || axis || other {
                                    segs.push(Seg {
                                        oblique: !axis && (hex || other),
                                        hex: hex && !axis,
                                        a: (x0 + a * dx, y0 + a * dy),
                                        b: (x0 + b * dx, y0 + b * dy),
                                    });
                                }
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

struct Group {
    segs: usize,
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
            oblique: 0,
            hex: 0,
            b: [u32::MAX, u32::MAX, 0, 0],
        });
        g.segs += 1;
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
    let mut v: Vec<Group> = groups.into_values().filter(|g| g.oblique > 0).collect();
    v.sort_by_key(|g| std::cmp::Reverse(g.segs));
    v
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
