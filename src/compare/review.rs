//! The review page (`okra compare --review FILE`, PLAN item 14 step 3): a random sample of
//! the differences, each with both readings and the snippet of the scan where it is, to be
//! settled one key at a time (1: first right, 2: second right, 3: both wrong, 0: can't
//! tell, 4: the snippet is missing or doesn't show the place: counted apart, owner). The page keeps the tally and estimates each side's share of errors among the
//! differences (95 % Wilson interval) and extrapolates it to all of them, so a hundred
//! keystrokes measure two transcriptions without a source of truth. Decisions stay in the
//! browser (localStorage) and can be saved as JSON. Self-contained: snippets are embedded.
//!
//! Snippets come from a PDF with a text layer over the scan: the other side's PDF (a patent
//! office's layer), or okra's output PDF, whose layer is okra's own words. A difference is
//! found on it by its words and context; the differing words are outlined.

use super::Comparison;
use super::align::{Token, key};
use super::report::context_parts;
use crate::pipeline::imaging::raster;
use anyhow::Result;
use image::{GrayImage, Rgb, RgbImage};
use std::collections::HashMap;
use std::fmt::Write;
use std::path::Path;

/// Resolution the snippets are cut at.
const DPI: u32 = 150;

/// A PDF's words over all pages: (page, key, box).
struct Layer {
    words: Vec<(usize, String, [f32; 4])>,
    by_key: HashMap<String, Vec<usize>>,
}

/// Where the review snippets come from: a PDF whose text layer holds the words of `side`;
/// `is_input` when it is that side's own file (its pages are then the side's pages, and a
/// difference is looked for on its own page only).
pub struct Scan<'a> {
    pub path: &'a Path,
    pub side: usize,
    pub is_input: bool,
    pub pdfium: &'a pdfium_render::prelude::Pdfium,
    /// The other side's own PDF over the same scan (okra's `fast/X.pdf` beside `fast/X.txt`),
    /// whose text layer holds that side's words; without it they are looked for in `path`.
    pub other: Option<&'a Path>,
}

/// A PDF's text layer as words.
fn layer_of(doc: &pdfium_render::prelude::PdfDocument) -> Result<Layer> {
    let mut words = Vec::new();
    for (p, page) in doc.pages().iter().enumerate() {
        for (w, b) in layer_words(raster::text_words(&page, DPI)?) {
            words.push((p, key(&w), b));
        }
    }
    let mut by_key: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, (_, k, _)) in words.iter().enumerate() {
        by_key.entry(k.clone()).or_default().push(i);
    }
    Ok(Layer { words, by_key })
}

/// Whether a page is a sequence listing (nucleotide or amino-acid sequences: `<210>`,
/// `<400>`, `SEQ ID NO` with runs of `acgt…`, or long runs of amino-acid names): its
/// differences can't be checked by eye and are left out of the review (owner).
pub fn sequence_page(text: &str) -> bool {
    let tags = text.contains("<210>") && text.contains("<400>");
    let words: Vec<&str> = text.split_whitespace().collect();
    let nucleotides = words
        .iter()
        .filter(|w| w.len() >= 10 && w.chars().all(|c| "acgtunACGTUN".contains(c)))
        .count();
    let amino = words
        .iter()
        .filter(|w| {
            [
                "Ala", "Arg", "Asn", "Asp", "Cys", "Gln", "Glu", "Gly", "His", "Ile", "Leu", "Lys",
                "Met", "Phe", "Pro", "Ser", "Thr", "Trp", "Tyr", "Val",
            ]
            .contains(w)
        })
        .count();
    tags || nucleotides >= 5 || (text.contains("SEQ ID NO") && nucleotides >= 2) || amino >= 30
}

/// Writes the review page: `sample` differences in random order (reproducible), or with
/// `None` all of them in reading order, at most `per` of each discrepancy pattern (owner;
/// `None`: all), with snippets from `scan`. Each item carries its pattern's weight.
pub fn page(
    c: &Comparison,
    scan: Option<Scan>,
    sample: Option<usize>,
    per: Option<usize>,
) -> Result<String> {
    let al = &c.alignment;
    let n = al.differences.len();
    // Differences on sequence-listing pages, left out (owner).
    let on_sequences = |d: &super::align::Difference| {
        [(0, &d.a), (1, &d.b)].iter().any(|&(s, r)| {
            let t = &al.tokens[s];
            t.get(r.start.min(t.len().saturating_sub(1)))
                .and_then(|t| c.cleaned[s].pages.get(t.page))
                .is_some_and(|(_, text)| sequence_page(text))
        })
    };
    type Place = (usize, Option<[f32; 4]>, [f32; 4]);
    // Each side's place on the scan, each found in its own PDF's text layer (owner: the two
    // texts often pointed to different places, and the snippets missed).
    let mut places: HashMap<usize, (Option<Place>, Option<Place>)> = HashMap::new();
    let mut doc_and_side = None;
    if let Some(Scan {
        path,
        side,
        is_input,
        pdfium,
        other,
    }) = scan
    {
        let doc = raster::open(pdfium, path)?;
        let layer = layer_of(&doc)?;
        let other_layer = match other {
            Some(o) => Some(layer_of(&raster::open(pdfium, o)?)?),
            None => None,
        };
        for (k, d) in al.differences.iter().enumerate() {
            let toks = &al.tokens[side];
            let r = if side == 0 { &d.a } else { &d.b };
            let expected = is_input
                .then(|| toks.get(r.start.min(toks.len().saturating_sub(1))))
                .flatten()
                .and_then(|t| c.cleaned[side].source.get(t.page).copied());
            let (o, ro) = if side == 0 { (1, &d.b) } else { (0, &d.a) };
            let oexpected = other_layer.as_ref().and_then(|_| {
                let t = &al.tokens[o];
                t.get(ro.start.min(t.len().saturating_sub(1)))
                    .and_then(|t| c.cleaned[o].source.get(t.page).copied())
            });
            let here = locate_any(&layer, toks, r, expected);
            let there = locate_any(
                other_layer.as_ref().unwrap_or(&layer),
                &al.tokens[o],
                ro,
                oexpected,
            );
            places.insert(k, (here, there));
        }
        doc_and_side = Some(doc);
    }
    let apart = |a: &Place, b: &Place| {
        a.0 != b.0
            || ((a.2[1] + a.2[3]) - (b.2[1] + b.2[3])).abs() / 2.0
                > 2.0 * (a.2[3] - a.2[1]).max(1.0)
    };
    // An order difference: both sides found, in different places (more than two lines
    // apart): the readings put the same text in a different order, nothing to judge.
    let order_difference = |k: usize| {
        places
            .get(&k)
            .is_some_and(|(h, t)| matches!((h, t), (Some(h), Some(t)) if apart(h, t)))
    };
    let sequences = (0..n).filter(|&k| on_sequences(&al.differences[k])).count();
    let ordered = (0..n)
        .filter(|&k| !on_sequences(&al.differences[k]) && order_difference(k))
        .count();
    let keep = |k: &usize| !on_sequences(&al.differences[*k]) && !order_difference(*k);
    let order: Vec<usize> = match sample {
        Some(_) => pick(n, n),
        None => (0..n).collect(),
    }
    .into_iter()
    .filter(keep)
    .collect();
    let picks = super::patterns::sample(al, &order, per, sample);
    let picked: Vec<usize> = picks.iter().map(|p| p.index).collect();
    let pattern_count = super::patterns::sizes(al).len();
    let mut snippets: HashMap<usize, String> = HashMap::new();
    // A second place, where the other reading is when that is elsewhere on the scan.
    let mut snippets2: HashMap<usize, String> = HashMap::new();
    if let Some(doc) = doc_and_side {
        let mut rendered: HashMap<usize, GrayImage> = HashMap::new();
        for &n in &picked {
            let (here, there) = places.get(&n).copied().unwrap_or((None, None));
            let (first, second) = match (here, there) {
                (Some(h), Some(t)) if apart(&h, &t) => (Some(h), Some(t)),
                (Some(h), _) => (Some(h), None),
                (None, t) => (t, None),
            };
            for (found, into) in [(first, &mut snippets), (second, &mut snippets2)] {
                let Some((page, outline, around)) = found else {
                    continue;
                };
                if let std::collections::hash_map::Entry::Vacant(e) = rendered.entry(page) {
                    let p = doc.pages().get(page as i32)?;
                    e.insert(raster::render_gray(&p, DPI)?);
                }
                into.insert(n, snippet(&rendered[&page], outline, around)?);
            }
        }
    }
    let mut items = String::from("[");
    for (k, &n) in picked.iter().enumerate() {
        let d = &al.differences[n];
        let side = |s: usize, r: &std::ops::Range<usize>| {
            let (b, m, a) = context_parts(&al.tokens[s], r);
            format!("[{},{},{}]", js(&b), js(&m), js(&a))
        };
        let page = |s: usize, r: &std::ops::Range<usize>| {
            let t = &al.tokens[s];
            t.get(r.start.min(t.len().saturating_sub(1)))
                .map(|t| c.cleaned[s].pages[t.page].0.clone())
                .unwrap_or_default()
        };
        let p = &picks[k];
        let _ = write!(
            items,
            "{}{{\"n\":{},\"w\":{:.6},\"size\":{},\"pat\":{},\"kind\":{},\"page\":{},\"a\":{},\"b\":{},\"img\":{},\"img2\":{}}}",
            if k > 0 { "," } else { "" },
            n + 1,
            p.weight,
            p.size,
            js(&p.pattern),
            js(d.kind.name()),
            js(&format!("{} | {}", page(0, &d.a), page(1, &d.b))),
            side(0, &d.a),
            side(1, &d.b),
            snippets.get(&n).map_or("null".to_string(), |s| js(s)),
            snippets2.get(&n).map_or("null".to_string(), |s| js(s))
        );
    }
    items.push(']');
    let [a, b] = &c.sides;
    let print = fingerprint(c);
    let id = format!("okra-review:{print}");
    let per_text = match per {
        Some(m) => format!(
            ", at most {m} of each of their {pattern_count} patterns (each sample stands for its pattern)"
        ),
        None => String::new(),
    };
    let left_out = match (ordered, sequences) {
        (0, 0) => String::new(),
        (o, 0) => format!("; {o} order differences left out (the same text in another order)"),
        (0, q) => format!("; {q} on sequence-listing pages left out"),
        (o, q) => format!(
            "; {o} order differences (the same text in another order) and {q} on sequence-listing pages left out"
        ),
    };
    let how = match sample {
        Some(_) => format!(
            "a random sample of {} of the {} differences{per_text}{left_out}",
            picked.len(),
            al.differences.len()
        ),
        None => format!(
            "{} of the {} differences, in reading order{per_text}{left_out}",
            picked.len(),
            al.differences.len()
        ),
    };
    Ok(TEMPLATE
        .replace("%TITLE%", &esc(&a.label))
        .replace("%FIRST%", &esc(&a.label))
        .replace("%SECOND%", &esc(&b.label))
        .replace("%TOTAL%", &al.differences.len().to_string())
        .replace("%HOW%", &esc(&how))
        .replace("%PRINT%", &js(&print))
        .replace("%DOWNLOAD%", &js(&decisions_name(&b.label)))
        .replace("%ID%", &js(&id))
        .replace("%FIRSTJS%", &js(&a.label))
        .replace("%SECONDJS%", &js(&b.label))
        .replace("%ITEMS%", &items))
}

/// The name a review page saves its decisions under: after the second text, which names
/// the document (`EP78300185NWB1.pdf` → `EP78300185NWB1-pdf.decisions.json`).
pub fn decisions_name(second: &str) -> String {
    let stem = match second.rsplit_once('.') {
        Some((s, ext)) => format!("{s}-{}", ext.to_lowercase()),
        None => second.to_string(),
    };
    format!("{stem}.decisions.json")
}

/// The comparison's fingerprint: its two texts and its differences. Decisions saved for one
/// comparison are checked against it before they are used for another run.
pub fn fingerprint(c: &Comparison) -> String {
    let mut h = blake3::Hasher::new();
    for s in &c.sides {
        h.update(s.label.as_bytes());
        h.update(b"\0");
    }
    for d in &c.alignment.differences {
        h.update(format!("{}:{:?}:{:?};", d.kind.name(), d.a, d.b).as_bytes());
    }
    h.finalize().to_hex()[..16].to_string()
}

/// A page's text-layer words as the comparison sees them: paragraph numbers left out (the
/// comparison leaves them out too), a word hyphenated at a line end joined again (`pos-`
/// `sible`), words without a key dropped.
fn layer_words(raw: Vec<(String, [f32; 4])>) -> Vec<(String, [f32; 4])> {
    let mut out: Vec<(String, [f32; 4])> = Vec::new();
    let mut i = 0;
    while i < raw.len() {
        let (w, b) = &raw[i];
        if super::align::is_paragraph_number(w) || key(w).is_empty() {
            i += 1;
            continue;
        }
        if w.ends_with('-')
            && w.len() > 2
            && let Some((next, nb)) = raw.get(i + 1)
            && next.chars().next().is_some_and(|c| c.is_lowercase())
            && nb[1] > b[3] - 2.0
        {
            // On the next line: the box is the first piece's (the snippet centres on it).
            out.push((format!("{}{next}", &w[..w.len() - 1]), *b));
            i += 2;
            continue;
        }
        out.push((w.clone(), *b));
        i += 1;
    }
    out
}

/// The wanted words walked along the layer from `start`, a stray word on either side skipped:
/// for each wanted word the layer word it matched, if any.
fn walk(layer: &Layer, start: usize, want: &[&str]) -> Vec<Option<usize>> {
    let w = &layer.words;
    let mut out = vec![None; want.len()];
    let (mut i, mut j) = (0, start);
    while i < want.len() && j < w.len() {
        if w[j].1 == want[i] {
            out[i] = Some(j);
            i += 1;
            j += 1;
        } else if w.get(j + 1).is_some_and(|x| x.1 == want[i]) {
            j += 1; // a stray word in the layer
        } else if want.get(i + 1).is_some_and(|k| w[j].1 == *k) {
            i += 1; // a word the layer lacks
        } else {
            i += 1;
            j += 1;
        }
    }
    out
}

/// `k` of `n` indices, in a random order that is the same on every run.
fn pick(n: usize, k: usize) -> Vec<usize> {
    let mut v: Vec<usize> = (0..n).collect();
    let mut x: u64 = 0x9e37_79b9_7f4a_7c15 ^ n as u64;
    for i in (1..v.len()).rev() {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        v.swap(i, (x % (i as u64 + 1)) as usize);
    }
    v.truncate(k);
    v
}

/// `locate`, and failing that the context alone (six words before, six after; two in five
/// found suffice, as the context is often short noise itself): a long
/// difference (a garbage passage, okra's drawing-sheet summary) is mostly words the layer
/// lacks, which sank the whole window (owner: often no snippet); the outline is then the
/// layer's words between the context.
fn locate_any(
    layer: &Layer,
    toks: &[Token],
    r: &std::ops::Range<usize>,
    expected: Option<usize>,
) -> Option<(usize, Option<[f32; 4]>, [f32; 4])> {
    let context = |expected: Option<usize>| {
        let from = r.start.saturating_sub(6);
        let to = (r.end + 6).min(toks.len());
        let mut context: Vec<Token> = toks[from..r.start].to_vec();
        let mid = context.len();
        context.extend_from_slice(&toks[r.end..to]);
        (context.len() >= 4)
            .then(|| locate(layer, &context, &(mid..mid), expected, 2))
            .flatten()
    };
    // Last, without the expected page: the page mapping can be one off (`p. 59 | p. 58`).
    locate(layer, toks, r, expected, 3)
        .or_else(|| context(expected))
        .or_else(|| expected.and_then(|_| locate(layer, toks, r, None, 3)))
        .or_else(|| expected.and_then(|_| context(None)))
}

/// Where a difference is on the scan: (page, box to outline: the differing words, or where
/// the other side's text would go, box to show: the context's whole lines). The side's words before, in and after the difference (six on each side) are
/// looked up in the layer, on the `expected` page when known (patent text repeats its
/// phrases: `said storage device`); the window agreeing on most of them wins, if at least
/// three in five agree.
fn locate(
    layer: &Layer,
    toks: &[Token],
    r: &std::ops::Range<usize>,
    expected: Option<usize>,
    fifths: usize,
) -> Option<(usize, Option<[f32; 4]>, [f32; 4])> {
    let from = r.start.saturating_sub(6);
    let to = (r.end + 6).min(toks.len());
    let want: Vec<&str> = toks[from..to].iter().map(|t| t.key.as_str()).collect();
    if want.is_empty() {
        return None;
    }
    // Candidate starts: where any wanted word occurs, shifted back to the window's start.
    let mut best: Option<(usize, usize)> = None;
    let mut tried = std::collections::HashSet::new();
    for (off, w) in want.iter().enumerate() {
        for &pos in layer.by_key.get(*w).map(|v| v.as_slice()).unwrap_or(&[]) {
            let Some(start) = pos.checked_sub(off) else {
                continue;
            };
            if !tried.insert(start) || expected.is_some_and(|p| layer.words[pos].0 != p) {
                continue;
            }
            let score = walk(layer, start, &want).iter().flatten().count();
            if best.is_none_or(|b| score > b.1) {
                best = Some((start, score));
            }
        }
    }
    let (start, score) = best?;
    if score * 5 < want.len() * fifths {
        return None;
    }
    let page = layer.words[start].0;
    let union = |range: std::ops::Range<usize>| -> Option<[f32; 4]> {
        let mut u: Option<[f32; 4]> = None;
        for i in range {
            let Some((p, _, b)) = layer.words.get(i) else {
                continue;
            };
            if *p != page {
                continue;
            }
            u = Some(match u {
                None => *b,
                Some(x) => [
                    x[0].min(b[0]),
                    x[1].min(b[1]),
                    x[2].max(b[2]),
                    x[3].max(b[3]),
                ],
            });
        }
        u
    };
    // The layer words matched to the difference's own words, and to its neighbours.
    let at = walk(layer, start, &want);
    let (m0, m1) = (r.start - from, r.end - from);
    let on_page = |i: &usize| layer.words[*i].0 == page;
    let mid: Vec<usize> = at[m0..m1]
        .iter()
        .flatten()
        .copied()
        .filter(on_page)
        .collect();
    let before = at[..m0].iter().flatten().copied().filter(on_page).max();
    let after = at[m1..].iter().flatten().copied().filter(on_page).min();
    // What to outline: the difference's own words; where okra's text has words its PDF layer
    // lacks (a repaired word) or none (text only on the other side), the layer's words
    // between the neighbours; with nothing between, a marker right after the word before.
    let outline = match (mid.iter().min(), mid.iter().max(), before, after) {
        (Some(&lo), Some(&hi), ..) => union(lo..hi + 1),
        (_, _, Some(b), Some(a)) if a > b + 1 => union(b + 1..a),
        (_, _, Some(b), _) => layer
            .words
            .get(b)
            .map(|w| [w.2[2] + 2.0, w.2[1], w.2[2] + 8.0, w.2[3]]),
        (_, _, None, Some(a)) => layer
            .words
            .get(a)
            .map(|w| [w.2[0] - 8.0, w.2[1], w.2[0] - 2.0, w.2[3]]),
        _ => None,
    };
    // What to show: the context's lines, the width of the text column.
    let context: Vec<usize> = at.iter().flatten().copied().filter(on_page).collect();
    let lines = union(*context.iter().min()?..*context.iter().max()? + 1)?;
    let lines = match outline {
        Some(o) => [
            lines[0].min(o[0]),
            lines[1].min(o[1]),
            lines[2].max(o[2]),
            lines[3].max(o[3]),
        ],
        None => lines,
    };
    let (y0, y1) = (lines[1] - 40.0, lines[3] + 40.0);
    let column = layer
        .words
        .iter()
        .filter(|w| w.0 == page && (w.2[1] + w.2[3]) / 2.0 > y0 && (w.2[1] + w.2[3]) / 2.0 < y1)
        .fold(lines, |c, w| {
            [c[0].min(w.2[0]), c[1], c[2].max(w.2[2]), c[3]]
        });
    Some((page, outline, [column[0], y0, column[2], y1]))
}

/// The snippet: the context's whole lines, the width of the text column, with a margin (owner:
/// the whole sentence to judge; a long passage is cut to 12 lines around the outline), the
/// difference outlined in red, as a PNG data URL.
fn snippet(page: &GrayImage, outline: Option<[f32; 4]>, view: [f32; 4]) -> Result<String> {
    let (w, h) = page.dimensions();
    let max_h = 480.0;
    let (mut top, mut bottom) = (view[1], view[3]);
    if bottom - top > max_h {
        let centre = outline.map_or(top + max_h / 2.0, |o| (o[1] + o[3]) / 2.0);
        top = (centre - max_h / 2.0).max(view[1]);
        bottom = top + max_h;
    }
    let x0 = (view[0] - 20.0).max(0.0) as u32;
    let y0 = top.max(0.0) as u32;
    let x1 = ((view[2] + 20.0) as u32).min(w);
    let y1 = (bottom as u32).min(h).max(y0 + 1);
    let crop = image::imageops::crop_imm(page, x0, y0, x1.max(x0 + 1) - x0, y1 - y0).to_image();
    let mut rgb: RgbImage = image::DynamicImage::ImageLuma8(crop).to_rgb8();
    if let Some(o) = outline {
        let (ox0, oy0) = (
            (o[0] - 3.0).max(x0 as f32) - x0 as f32,
            (o[1] - 3.0).max(y0 as f32) - y0 as f32,
        );
        let (ox1, oy1) = (o[2] + 3.0 - x0 as f32, o[3] + 3.0 - y0 as f32);
        rect(&mut rgb, ox0 as u32, oy0 as u32, ox1 as u32, oy1 as u32);
    }
    let mut png = Vec::new();
    image::DynamicImage::ImageRgb8(rgb)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)?;
    Ok(format!("data:image/png;base64,{}", base64(&png)))
}

/// A 3-pixel red outline.
fn rect(img: &mut RgbImage, x0: u32, y0: u32, x1: u32, y1: u32) {
    let (w, h) = img.dimensions();
    let c = Rgb([220, 30, 30]);
    for t in 0..3 {
        for x in x0..x1.min(w) {
            for y in [y0 + t, y1.saturating_sub(t)] {
                if y < h {
                    img.put_pixel(x, y, c);
                }
            }
        }
        for y in y0..y1.min(h) {
            for x in [x0 + t, x1.saturating_sub(t)] {
                if x < w {
                    img.put_pixel(x, y, c);
                }
            }
        }
    }
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            if k <= c.len() {
                s.push(T[(n >> (18 - 6 * k) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

/// A JSON string literal (safe inside a `<script>`).
fn js(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '<' => o.push_str("\\u003c"),
            '>' => o.push_str("\\u003e"),
            '&' => o.push_str("\\u0026"),
            c if (c as u32) < 0x20 => {
                let _ = write!(o, "\\u{:04x}", c as u32);
            }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

const TEMPLATE: &str = r##"<!doctype html><html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>okra review: %TITLE%</title>
<style>
.viz-root { color-scheme: light; --surface-1:#ffffff; --surface-2:#f5f6f7; --text-primary:#191919;
  --text-secondary:#666666; --grid:#e3e5e8; --series-1:#257de0; --series-2:#f47230; }
@media (prefers-color-scheme: dark) { .viz-root { color-scheme: dark; --surface-1:#191919;
  --surface-2:#232425; --text-primary:#efefef; --text-secondary:#9c9c9c; --grid:#333536;
  --series-1:#338ced; --series-2:#e76624; } }
body { margin:0; }
.viz-root { background:var(--surface-1); color:var(--text-primary); min-height:100vh;
  font:15px/1.5 -apple-system, "Segoe UI", Helvetica, Arial, sans-serif; padding:24px 32px; }
.wrap { max-width: 980px; margin: 0 auto; }
h1 { font-size:20px; margin:0 0 2px; } .sub { color:var(--text-secondary); margin:0 0 16px; font-size:14px; }
.card { background:var(--surface-2); border-radius:10px; padding:16px 18px; }
.progress { display:flex; align-items:center; gap:12px; margin:0 0 14px; font-size:13px; color:var(--text-secondary); }
.progress .track { flex:1; height:8px; border-radius:4px; background:var(--grid); overflow:hidden; }
.progress .fill { height:100%; width:0; border-radius:4px; background:var(--series-1); transition: width .2s; }
.meta { color:var(--text-secondary); font-size:13px; margin-bottom:10px; }
.snip { background:#fff; border-radius:6px; padding:6px; text-align:center; margin-bottom:14px; }
.snip img { max-width:100%; }
.noimg { color:var(--text-secondary); font-size:13px; padding:18px; }
.nothing { color:var(--text-secondary); font-style:italic; font-weight:400; text-decoration:none; }
.read { font-family: ui-monospace, Menlo, Consolas, monospace; font-size:14px; margin:6px 0; }
.who { display:inline-block; width:74px; font-family: -apple-system, "Segoe UI", sans-serif; font-size:13px; color:var(--text-secondary); }
.sw { display:inline-block; width:10px; height:10px; border-radius:2px; margin-right:6px; vertical-align:-1px; }
mark { background:none; color:inherit; font-weight:700; text-decoration: underline 2px; }
mark .c { color:#c62828; background:rgba(198,40,40,.14); border-radius:2px; }
@media (prefers-color-scheme: dark) { mark .c { color:#ff7b72; background:rgba(255,123,114,.18); } }
.buttons { display:flex; gap:10px; margin-top:16px; flex-wrap:wrap; }
button { font:inherit; padding:8px 14px; border-radius:8px; border:1px solid var(--grid);
  background:var(--surface-1); color:var(--text-primary); cursor:pointer; }
button:hover { border-color: var(--text-secondary); }
button.on { outline: 2px solid var(--series-1); }
#note { width:100%; box-sizing:border-box; margin-top:10px; font:inherit; font-size:13px; padding:6px 8px;
  border-radius:8px; border:1px solid var(--grid); background:var(--surface-1); color:var(--text-primary); }
kbd { font-family: ui-monospace, Menlo, monospace; font-size:12px; color:var(--text-secondary); margin-right:6px; }
.tally { display:grid; grid-template-columns:repeat(5,1fr); gap:10px; margin-top:20px; }
.t { background:var(--surface-2); border-radius:8px; padding:10px 12px; }
.t .v { font-size:22px; font-weight:600; } .t .l { font-size:13px; color:var(--text-secondary); }
.est { margin-top:14px; font-size:14px; }
.bar { height:10px; border-radius:5px; background:var(--grid); overflow:hidden; margin:4px 0 10px; }
.bar > div { height:100%; border-radius:5px; }
.foot { margin-top:18px; display:flex; gap:10px; align-items:center; color:var(--text-secondary); font-size:13px; }
</style></head><body><div class="viz-root"><div class="wrap">
<h1>okra review</h1>
<p class="sub"><span class="sw" style="background:var(--series-1)"></span>first: %FIRST% &nbsp;
<span class="sw" style="background:var(--series-2)"></span>second: %SECOND% &nbsp;·&nbsp; %HOW%</p>
<div class="progress"><div class="track"><div class="fill" id="bar"></div></div><span id="barlabel">0 of 0 decided</span></div>
<div class="card">
  <div class="meta" id="meta"></div>
  <div class="snip" id="snip"></div>
  <div class="read"><span class="who"><span class="sw" style="background:var(--series-1)"></span>first</span><span id="ra"></span></div>
  <div class="read"><span class="who"><span class="sw" style="background:var(--series-2)"></span>second</span><span id="rb"></span></div>
  <div class="buttons">
    <button data-v="1"><kbd>1</kbd>first is right</button>
    <button data-v="2"><kbd>2</kbd>second is right</button>
    <button data-v="3"><kbd>3</kbd>both wrong</button>
    <button data-v="0"><kbd>0</kbd>can't tell</button>
    <button data-v="4"><kbd>4</kbd>snippet missing or not useful</button>
    <button id="back"><kbd>←</kbd>back</button>
  </div>
  <div class="buttons">
    <button data-v="5"><kbd>5</kbd>first better, imperfect</button>
    <button data-v="6"><kbd>6</kbd>second better, imperfect</button>
    <button data-v="7"><kbd>7</kbd>both acceptable, imperfect</button>
  </div>
  <textarea id="note" rows="2" placeholder="Comment on this difference (optional; c to type, Esc to leave)"></textarea>
</div>
<div class="tally">
  <div class="t"><div class="v" id="c1">0</div><div class="l">first right</div></div>
  <div class="t"><div class="v" id="c2">0</div><div class="l">second right</div></div>
  <div class="t"><div class="v" id="c3">0</div><div class="l">both wrong</div></div>
  <div class="t"><div class="v" id="c0">0</div><div class="l">can't tell</div></div>
  <div class="t"><div class="v" id="c4">0</div><div class="l">snippet not useful</div></div>
  <div class="t"><div class="v" id="c5">0</div><div class="l">first better, imperfect</div></div>
  <div class="t"><div class="v" id="c6">0</div><div class="l">second better, imperfect</div></div>
  <div class="t"><div class="v" id="c7">0</div><div class="l">both imperfect</div></div>
</div>
<div class="est" id="est"></div>
<div class="foot"><button id="save">Save decisions (JSON)</button>
<button id="load">Load decisions…</button><input type="file" id="file" accept=".json,application/json" hidden>
<span id="prog"></span></div>
</div></div>
<script>
const ITEMS = %ITEMS%;
const KEY = %ID%, TOTAL = %TOTAL%, PRINT = %PRINT%, DOWNLOAD = %DOWNLOAD%;
let dec = {}; try { dec = JSON.parse(localStorage.getItem(KEY) || "{}"); } catch (e) {}
// Comments per difference (owner: a hint for whoever fixes it).
let notes = {}; try { notes = JSON.parse(localStorage.getItem(KEY + ":notes") || "{}"); } catch (e) {}
let at = ITEMS.findIndex(it => !(it.n in dec)); if (at < 0) at = 0;
const $ = id => document.getElementById(id);
function esc(s) { return s.replace(/&/g,"&amp;").replace(/</g,"&lt;").replace(/>/g,"&gt;"); }
// Owner: in long readings the differing words are hard to compare; the characters that
// differ from the other reading are marked within them (a longest common subsequence;
// too long a pair keeps the words' marking only).
function keep(a, b) {
  const n = a.length, m = b.length;
  if (!n || !m || n * m > 4000000) return null;
  const dp = []; for (let i = 0; i <= n; i++) dp.push(new Uint16Array(m + 1));
  for (let i = n - 1; i >= 0; i--) for (let j = m - 1; j >= 0; j--)
    dp[i][j] = a[i] === b[j] ? dp[i+1][j+1] + 1 : Math.max(dp[i+1][j], dp[i][j+1]);
  const ka = new Array(n).fill(false), kb = new Array(m).fill(false);
  let i = 0, j = 0;
  while (i < n && j < m) {
    if (a[i] === b[j]) { ka[i++] = true; kb[j++] = true; }
    else if (dp[i+1][j] >= dp[i][j+1]) i++; else j++;
  }
  return [ka, kb];
}
function marked(s, k) {
  if (!k) return esc(s);
  let out = "", run = "", odd = false;
  const flush = () => { if (run) out += odd ? '<span class="c">' + esc(run) + "</span>" : esc(run); run = ""; };
  for (let i = 0; i < s.length; i++) { const d = !k[i]; if (d !== odd) { flush(); odd = d; } run += s[i]; }
  flush(); return out;
}
function reading(p, k) { return "… " + esc(p[0]) + " " + (p[1] ? "<mark>" + marked(p[1], k) + "</mark>" : '<span class="nothing">(nothing here)</span>') + " " + esc(p[2]) + " …"; }
function wilson(k, n) { if (!n) return [0,0,0]; const z=1.96, p=k/n, d=1+z*z/n;
  const c=(p+z*z/(2*n))/d, h=z*Math.sqrt(p*(1-p)/n+z*z/(4*n*n))/d; return [p, Math.max(0,c-h), Math.min(1,c+h)]; }
function show() {
  if (!ITEMS.length) { $("meta").textContent = "No differences."; return; }
  const it = ITEMS[at];
  $("meta").textContent = (at+1) + " of " + ITEMS.length + " · difference #" + it.n + " · " + it.kind + " · " + it.page +
    (it.size > 1 ? " · pattern " + it.pat.replace(/^[a-z ]+: /, "") + ", stands for " + Math.round(it.w) + " of its " + it.size : "");
  $("snip").innerHTML = (it.img ? '<img alt="scan" src="' + it.img + '">' : '<div class="noimg">No snippet: the words were not found on the scan.</div>') +
    (it.img2 ? '<div class="noimg">The second reading is elsewhere on the scan:</div><img alt="scan, the second reading\'s place" src="' + it.img2 + '">' : "");
  const k = keep(it.a[1] || "", it.b[1] || "") || [null, null];
  $("ra").innerHTML = reading(it.a, k[0]); $("rb").innerHTML = reading(it.b, k[1]);
  document.querySelectorAll("button[data-v]").forEach(b => b.classList.toggle("on", dec[it.n] === b.dataset.v));
  $("note").value = notes[it.n] || "";
  tally();
}
function tally() {
  const c = {"0":0,"1":0,"2":0,"3":0,"4":0,"5":0,"6":0,"7":0}; for (const k in dec) c[dec[k]]++;
  for (const v of ["0","1","2","3","4","5","6","7"]) $("c"+v).textContent = c[v];
  // Weighted: each sample stands for its pattern; the interval uses the effective number
  // of samples (Kish), so a few samples standing for many differences count as a few.
  // `first better, imperfect` counts the second as wrong, and the other way round; `both
  // imperfect` is decided, neither counted wrong.
  const W = {"1":0,"2":0,"3":0}; const ws = [];
  const as = {"1":"1","2":"2","3":"3","5":"1","6":"2","7":null};
  for (const it of ITEMS) { const v = dec[it.n]; if (v in as) { if (as[v]) W[as[v]] += it.w; ws.push(it.w); } }
  const wsum = ws.reduce((a, b) => a + b, 0), wsq = ws.reduce((a, b) => a + b*b, 0);
  const neff = wsq > 0 ? wsum * wsum / wsq : 0;
  const n = c["1"] + c["2"] + c["3"];
  const done = ITEMS.filter(it => it.n in dec).length;
  $("prog").textContent = done + " of " + ITEMS.length + " decided";
  $("bar").style.width = (ITEMS.length ? 100 * done / ITEMS.length : 0) + "%";
  $("barlabel").textContent = done + " of " + ITEMS.length + " decided (" + (ITEMS.length ? Math.round(100 * done / ITEMS.length) : 0) + " %)";
  if (!n) { $("est").innerHTML = ""; return; }
  const line = (name, kw, color) => { const p0 = wsum ? kw / wsum : 0; const [, lo, hi] = wilson(p0 * neff, neff); const p = p0;
    return "<div><b>" + name + "</b> wrong in " + Math.round(100*p) + " % of the differences (95 %: " + Math.round(100*lo) + "–" + Math.round(100*hi) +
      " %) ≈ " + Math.round(p*TOTAL) + " of " + TOTAL + " (" + Math.round(lo*TOTAL) + "–" + Math.round(hi*TOTAL) + ")</div>" +
      '<div class="bar"><div style="width:' + (100*p) + '%;background:' + color + '"></div></div>'; };
  $("est").innerHTML = line("First", W["2"] + W["3"], "var(--series-1)") + line("Second", W["1"] + W["3"], "var(--series-2)");
}
function decide(v) { if (!ITEMS.length) return; dec[ITEMS[at].n] = v; localStorage.setItem(KEY, JSON.stringify(dec));
  if (at < ITEMS.length - 1) at++; show(); }
document.querySelectorAll("button[data-v]").forEach(b => b.onclick = () => decide(b.dataset.v));
$("back").onclick = () => { if (at > 0) at--; show(); };
$("note").oninput = () => { const n = ITEMS[at].n, v = $("note").value.trim();
  if (v) notes[n] = v; else delete notes[n]; localStorage.setItem(KEY + ":notes", JSON.stringify(notes)); };
document.addEventListener("keydown", e => {
  if (e.target === $("note")) { if (e.key === "Escape") $("note").blur(); return; }
  if (e.key === "c") { e.preventDefault(); $("note").focus(); return; }
  if (["0","1","2","3","4","5","6","7"].includes(e.key)) decide(e.key);
  else if (e.key === "ArrowLeft" || e.key === "Backspace") { if (at > 0) at--; show(); }
  else if (e.key === "ArrowRight") { if (at < ITEMS.length - 1) at++; show(); } });
const NAMES = {"0":"cant_tell","1":"first","2":"second","3":"both_wrong","4":"bad_snippet",
  "5":"first_better","6":"second_better","7":"both_imperfect"};
$("save").onclick = () => {
  const byN = {}; for (const it of ITEMS) byN[it.n] = it;
  // Readings and context too: they identify the spot in a later comparison (another okra
  // version), where difference numbers have moved.
  const out = { first: %FIRSTJS%, second: %SECONDJS%, fingerprint: PRINT, differences: TOTAL,
    decisions: Object.keys(dec).map(n => ({ difference: +n, kind: byN[n] && byN[n].kind, verdict: NAMES[dec[n]],
      page: byN[n] && byN[n].page, first_reading: byN[n] && byN[n].a, second_reading: byN[n] && byN[n].b,
      comment: notes[n] || undefined })) };
  const a = document.createElement("a"); a.href = URL.createObjectURL(new Blob([JSON.stringify(out, null, 1)], {type:"application/json"}));
  a.download = DOWNLOAD; a.click(); };
$("load").onclick = () => $("file").click();
$("file").onchange = e => { const f = e.target.files[0]; if (!f) return; f.text().then(t => {
  let j; try { j = JSON.parse(t); } catch (err) { alert("Not a decisions file."); return; }
  if (j.fingerprint !== PRINT && !confirm("These decisions were saved for another comparison (other texts or another okra version). Load them anyway?")) return;
  const codes = {}; for (const k in NAMES) codes[NAMES[k]] = k;
  for (const d of j.decisions || []) {
    if (codes[d.verdict] !== undefined) dec[d.difference] = codes[d.verdict];
    if (d.comment) notes[d.difference] = d.comment;
  }
  localStorage.setItem(KEY, JSON.stringify(dec)); localStorage.setItem(KEY + ":notes", JSON.stringify(notes));
  at = ITEMS.findIndex(it => !(it.n in dec)); if (at < 0) at = 0; show(); }); e.target.value = ""; };
show();
</script></body></html>
"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequence_listing_pages() {
        assert!(sequence_page(
            "<210> 1 <211> 120 <212> DNA <400> 1 atgcgtacgt tagcatgcat"
        ));
        assert!(sequence_page(
            "SEQ ID NO: 3 atgcgtacgtta ccgtagcatgca gattacagattaca"
        ));
        let amino = "Met Ala Gly Ser ".repeat(10);
        assert!(sequence_page(&amino));
        assert!(!sequence_page(
            "The sequence of SEQ ID NO: 3 encodes a protein."
        ));
        assert!(!sequence_page(
            "A method for coating glass with a layer of silver."
        ));
    }

    #[test]
    fn decisions_are_named_after_the_document() {
        assert_eq!(
            decisions_name("EP78300185NWB1.pdf"),
            "EP78300185NWB1-pdf.decisions.json"
        );
        assert_eq!(
            decisions_name("EP78300185NWB1.XML"),
            "EP78300185NWB1-xml.decisions.json"
        );
    }

    #[test]
    fn layer_words_join_hyphens_and_drop_paragraph_numbers() {
        let b = |y: f32| [0.0, y, 10.0, y + 10.0];
        let raw = vec![
            ("[00034]".to_string(), b(0.0)),
            ("a".to_string(), b(0.0)),
            ("pos-".to_string(), b(0.0)),
            ("sible".to_string(), b(14.0)),
            ("way".to_string(), b(14.0)),
        ];
        let w: Vec<String> = layer_words(raw).into_iter().map(|x| x.0).collect();
        assert_eq!(w, ["a", "possible", "way"]);
    }

    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn the_sample_is_a_reproducible_permutation() {
        let a = pick(50, 10);
        assert_eq!(a, pick(50, 10));
        assert_eq!(a.len(), 10);
        let mut all = pick(50, 50);
        all.sort();
        assert_eq!(all, (0..50).collect::<Vec<_>>());
    }

    #[test]
    fn json_strings_are_safe_in_a_script() {
        assert_eq!(js("a\"b</script>"), "\"a\\\"b\\u003c/script\\u003e\"");
    }
}
