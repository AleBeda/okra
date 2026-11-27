//! Flowcharts on drawing sheets as mermaid (ADR-0042), best effort and opt-in: boxes are
//! large white regions enclosed by ink; their text is the OCR words inside; connectors are
//! the ink left once boxes and words are removed, an edge where a piece touches two boxes,
//! pointing to the box it meets at the top (flowcharts run downwards); merged connectors
//! only when unambiguous (one source or one target). Emitted only when the
//! result looks like a flowchart (enough boxes, mostly connected). Pure functions on the
//! page image (pixels at the OCR resolution) and the OCR words.

use crate::pipeline::layout::drawings::is_numeral;
use crate::pipeline::ocr::{PageText, Word};
use image::GrayImage;

/// Grey value below which a pixel is ink.
const INK: u8 = 128;
/// A region's pixels, (x, y).
type Pixels = Vec<(u32, u32)>;

/// Smallest enclosed area for a box, in pixels at 300 dpi (letter counters are far smaller).
const MIN_BOX_AREA: usize = 2500;
/// Smallest box size, pixels.
const MIN_BOX_SIDE: u32 = 50;
/// How far beyond a box's interior its outline reaches, pixels.
const OUTLINE: u32 = 12;
/// How near a connector must come to a box to touch it, pixels.
const TOUCH: u32 = 20;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    Rect,
    Diamond,
    Rounded,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub id: String,
    pub shape: Shape,
    pub text: String,
    /// Interior box in pixels: x0, y0, x1, y1 (exclusive).
    bbox: [u32; 4],
}

#[derive(Debug, Clone, PartialEq)]
pub struct Edge {
    pub from: usize,
    pub to: usize,
    pub label: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Flowchart {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

/// Fewest boxes and edges for a flowchart, and the share of boxes that must be connected.
const MIN_NODES: usize = 3;
const MIN_EDGES: usize = 2;
const MIN_CONNECTED: f32 = 0.6;

/// The flowchart on a page, if there is one.
pub fn detect(img: &GrayImage, text: &PageText) -> Option<Flowchart> {
    let (w, h) = img.dimensions();
    let ink: Vec<bool> = img.pixels().map(|p| p.0[0] < INK).collect();
    let words: Vec<&Word> = text
        .paragraphs
        .iter()
        .flat_map(|p| p.lines.iter().flat_map(|l| l.words.iter()))
        .collect();
    let (regions, labels) = boxes(&dilate(&ink, w, h), w, h);
    if regions.len() < MIN_NODES {
        return None;
    }
    // A word belongs to the box that owns most of the white around its letters.
    let owner = |wd: &Word| -> Option<usize> {
        let mut votes = vec![0usize; regions.len()];
        let mut white = 0;
        for y in (wd.y0.max(0.0) as u32)..(wd.y1 as u32).min(h) {
            for x in (wd.x0.max(0.0) as u32)..(wd.x1 as u32).min(w) {
                let i = (y * w + x) as usize;
                if !ink[i] {
                    white += 1;
                    if labels[i] > 0 {
                        votes[labels[i] as usize - 1] += 1;
                    }
                }
            }
        }
        let (k, v) = votes.iter().enumerate().max_by_key(|(_, v)| **v)?;
        (*v > 0 && *v * 2 >= white).then_some(k)
    };
    let owners: Vec<Option<usize>> = words.iter().map(|wd| owner(wd)).collect();
    let mut used: Vec<bool> = owners.iter().map(Option::is_some).collect();
    let mut nodes: Vec<Node> = regions
        .iter()
        .enumerate()
        .map(|(k, (bbox, shape))| {
            let mut mine: Vec<&Word> = words
                .iter()
                .zip(&owners)
                .filter(|(_, o)| **o == Some(k))
                .map(|(wd, _)| *wd)
                .collect();
            mine.sort_by(|a, b| {
                let row = |wd: &Word| (wd.y0 / 20.0) as i32;
                row(a).cmp(&row(b)).then(a.x0.total_cmp(&b.x0))
            });
            let text: Vec<&str> = mine.iter().map(|wd| wd.text.as_str()).collect();
            Node {
                id: String::new(),
                shape: *shape,
                text: text.join(" "),
                bbox: *bbox,
            }
        })
        .collect();
    // Step numbers beside boxes (`804`, `S310`) become ids.
    for (k, n) in nodes.iter_mut().enumerate() {
        let near = words
            .iter()
            .enumerate()
            .filter(|(i, wd)| !used[*i] && step_label(&wd.text) && distance(&n.bbox, wd) < 140.0);
        if let Some((i, wd)) =
            near.min_by(|a, b| distance(&n.bbox, a.1).total_cmp(&distance(&n.bbox, b.1)))
        {
            used[i] = true;
            n.id = format!("n{}", wd.text.trim_matches(|c: char| !c.is_alphanumeric()));
        } else {
            n.id = format!("b{}", k + 1);
        }
    }
    // Ids must be unique.
    for k in 0..nodes.len() {
        if nodes[..k].iter().any(|m| m.id == nodes[k].id) {
            nodes[k].id = format!("b{}", k + 1);
        }
    }

    // Connectors: ink outside the boxes (with their outlines) and the words.
    let mut rest = ink.clone();
    for (b, _) in &regions {
        clear(&mut rest, w, h, grow(b, OUTLINE, w, h));
    }
    for wd in &words {
        let b = [
            wd.x0.max(0.0) as u32,
            wd.y0.max(0.0) as u32,
            wd.x1 as u32,
            wd.y1 as u32,
        ];
        clear(&mut rest, w, h, grow(&b, 2, w, h));
    }
    let mut edges = Vec::new();
    for comp in components(&rest, w, h, true) {
        if comp.len() < 40 {
            continue;
        }
        let touched: Vec<usize> = (0..nodes.len())
            .filter(|&k| {
                let t = grow(&nodes[k].bbox, OUTLINE + TOUCH, w, h);
                comp.iter().any(|&(x, y)| within(&t, x, y))
            })
            .collect();
        if touched.len() < 2 {
            continue;
        }
        // Flowcharts run downwards: arrows enter a box at its top and leave from its
        // bottom or sides. A box the connector meets at its top is a target.
        let (heads, tails): (Vec<usize>, Vec<usize>) = touched.iter().partition(|&&k| {
            let b = nodes[k].bbox;
            let top = grow(&b, OUTLINE + TOUCH, w, h);
            comp.iter()
                .any(|&(x, y)| within(&top, x, y) && y < b[1] && x >= b[0] && x < b[2])
        });
        if std::env::var_os("OKRA_DEBUG_FLOWCHART").is_some() {
            let ids = |v: &[usize]| v.iter().map(|&k| nodes[k].id.clone()).collect::<Vec<_>>();
            eprintln!(
                "connector {} px: into {:?} from {:?}",
                comp.len(),
                ids(&heads),
                ids(&tails)
            );
        }
        // Only what is unambiguous: one arrow between two boxes, a fan-out (one source,
        // several targets) or a join (several sources, one target), each source above its
        // target. Other trees of merged connectors are left out rather than guessed.
        let above = |f: usize, t: usize| nodes[f].bbox[3] <= nodes[t].bbox[1];
        let pairs: Vec<(usize, usize)> = match (tails.len(), heads.len()) {
            (1, n) if n >= 1 => heads.iter().map(|&t| (tails[0], t)).collect(),
            (n, 1) if n >= 2 => tails.iter().map(|&f| (f, heads[0])).collect(),
            _ => Vec::new(),
        };
        // Flow goes down: a source lies above its target.
        let pairs: Vec<(usize, usize)> = pairs.into_iter().filter(|&(f, t)| above(f, t)).collect();
        for (f, t) in pairs {
            let label = (nodes[f].shape == Shape::Diamond)
                .then(|| edge_label(&words, &used, &comp, &nodes[f].bbox))
                .flatten();
            edges.push(Edge {
                from: f,
                to: t,
                label,
            });
        }
    }
    edges.sort_by_key(|e| (e.from, e.to));
    edges.dedup_by_key(|e| (e.from, e.to));
    // Boxes with neither text nor edges (circled connector letters, stray loops) go.
    let keep: Vec<bool> = (0..nodes.len())
        .map(|k| {
            nodes[k].text.chars().any(char::is_alphanumeric)
                || edges.iter().any(|e| e.from == k || e.to == k)
        })
        .collect();
    let mut index = vec![0; nodes.len()];
    let mut kept = 0;
    for k in 0..nodes.len() {
        index[k] = kept;
        kept += keep[k] as usize;
    }
    let mut k = 0;
    nodes.retain(|_| {
        k += 1;
        keep[k - 1]
    });
    for e in &mut edges {
        (e.from, e.to) = (index[e.from], index[e.to]);
    }

    let connected = (0..nodes.len())
        .filter(|&k| edges.iter().any(|e| e.from == k || e.to == k))
        .count();
    let texted = nodes.iter().filter(|n| !n.text.is_empty()).count();
    (edges.len() >= MIN_EDGES
        && connected as f32 >= MIN_CONNECTED * nodes.len() as f32
        && texted * 2 >= nodes.len())
    .then_some(Flowchart { nodes, edges })
}

impl Flowchart {
    /// The mermaid source (`flowchart TD`).
    pub fn to_mermaid(&self) -> String {
        let mut out = String::from("flowchart TD\n");
        let quote = |t: &str| t.replace('"', "#quot;");
        for n in &self.nodes {
            let t = if n.text.is_empty() {
                n.id.clone()
            } else {
                quote(&n.text)
            };
            let shape = match n.shape {
                Shape::Rect => format!("[\"{t}\"]"),
                Shape::Diamond => format!("{{\"{t}\"}}"),
                Shape::Rounded => format!("([\"{t}\"])"),
            };
            out += &format!("    {}{shape}\n", n.id);
        }
        for e in &self.edges {
            let (a, b) = (&self.nodes[e.from].id, &self.nodes[e.to].id);
            match &e.label {
                Some(l) => out += &format!("    {a} -->|{}| {b}\n", quote(l)),
                None => out += &format!("    {a} --> {b}\n"),
            }
        }
        out
    }
}

/// A step label beside a box: a reference numeral or `S310`.
fn step_label(t: &str) -> bool {
    let t = t.trim_matches(|c: char| !c.is_alphanumeric());
    is_numeral(t)
        || (t.len() >= 3 && t.starts_with(['S', 's']) && t[1..].chars().all(|c| c.is_ascii_digit()))
}

/// The label of an edge leaving a decision: `Yes`/`No` (or `Y`/`N`) near both the
/// connector and the decision box.
fn edge_label(
    words: &[&Word],
    used: &[bool],
    comp: &[(u32, u32)],
    source: &[u32; 4],
) -> Option<String> {
    let to_comp = |wd: &Word| {
        let (cx, cy) = ((wd.x0 + wd.x1) / 2.0, (wd.y0 + wd.y1) / 2.0);
        comp.iter()
            .map(|&(x, y)| (x as f32 - cx).hypot(y as f32 - cy))
            .fold(f32::MAX, f32::min)
    };
    words
        .iter()
        .enumerate()
        .filter(|(i, wd)| {
            let t = wd
                .text
                .trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase();
            !used[*i]
                && matches!(t.as_str(), "yes" | "no" | "y" | "n" | "true" | "false")
                && distance(source, wd) < 150.0
                && to_comp(wd) < 45.0
        })
        .min_by(|a, b| to_comp(a.1).total_cmp(&to_comp(b.1)))
        .map(|(_, wd)| {
            wd.text
                .trim_matches(|c: char| !c.is_alphanumeric())
                .to_string()
        })
}

/// Distance from a box to a word's centre, pixels (0 inside).
fn distance(b: &[u32; 4], wd: &Word) -> f32 {
    let (cx, cy) = ((wd.x0 + wd.x1) / 2.0, (wd.y0 + wd.y1) / 2.0);
    let dx = (b[0] as f32 - cx).max(cx - b[2] as f32).max(0.0);
    let dy = (b[1] as f32 - cy).max(cy - b[3] as f32).max(0.0);
    (dx * dx + dy * dy).sqrt()
}

fn grow(b: &[u32; 4], by: u32, w: u32, h: u32) -> [u32; 4] {
    [
        b[0].saturating_sub(by),
        b[1].saturating_sub(by),
        (b[2] + by).min(w),
        (b[3] + by).min(h),
    ]
}

fn within(b: &[u32; 4], x: u32, y: u32) -> bool {
    x >= b[0] && x < b[2] && y >= b[1] && y < b[3]
}

fn clear(mask: &mut [bool], w: u32, h: u32, b: [u32; 4]) {
    for y in b[1]..b[3].min(h) {
        for x in b[0]..b[2].min(w) {
            mask[(y * w + x) as usize] = false;
        }
    }
}

/// Ink grown by one pixel (3×3), closing small gaps in box outlines.
fn dilate(ink: &[bool], w: u32, h: u32) -> Vec<bool> {
    let (wu, hu) = (w as usize, h as usize);
    let mut out = vec![false; ink.len()];
    for y in 0..hu {
        for x in 0..wu {
            if ink[y * wu + x] {
                for yy in y.saturating_sub(1)..(y + 2).min(hu) {
                    for xx in x.saturating_sub(1)..(x + 2).min(wu) {
                        out[yy * wu + xx] = true;
                    }
                }
            }
        }
    }
    out
}

/// 4-connected components of the pixels equal to `value`, as pixel lists.
fn components(mask: &[bool], w: u32, h: u32, value: bool) -> Vec<Vec<(u32, u32)>> {
    let (wu, hu) = (w as usize, h as usize);
    let mut seen = vec![false; mask.len()];
    let mut out = Vec::new();
    let mut stack = Vec::new();
    for start in 0..mask.len() {
        if mask[start] != value || seen[start] {
            continue;
        }
        seen[start] = true;
        stack.push(start);
        let mut comp = Vec::new();
        while let Some(i) = stack.pop() {
            let (x, y) = (i % wu, i / wu);
            comp.push((x as u32, y as u32));
            let mut visit = |j: usize| {
                if mask[j] == value && !seen[j] {
                    seen[j] = true;
                    stack.push(j);
                }
            };
            if x > 0 {
                visit(i - 1);
            }
            if x + 1 < wu {
                visit(i + 1);
            }
            if y > 0 {
                visit(i - wu);
            }
            if y + 1 < hu {
                visit(i + wu);
            }
        }
        out.push(comp);
    }
    out
}

/// The boxes `detect` finds on a page (for debugging): interior boxes and shapes.
pub fn find_boxes(img: &GrayImage) -> Vec<([u32; 4], Shape)> {
    let (w, h) = img.dimensions();
    let ink: Vec<bool> = img.pixels().map(|p| p.0[0] < INK).collect();
    boxes(&dilate(&ink, w, h), w, h).0
}

/// Boxes: enclosed white regions large enough, not touching the border, not holding other
/// boxes (a frame around the whole figure); of two overlapping ones the smaller (a white
/// area enclosed by connectors spans the boxes around it). With
/// their shapes, and per pixel the box it belongs to (index + 1, 0 for none).
fn boxes(ink: &[bool], w: u32, h: u32) -> (Vec<([u32; 4], Shape)>, Vec<u32>) {
    let mut found: Vec<([u32; 4], Pixels)> = Vec::new();
    for comp in components(ink, w, h, false) {
        if comp.len() < MIN_BOX_AREA || comp.len() * 3 > (w * h) as usize {
            continue;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
        for &(x, y) in &comp {
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
        if x0 == 0 || y0 == 0 || x1 + 1 >= w || y1 + 1 >= h {
            continue;
        }
        if x1 - x0 + 1 < MIN_BOX_SIDE || y1 - y0 + 1 < MIN_BOX_SIDE / 2 {
            continue;
        }
        found.push(([x0, y0, x1 + 1, y1 + 1], comp));
    }
    let contains =
        |a: &[u32; 4], b: &[u32; 4]| a[0] <= b[0] && a[1] <= b[1] && a[2] >= b[2] && a[3] >= b[3];
    let area = |b: &[u32; 4]| ((b[2] - b[0]) * (b[3] - b[1])) as f32;
    let overlap = |a: &[u32; 4], b: &[u32; 4]| {
        let (x0, y0) = (a[0].max(b[0]), a[1].max(b[1]));
        let (x1, y1) = (a[2].min(b[2]), a[3].min(b[3]));
        if x1 <= x0 || y1 <= y0 {
            0.0
        } else {
            ((x1 - x0) * (y1 - y0)) as f32 / area(a).min(area(b))
        }
    };
    let mut keep: Vec<usize> = Vec::new();
    for (i, (b, _)) in found.iter().enumerate() {
        let worse = found.iter().enumerate().any(|(j, (c, _))| {
            j != i && (contains(b, c) || (overlap(b, c) > 0.1 && area(c) < area(b)))
        });
        if !worse {
            keep.push(i);
        }
    }
    keep.sort_by_key(|&i| (found[i].0[1], found[i].0[0]));
    let mut labels = vec![0u32; (w * h) as usize];
    let mut out = Vec::new();
    for (k, &i) in keep.iter().enumerate() {
        let (b, comp) = &found[i];
        for &(x, y) in comp {
            labels[(y * w + x) as usize] = k as u32 + 1;
        }
        out.push((*b, shape(b, comp, w)));
    }
    (out, labels)
}

/// A box's shape from how much of its corners the region fills: square corners for a
/// rectangle, empty corners (and full edge middles) for a diamond, else rounded.
fn shape(b: &[u32; 4], comp: &[(u32, u32)], w: u32) -> Shape {
    let set: std::collections::HashSet<u32> = comp.iter().map(|&(x, y)| y * w + x).collect();
    let fill = |cx: u32, cy: u32| {
        let r = 4;
        let mut n = 0;
        let mut tot = 0;
        for y in cy.saturating_sub(r)..cy + r {
            for x in cx.saturating_sub(r)..cx + r {
                tot += 1;
                if set.contains(&(y * w + x)) {
                    n += 1;
                }
            }
        }
        n as f32 / tot as f32
    };
    let inset = 6;
    let corners = [
        fill(b[0] + inset, b[1] + inset),
        fill(b[2] - inset, b[1] + inset),
        fill(b[0] + inset, b[3] - inset),
        fill(b[2] - inset, b[3] - inset),
    ];
    // A diamond fills half its bounding box, an ellipse about 0.79 (text inside lowers both).
    let fill = comp.len() as f32 / ((b[2] - b[0]) * (b[3] - b[1])) as f32;
    if corners.iter().all(|&c| c > 0.5) {
        Shape::Rect
    } else if corners.iter().all(|&c| c < 0.1) && fill < 0.6 {
        Shape::Diamond
    } else {
        Shape::Rounded
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::ocr::{Line, Paragraph};

    /// Two boxes, one above the other, joined by a vertical line with an arrowhead at the
    /// lower box, each box with a word inside, a step number beside each.
    fn sample() -> (GrayImage, PageText) {
        let mut img = GrayImage::from_pixel(600, 600, image::Luma([255]));
        let mut rect = |x0: u32, y0: u32, x1: u32, y1: u32| {
            for x in x0..x1 {
                for t in 0..3 {
                    img.put_pixel(x, y0 + t, image::Luma([0]));
                    img.put_pixel(x, y1 - 1 - t, image::Luma([0]));
                }
            }
            for y in y0..y1 {
                for t in 0..3 {
                    img.put_pixel(x0 + t, y, image::Luma([0]));
                    img.put_pixel(x1 - 1 - t, y, image::Luma([0]));
                }
            }
        };
        rect(100, 50, 500, 150);
        rect(100, 300, 500, 400);
        rect(100, 480, 500, 580);
        // Lines from box 1 to 2 and 2 to 3, arrowheads at the lower ends.
        for (y0, y1) in [(150u32, 300u32), (400, 480)] {
            for y in y0..y1 {
                for x in 298..302 {
                    img.put_pixel(x, y, image::Luma([0]));
                }
            }
            for dy in 0..20u32 {
                for x in (300 - dy)..(300 + dy) {
                    img.put_pixel(x, y1 - 20 + dy, image::Luma([0]));
                }
            }
        }
        let word = |t: &str, x0: f32, y0: f32| Word {
            text: t.into(),
            x0,
            y0,
            x1: x0 + 60.0,
            y1: y0 + 20.0,
        };
        let text = PageText {
            width: 600,
            height: 600,
            paragraphs: vec![Paragraph {
                lines: vec![Line {
                    words: vec![
                        word("Start", 250.0, 90.0),
                        word("802", 520.0, 90.0),
                        word("Check", 250.0, 340.0),
                        word("804", 520.0, 340.0),
                        word("End", 250.0, 520.0),
                    ],
                }],
            }],
        };
        (img, text)
    }

    #[test]
    fn boxes_arrows_and_mermaid() {
        let (img, text) = sample();
        let f = detect(&img, &text).expect("a flowchart");
        let texts: Vec<&str> = f.nodes.iter().map(|n| n.text.as_str()).collect();
        assert_eq!(texts, ["Start", "Check", "End"]);
        assert_eq!(f.nodes[0].id, "n802");
        assert_eq!(f.nodes[0].shape, Shape::Rect);
        let edges: Vec<(usize, usize)> = f.edges.iter().map(|e| (e.from, e.to)).collect();
        assert_eq!(edges, [(0, 1), (1, 2)]);
        let m = f.to_mermaid();
        assert!(m.starts_with("flowchart TD\n"), "{m}");
        assert!(
            m.contains("n802[\"Start\"]") && m.contains("n802 --> n804"),
            "{m}"
        );
    }

    #[test]
    fn a_page_without_boxes_has_no_flowchart() {
        let img = GrayImage::from_pixel(300, 300, image::Luma([255]));
        let text = PageText {
            width: 300,
            height: 300,
            paragraphs: vec![],
        };
        assert_eq!(detect(&img, &text), None);
    }
}
