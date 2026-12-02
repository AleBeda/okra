//! Flowcharts and block diagrams read from a born-digital page's vector drawing (ADR-0068):
//! boxes are closed shapes with text inside (or other boxes: an outer box is a group),
//! connectors are the other lines, joined where they meet or branch, arrowheads small
//! triangles or V strokes at a connector's end. Exact where the pixel reader (`flowchart`)
//! guesses: box texts are the PDF's own, a line is a line. Each diagram goes to the figure
//! whose label (`FIG. 5`) is nearest. Pure functions on the paths and words, in pixels at the
//! OCR resolution (`raster::paths`).

use crate::pipeline::content::flowchart::{Edge, Flowchart, Node, Shape};
use crate::pipeline::ocr::Word;

/// One subpath of a vector path object, in pixels (y down).
#[derive(Debug, Clone, PartialEq)]
pub struct VPath {
    /// Its points in order (Bézier control points included).
    pub pts: Vec<(f32, f32)>,
    pub closed: bool,
    /// Has Bézier segments (a rounded box, an ellipse, a curved connector).
    pub curved: bool,
    pub filled: bool,
    /// Drawn with an outline (a box is; a label's background is only filled).
    pub stroked: bool,
}

impl VPath {
    fn bbox(&self) -> [f32; 4] {
        let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for &(x, y) in &self.pts {
            b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
        }
        b
    }

    fn is_closed(&self) -> bool {
        self.closed || (self.pts.len() > 2 && dist(self.pts[0], *self.pts.last().unwrap()) <= JOIN)
    }

    fn segments(&self) -> Vec<((f32, f32), (f32, f32))> {
        let mut s: Vec<_> = self.pts.windows(2).map(|w| (w[0], w[1])).collect();
        if self.closed && self.pts.len() > 2 {
            s.push((*self.pts.last().unwrap(), self.pts[0]));
        }
        s
    }

    fn length(&self) -> f32 {
        self.segments().iter().map(|&(a, b)| dist(a, b)).sum()
    }
}

/// Smallest box, pixels at 300 dpi (≈ 3.4 × 2.1 mm).
const MIN_BOX_W: f32 = 40.0;
const MIN_BOX_H: f32 = 25.0;
/// Pieces of a connector closer than this (pixels) meet.
const JOIN: f32 = 6.0;
/// A connector's end this near a box's outline (pixels) touches it.
const TOUCH: f32 = 12.0;
/// Largest arrowhead side, pixels (≈ 3.4 mm).
const ARROW_MAX: f32 = 40.0;
/// Fewest boxes for a diagram.
const MIN_NODES: usize = 2;
/// Two outlines overlapping this much (of the larger one's area) are one box.
const SAME_BOX: f32 = 0.85;
/// How far a branch label may be from its connector, pixels.
const LABEL_REACH: f32 = 60.0;

fn dist(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// Distance from `p` to the segment `a`–`b`.
fn to_segment(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    if len2 == 0.0 {
        return dist(p, a);
    }
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0);
    dist(p, (a.0 + t * dx, a.1 + t * dy))
}

/// Distance from `p` to the outline of the box `b` (0 on it).
fn to_outline(p: (f32, f32), b: [f32; 4]) -> f32 {
    let inside = p.0 >= b[0] && p.0 <= b[2] && p.1 >= b[1] && p.1 <= b[3];
    if inside {
        (p.0 - b[0]).min(b[2] - p.0).min(p.1 - b[1]).min(b[3] - p.1)
    } else {
        let dx = (b[0] - p.0).max(p.0 - b[2]).max(0.0);
        let dy = (b[1] - p.1).max(p.1 - b[3]).max(0.0);
        dx.hypot(dy)
    }
}

fn contains(outer: [f32; 4], inner: [f32; 4]) -> bool {
    inner[0] >= outer[0] - 1.0
        && inner[1] >= outer[1] - 1.0
        && inner[2] <= outer[2] + 1.0
        && inner[3] <= outer[3] + 1.0
        && (inner[2] - inner[0]) * (inner[3] - inner[1])
            < 0.9 * (outer[2] - outer[0]) * (outer[3] - outer[1])
}

fn centre(w: &Word) -> (f32, f32) {
    ((w.x0 + w.x1) / 2.0, (w.y0 + w.y1) / 2.0)
}

fn inside(p: (f32, f32), b: [f32; 4]) -> bool {
    p.0 > b[0] && p.0 < b[2] && p.1 > b[1] && p.1 < b[3]
}

/// The shape of a closed outline: a diamond has its corners at the middles of its box's
/// sides, a rectangle its sides along the axes, a curved outline is rounded.
fn shape(p: &VPath) -> Shape {
    if p.curved {
        return Shape::Rounded;
    }
    let b = p.bbox();
    let (mx, my) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let tol = 0.12 * (b[2] - b[0]).max(b[3] - b[1]);
    let mids = [(mx, b[1]), (b[2], my), (mx, b[3]), (b[0], my)];
    let corners: Vec<(f32, f32)> = p.pts.iter().copied().take(4).collect();
    if corners.len() == 4
        && mids
            .iter()
            .all(|&m| corners.iter().any(|&c| dist(c, m) <= tol))
    {
        Shape::Diamond
    } else {
        Shape::Rect
    }
}

/// An arrowhead: a small closed triangle (or a V of two short strokes); its tip.
/// `Some(Some(tip))` for a head whose tip its shape gives, `Some(None)` for a curved head
/// (a "stealth" arrow: tip and concave base drawn with curves) whose tip is the point
/// farthest from the connector it sits on (`detect`).
fn arrowhead(p: &VPath) -> Option<Option<(f32, f32)>> {
    let b = p.bbox();
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    if w.max(h) > ARROW_MAX || w.max(h) < 3.0 {
        return None;
    }
    if p.curved {
        // Not a round dot (a junction): its points are about equally far from its middle
        // (Bézier control points of a circle 1.14 × the radius), a head's are not.
        if !p.is_closed() {
            return None;
        }
        let c = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
        let d: Vec<f32> = p.pts.iter().map(|&q| dist(q, c)).collect();
        let (lo, hi) = d
            .iter()
            .fold((f32::MAX, 0.0f32), |(lo, hi), &x| (lo.min(x), hi.max(x)));
        return (hi >= 1.5 * lo.max(0.5)).then_some(None);
    }
    let mut v: Vec<(f32, f32)> = p.pts.clone();
    if v.len() > 1 && dist(v[0], *v.last().unwrap()) <= 1.0 {
        v.pop();
    }
    if p.is_closed() && v.len() == 3 {
        // The tip is the corner opposite the shortest side.
        let side = |i: usize| dist(v[(i + 1) % 3], v[(i + 2) % 3]);
        let i = (0..3).min_by(|&a, &b| side(a).total_cmp(&side(b)))?;
        return Some(Some(v[i]));
    }
    if !p.is_closed() && v.len() == 3 {
        // A V: two strokes of similar length meeting at an angle.
        let (a, t, c) = (v[0], v[1], v[2]);
        let (la, lc) = (dist(a, t), dist(c, t));
        let cos = ((a.0 - t.0) * (c.0 - t.0) + (a.1 - t.1) * (c.1 - t.1)) / (la * lc).max(1e-3);
        if la > 3.0 && lc > 3.0 && (la / lc).max(lc / la) < 2.0 && cos > -0.2 && cos < 0.95 {
            return Some(Some(t));
        }
    }
    None
}

/// A figure label among the words: `FIG.` / `Fig.` / `FIG` followed by its number (also
/// `FIG.5`), with the label's box.
fn figure_labels(words: &[Word]) -> Vec<(String, [f32; 4])> {
    let mut out = Vec::new();
    for (i, w) in words.iter().enumerate() {
        let up = w.text.to_uppercase();
        let Some(rest) = up.strip_prefix("FIG") else {
            continue;
        };
        let rest = rest.trim_start_matches(['.', 'S', ' ']);
        let (num, last) = if !rest.is_empty() {
            (rest.to_string(), w)
        } else if let Some(n) = words.get(i + 1) {
            (n.text.to_uppercase(), n)
        } else {
            continue;
        };
        let num = num.trim_end_matches(['.', ':', ',']);
        if num.chars().next().is_some_and(|c| c.is_ascii_digit()) && num.len() <= 5 {
            out.push((
                format!("FIG. {num}"),
                [w.x0, w.y0.min(last.y0), last.x1, w.y1.max(last.y1)],
            ));
        }
    }
    out
}

/// The diagrams on a page: each with the figure it belongs to (the nearest figure label),
/// if any. `words` are the page's words (its own text), `paths` its vector drawing.
pub fn detect(paths: &[VPath], words: &[Word]) -> Vec<(Option<String>, Flowchart)> {
    // 1. Boxes: closed outlines big enough, with text inside or other boxes inside. Not a
    // label's background (filled, no outline, `Yes`/`No` on it), and an outline drawn twice
    // (fill, then stroke; or nearly the same rectangle again) is one box.
    let mut boxes: Vec<(usize, [f32; 4], Shape)> = Vec::new();
    for (k, p) in paths.iter().enumerate() {
        if !p.is_closed() {
            continue;
        }
        let b = p.bbox();
        if b[2] - b[0] < MIN_BOX_W || b[3] - b[1] < MIN_BOX_H {
            continue;
        }
        let mine: Vec<&Word> = words.iter().filter(|w| inside(centre(w), b)).collect();
        if !p.stroked && !mine.is_empty() && mine.iter().all(|w| branch_label(&w.text)) {
            continue;
        }
        if boxes.iter().any(|(_, o, _)| overlap(*o, b) >= SAME_BOX) {
            continue;
        }
        boxes.push((k, b, shape(p)));
    }
    let has_text = |b: [f32; 4]| words.iter().any(|w| inside(centre(w), b));
    let holds_box = |b: [f32; 4]| boxes.iter().any(|(_, o, _)| *o != b && contains(b, *o));
    let boxes: Vec<(usize, [f32; 4], Shape)> = boxes
        .iter()
        .copied()
        .filter(|(_, b, _)| has_text(*b) || holds_box(*b))
        .collect();
    if boxes.len() < MIN_NODES {
        return Vec::new();
    }
    let box_paths: Vec<usize> = boxes.iter().map(|b| b.0).collect();
    let outlines: Vec<usize> = paths
        .iter()
        .enumerate()
        .filter(|(k, p)| {
            box_paths.contains(k)
                || (p.is_closed()
                    && boxes
                        .iter()
                        .any(|(_, o, _)| overlap(*o, p.bbox()) >= SAME_BOX))
        })
        .map(|(k, _)| k)
        .collect();

    // Each word goes to the innermost box around it.
    let owner = |w: &Word| -> Option<usize> {
        boxes
            .iter()
            .enumerate()
            .filter(|(_, (_, b, _))| inside(centre(w), *b))
            .min_by(|a, b| {
                let area = |b: [f32; 4]| (b[2] - b[0]) * (b[3] - b[1]);
                area(a.1.1).total_cmp(&area(b.1.1))
            })
            .map(|(i, _)| i)
    };
    let mut texts: Vec<Vec<&Word>> = vec![Vec::new(); boxes.len()];
    let mut loose: Vec<&Word> = Vec::new();
    for w in words {
        match owner(w) {
            Some(i) => texts[i].push(w),
            None => loose.push(w),
        }
    }

    // 2. Connectors and arrowheads: the other paths. A head sits on a connector's end (its
    // base there, its tip at a box or on another connector, often past the line's end).
    let mut heads: Vec<(Option<(f32, f32)>, &VPath)> = Vec::new();
    let mut lines: Vec<&VPath> = Vec::new();
    for (k, p) in paths.iter().enumerate() {
        if outlines.contains(&k) {
            continue;
        }
        if let Some(t) = arrowhead(p) {
            heads.push((t, p));
        } else if p.length() >= 8.0 && !(p.is_closed() && p.bbox()[2] - p.bbox()[0] < MIN_BOX_W) {
            lines.push(p);
        }
    }
    let near = |p: (f32, f32), l: &VPath, d: f32| {
        l.segments().iter().any(|&(s, t)| to_segment(p, s, t) <= d)
    };
    let ends = |p: &VPath| [p.pts[0], *p.pts.last().unwrap()];
    // Each head's line and tip: the line it sits on (nearest end), the tip its own point
    // farthest from that end unless its shape gives it.
    let tips: Vec<(usize, (f32, f32))> = heads
        .iter()
        .filter_map(|&(tip, head)| {
            let (line, end) = lines
                .iter()
                .enumerate()
                .flat_map(|(i, l)| ends(l).into_iter().map(move |e| (i, e)))
                .filter(|&(_, e)| head.pts.iter().any(|&q| dist(q, e) <= TOUCH * 2.0))
                .min_by(|a, b| {
                    let d = |e: (f32, f32)| {
                        head.pts
                            .iter()
                            .map(|&q| dist(q, e))
                            .fold(f32::MAX, f32::min)
                    };
                    d(a.1).total_cmp(&d(b.1))
                })?;
            let t = tip.unwrap_or_else(|| {
                head.pts
                    .iter()
                    .copied()
                    .max_by(|a, b| dist(*a, end).total_cmp(&dist(*b, end)))
                    .unwrap_or(end)
            });
            Some((line, t))
        })
        .collect();

    // Pieces that meet or branch off each other are one connector, unless one ends with an
    // arrowhead on the other: that joins its flow into the other's (a loop back).
    let n = lines.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(p: &mut [usize], i: usize) -> usize {
        let mut i = i;
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    let mut joins: Vec<(usize, usize)> = Vec::new();
    for a in 0..n {
        for b in 0..n {
            if a == b {
                continue;
            }
            for e in ends(lines[a]) {
                let arrow_here = tips
                    .iter()
                    .any(|&(l, t)| l == a && dist(t, e) <= TOUCH * 3.0 && near(t, lines[b], TOUCH));
                if arrow_here {
                    joins.push((a, b));
                } else if near(e, lines[b], JOIN) {
                    let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
                    parent[ra] = rb;
                }
            }
        }
    }
    let mut groups: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
    for i in 0..n {
        let r = find(&mut parent, i);
        groups.entry(r).or_default().push(i);
    }
    let roots: Vec<usize> = groups.keys().copied().collect();
    let group_of = |i: usize, parent: &mut Vec<usize>| find(parent, i);

    // A branch label (`Yes`, `No`) goes to the connector nearest to it.
    let mut labels_of: std::collections::HashMap<usize, String> = Default::default();
    for w in loose.iter().filter(|w| branch_label(&w.text)) {
        let c = centre(w);
        let best = (0..n)
            .map(|i| {
                let d = lines[i]
                    .segments()
                    .iter()
                    .map(|&(s, t)| to_segment(c, s, t))
                    .fold(f32::MAX, f32::min);
                (i, d)
            })
            .filter(|&(_, d)| d <= LABEL_REACH)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((i, _)) = best {
            let r = group_of(i, &mut parent);
            labels_of.entry(r).or_insert_with(|| {
                w.text
                    .trim_matches(|c: char| !c.is_alphanumeric())
                    .to_string()
            });
        }
    }

    // 3. Each connector: the boxes its ends touch, and those its arrowheads point at.
    let mut touched_of: std::collections::HashMap<usize, Vec<usize>> = Default::default();
    let mut targets_of: std::collections::HashMap<usize, Vec<usize>> = Default::default();
    for (&root, members) in &groups {
        let mut touched: Vec<usize> = Vec::new();
        let mut targets: Vec<usize> = Vec::new();
        let connector_ends: Vec<(f32, f32)> =
            members.iter().flat_map(|&m| ends(lines[m])).collect();
        for (i, (_, b, _)) in boxes.iter().enumerate() {
            // A connector inside an outer box doesn't touch the outer box.
            let at = connector_ends
                .iter()
                .any(|&e| to_outline(e, *b) <= TOUCH && !inner_box(&boxes, i, e));
            let arrow = tips.iter().any(|&(l, t)| {
                members.contains(&l) && to_outline(t, *b) <= TOUCH && !inner_box(&boxes, i, t)
            });
            if at || arrow {
                touched.push(i);
            }
            if arrow {
                targets.push(i);
            }
        }
        touched_of.insert(root, touched);
        targets_of.insert(root, targets);
    }
    let mut edges: Vec<Edge> = Vec::new();
    let edge = |from: usize, to: usize, directed: bool, label: Option<String>| Edge {
        from,
        to,
        label,
        directed,
        weak: false,
    };
    for &root in &roots {
        let touched = &touched_of[&root];
        let targets = &targets_of[&root];
        let label = labels_of.get(&root).cloned();
        match (touched.len(), targets.len()) {
            (0 | 1, _) => {}
            (2, 0) => edges.push(edge(touched[0], touched[1], false, label)),
            (_, 0) => {
                // A bus (block diagram): one plain connector to several boxes; written as
                // links between the boxes it touches, in reading order.
                let mut t = touched.clone();
                t.sort_by(|&a, &b| {
                    let (ba, bb) = (boxes[a].1, boxes[b].1);
                    ba[1].total_cmp(&bb[1]).then(ba[0].total_cmp(&bb[0]))
                });
                for w in t.windows(2) {
                    edges.push(edge(w[0], w[1], false, None));
                }
            }
            (_, _) => {
                let sources: Vec<usize> = touched
                    .iter()
                    .copied()
                    .filter(|i| !targets.contains(i))
                    .collect();
                if sources.is_empty() && targets.len() == 2 {
                    edges.push(edge(targets[0], targets[1], false, label.clone()));
                }
                for &s in &sources {
                    for &t in targets {
                        edges.push(edge(s, t, true, label.clone()));
                    }
                }
            }
        }
    }
    // A connector ending with an arrowhead on another one: its boxes lead to where the
    // other one goes (its arrowheads' boxes, else the boxes it touches).
    for &(a, b) in &joins {
        let (ra, rb) = (group_of(a, &mut parent), group_of(b, &mut parent));
        if ra == rb {
            continue;
        }
        let sources: Vec<usize> = touched_of[&ra]
            .iter()
            .copied()
            .filter(|i| !targets_of[&ra].contains(i))
            .collect();
        let onward = if targets_of[&rb].is_empty() {
            touched_of[&rb].clone()
        } else {
            targets_of[&rb].clone()
        };
        let label = labels_of.get(&ra).cloned();
        for &s in &sources {
            for &t in &onward {
                if s != t || boxes[s].2 == Shape::Diamond {
                    edges.push(edge(s, t, true, label.clone()));
                }
            }
        }
    }
    // A line between a box and a box inside it is part of the drawing, not a connector.
    edges.retain(|e| {
        !contains(boxes[e.from].1, boxes[e.to].1) && !contains(boxes[e.to].1, boxes[e.from].1)
    });
    edges.sort_by_key(|e| (e.from, e.to));
    edges.dedup_by_key(|e| (e.from, e.to));

    // 4. Diagrams: boxes linked by connectors or nested; each to its nearest figure label.
    let nb = boxes.len();
    let mut comp: Vec<usize> = (0..nb).collect();
    for e in &edges {
        let (a, b) = (find(&mut comp, e.from), find(&mut comp, e.to));
        comp[a] = b;
    }
    // Each box belongs to its innermost enclosing box only.
    let area = |b: [f32; 4]| (b[2] - b[0]) * (b[3] - b[1]);
    let parent_box: Vec<Option<usize>> = (0..nb)
        .map(|i| {
            (0..nb)
                .filter(|&o| o != i && contains(boxes[o].1, boxes[i].1))
                .min_by(|&a, &b| area(boxes[a].1).total_cmp(&area(boxes[b].1)))
        })
        .collect();
    let mut nests: Vec<(usize, Vec<usize>)> = Vec::new();
    for o in 0..nb {
        let inner: Vec<usize> = (0..nb).filter(|&i| parent_box[i] == Some(o)).collect();
        if !inner.is_empty() {
            for &i in &inner {
                let (a, b) = (find(&mut comp, o), find(&mut comp, i));
                comp[a] = b;
            }
            nests.push((o, inner));
        }
    }
    let labels = figure_labels(words);
    let mut by_root: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
    for i in 0..nb {
        let r = find(&mut comp, i);
        by_root.entry(r).or_default().push(i);
    }
    let mut out: Vec<(Option<String>, Flowchart, f32)> = Vec::new();
    for members in by_root.values() {
        let linked = members.len() >= MIN_NODES;
        if !linked {
            continue;
        }
        let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for &i in members {
            let x = boxes[i].1;
            b = [
                b[0].min(x[0]),
                b[1].min(x[1]),
                b[2].max(x[2]),
                b[3].max(x[3]),
            ];
        }
        // Patent figures have their label below: the nearest label below the diagram (and
        // across from it), else the nearest one.
        let d = |l: &[f32; 4]| to_outline(((l[0] + l[2]) / 2.0, (l[1] + l[3]) / 2.0), b);
        let below =
            |l: &[f32; 4]| (l[1] + l[3]) / 2.0 > (b[1] + b[3]) / 2.0 && l[0] < b[2] && l[2] > b[0];
        let figure = labels
            .iter()
            .filter(|l| below(&l.1))
            .min_by(|x, y| d(&x.1).total_cmp(&d(&y.1)))
            .or_else(|| labels.iter().min_by(|x, y| d(&x.1).total_cmp(&d(&y.1))))
            .map(|l| l.0.clone());
        let index: std::collections::HashMap<usize, usize> =
            members.iter().enumerate().map(|(k, &i)| (i, k)).collect();
        let nodes: Vec<Node> = members
            .iter()
            .enumerate()
            .map(|(k, &i)| {
                // In reading order, as the page's text gives them (turned text too).
                let mine = texts[i].clone();
                let text = mine
                    .iter()
                    .map(|w| w.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                let bx = boxes[i].1;
                Node {
                    id: format!("n{}", k + 1),
                    shape: boxes[i].2,
                    voted: !text.trim().is_empty(),
                    number: None,
                    text,
                    bbox: [bx[0] as u32, bx[1] as u32, bx[2] as u32, bx[3] as u32],
                }
            })
            .collect();
        let fe: Vec<Edge> = edges
            .iter()
            .filter(|e| index.contains_key(&e.from) && index.contains_key(&e.to))
            .map(|e| Edge {
                from: index[&e.from],
                to: index[&e.to],
                ..e.clone()
            })
            .collect();
        let fg: Vec<(usize, Vec<usize>)> = nests
            .iter()
            .filter(|(o, _)| index.contains_key(o))
            .map(|(o, inner)| {
                (
                    index[o],
                    inner.iter().filter_map(|i| index.get(i).copied()).collect(),
                )
            })
            .collect();
        // A diagram is boxes joined by connectors, or an outer box with boxes inside, with
        // text in at least two boxes (not a mechanical drawing's rectangles).
        // Boxes with readable text that aren't outer boxes (a screen drawn as nested frames
        // isn't a diagram, nor are boxes of rotated lettering, which the PDF gives letter by
        // letter: `p a t h t g i L`).
        let texted = nodes
            .iter()
            .enumerate()
            .filter(|(k, n)| readable(&n.text) && !fg.iter().any(|(o, _)| o == k))
            .count();
        // At least one connector: an app screen (frames with text boxes, nothing joined) is
        // not a diagram (owner: EP25914918 FIG. 25).
        // Without connectors only a device and its parts: an outer box whose inner boxes
        // are all rectangles with readable text (an app screen has rounded widgets and
        // boxes without text).
        let parts_only = !fg.is_empty()
            && nodes.iter().enumerate().all(|(k, n)| {
                fg.iter().any(|(o, _)| *o == k) || (n.shape == Shape::Rect && readable(&n.text))
            });
        if (fe.is_empty() && !parts_only) || texted < MIN_NODES {
            continue;
        }
        out.push((
            figure,
            Flowchart {
                nodes,
                edges: fe,
                groups: fg,
                exact: true,
            },
            b[1],
        ));
    }
    out.sort_by(|a, b| a.2.total_cmp(&b.2));
    out.into_iter().map(|(f, c, _)| (f, c)).collect()
}

/// How much two boxes overlap: the shared area over the larger box's.
fn overlap(a: [f32; 4], b: [f32; 4]) -> f32 {
    let w = (a[2].min(b[2]) - a[0].max(b[0])).max(0.0);
    let h = (a[3].min(b[3]) - a[1].max(b[1])).max(0.0);
    let area = |x: [f32; 4]| (x[2] - x[0]) * (x[3] - x[1]);
    w * h / area(a).max(area(b)).max(1.0)
}

/// Text a reader can use (`pub(crate)`: the NPL rule in `pipeline::page` uses it): not empty, and not mostly single letters (rotated lettering comes
/// out of the PDF one glyph at a time).
pub(crate) fn readable(t: &str) -> bool {
    let tokens: Vec<&str> = t.split_whitespace().collect();
    let single = tokens
        .iter()
        .filter(|w| w.chars().filter(|c| c.is_alphabetic()).count() == 1 && w.chars().count() == 1)
        .count();
    t.chars().any(char::is_alphanumeric) && !(tokens.len() >= 2 && 2 * single >= tokens.len())
}

/// A branch label on a decision's way out.
fn branch_label(t: &str) -> bool {
    let t = t
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase();
    matches!(t.as_str(), "yes" | "no" | "y" | "n" | "true" | "false")
}

/// Whether point `p` near box `i`'s outline lies inside one of the boxes nested in it (a
/// connector between inner boxes doesn't touch the outer one).
fn inner_box(boxes: &[(usize, [f32; 4], Shape)], i: usize, p: (f32, f32)) -> bool {
    boxes
        .iter()
        .enumerate()
        .any(|(j, (_, b, _))| j != i && contains(boxes[i].1, *b) && to_outline(p, *b) <= TOUCH)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> VPath {
        VPath {
            pts: vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)],
            closed: true,
            curved: false,
            filled: false,
            stroked: true,
        }
    }

    fn line(pts: &[(f32, f32)]) -> VPath {
        VPath {
            pts: pts.to_vec(),
            closed: false,
            curved: false,
            filled: false,
            stroked: true,
        }
    }

    /// A filled triangle pointing down with its tip at (x, y).
    fn arrow_down(x: f32, y: f32) -> VPath {
        VPath {
            pts: vec![(x - 6.0, y - 14.0), (x + 6.0, y - 14.0), (x, y)],
            closed: true,
            curved: false,
            filled: true,
            stroked: false,
        }
    }

    fn word(t: &str, x: f32, y: f32) -> Word {
        Word {
            text: t.into(),
            x0: x,
            y0: y,
            x1: x + 10.0 * t.len() as f32,
            y1: y + 20.0,
            style: Default::default(),
        }
    }

    #[test]
    fn three_steps_with_arrows_under_their_figure() {
        let paths = vec![
            rect(100.0, 100.0, 500.0, 160.0),
            rect(100.0, 260.0, 500.0, 320.0),
            rect(100.0, 420.0, 500.0, 480.0),
            line(&[(300.0, 160.0), (300.0, 258.0)]),
            arrow_down(300.0, 260.0),
            line(&[(300.0, 320.0), (300.0, 418.0)]),
            arrow_down(300.0, 420.0),
        ];
        let words = vec![
            word("Detect", 150.0, 120.0),
            word("Determine", 150.0, 280.0),
            word("Respond", 150.0, 440.0),
            word("FIG.", 260.0, 520.0),
            word("5", 310.0, 520.0),
        ];
        let found = detect(&paths, &words);
        assert_eq!(found.len(), 1);
        let (fig, f) = &found[0];
        assert_eq!(fig.as_deref(), Some("FIG. 5"));
        let texts: Vec<&str> = f.nodes.iter().map(|n| n.text.as_str()).collect();
        assert_eq!(texts, ["Detect", "Determine", "Respond"]);
        let e: Vec<(usize, usize, bool)> =
            f.edges.iter().map(|e| (e.from, e.to, e.directed)).collect();
        assert_eq!(e, [(0, 1, true), (1, 2, true)]);
        assert!(f.to_mermaid().contains("n1 --> n2"));
    }

    #[test]
    fn an_outer_box_is_a_group_and_lines_without_arrowheads_are_plain() {
        // Fig. 43: an electrode 4300 around three boxes joined by plain lines.
        let paths = vec![
            rect(50.0, 50.0, 900.0, 600.0),
            rect(100.0, 100.0, 300.0, 200.0),
            rect(400.0, 100.0, 600.0, 200.0),
            rect(700.0, 100.0, 850.0, 200.0),
            line(&[(300.0, 150.0), (400.0, 150.0)]),
            line(&[(600.0, 150.0), (700.0, 150.0)]),
        ];
        let words = vec![
            word("4300", 400.0, 500.0),
            word("4310", 150.0, 140.0),
            word("4320", 450.0, 140.0),
            word("4330", 720.0, 140.0),
            word("FIG.", 400.0, 650.0),
            word("43", 450.0, 650.0),
        ];
        let found = detect(&paths, &words);
        assert_eq!(found.len(), 1);
        let (fig, f) = &found[0];
        assert_eq!(fig.as_deref(), Some("FIG. 43"));
        assert_eq!(f.groups.len(), 1);
        assert_eq!(f.groups[0].1.len(), 3);
        assert!(f.edges.iter().all(|e| !e.directed));
        assert_eq!(f.edges.len(), 2);
        let m = f.to_mermaid();
        assert!(m.contains("subgraph n1[\"4300\"]"), "{m}");
        assert!(m.contains(" --- "), "{m}");
    }

    #[test]
    fn two_figures_on_a_sheet_are_two_diagrams() {
        let mut paths = vec![
            rect(100.0, 100.0, 400.0, 160.0),
            rect(100.0, 260.0, 400.0, 320.0),
            line(&[(250.0, 160.0), (250.0, 258.0)]),
            arrow_down(250.0, 260.0),
        ];
        let mut words = vec![
            word("A", 200.0, 120.0),
            word("B", 200.0, 280.0),
            word("FIG.", 200.0, 360.0),
            word("1", 250.0, 360.0),
        ];
        for p in paths.clone() {
            let mut q = p;
            for pt in &mut q.pts {
                pt.1 += 600.0;
            }
            paths.push(q);
        }
        words.extend([
            word("C", 200.0, 720.0),
            word("D", 200.0, 880.0),
            word("FIG.", 200.0, 960.0),
            word("2", 250.0, 960.0),
        ]);
        let found = detect(&paths, &words);
        let figs: Vec<Option<&str>> = found.iter().map(|(f, _)| f.as_deref()).collect();
        assert_eq!(figs, [Some("FIG. 1"), Some("FIG. 2")]);
    }

    #[test]
    fn shapes_and_arrowheads() {
        let diamond = VPath {
            pts: vec![
                (200.0, 100.0),
                (300.0, 150.0),
                (200.0, 200.0),
                (100.0, 150.0),
            ],
            closed: true,
            curved: false,
            filled: false,
            stroked: true,
        };
        assert_eq!(shape(&diamond), Shape::Diamond);
        assert_eq!(shape(&rect(0.0, 0.0, 100.0, 50.0)), Shape::Rect);
        assert_eq!(arrowhead(&arrow_down(50.0, 50.0)), Some(Some((50.0, 50.0))));
        let v = line(&[(44.0, 36.0), (50.0, 50.0), (56.0, 36.0)]);
        assert_eq!(arrowhead(&v), Some(Some((50.0, 50.0))));
        assert_eq!(arrowhead(&line(&[(0.0, 0.0), (0.0, 100.0)])), None);
        assert!(readable("Processing module 4320"));
        assert!(!readable("p a t h t g i L"));
        assert!(!readable(" "));
        assert!(!readable("N G I"));
        assert!(readable("A2 A1 Slave A0"));
        // A curved "stealth" head pointing down (US-style Word arrows), and a round dot.
        let stealth = VPath {
            pts: vec![
                (1271.0, 1322.0),
                (1257.0, 1294.0),
                (1265.0, 1298.0),
                (1276.0, 1298.0),
                (1284.0, 1294.0),
                (1271.0, 1322.0),
            ],
            closed: true,
            curved: true,
            filled: true,
            stroked: false,
        };
        assert_eq!(arrowhead(&stealth), Some(None));
        let dot = VPath {
            pts: vec![
                (10.0, 0.0),
                (20.0, 10.0),
                (10.0, 20.0),
                (0.0, 10.0),
                (10.0, 0.0),
            ],
            closed: true,
            curved: true,
            filled: true,
            stroked: false,
        };
        assert_eq!(arrowhead(&dot), None);
    }
}
