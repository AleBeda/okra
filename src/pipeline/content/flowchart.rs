//! Flowcharts on drawing sheets as mermaid (ADR-0042), best effort and opt-in: boxes are
//! large white regions enclosed by ink; their text is the OCR words inside; connectors are
//! the ink left once boxes and words are removed, an edge where a piece touches two boxes,
//! pointing to the box it meets at the top (flowcharts run downwards); merged connectors
//! only when unambiguous (one source or one target). Emitted only when the
//! result looks like a flowchart (enough boxes, mostly connected). Pure functions on the
//! page image (pixels at the OCR resolution) and the OCR words.

use crate::pipeline::content::{arrowheads, diamonds, lines};
use crate::pipeline::ocr::{PageText, Word};
use crate::pipeline::patent::drawings::is_numeral;
use image::GrayImage;

/// Grey value below which a pixel is ink: on scans; and on a born-digital page rendered
/// from its vectors, whose hairline arrows and grey outlines come out light grey.
const INK: u8 = 128;
pub const INK_RENDERED: u8 = 200;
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
    /// A bus or network line many boxes connect to: a small circle.
    Junction,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub id: String,
    pub shape: Shape,
    pub text: String,
    /// Interior box in pixels: x0, y0, x1, y1 (exclusive).
    pub(crate) bbox: [u32; 4],
    /// Text by the white vote alone (image reader; the vector reader: any text): what the
    /// chart's acceptance looks at, before the position rule completed the wording.
    pub(crate) voted: bool,
    /// The box's number as printed beside it (`300`, `S310`), shown in the chart (owner).
    pub(crate) number: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Edge {
    pub from: usize,
    pub to: usize,
    pub label: Option<String>,
    /// An arrow (`-->`); a plain connector without an arrowhead is `---`.
    pub directed: bool,
    /// Direction only by the top rule, between two boxes: written `--->` until the writer,
    /// with the box numbers repaired, points it from the lower to the higher number
    /// (`repair::step_numbers::orient`; a column flowing upward: 320 → 322).
    pub weak: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Flowchart {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    /// Boxes drawn around other boxes (a device and its parts): (the outer box, the boxes
    /// inside), written as mermaid subgraphs.
    pub groups: Vec<(usize, Vec<usize>)>,
    /// Read from the PDF's vector shapes and text (`vflow`), not from an image and OCR.
    pub exact: bool,
}

/// Heuristics switched off for a bench comparison (ADR-0087): `OKRA_CHART_OFF=reach,…`
/// (developer use; all are on by default).
pub fn off(name: &str) -> bool {
    static OFF: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    OFF.get_or_init(|| {
        std::env::var("OKRA_CHART_OFF")
            .map(|v| v.split(',').map(|s| s.trim().to_string()).collect())
            .unwrap_or_default()
    })
    .iter()
    .any(|o| o == name)
}

/// Fewest boxes and edges for a flowchart, and the share of boxes that must be connected.
const MIN_NODES: usize = 3;
const MIN_EDGES: usize = 2;
const MIN_CONNECTED: f32 = 0.6;
/// A region between two boxes, at most this far from each (pixels), and shorter than both by
/// at least `WEDGE_INSET` at either end, is the white between two parallel arrows.
const WEDGE_GAP: u32 = 16;
const WEDGE_INSET: u32 = 10;
/// A box around other boxes: ink within this many pixels outside its white along at least
/// this share of each side.
const FRAME_REACH: u32 = 6;
const FRAMED: f32 = 0.95;

/// Whether a flowchart is clear enough for non-patent literature (owner: mermaid there only
/// for a clear diagram): at least four boxes, each with text, three quarters of them
/// connected, and at least boxes − 2 arrows (one arrow missed is common; the chart's
/// comment says the reading is uncertain).
pub fn obvious(f: &Flowchart) -> bool {
    let n = f.nodes.len();
    let mut linked = vec![false; n];
    for e in &f.edges {
        if e.from < n && e.to < n {
            linked[e.from] = true;
            linked[e.to] = true;
        }
    }
    n >= 4
        && f.edges.len() + 2 >= n
        && 4 * linked.iter().filter(|&&l| l).count() >= 3 * n
        && f.nodes.iter().all(|nd| nd.voted)
}

/// The flowchart on a scanned page, if there is one.
pub fn detect(img: &GrayImage, text: &PageText) -> Option<Flowchart> {
    detect_at(img, text, INK)
}

/// The flowchart on a page, with pixels darker than `ink` as ink (`INK_RENDERED` for a
/// born-digital page rendered from its vectors).
pub fn detect_at(img: &GrayImage, text: &PageText, ink_level: u8) -> Option<Flowchart> {
    detect_with(img, text, ink_level, &[])
}

/// As `detect_at`, with arrow labels (`Yes`, `No`) found by another reading of the page:
/// used only to label arrows out of decisions, never as box text or connector ink (a stray
/// `N` read by the sparse pass on a Korean sheet would otherwise land in a box).
pub fn detect_with(
    img: &GrayImage,
    text: &PageText,
    ink_level: u8,
    arrow_labels: &[Word],
) -> Option<Flowchart> {
    let (w, h) = img.dimensions();
    let ink: Vec<bool> = img.pixels().map(|p| p.0[0] < ink_level).collect();
    let words: Vec<&Word> = text
        .paragraphs
        .iter()
        .flat_map(|p| p.lines.iter().flat_map(|l| l.words.iter()))
        .collect();
    // The drawing's straight lines, gaps closed and text left out (`lines`).
    let lined = lines::line_mask(&ink, w as usize, h as usize, lines::Params::default());
    let geo = if off("geodiamond") {
        Vec::new()
    } else {
        diamonds::find(&ink, w as usize, h as usize)
    };
    if std::env::var_os("OKRA_DEBUG_FLOWCHART").is_some() {
        eprintln!(
            "geometric diamonds: {:?}",
            geo.iter().map(|d| d.bbox()).collect::<Vec<_>>()
        );
    }
    let (regions, labels) = {
        let from_ink = boxes(&dilate(&ink, w, h), w, h, 0.1);
        // Boxes from the straight lines alone: a decision packed with bold text, whose
        // letters cut its white inside into strips, is one region there (US8676707 Fig. 3);
        // rounded ends are no straight lines, so both are kept.
        // Dilated twice: a slanted side is marked only mostly (one-pixel steps between
        // directions); the inside must not leak through.
        let from_lines = boxes(&dilate(&dilate(&lined, w, h), w, h), w, h, 0.5);
        let merged = merge_boxes(from_ink, from_lines);
        // Decisions found by their four sides (owner: slopes 20°–50°, corners in order).
        if geo.is_empty() {
            merged
        } else {
            let added = add_diamonds(merged, &geo, &ink, w, h);
            // The white a decision's loop encloses beside it, in its bounding box's corners
            // and without a word: no box (US8676707 Fig. 3: decisions 314, 318).
            // Words of its own: not the decision's (inside the diamond), not marks OCR read
            // from arrow ink (`-`).
            let words_in = |b: &[u32; 4]| {
                words.iter().any(|wd| {
                    let (cx, cy) = ((wd.x0 + wd.x1) / 2.0, (wd.y0 + wd.y1) / 2.0);
                    wd.text.chars().any(char::is_alphanumeric)
                        && within(b, cx as u32, cy as u32)
                        && !geo.iter().any(|d| d.contains(cx, cy))
                })
            };
            let beside: Vec<bool> = added
                .0
                .iter()
                .map(|(r, shape)| {
                    *shape != Shape::Diamond
                        && !words_in(r)
                        && geo.iter().any(|d| {
                            let b = d.bbox();
                            let (x0, y0, x1, y1) = (
                                r[0].max(b[0]),
                                r[1].max(b[1]),
                                r[2].min(b[2]),
                                r[3].min(b[3]),
                            );
                            let inter = if x1 > x0 && y1 > y0 {
                                (x1 - x0) * (y1 - y0)
                            } else {
                                0
                            };
                            let (cx, cy) = ((r[0] + r[2]) as f32 / 2.0, (r[1] + r[3]) as f32 / 2.0);
                            4 * inter >= (r[2] - r[0]) * (r[3] - r[1]) && !d.contains(cx, cy)
                        })
                })
                .collect();
            drop_regions(added, &beside)
        }
    };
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
    // First by position: a word whose centre lies inside a box belongs to it (the smallest
    // such box); the white vote loses short, dense words (`TO`, `OF`) whose letters fill
    // most of their own box (US8867847 Fig. 19).
    let inside = |wd: &Word| -> Option<usize> {
        let (cx, cy) = (
            ((wd.x0 + wd.x1) / 2.0) as u32,
            ((wd.y0 + wd.y1) / 2.0) as u32,
        );
        regions
            .iter()
            .enumerate()
            .filter(|(_, (b, _))| (b[0]..b[2]).contains(&cx) && (b[1]..b[3]).contains(&cy))
            .min_by_key(|(_, (b, _))| (b[2] - b[0]) as u64 * (b[3] - b[1]) as u64)
            .map(|(k, _)| k)
    };
    let vote: Vec<Option<usize>> = words.iter().map(|wd| owner(wd)).collect();
    let owners: Vec<Option<usize>> = words
        .iter()
        .zip(&vote)
        .map(|(wd, v)| inside(wd).or(*v))
        .collect();
    // Which boxes have text by the white vote alone: the chart is accepted or rejected on
    // that, as before; the position rule only completes the wording (with it, a memory map's
    // regions had text and passed for a chart: US5913228 FIG. 4).
    // The box texts by the white vote, cleaned and ordered as before: the chart is accepted
    // or rejected on these, exactly as before the position rule (which only completes the
    // wording shown).
    let vote_text: Vec<String> = (0..regions.len())
        .map(|k| {
            let mut mine: Vec<&Word> = words
                .iter()
                .zip(&vote)
                .filter(|(_, v)| **v == Some(k))
                .map(|(wd, _)| *wd)
                .collect();
            mine.sort_by(|a, b| {
                let row = |wd: &Word| (wd.y0 / 20.0) as i32;
                row(a).cmp(&row(b)).then(a.x0.total_cmp(&b.x0))
            });
            let text: Vec<&str> = mine.iter().map(|wd| wd.text.as_str()).collect();
            box_text(&text)
        })
        .collect();
    let voted: Vec<bool> = vote_text
        .iter()
        .map(|t| t.chars().any(char::is_alphanumeric))
        .collect();
    let mut used: Vec<bool> = vote.iter().map(Option::is_some).collect();
    // Letters and digits each box has by the white vote (the off-page-connector test).
    let vote_chars: Vec<usize> = vote_text
        .iter()
        .map(|t| t.chars().filter(|c| c.is_alphanumeric()).count())
        .collect();
    let region_boxes: Vec<[u32; 4]> = regions.iter().map(|r| r.0).collect();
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
            // Lines by vertical overlap, then left to right (fixed bands split a line whose
            // words sit a few pixels apart: `SCAN STEP FINE`).
            mine.sort_by(|a, b| a.y0.total_cmp(&b.y0));
            let mut lines: Vec<Vec<&Word>> = Vec::new();
            for wd in mine {
                let mid = (wd.y0 + wd.y1) / 2.0;
                match lines.last_mut() {
                    Some(l) if l.iter().any(|o| (o.y0..o.y1).contains(&mid)) => l.push(wd),
                    _ => lines.push(vec![wd]),
                }
            }
            for l in &mut lines {
                l.sort_by(|a, b| a.x0.total_cmp(&b.x0));
            }
            // A box drawn around boxes is labelled by its title, its first line; the rest
            // is the ink of its parts' lines read as text.
            if holds_box(&region_boxes, bbox) {
                lines.truncate(1);
            }
            let mine: Vec<&Word> = lines.into_iter().flatten().collect();
            let text: Vec<&str> = mine.iter().map(|wd| wd.text.as_str()).collect();
            Node {
                id: String::new(),
                shape: *shape,
                text: box_text(&text),
                bbox: *bbox,
                voted: !vote_text[k].trim().is_empty(),
                number: None,
            }
        })
        .collect();
    // Step numbers beside boxes (`804`, `S310`) become ids: the page's words, and the sparse
    // reading's numbers where the page has no word (automatic segmentation drops small
    // isolated numbers: US6061660 Fig. 8 had none of its ten).
    let sparse: Vec<&Word> = if off("sparsenumbers") {
        Vec::new()
    } else {
        arrow_labels
            .iter()
            .filter(|s| step_label(&s.text))
            .filter(|s| {
                let (cx, cy) = ((s.x0 + s.x1) / 2.0, (s.y0 + s.y1) / 2.0);
                !words
                    .iter()
                    .any(|wd| cx >= wd.x0 && cx <= wd.x1 && cy >= wd.y0 && cy <= wd.y1)
            })
            .collect()
    };
    let mut sparse_used = vec![false; sparse.len()];
    for (k, n) in nodes.iter_mut().enumerate() {
        // (from the page's words, index, word)
        let page = words
            .iter()
            .enumerate()
            .filter(|(i, wd)| !used[*i] && step_label(&wd.text) && distance(&n.bbox, wd) < 140.0)
            .map(|(i, wd)| (true, i, *wd));
        let extra = sparse
            .iter()
            .enumerate()
            .filter(|(i, wd)| !sparse_used[*i] && distance(&n.bbox, wd) < 140.0)
            .map(|(i, wd)| (false, i, *wd));
        if let Some((own, i, wd)) = page
            .chain(extra)
            .min_by(|a, b| distance(&n.bbox, a.2).total_cmp(&distance(&n.bbox, b.2)))
        {
            if own {
                used[i] = true;
            } else {
                sparse_used[i] = true;
            }
            let number = wd
                .text
                .trim_matches(|c: char| !c.is_alphanumeric())
                .to_string();
            n.id = format!("n{number}");
            n.number = Some(number);
        } else {
            n.id = format!("b{}", k + 1);
        }
    }
    // A number printed inside the box under its text (US11836240 Fig. 16, underlined) is read
    // as the text's last word: it is the box's number (3–4 digits, or `S310`).
    if !off("numberinbox") {
        for n in nodes.iter_mut() {
            let Some((head, last)) = n.text.rsplit_once(' ') else {
                continue;
            };
            let last = last.trim_matches(|c: char| !c.is_alphanumeric());
            let long = last.chars().filter(char::is_ascii_digit).count() >= 3;
            if !(step_label(last) && long) {
                continue;
            }
            match &n.number {
                None => {
                    n.id = format!("n{last}");
                    n.number = Some(last.to_string());
                    n.text = head.trim_end().to_string();
                }
                Some(k) if k == last => n.text = head.trim_end().to_string(),
                _ => {}
            }
        }
    }
    repair_step_numbers(&mut nodes);
    // A word garbled by one letter, repaired from the page's other words (`POQINTS`).
    let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for wd in &words {
        let core = wd.text.trim_matches(|c: char| !c.is_alphanumeric());
        if !core.is_empty() {
            *counts.entry(core.to_string()).or_default() += 1;
        }
    }
    for n in nodes.iter_mut() {
        let fixed: Vec<String> = n
            .text
            .split(' ')
            .map(|w| {
                crate::pipeline::repair::fixups::page_word(w, &counts)
                    .unwrap_or_else(|| w.to_string())
            })
            .collect();
        n.text = fixed.join(" ");
    }
    // Ids must be unique.
    for k in 0..nodes.len() {
        if nodes[..k].iter().any(|m| m.id == nodes[k].id) {
            nodes[k].id = format!("b{}", k + 1);
        }
    }

    // Connectors: ink outside the boxes (with their outlines) and the words.
    // On the ink with the lines' gaps closed (a broken scan line is one connector); the
    // ink keeps the arrowheads, which the line mask drops.
    let mut rest: Vec<bool> = ink.iter().zip(&lined).map(|(&a, &b)| a || b).collect();
    for (b, _) in &regions {
        if holds_box(&region_boxes, b) {
            // A box around boxes: only its outline goes; the lines inside stay.
            let g = grow(b, OUTLINE, w, h);
            for side in [
                [g[0], g[1], g[2], b[1]],
                [g[0], b[3], g[2], g[3]],
                [g[0], g[1], b[0], g[3]],
                [b[2], g[1], g[2], g[3]],
            ] {
                clear(&mut rest, w, h, side);
            }
        } else {
            clear(&mut rest, w, h, grow(b, OUTLINE, w, h));
        }
    }
    // Not "words" that are really line pieces: OCR reads a connector as `|`, `l`, `1`.
    let glyph_like = |wd: &Word| {
        let (bw, bh) = (wd.x1 - wd.x0, wd.y1 - wd.y0);
        wd.text.chars().filter(|c| c.is_alphanumeric()).count() >= 2
            && bh < 3.0 * bw
            && bw < 25.0 * bh
    };
    // Nor "words" OCR read from a short arrow (`et`, `|et»>` between a box and a bus:
    // US11836240 Fig. 5): a straight run of ink across most of the word's width is a line,
    // which letters don't have.
    let line_through = |wd: &Word| {
        let (x0, x1) = (wd.x0.max(0.0) as u32, (wd.x1 as u32).min(w));
        let (y0, y1) = (wd.y0.max(0.0) as u32, (wd.y1 as u32).min(h));
        let need = ((x1.saturating_sub(x0)) as f32 * LINE_THROUGH) as u32;
        need >= 20
            && (y0..y1).any(|y| {
                let (mut run, mut best) = (0u32, 0u32);
                for x in x0..x1 {
                    if ink[(y * w + x) as usize] {
                        run += 1;
                        best = best.max(run);
                    } else {
                        run = 0;
                    }
                }
                best >= need
            })
    };
    for wd in words
        .iter()
        .filter(|wd| glyph_like(wd) && (off("arrowwords") || !line_through(wd)))
    {
        let b = [
            wd.x0.max(0.0) as u32,
            wd.y0.max(0.0) as u32,
            wd.x1 as u32,
            wd.y1 as u32,
        ];
        clear(&mut rest, w, h, grow(&b, 2, w, h));
    }
    let inks = Inks {
        rest: &rest,
        ink: &ink,
    };
    let (mut edges, hubs) = connect(inks, w, h, &nodes, &words, &used, arrow_labels);
    // Bus lines become nodes of their own (after the boxes).
    let (mut voted, mut vote_text, mut vote_chars) = (voted, vote_text, vote_chars);
    for hub in hubs {
        nodes.push(hub);
        voted.push(false);
        vote_text.push(String::new());
        vote_chars.push(0);
    }
    edges.extend(floating_arrows(&rest, w, h, &nodes, &edges));
    edges.sort_by_key(|e| (e.from, e.to));
    edges.dedup_by_key(|e| (e.from, e.to));
    if !off("corners") {
        // Label words: the page's own (not used for box text or numbers) and the sparse
        // reading's.
        let mut cands: Vec<&Word> = words
            .iter()
            .zip(&used)
            .filter(|(wd, u)| !**u && label_word(&wd.text))
            .map(|(wd, _)| *wd)
            .collect();
        cands.extend(arrow_labels.iter().filter(|w| label_word(&w.text)));
        corner_labels(&mut edges, &nodes, &cands);
    }
    if !off("answers") {
        complete_answers(&mut edges, &nodes);
    }
    // Boxes with neither text nor edges (circled connector letters, stray loops) go.
    // Off-page connectors (a small circle with one letter: `A`, `B`) are no steps: they go
    // with their arrows.
    let connector = |k: usize| {
        let n = &nodes[k];
        let (bw, bh) = (
            (n.bbox[2] - n.bbox[0]) as f32,
            (n.bbox[3] - n.bbox[1]) as f32,
        );
        n.shape == Shape::Rounded && bw < 1.4 * bh && vote_chars[k] < 2
    };
    edges.retain(|e| !connector(e.from) && !connector(e.to));
    // Cells of a table or grid drawn on the same sheet (a NAME/TYPE/NOTES table above the
    // chart, a dot grid beside it: US8867847 Fig. 26–28) are no steps: without arrows they
    // go, or they would sink the chart's share of connected boxes.
    // An "arrow" between two cells is a table rule (EP13817261 A2 Table 8).
    let cells: Vec<bool> = (0..nodes.len()).map(|k| grid_cell(&nodes, k)).collect();
    edges.retain(|e| !(cells[e.from] && cells[e.to]));
    let has_edge = |k: usize| edges.iter().any(|e| e.from == k || e.to == k);
    let keep: Vec<bool> = (0..nodes.len())
        .map(|k| !connector(k) && !(cells[k] && !has_edge(k)) && (voted[k] || has_edge(k)))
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

    // Boxes drawn around boxes hold them: mermaid subgraphs, each with the boxes directly
    // inside it (a nested holder holds its own).
    let bboxes: Vec<[u32; 4]> = nodes.iter().map(|n| n.bbox).collect();
    // A bus's bounding box (its lines) may enclose the boxes it joins: it holds none.
    let inside = |a: usize, b: usize| {
        a != b && nodes[b].shape != Shape::Junction && encloses(&bboxes[b], &bboxes[a])
    };
    let groups: Vec<(usize, Vec<usize>)> = (0..nodes.len())
        .filter_map(|g| {
            let members: Vec<usize> = (0..nodes.len())
                .filter(|&m| {
                    inside(m, g)
                        && !(0..nodes.len()).any(|j| j != g && inside(m, j) && inside(j, g))
                })
                .collect();
            (!members.is_empty()).then_some((g, members))
        })
        .collect();
    // A holder needs no arrow of its own, a bus no text.
    let hubs = nodes.iter().filter(|n| n.shape == Shape::Junction).count();
    let steps = nodes.len() - groups.len() - hubs;
    let connected = (0..nodes.len())
        .filter(|&k| !groups.iter().any(|g| g.0 == k))
        .filter(|&k| edges.iter().any(|e| e.from == k || e.to == k))
        .count();
    // Lone characters are no step's text: the inputs `0 1` of a multiplexer (US 6 049 854,
    // sheet 11, an adder).
    let texted = (0..vote_text.len())
        .filter(|&k| keep[k] && !vote_text[k].is_empty() && !lone_characters(&vote_text[k]))
        .count();
    (edges.len() >= MIN_EDGES
        && connected as f32 >= MIN_CONNECTED * steps as f32
        && texted * 2 >= nodes.len() - hubs)
        .then_some(Flowchart {
            nodes,
            edges,
            groups,
            exact: false,
        })
}

/// Whether a box's text is letters or digits standing alone (`0 1`).
fn lone_characters(text: &str) -> bool {
    text.split_whitespace()
        .all(|t| t.len() == 1 && t.is_ascii())
}

/// Spurs shorter than this (pixels) are pruned: arrowhead strokes and noise.
const SPUR: usize = 22;
/// How near a line end must come to a box to connect to it, pixels.
const ATTACH: u32 = OUTLINE + TOUCH + 8;
/// Boxes on one line without arrowheads that make it a bus (on a chart without decisions).
const HEADLESS_BUS: usize = 4;
/// A "word" crossed by a straight run of ink over this share of its width is a line.
const LINE_THROUGH: f32 = 0.7;
/// A junction this close to a box (pixels beyond its white) touches it.
const JUNCTION_TOUCH: u32 = OUTLINE + TOUCH;
/// A line end joins another line it points at within this many pixels straight on (and
/// this many to either side); its direction is taken from the pixel this far back.
const JOIN_REACH: i64 = 25;
const JOIN_ACROSS: i64 = 3;
const JOIN_BACK: usize = 12;

/// How close (pixels) the boxes of a table or grid sit to their neighbours.
const CELL_GAP: u32 = 16;

/// Whether box `k` is a cell of a table or grid: boxes directly beside it (within
/// `CELL_GAP`, overlapping it along that side) on at least two of its four sides.
fn grid_cell(nodes: &[Node], k: usize) -> bool {
    let b = nodes[k].bbox;
    let near = |a: u32, c: u32| a.abs_diff(c) <= CELL_GAP;
    let overlap = |a0: u32, a1: u32, c0: u32, c1: u32| a0.max(c0) < a1.min(c1);
    let mut sides = [false; 4];
    for (j, n) in nodes.iter().enumerate() {
        if j == k {
            continue;
        }
        let o = n.bbox;
        if overlap(b[1], b[3], o[1], o[3]) {
            sides[0] |= near(o[2], b[0]);
            sides[1] |= near(o[0], b[2]);
        }
        if overlap(b[0], b[2], o[0], o[2]) {
            sides[2] |= near(o[3], b[1]);
            sides[3] |= near(o[1], b[3]);
        }
    }
    sides.iter().filter(|&&s| s).count() >= 2
}

/// Box numbers OCR misread (`390` for an italic `320`), repaired from the chart's own
/// sequence (owner: consistency): top to bottom, the numbers of a column of boxes step
/// evenly (300, 310, 320 …); a number off the step whose neighbours are two steps apart is
/// the one between them.
fn repair_step_numbers(nodes: &mut [Node]) {
    let mut order: Vec<usize> = (0..nodes.len())
        .filter(|&k| {
            nodes[k]
                .number
                .as_deref()
                .is_some_and(|n| n.parse::<u32>().is_ok())
        })
        .collect();
    if order.len() < 4 {
        return;
    }
    order.sort_by_key(|&k| nodes[k].bbox[1]);
    let value =
        |k: usize, nodes: &[Node]| nodes[k].number.as_deref().unwrap().parse::<i64>().unwrap();
    // The common step between neighbours: the most frequent rise, the smallest on a tie
    // (misread numbers make big jumps; a median of all differences landed on one of them
    // when a box around boxes took its number: US8867847 Fig. 12A, 1910 for 1210).
    let mut rises: std::collections::HashMap<i64, usize> = std::collections::HashMap::new();
    for w in order.windows(2) {
        let d = value(w[1], nodes) - value(w[0], nodes);
        if d > 0 {
            *rises.entry(d).or_default() += 1;
        }
    }
    let Some(step) = rises
        .into_iter()
        .max_by_key(|&(d, n)| (n, -d))
        .map(|(d, _)| d)
    else {
        return;
    };
    for i in 1..order.len() - 1 {
        let (a, b, c) = (
            value(order[i - 1], nodes),
            value(order[i], nodes),
            value(order[i + 1], nodes),
        );
        if c - a == 2 * step && b - a != step {
            let fixed = (a + step).to_string();
            let n = &mut nodes[order[i]];
            n.id = format!("n{fixed}");
            n.number = Some(fixed);
        }
    }
}

/// A floating arrow's ends may lie this far from the boxes it joins, pixels (300 dpi).
const FLOAT_GAP: u32 = 110;

/// Arrows drawn in the gap between two boxes without touching either (USPTO drawings: a
/// column of boxes with a short `↓` between each pair, Fig. 9 of US8676707), which the line
/// tracer drops as too short: a small, thin piece of connector ink with an arrowhead lying
/// between a box above and one below it (or left and right), within both boxes' span, joins
/// them in the arrowhead's direction. Only for pairs not joined already.
fn floating_arrows(rest: &[bool], w: u32, h: u32, nodes: &[Node], have: &[Edge]) -> Vec<Edge> {
    let bboxes: Vec<[u32; 4]> = nodes.iter().map(|n| n.bbox).collect();
    let mut out: Vec<Edge> = Vec::new();
    let joined = |a: usize, b: usize, out: &[Edge]| {
        have.iter()
            .chain(out)
            .any(|e| (e.from == a && e.to == b) || (e.from == b && e.to == a))
    };
    for comp in components(rest, w, h, true) {
        if comp.len() < 20 {
            continue;
        }
        let x0 = comp.iter().map(|p| p.0).min().unwrap();
        let x1 = comp.iter().map(|p| p.0).max().unwrap() + 1;
        let y0 = comp.iter().map(|p| p.1).min().unwrap();
        let y1 = comp.iter().map(|p| p.1).max().unwrap() + 1;
        let (cw, ch) = (x1 - x0, y1 - y0);
        // At least twice as long as wide (an arrow with its head: 21 × 63 px).
        let vertical = (25..=400).contains(&ch) && cw * 2 <= ch;
        let horizontal = (25..=400).contains(&cw) && ch * 2 <= cw;
        if !vertical && !horizontal {
            continue;
        }
        let (cx, cy) = ((x0 + x1) / 2, (y0 + y1) / 2);
        // The nearest box on each side, within the gap and across the arrow's line.
        // Not a box drawn around boxes: its parts are what arrows join.
        let nearest = |before: bool| -> Option<usize> {
            nodes
                .iter()
                .enumerate()
                .filter(|(_, n)| !holds_box(&bboxes, &n.bbox))
                .filter(|(_, n)| {
                    let b = n.bbox;
                    if vertical {
                        (b[0]..b[2]).contains(&cx)
                            && if before {
                                b[3] <= y0 + 4 && y0 - b[3].min(y0) <= FLOAT_GAP
                            } else {
                                b[1] + 4 >= y1 && b[1].max(y1) - y1 <= FLOAT_GAP
                            }
                    } else {
                        (b[1]..b[3]).contains(&cy)
                            && if before {
                                b[2] <= x0 + 4 && x0 - b[2].min(x0) <= FLOAT_GAP
                            } else {
                                b[0] + 4 >= x1 && b[0].max(x1) - x1 <= FLOAT_GAP
                            }
                    }
                })
                .min_by_key(|(_, n)| {
                    let b = n.bbox;
                    match (vertical, before) {
                        (true, true) => y0.saturating_sub(b[3]),
                        (true, false) => b[1].saturating_sub(y1),
                        (false, true) => x0.saturating_sub(b[2]),
                        (false, false) => b[0].saturating_sub(x1),
                    }
                })
                .map(|(k, _)| k)
        };
        let (Some(a), Some(b)) = (nearest(true), nearest(false)) else {
            continue;
        };
        if a == b || joined(a, b, &out) {
            continue;
        }
        // The arrowhead: the end third with the wider spread of ink.
        let spread = |lo: u32, hi: u32| -> u32 {
            let pts = comp.iter().filter(|p| {
                let v = if vertical { p.1 } else { p.0 };
                (lo..hi).contains(&v)
            });
            let (mut mn, mut mx) = (u32::MAX, 0);
            for p in pts {
                let v = if vertical { p.0 } else { p.1 };
                mn = mn.min(v);
                mx = mx.max(v);
            }
            mx.saturating_sub(mn)
        };
        let (lo, hi) = if vertical { (y0, y1) } else { (x0, x1) };
        let third = (hi - lo) / 3;
        let (start, end) = (spread(lo, lo + third), spread(hi - third, hi));
        // An arrowhead is required: one end at least 8 px wide and twice as wide as the
        // other (a plain line between a screenshot's panels has none: DE102023124586A1).
        let (head, tail) = (start.max(end), start.min(end));
        if head < 8 || head < 2 * tail.max(2) {
            continue;
        }
        let backwards = start > end;
        let (from, to) = if backwards { (b, a) } else { (a, b) };
        out.push(Edge {
            from,
            to,
            label: None,
            directed: true,
            weak: false,
        });
    }
    out
}

/// Which side of a box a line meets.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Side {
    Top,
    Bottom,
    Left,
    Right,
}

/// A line end at a box.
#[derive(Debug, Clone, Copy)]
struct Contact {
    node: usize,
    side: Side,
    /// An arrowhead by the spur rule (thinned head).
    head: bool,
    /// A filled arrowhead measured on the ink (`head_toward_box`): only asked when the other
    /// rules can't tell the direction.
    solid: bool,
}

/// Edges from the connector ink `rest` (ADR-0042): thinned to a skeleton, cut into line
/// segments between ends and junctions; short spurs pruned (a junction that loses two is an
/// arrowhead tip); 4-way junctions whose branches pair up straight are crossings, not
/// connections. Line ends near a box are contacts: a target with an arrowhead or meeting
/// the box at its top, else a source. In each network of connected lines every source
/// feeds every target.
/// The images connectors are read from: `rest`, the ink outside boxes and words with the
/// lines' gaps closed (traced); `ink`, the page's ink as it is (arrowheads looked at).
struct Inks<'a> {
    rest: &'a [bool],
    ink: &'a [bool],
}

fn connect(
    inks: Inks,
    w: u32,
    h: u32,
    nodes: &[Node],
    words: &[&Word],
    used: &[bool],
    labels: &[Word],
) -> (Vec<Edge>, Vec<Node>) {
    let (wu, hu) = (w as usize, h as usize);
    let Inks { rest, ink } = inks;
    let mut sk = rest.to_vec();
    thin(&mut sk, wu, hu);
    if let Some(out) = std::env::var_os("OKRA_DEBUG_FLOWCHART_IMG") {
        // Grey: connector ink; black: its skeleton.
        let img = GrayImage::from_fn(w, h, |x, y| {
            let i = y as usize * wu + x as usize;
            image::Luma([if sk[i] {
                0
            } else if rest[i] {
                160
            } else {
                255
            }])
        });
        let _ = img.save(out);
    }
    let at = |x: usize, y: usize| x < wu && y < hu && sk[y * wu + x];
    let neighbours = |i: usize| -> Vec<usize> {
        let (x, y) = (i % wu, i / wu);
        let mut v = Vec::with_capacity(8);
        for dy in -1i64..=1 {
            for dx in -1i64..=1 {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let (nx, ny) = (x as i64 + dx, y as i64 + dy);
                if nx >= 0 && ny >= 0 && at(nx as usize, ny as usize) {
                    v.push(ny as usize * wu + nx as usize);
                }
            }
        }
        v
    };
    // Graph points: line ends (1 neighbour) and junctions (3+, clustered).
    let mut point = vec![usize::MAX; sk.len()];
    let mut points: Vec<Vec<usize>> = Vec::new();
    for i in 0..sk.len() {
        if !sk[i] || point[i] != usize::MAX {
            continue;
        }
        let d = neighbours(i).len();
        if d == 2 {
            continue;
        }
        // A junction cluster: adjacent pixels that are junctions too.
        let id = points.len();
        let mut cluster = vec![i];
        point[i] = id;
        let mut k = 0;
        while d >= 3 && k < cluster.len() {
            for n in neighbours(cluster[k]) {
                if point[n] == usize::MAX && neighbours(n).len() >= 3 {
                    point[n] = id;
                    cluster.push(n);
                }
            }
            k += 1;
        }
        points.push(cluster);
    }
    // Segments between points: (a, b, pixels from a to b).
    let mut segs: Vec<(usize, usize, Vec<usize>)> = Vec::new();
    let mut walked = vec![false; sk.len()];
    for (id, cluster) in points.iter().enumerate() {
        for &start in cluster {
            for first in neighbours(start) {
                if point[first] == id || walked[first] {
                    continue;
                }
                let mut path = vec![first];
                let (mut prev, mut cur) = (start, first);
                let end = loop {
                    if point[cur] != usize::MAX {
                        break Some(point[cur]);
                    }
                    walked[cur] = true;
                    let next = neighbours(cur)
                        .into_iter()
                        .find(|&n| n != prev && !(walked[n] && point[n] == usize::MAX));
                    match next {
                        Some(n) => {
                            path.push(n);
                            (prev, cur) = (cur, n);
                        }
                        None => break None,
                    }
                };
                if let Some(b) = end
                    && !(b == id && path.len() <= 2)
                {
                    segs.push((id, b, path));
                }
            }
        }
    }
    let centre = |id: usize| {
        let c = &points[id];
        let (sx, sy) = c.iter().fold((0, 0), |(a, b), &i| (a + i % wu, b + i / wu));
        ((sx / c.len()) as u32, (sy / c.len()) as u32)
    };
    // The smallest box a point is near; a box around boxes only near its outline (the lines
    // inside it connect its parts).
    let bboxes: Vec<[u32; 4]> = nodes.iter().map(|n| n.bbox).collect();
    let holders: Vec<bool> = bboxes.iter().map(|b| holds_box(&bboxes, b)).collect();
    let near_box = |id: usize| {
        let (x, y) = centre(id);
        let inner = |b: &[u32; 4]| {
            [
                b[0] + ATTACH,
                b[1] + ATTACH,
                b[2].saturating_sub(ATTACH),
                b[3].saturating_sub(ATTACH),
            ]
        };
        // Nor a box inside a box drawn around boxes, from outside that one: a line ending
        // just outside a device's outline joins the device, not a part near its edge.
        let reachable = |k: usize| {
            (0..nodes.len()).all(|j| {
                !(holders[j] && encloses(&bboxes[j], &bboxes[k])) || within(&bboxes[j], x, y)
            })
        };
        (0..nodes.len())
            .filter(|&k| {
                let b = &bboxes[k];
                within(&grow(b, ATTACH, w, h), x, y)
                    && !(holders[k] && within(&inner(b), x, y))
                    && (off("reach") || reachable(k))
            })
            // The box it is closest to, then the smallest (a part inside a box drawn
            // around boxes); the smallest alone took both ends of a short arrow between two
            // close boxes for the smaller one (US8676707 Fig. 3: 312 above decision 314).
            .min_by_key(|&k| {
                let b = &bboxes[k];
                let dx = (b[0] as i64 - x as i64).max(x as i64 - b[2] as i64).max(0);
                let dy = (b[1] as i64 - y as i64).max(y as i64 - b[3] as i64).max(0);
                // For a box drawn around boxes, from inside: the distance to its outline
                // (a line end beside a part, inside the device, is the part's).
                let (x, y) = (x as i64, y as i64);
                let to_outline = (x - b[0] as i64)
                    .min(b[2] as i64 - x)
                    .min(y - b[1] as i64)
                    .min(b[3] as i64 - y);
                let d = if holders[k] && dx == 0 && dy == 0 {
                    to_outline
                } else {
                    dx.max(dy)
                };
                let near = if off("nearest") { 0 } else { d };
                (near, (b[2] - b[0]) as u64 * (b[3] - b[1]) as u64)
            })
    };
    // Prune spurs: short segments to a line end that isn't at a box.
    let mut alive = vec![true; segs.len()];
    let mut spurs = vec![0usize; points.len()];
    let degree = |alive: &[bool], id: usize| {
        segs.iter()
            .zip(alive)
            .filter(|((a, b, _), l)| **l && (*a == id || *b == id))
            .count()
    };
    for _ in 0..3 {
        let mut changed = false;
        for k in 0..segs.len() {
            if !alive[k] {
                continue;
            }
            let (a, b, ref path) = segs[k];
            for (end, other) in [(a, b), (b, a)] {
                if path.len() < SPUR
                    && end != other
                    && degree(&alive, end) == 1
                    && degree(&alive, other) >= 3
                    && near_box(end).is_none()
                {
                    alive[k] = false;
                    spurs[other] += 1;
                    changed = true;
                    break;
                }
            }
        }
        if !changed {
            break;
        }
    }
    // Union the points into networks; a 4-way junction pairs its branches straight
    // through (a crossing) instead of joining them.
    let mut parent: Vec<usize> = (0..points.len() + segs.len()).collect();
    fn find(p: &mut [usize], i: usize) -> usize {
        let mut r = i;
        while p[r] != r {
            r = p[r];
        }
        let mut j = i;
        while p[j] != r {
            let n = p[j];
            p[j] = r;
            j = n;
        }
        r
    }
    let union = |p: &mut Vec<usize>, a: usize, b: usize| {
        let (ra, rb) = (find(p, a), find(p, b));
        p[ra] = rb;
    };
    // Each segment is its own element (index points.len() + k).
    let seg_el = |k: usize| points.len() + k;
    for id in 0..points.len() {
        let at_point: Vec<usize> = (0..segs.len())
            .filter(|&k| alive[k] && (segs[k].0 == id || segs[k].1 == id))
            .collect();
        let dir = |k: usize| {
            let (a, _, path) = &segs[k];
            let px = if *a == id {
                path.get(12.min(path.len() - 1))
            } else {
                path.iter().rev().nth(12.min(path.len() - 1))
            };
            let (cx, cy) = centre(id);
            px.map_or((0.0, 0.0), |&i| {
                ((i % wu) as f32 - cx as f32, (i / wu) as f32 - cy as f32)
            })
        };
        if at_point.len() == 4 {
            // Pair each branch with the most opposite one.
            let d: Vec<(f32, f32)> = at_point.iter().map(|&k| dir(k)).collect();
            let cos = |i: usize, j: usize| {
                let (a, b) = (d[i], d[j]);
                (a.0 * b.0 + a.1 * b.1) / ((a.0.hypot(a.1) * b.0.hypot(b.1)).max(1e-3))
            };
            let mut best = (1, f32::MAX);
            for j in 1..4 {
                if cos(0, j) < best.1 {
                    best = (j, cos(0, j));
                }
            }
            if best.1 < -0.8 {
                let others: Vec<usize> = (1..4).filter(|&j| j != best.0).collect();
                if cos(others[0], others[1]) < -0.8 {
                    union(&mut parent, seg_el(at_point[0]), seg_el(at_point[best.0]));
                    union(
                        &mut parent,
                        seg_el(at_point[others[0]]),
                        seg_el(at_point[others[1]]),
                    );
                    continue;
                }
            }
        }
        for &k in &at_point {
            union(&mut parent, seg_el(k), id);
        }
    }
    // A line that ends a few pixels short of another line joins it (a T-junction or a
    // merge drawn with a gap, or ending on the other line's arrowhead: US5913228 Fig. 8A,
    // the branch into 808, 812 and 816 into 818's arrow, the crossing Yes/No lines). Its
    // end, followed straight on, meets the other network's line before any box: the two
    // networks are one, and the end is no box contact.
    let mut seg_at = vec![usize::MAX; sk.len()];
    for (k, (_, _, path)) in segs.iter().enumerate() {
        if alive[k] {
            for &i in path {
                seg_at[i] = k;
            }
        }
    }
    let mut joined = vec![false; points.len()];
    for id in 0..points.len() {
        let live: Vec<usize> = (0..segs.len())
            .filter(|&k| alive[k] && (segs[k].0 == id || segs[k].1 == id))
            .collect();
        let [k] = live[..] else { continue };
        let (a, _, path) = &segs[k];
        if path.len() < SPUR {
            continue;
        }
        // The line's direction at its end, from a pixel some way back.
        let back = if *a == id {
            path[JOIN_BACK.min(path.len() - 1)]
        } else {
            path[path.len() - 1 - JOIN_BACK.min(path.len() - 1)]
        };
        let (ex, ey) = centre(id);
        let (dx, dy) = (
            ex as f32 - (back % wu) as f32,
            ey as f32 - (back / wu) as f32,
        );
        let len = dx.hypot(dy);
        if len < 1.0 {
            continue;
        }
        let (ux, uy) = (dx / len, dy / len);
        let net = find(&mut parent, seg_el(k));
        let hit = (1..=JOIN_REACH)
            .map(|t| {
                (-JOIN_ACROSS..=JOIN_ACROSS)
                    .map(|o| {
                        let x = (ex as f32 + ux * t as f32 - uy * o as f32).round();
                        let y = (ey as f32 + uy * t as f32 + ux * o as f32).round();
                        (x, y)
                    })
                    .filter(|&(x, y)| {
                        x >= 0.0 && y >= 0.0 && (x as usize) < wu && (y as usize) < hu
                    })
                    .map(|(x, y)| (x as u32, y as u32))
                    .collect::<Vec<_>>()
            })
            // Stop at a box: a line ending at a box goes no farther. Not at a box drawn
            // around boxes: a line crossing its outline (cut out with it) goes on.
            .take_while(|row| {
                !row.iter().any(|&(x, y)| {
                    (0..nodes.len()).any(|n| !holders[n] && within(&bboxes[n], x, y))
                })
            })
            .find_map(|row| {
                row.into_iter().find_map(|(x, y)| {
                    let o = seg_at[y as usize * wu + x as usize];
                    (o != usize::MAX && o != k && find(&mut parent, seg_el(o)) != net)
                        .then_some((o, (x, y)))
                })
            });
        if let Some((o, (x, y))) = hit {
            union(&mut parent, seg_el(k), seg_el(o));
            joined[id] = true;
            // Met at its own end, the other line goes on across the gap too (a line cut by
            // the outline of a box drawn around boxes): that end is no box contact either.
            for e in [segs[o].0, segs[o].1] {
                let (cx, cy) = centre(e);
                if cx.abs_diff(x) + cy.abs_diff(y) <= 2 * JOIN_ACROSS as u32 + 2 {
                    joined[e] = true;
                }
            }
        }
    }
    // Contacts: line ends at boxes.
    let mut contacts: Vec<(usize, Contact)> = Vec::new();
    // Line ends near no box, by network.
    let mut dangling: Vec<(usize, (u32, u32))> = Vec::new();
    let has_decision = nodes.iter().any(|n| n.shape == Shape::Diamond);
    // For the arrowhead diagnostic (`OKRA_DEBUG_ARROWS`): where each line end is, its side
    // and box, and whether the spur rule sees a head.
    let mut diag: Vec<Diag> = Vec::new();
    // Each contact's probe for a head, and the heads the generic kernels matched.
    let mut probes: Vec<arrowheads::Probe> = Vec::new();
    let mut found: Vec<arrowheads::Match> = Vec::new();
    for id in 0..points.len() {
        let live: Vec<usize> = (0..segs.len())
            .filter(|&k| alive[k] && (segs[k].0 == id || segs[k].1 == id))
            .collect();
        // A junction right at a box's outline touches the box too: a loop coming back into
        // the line just under the box it leaves (US8676707 Fig. 3, under 312), where the line
        // has no end of its own.
        // Only on charts with a decision: loops start at decisions; elsewhere (a memory
        // diagram, US5913228 Fig. 1) lines meeting beside boxes made a false chart.
        if live.len() >= 3 && !off("junction") && has_decision {
            let (x, y) = centre(id);
            if let Some(node) = (0..nodes.len()).find(|&k| {
                !holders[k]
                    && within(&grow(&nodes[k].bbox, JUNCTION_TOUCH, w, h), x, y)
                    && !within(&nodes[k].bbox, x, y)
            }) {
                let b = nodes[node].bbox;
                let side = if y < b[1] {
                    Side::Top
                } else if y >= b[3] {
                    Side::Bottom
                } else if x < b[0] {
                    Side::Left
                } else {
                    Side::Right
                };
                contacts.push((
                    find(&mut parent, seg_el(live[0])),
                    Contact {
                        node,
                        side,
                        head: false,
                        solid: false,
                    },
                ));
                probes.push(arrowheads::Probe {
                    end: (x, y),
                    dir: arrowheads::Dir::Down,
                    line: 3,
                    reach: 0,
                    across: 0,
                });
                diag.push((x, y, side, node, false, None, None));
            }
            continue;
        }
        if live.len() != 1 || joined[id] {
            continue;
        }
        let Some(node) = near_box(id) else {
            // A loose end: kept for the extra effort below.
            dangling.push((find(&mut parent, seg_el(live[0])), centre(id)));
            continue;
        };
        let (x, y) = centre(id);
        let b = nodes[node].bbox;
        let side = if y < b[1] {
            Side::Top
        } else if y >= b[3] {
            Side::Bottom
        } else if x < b[0] {
            Side::Left
        } else {
            Side::Right
        };
        let net = find(&mut parent, seg_el(live[0]));
        // An arrowhead thins to spurs at its tip, or (filled) to a short fork just before
        // the line end: look one short segment back too.
        let (a, b, path) = &segs[live[0]];
        let back = if *a == id { *b } else { *a };
        let spur_head = spurs[id] >= 2 || (path.len() < 2 * SPUR && spurs[back] >= 2);
        // Or a head matched on the ink by template (owner: the few styles drawing programs
        // use), pointing at the box: filled heads thin to no spurs (US8676707 Fig. 3).
        let probe = arrowheads::Probe {
            end: (x, y),
            dir: match side {
                Side::Top => arrowheads::Dir::Down,
                Side::Bottom => arrowheads::Dir::Up,
                Side::Left => arrowheads::Dir::Right,
                Side::Right => arrowheads::Dir::Left,
            },
            line: line_width(ink, wu, hu, (x, y), side),
            reach: 22,
            across: 4,
        };
        let template = arrowheads::find(ink, wu, hu, probe);
        let toward = template.is_some();
        probes.push(probe);
        contacts.push((
            net,
            Contact {
                node,
                side,
                head: spur_head || toward,
                solid: toward,
            },
        ));
        diag.push((
            x,
            y,
            side,
            node,
            spur_head,
            template.as_ref().map(|m| (m.score, m.style)),
            None,
        ));
        found.extend(template);
    }
    // The sheet's own head, learned from the heads matched well, looked for again at the
    // line ends without one (small filled heads the generic kernels fit loosely).
    if let Some(learned) = arrowheads::learn(ink, wu, hu, &found) {
        for (i, (_, c)) in contacts.iter_mut().enumerate() {
            // Its tip may lie farther ahead than the generic kernels look: their shortest
            // head fits a line end inside the learned one's body.
            let probe = arrowheads::Probe {
                reach: probes[i].reach + learned.h as i64 / 2,
                ..probes[i]
            };
            if c.solid {
                continue;
            }
            let score = arrowheads::score_learned(ink, wu, hu, probe, &learned);
            diag[i].6 = Some(score);
            if score >= arrowheads::ACCEPT_LEARNED {
                c.head = true;
                c.solid = true;
            }
        }
    }
    if let Some(out) = std::env::var_os("OKRA_DEBUG_NETS") {
        let nets: Vec<Option<usize>> = (0..segs.len())
            .map(|k| alive[k].then(|| find(&mut parent, seg_el(k))))
            .collect();
        save_nets(ink, wu, hu, &segs, &nets, nodes, &out);
    }
    if let Some(out) = std::env::var_os("OKRA_DEBUG_ARROWS") {
        save_contact_sheet(ink, wu, hu, &diag, nodes, &out);
    }
    if std::env::var_os("OKRA_DEBUG_FLOWCHART").is_some() {
        for (net, c) in &contacts {
            eprintln!(
                "net {net}: {} {:?}{}",
                nodes[c.node].id,
                c.side,
                if c.head { " head" } else { "" }
            );
        }
    }
    let mut nets: Vec<usize> = contacts.iter().map(|(n, _)| *n).collect();
    nets.sort_unstable();
    nets.dedup();
    let mut edges = Vec::new();
    let mut hubs: Vec<Node> = Vec::new();
    // Networks with arrows into boxes but no box they come from.
    let mut sourceless: Vec<(usize, Vec<usize>)> = Vec::new();
    for net in nets {
        // One contact per box and side (leftover glyph ink makes duplicates).
        let mut cs: Vec<Contact> = Vec::new();
        for (_, c) in contacts.iter().filter(|(n, _)| *n == net) {
            match cs.iter_mut().find(|d| d.node == c.node && d.side == c.side) {
                Some(d) => {
                    d.head |= c.head;
                    d.solid |= c.solid;
                }
                None => cs.push(*c),
            }
        }
        // Arrowheads decide where the network has them; else arrows enter at the top (a
        // decision may leave through its top on a loop, so the top rule comes second).
        // Heads decide where some line ends have one and some don't; heads at every end
        // leave no source (two arrows meeting, or a false head beside a real one): then the
        // top rule decides, or the network gives no arrow at all.
        let heads = cs.iter().any(|c| c.head) && !cs.iter().all(|c| c.head);
        // Without spur heads, the top rule decides when it can (some line ends enter a top,
        // some don't); when it can't (none or all do), filled heads measured on the ink do.
        let tops = cs.iter().filter(|c| c.side == Side::Top).count();
        // Heads at every end where the top rule has no answer either: arrows both ways (a
        // block diagram's data paths). Two boxes are linked without a direction; three or
        // more hang on a bus, a node of its own (US11836240 Fig. 5, bus 556).
        let mut boxes: Vec<usize> = cs.iter().map(|c| c.node).collect();
        boxes.sort_unstable();
        boxes.dedup();
        // Also a line many boxes hang on with hardly an arrowhead, on a chart without a
        // decision: a block diagram's bus (US6061660 Fig. 1), where the top rule would make
        // every box above point at every box below.
        let headless_bus = !off("headlessbus")
            && !has_decision
            && boxes.len() >= HEADLESS_BUS
            // (false heads where its stems meet boxes: at most half the ends)
            && 2 * cs.iter().filter(|c| c.head || c.solid).count() <= cs.len();
        if headless_bus
            || (boxes.len() >= 2 && cs.iter().all(|c| c.head) && (tops == 0 || tops == cs.len()))
        {
            let link = |from: usize, to: usize| Edge {
                from,
                to,
                label: None,
                directed: false,
                weak: false,
            };
            if boxes.len() == 2 {
                edges.push(link(boxes[0], boxes[1]));
            } else {
                let hub = nodes.len() + hubs.len();
                let mut bbox = [u32::MAX, u32::MAX, 0, 0];
                for (k, (_, _, path)) in segs.iter().enumerate() {
                    if alive[k] && find(&mut parent, seg_el(k)) == net {
                        for &i in path {
                            let (x, y) = ((i % wu) as u32, (i / wu) as u32);
                            bbox = [
                                bbox[0].min(x),
                                bbox[1].min(y),
                                bbox[2].max(x + 1),
                                bbox[3].max(y + 1),
                            ];
                        }
                    }
                }
                hubs.push(Node {
                    id: format!("bus{}", hubs.len() + 1),
                    shape: Shape::Junction,
                    text: String::new(),
                    bbox,
                    voted: false,
                    number: None,
                });
                edges.extend(boxes.iter().map(|&b| link(b, hub)));
            }
            continue;
        }
        let solids = cs.iter().any(|c| c.solid);
        let use_solid = !heads && solids && tops == cs.len();
        let target = |c: &Contact| {
            if heads {
                c.head
            } else if use_solid {
                c.solid
            } else {
                c.side == Side::Top
            }
        };
        let targets: Vec<usize> = cs.iter().filter(|c| target(c)).map(|c| c.node).collect();
        let sources: Vec<usize> = cs.iter().filter(|c| !target(c)).map(|c| c.node).collect();
        if sources.is_empty() && !targets.is_empty() {
            sourceless.push((net, targets.clone()));
        }
        let pixels: Vec<(u32, u32)> = segs
            .iter()
            .enumerate()
            .filter(|(k, _)| alive[*k] && find(&mut parent, seg_el(*k)) == net)
            .flat_map(|(_, (_, _, p))| p.iter().map(|&i| ((i % wu) as u32, (i / wu) as u32)))
            .collect();
        // Two boxes, direction by the top rule only: the writer may turn it by the numbers.
        let weak = !heads && !use_solid && {
            let mut n: Vec<usize> = cs.iter().map(|c| c.node).collect();
            n.sort_unstable();
            n.dedup();
            n.len() == 2
        };
        // A decision asking again (`No` back to itself, US8676707 Fig. 3: 314, 318): its
        // network leaves it on one side and comes back into it on another.
        let again = |f: usize| {
            !off("selfloop")
                && nodes[f].shape == Shape::Diamond
                && cs.iter().any(|c| c.node == f && target(c))
                && cs.iter().any(|c| c.node == f && !target(c))
        };
        for &f in &sources {
            for &t in &targets {
                if f != t || again(f) {
                    let label = (nodes[f].shape == Shape::Diamond)
                        .then(|| {
                            edge_label(words, used, &pixels, &nodes[f].bbox).or_else(|| {
                                let extra: Vec<&Word> = labels.iter().collect();
                                let free = vec![false; extra.len()];
                                edge_label(&extra, &free, &pixels, &nodes[f].bbox)
                            })
                        })
                        .flatten();
                    edges.push(Edge {
                        from: f,
                        to: t,
                        label,
                        directed: true,
                        weak,
                    });
                }
            }
        }
    }
    if !off("rescue") {
        rescue(&mut edges, &sourceless, &dangling, nodes);
    }
    (edges, hubs)
}

/// How far (pixels) from the corner an arrow leaves a decision its label may lie.
const CORNER_LABEL: f32 = 130.0;

/// A decision's unlabelled outgoing arrows labelled by the answer word next to the corner
/// they leave from (below for a target below, else the side towards the target), when exactly
/// one such word is near that corner and no other of the decision's arrows has it.
fn corner_labels(edges: &mut [Edge], nodes: &[Node], cands: &[&Word]) {
    for (k, n) in nodes.iter().enumerate() {
        if n.shape != Shape::Diamond {
            continue;
        }
        let b = n.bbox;
        let (cx, cy) = ((b[0] + b[2]) as f32 / 2.0, (b[1] + b[3]) as f32 / 2.0);
        let out: Vec<usize> = (0..edges.len())
            .filter(|&i| edges[i].from == k && edges[i].directed && edges[i].to != k)
            .collect();
        for &i in &out {
            // A loop back to the decision itself leaves from a corner its target doesn't
            // tell: the opposite answer labels it (`complete_answers`).
            if edges[i].label.is_some() || edges[i].to == k {
                continue;
            }
            let t = nodes[edges[i].to].bbox;
            let tx = (t[0] + t[2]) as f32 / 2.0;
            // The corner the arrow leaves from.
            let corner = if t[1] as f32 > cy && (tx - cx).abs() < (b[2] - b[0]) as f32 {
                (cx, b[3] as f32)
            } else if tx < cx {
                (b[0] as f32, cy)
            } else {
                (b[2] as f32, cy)
            };
            let near: Vec<&&Word> = cands
                .iter()
                .filter(|wd| {
                    let (wx, wy) = ((wd.x0 + wd.x1) / 2.0, (wd.y0 + wd.y1) / 2.0);
                    (wx - corner.0).hypot(wy - corner.1) <= CORNER_LABEL
                })
                .collect();
            let word = |wd: &Word| {
                wd.text
                    .trim_matches(|c: char| !c.is_alphanumeric())
                    .to_string()
            };
            let mut texts: Vec<String> = near.iter().map(|wd| word(wd)).collect();
            texts.sort_by_key(|t| t.to_lowercase());
            texts.dedup_by_key(|t| t.to_lowercase());
            let [ref l] = texts[..] else { continue };
            let taken = out.iter().any(|&j| {
                edges[j]
                    .label
                    .as_deref()
                    .is_some_and(|m| m.eq_ignore_ascii_case(l))
            });
            if !taken {
                edges[i].label = Some(l.clone());
            }
        }
    }
}

/// A decision's two answers (owner: a decision has one outgoing arrow per answer): when it
/// has exactly two outgoing arrows and one carries an answer (`Yes`, `N`, `True` …), the other
/// gets the opposite, written the same way (`No`, `Y`, `False`); the sparse reading often
/// finds one of the two labels only.
fn complete_answers(edges: &mut [Edge], nodes: &[Node]) {
    let opposite = |l: &str| -> Option<String> {
        let pairs = [("yes", "no"), ("y", "n"), ("true", "false")];
        let low = l.to_lowercase();
        let other = pairs.iter().find_map(|&(a, b)| {
            if low == a {
                Some(b)
            } else if low == b {
                Some(a)
            } else {
                None
            }
        })?;
        // Written like the label found: `YES` → `NO`, `Yes` → `No`, `yes` → `no`.
        Some(if l.chars().all(|c| c.is_uppercase()) {
            other.to_uppercase()
        } else if l.chars().next().is_some_and(char::is_uppercase) {
            let mut c = other.chars();
            c.next().map_or(String::new(), |f| {
                f.to_uppercase().collect::<String>() + c.as_str()
            })
        } else {
            other.to_string()
        })
    };
    for (k, n) in nodes.iter().enumerate() {
        if n.shape != Shape::Diamond {
            continue;
        }
        let out: Vec<usize> = (0..edges.len())
            .filter(|&i| edges[i].from == k && edges[i].directed)
            .collect();
        let [a, b] = out[..] else { continue };
        match (edges[a].label.clone(), edges[b].label.clone()) {
            (Some(l), None) => edges[b].label = opposite(&l),
            (None, Some(l)) => edges[a].label = opposite(&l),
            // The same answer twice (`Yes` and `y`): the single letter, the less sure
            // reading, is the other answer (US8676707 Fig. 3: 314's loop back to itself).
            (Some(l), Some(m)) if same_answer(&l, &m) && l.len() != m.len() => {
                if l.len() < m.len() {
                    edges[a].label = opposite(&m);
                } else {
                    edges[b].label = opposite(&l);
                }
            }
            _ => {}
        }
    }
}

/// Whether two answer labels say the same (`Yes`, `y`; `N`, `NO`; `true`, `T`).
fn same_answer(a: &str, b: &str) -> bool {
    let first = |s: &str| s.chars().next().map(|c| c.to_ascii_lowercase());
    label_word(a) && label_word(b) && first(a) == first(b)
}

/// How far (pixels) a loose line end may lie from a box short of an outgoing arrow for the
/// extra effort to take that box as the line's source.
const RESCUE_REACH: f32 = 3.0 * ATTACH as f32;

/// Outgoing arrows box `k` should have (owner's rule): none for an end, two for a decision
/// (one per answer), else one.
fn arrows_out(n: &Node) -> usize {
    let end = n.text.split(|c: char| !c.is_alphabetic()).any(|w| {
        matches!(
            w.to_lowercase().as_str(),
            "end" | "stop" | "return" | "returns" | "exit" | "finish" | "done"
        )
    });
    if end {
        0
    } else if n.shape == Shape::Diamond {
        2
    } else {
        1
    }
}

/// Extra effort for boxes short of outgoing arrows (owner, ADR-0089): a network with arrows
/// into boxes but no source has a loose end that stopped short of every box; one within
/// `RESCUE_REACH` of a short box, nearer to it than to any other box, makes that box the
/// source. Only short boxes are helped, so the wider reach adds no arrows elsewhere. The
/// lowest box without outgoing arrows is taken for the chart's end.
fn rescue(
    edges: &mut Vec<Edge>,
    sourceless: &[(usize, Vec<usize>)],
    dangling: &[(usize, (u32, u32))],
    nodes: &[Node],
) {
    let gap = |b: &[u32; 4], (x, y): (u32, u32)| {
        let dx = (b[0] as f32 - x as f32)
            .max(x as f32 - b[2] as f32)
            .max(0.0);
        let dy = (b[1] as f32 - y as f32)
            .max(y as f32 - b[3] as f32)
            .max(0.0);
        dx.hypot(dy)
    };
    let outgoing = |k: usize, edges: &[Edge]| {
        let mut to: Vec<usize> = edges
            .iter()
            .filter(|e| e.from == k && e.directed)
            .map(|e| e.to)
            .collect();
        to.sort_unstable();
        to.dedup();
        to.len()
    };
    let end = (0..nodes.len())
        .filter(|&k| outgoing(k, edges) == 0)
        .max_by_key(|&k| nodes[k].bbox[1]);
    let mut used: Vec<usize> = Vec::new();
    for k in 0..nodes.len() {
        if Some(k) == end || nodes[k].shape == Shape::Junction {
            continue;
        }
        let mut missing = arrows_out(&nodes[k]).saturating_sub(outgoing(k, edges));
        while missing > 0 {
            // The nearest loose end of a sourceless network, nearer to this box than to any.
            let best = dangling
                .iter()
                .filter(|(net, _)| !used.contains(net))
                .filter_map(|&(net, end)| {
                    let (_, targets) = sourceless.iter().find(|(n, _)| *n == net)?;
                    let d = gap(&nodes[k].bbox, end);
                    let nearest = (0..nodes.len()).all(|j| j == k || gap(&nodes[j].bbox, end) > d);
                    (d <= RESCUE_REACH && nearest && !targets.contains(&k))
                        .then_some((d, net, targets))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let Some((_, net, targets)) = best else { break };
            used.push(net);
            for &t in targets {
                edges.push(Edge {
                    from: k,
                    to: t,
                    label: None,
                    directed: true,
                    weak: false,
                });
            }
            missing -= 1;
        }
    }
}

/// Zhang–Suen thinning of `mask` to one-pixel lines.
fn thin(mask: &mut [bool], w: usize, h: usize) {
    if w < 3 || h < 3 {
        return;
    }
    let mut remove = Vec::new();
    loop {
        let mut changed = false;
        for step in 0..2 {
            remove.clear();
            for y in 1..h - 1 {
                for x in 1..w - 1 {
                    let i = y * w + x;
                    if !mask[i] {
                        continue;
                    }
                    // Neighbours p2..p9, clockwise from north.
                    let p = [
                        mask[i - w],
                        mask[i - w + 1],
                        mask[i + 1],
                        mask[i + w + 1],
                        mask[i + w],
                        mask[i + w - 1],
                        mask[i - 1],
                        mask[i - w - 1],
                    ];
                    let b = p.iter().filter(|&&v| v).count();
                    if !(2..=6).contains(&b) {
                        continue;
                    }
                    let a = (0..8).filter(|&k| !p[k] && p[(k + 1) % 8]).count();
                    if a != 1 {
                        continue;
                    }
                    let (n, e, s, wst) = (p[0], p[2], p[4], p[6]);
                    let ok = if step == 0 {
                        // p2·p4·p6 = 0 and p4·p6·p8 = 0
                        !e || !s || !n && !wst
                    } else {
                        // p2·p4·p8 = 0 and p2·p6·p8 = 0
                        !n || !wst || !e && !s
                    };
                    if ok {
                        remove.push(i);
                    }
                }
            }
            for &i in &remove {
                mask[i] = false;
            }
            changed |= !remove.is_empty();
        }
        if !changed {
            break;
        }
    }
}

impl Flowchart {
    /// A mermaid comment for readers (and LLMs): this is a machine reading of a drawing,
    /// with what it may have missed.
    pub fn caveat(&self) -> String {
        let unconnected = (0..self.nodes.len())
            .filter(|&k| !self.edges.iter().any(|e| e.from == k || e.to == k))
            .count();
        // A bus is no box: it has no text and is not counted.
        let textless = self
            .nodes
            .iter()
            .filter(|n| n.shape != Shape::Junction && !n.text.chars().any(char::is_alphanumeric))
            .count();
        let boxes = self
            .nodes
            .iter()
            .filter(|n| n.shape != Shape::Junction)
            .count();
        let mut doubts = Vec::new();
        if unconnected > 0 {
            doubts.push(format!("{unconnected} without an arrow"));
        }
        if textless > 0 {
            doubts.push(format!("{textless} without readable text"));
        }
        let doubts = if doubts.is_empty() {
            String::new()
        } else {
            format!(", boxes {}", doubts.join(", "))
        };
        if self.exact {
            return format!(
                "okra: flowchart read from the PDF's drawing ({} boxes, {} connectors{doubts}); box texts are the PDF's, connectors are joined from line pieces and may be wrong; check the drawing",
                boxes,
                self.edges.len()
            );
        }
        format!(
            "okra: uncertain machine reading of a flowchart drawing ({} boxes, {} arrows{doubts}); box texts are OCR, arrows may be missing or wrong, loops back are usually missing; check the drawing",
            boxes,
            self.edges.len()
        )
    }

    /// The mermaid source (`flowchart TD`).
    pub fn to_mermaid(&self) -> String {
        let mut out = String::from("flowchart TD\n");
        out += &format!("    %% {}\n", self.caveat());
        let quote = |t: &str| t.replace('"', "#quot;");
        // The printed box number first (`300: CHOOSE …`), as the drawing labels the box.
        let label = |n: &Node| match (&n.number, n.text.is_empty()) {
            (Some(k), true) => k.clone(),
            (Some(k), false) => format!("{k}: {}", quote(&n.text)),
            (None, true) => n.id.clone(),
            (None, false) => quote(&n.text),
        };
        let line = |n: &Node, indent: &str| {
            let t = label(n);
            let shape = match n.shape {
                Shape::Rect => format!("[\"{t}\"]"),
                Shape::Diamond => format!("{{\"{t}\"}}"),
                Shape::Rounded => format!("([\"{t}\"])"),
                Shape::Junction => format!("((\"{t}\"))"),
            };
            format!("{indent}{}{shape}\n", n.id)
        };
        // Outer boxes are subgraphs holding their boxes (nested ones inside theirs).
        let outer: Vec<usize> = self.groups.iter().map(|g| g.0).collect();
        let grouped: Vec<usize> = self.groups.iter().flat_map(|g| g.1.clone()).collect();
        fn group(
            f: &Flowchart,
            g: usize,
            depth: usize,
            out: &mut String,
            line: &dyn Fn(&Node, &str) -> String,
            label: &dyn Fn(&Node) -> String,
        ) {
            let indent = "    ".repeat(depth);
            let (_, members) = &f.groups[g];
            let n = &f.nodes[f.groups[g].0];
            *out += &format!("{indent}subgraph {}[\"{}\"]\n", n.id, label(n));
            for &m in members {
                match f.groups.iter().position(|h| h.0 == m) {
                    Some(h) => group(f, h, depth + 1, out, line, label),
                    None => *out += &line(&f.nodes[m], &"    ".repeat(depth + 1)),
                }
            }
            *out += &format!("{indent}end\n");
        }
        for (g, (o, _)) in self.groups.iter().enumerate() {
            if !grouped.contains(o) {
                group(self, g, 1, &mut out, &line, &label);
            }
        }
        for (k, n) in self.nodes.iter().enumerate() {
            if !outer.contains(&k) && !grouped.contains(&k) {
                out += &line(n, "    ");
            }
        }
        for e in &self.edges {
            let (a, b) = (&self.nodes[e.from].id, &self.nodes[e.to].id);
            let arrow = match (e.directed, e.weak) {
                (true, true) => "--->",
                (true, false) => "-->",
                _ => "---",
            };
            match &e.label {
                Some(l) => out += &format!("    {a} {arrow}|{}| {b}\n", quote(l)),
                None => out += &format!("    {a} {arrow} {b}\n"),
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

/// A box's step number as printed beside it (`804`, `S310`): kept from the sparse reading
/// with the arrow labels.
pub fn number_word(t: &str) -> bool {
    step_label(t)
}

/// A word that labels an arrow out of a decision: `Yes`, `No`, `Y`, `N`, `True`, `False`.
pub fn label_word(t: &str) -> bool {
    let t = t
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase();
    matches!(t.as_str(), "yes" | "no" | "y" | "n" | "true" | "false")
}

/// A line's width near its end at `end` (meeting a box on `side`): its narrowest
/// cross-section 5–40 px back along it (a short connector reaches the box it comes from
/// within that, which is wide); 3 if none is found.
fn line_width(ink: &[bool], w: usize, h: usize, end: (u32, u32), side: Side) -> usize {
    let (ux, uy): (i64, i64) = match side {
        Side::Top => (0, 1),
        Side::Bottom => (0, -1),
        Side::Left => (1, 0),
        Side::Right => (-1, 0),
    };
    let (nx, ny) = (-uy, ux);
    let at = |x: i64, y: i64| {
        x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h && ink[y as usize * w + x as usize]
    };
    let width = |t: i64| -> usize {
        let (cx, cy) = (end.0 as i64 - ux * t, end.1 as i64 - uy * t);
        let Some(c) = (-3i64..=3).find(|&o| at(cx + nx * o, cy + ny * o)) else {
            return 0;
        };
        let run = |sign: i64| {
            (1..=25)
                .take_while(|&k| at(cx + nx * (c + sign * k), cy + ny * (c + sign * k)))
                .count()
        };
        1 + run(1) + run(-1)
    };
    (5..=40).map(width).filter(|&wd| wd > 0).min().unwrap_or(3)
}

/// Network diagnostic (`OKRA_DEBUG_NETS=FILE.png`): the sheet's ink in light grey, each
/// connector network's skeleton in its own colour (thickened), boxes outlined in blue with
/// their index.
fn save_nets(
    ink: &[bool],
    w: usize,
    h: usize,
    segs: &[(usize, usize, Vec<usize>)],
    nets: &[Option<usize>],
    nodes: &[Node],
    out: &std::ffi::OsStr,
) {
    let mut img = image::RgbImage::from_fn(w as u32, h as u32, |x, y| {
        if ink[y as usize * w + x as usize] {
            image::Rgb([200, 200, 200])
        } else {
            image::Rgb([255, 255, 255])
        }
    });
    let colour = |net: usize| {
        // Well-separated hues from the network's number.
        let hue = (net as f32 * 0.618_034).fract() * 6.0;
        let (i, f) = (hue as u32, hue.fract());
        let (a, b) = ((255.0 * (1.0 - f)) as u8, (255.0 * f) as u8);
        let rgb = match i {
            0 => [230, b, 0],
            1 => [a, 200, 0],
            2 => [0, 200, b],
            3 => [0, a, 230],
            4 => [b, 0, 230],
            _ => [230, 0, a],
        };
        image::Rgb(rgb)
    };
    for ((_, _, path), net) in segs.iter().zip(nets) {
        let Some(net) = net else { continue };
        for &i in path {
            let (x, y) = ((i % w) as i64, (i / w) as i64);
            for dy in -2..=2 {
                for dx in -2..=2 {
                    let (px, py) = (x + dx, y + dy);
                    if px >= 0 && py >= 0 && (px as usize) < w && (py as usize) < h {
                        img.put_pixel(px as u32, py as u32, colour(*net));
                    }
                }
            }
        }
    }
    for n in nodes {
        let [x0, y0, x1, y1] = n.bbox;
        for x in x0..x1.min(w as u32) {
            for y in [y0, y1.saturating_sub(1)] {
                img.put_pixel(x, y.min(h as u32 - 1), image::Rgb([40, 90, 230]));
            }
        }
        for y in y0..y1.min(h as u32) {
            for x in [x0, x1.saturating_sub(1)] {
                img.put_pixel(x.min(w as u32 - 1), y, image::Rgb([40, 90, 230]));
            }
        }
    }
    let _ = img.save(out);
}

/// One line end at a box, for the arrowhead diagnostic: where, side, box, the spur rule's
/// verdict, the template match (score, style) and the sheet's learned head's score.
type Diag = (
    u32,
    u32,
    Side,
    usize,
    bool,
    Option<(f32, arrowheads::Style)>,
    Option<f32>,
);

/// Arrowhead diagnostic: a sheet of 80 × 80 px crops of the ink around each line end at a
/// box, ten to a row, framed green where a template matches, orange where the sheet's learned
/// head does, blue where only the spur rule finds a head, grey where none; written
/// as PNG to `out`, with a text file beside it listing each crop's side and box.
fn save_contact_sheet(
    ink: &[bool],
    w: usize,
    h: usize,
    diag: &[Diag],
    nodes: &[Node],
    out: &std::ffi::OsStr,
) {
    const C: u32 = 80;
    let cols = 10u32;
    let rows = (diag.len() as u32).div_ceil(cols).max(1);
    let mut img =
        image::RgbImage::from_pixel(cols * (C + 4), rows * (C + 4), image::Rgb([255, 255, 255]));
    let mut notes = String::new();
    for (k, &(x, y, side, node, head, template, learned)) in diag.iter().enumerate() {
        let toward = template.is_some();
        let (ox, oy) = ((k as u32 % cols) * (C + 4), (k as u32 / cols) * (C + 4));
        let frame = match (head, toward, learned >= Some(arrowheads::ACCEPT_LEARNED)) {
            (_, true, _) => image::Rgb([30, 170, 60]),
            (_, _, true) => image::Rgb([240, 140, 20]),
            (true, false, _) => image::Rgb([40, 90, 230]),
            _ => image::Rgb([170, 170, 170]),
        };
        for i in 0..C + 4 {
            for (px, py) in [
                (ox + i, oy),
                (ox + i, oy + C + 3),
                (ox, oy + i),
                (ox + C + 3, oy + i),
            ] {
                img.put_pixel(px, py, frame);
            }
        }
        for dy in 0..C {
            for dx in 0..C {
                let (sx, sy) = (
                    x as i64 + dx as i64 - C as i64 / 2,
                    y as i64 + dy as i64 - C as i64 / 2,
                );
                if sx >= 0
                    && sy >= 0
                    && (sx as usize) < w
                    && (sy as usize) < h
                    && ink[sy as usize * w + sx as usize]
                {
                    img.put_pixel(ox + 2 + dx, oy + 2 + dy, image::Rgb([0, 0, 0]));
                }
            }
        }
        // The line end itself: a red dot.
        img.put_pixel(ox + 2 + C / 2, oy + 2 + C / 2, image::Rgb([230, 30, 30]));
        notes.push_str(&format!(
            "{k}: {} {side:?}{}{}{}\n",
            nodes[node].id,
            if head { " spur-head" } else { "" },
            template.map_or(String::new(), |(sc, st)| format!(" head {st:?} {sc:.2}")),
            learned.map_or(String::new(), |sc| format!(" learned {sc:.2}"))
        ));
    }
    let _ = img.save(out);
    let _ = std::fs::write(std::path::Path::new(out).with_extension("txt"), notes);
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
            !used[*i] && label_word(&t) && distance(source, wd) < 150.0 && to_comp(wd) < 45.0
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

/// Whether `outer` contains `inner` (bounding boxes).
fn encloses(outer: &[u32; 4], inner: &[u32; 4]) -> bool {
    outer != inner
        && outer[0] <= inner[0]
        && outer[1] <= inner[1]
        && outer[2] >= inner[2]
        && outer[3] >= inner[3]
}

/// Whether box `b` is drawn around another of `boxes`.
fn holds_box(boxes: &[[u32; 4]], b: &[u32; 4]) -> bool {
    boxes.iter().any(|c| encloses(b, c))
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

/// A box's words without the debris OCR makes of its corners and edges: brackets at word
/// edges (`[Read`, `Tablet}`) and lone bracket-like tokens at either end (`[ }`, `L J`).
fn box_text(words: &[&str]) -> String {
    const EDGE: &[char] = &['[', ']', '{', '}', '|'];
    let lone = |w: &str| w.chars().count() <= 1 && w.chars().all(|c| "[]{}()|LJ".contains(c));
    let mut v: Vec<String> = words
        .iter()
        .map(|w| {
            let t = w.trim_start_matches(EDGE).trim_end_matches(EDGE);
            if t.is_empty() {
                w.to_string()
            } else {
                t.to_string()
            }
        })
        .collect();
    while v.first().is_some_and(|w| lone(w)) {
        v.remove(0);
    }
    while v.last().is_some_and(|w| lone(w)) {
        v.pop();
    }
    v.join(" ")
}

/// The boxes `detect` finds on a page (for debugging): interior boxes and shapes.
pub fn find_boxes(img: &GrayImage) -> Vec<([u32; 4], Shape)> {
    let (w, h) = img.dimensions();
    let ink: Vec<bool> = img.pixels().map(|p| p.0[0] < INK).collect();
    boxes(&dilate(&ink, w, h), w, h, 0.1).0
}

/// Boxes: enclosed white regions large enough, not touching the border, not holding other
/// boxes (a frame around the whole figure); of two overlapping ones the smaller (a white
/// area enclosed by connectors spans the boxes around it). With
/// their shapes, and per pixel the box it belongs to (index + 1, 0 for none).
/// `max_overlap`: how much a box's bounding box may overlap a smaller region's before it
/// gives way to it (0.1 on the ink; 0.5 on the line mask, where a diamond's bounding box
/// overlaps the white a loop line encloses beside it: US8676707 Fig. 3).
fn boxes(ink: &[bool], w: u32, h: u32, max_overlap: f32) -> (Vec<([u32; 4], Shape)>, Vec<u32>) {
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
    // The white between two parallel arrows joining two boxes (a request and its response) is
    // closed by the boxes' sides: a region wedged between two boxes, touching each, and
    // shorter than both across the arrows, is no box (US12008727 Fig. 3).
    let between = |b: &[u32; 4]| {
        let wedged = |lo: usize, hi: usize| {
            let (a0, a1, c0, c1) = (lo, lo + 2, hi, hi + 2);
            let touches = |far: u32, near: u32| far <= near && near - far <= WEDGE_GAP;
            let shorter =
                |c: &[u32; 4]| c[c0] + WEDGE_INSET <= b[c0] && b[c1] + WEDGE_INSET <= c[c1];
            found
                .iter()
                .any(|(c, _)| touches(c[a1], b[a0]) && shorter(c))
                && found
                    .iter()
                    .any(|(c, _)| touches(b[a1], c[a0]) && shorter(c))
        };
        // Side by side (arrows across), or one above the other (arrows down).
        wedged(0, 1) || wedged(1, 0)
    };
    // A region holding other boxes is the white inside a box drawn around them (a device and
    // its parts: US11836240 Fig. 5) when its bounding box is outlined all round; the white a
    // loop line encloses is bounded partly by other boxes and lines, with gaps between them.
    let framed = |b: &[u32; 4]| {
        let ink_near = |x: u32, y: u32, dx: i64, dy: i64| {
            (1..=FRAME_REACH as i64).any(|t| {
                let (px, py) = (x as i64 + dx * t, y as i64 + dy * t);
                px >= 0
                    && py >= 0
                    && (px as u32) < w
                    && (py as u32) < h
                    && ink[(py as u32 * w + px as u32) as usize]
            })
        };
        let share = |n: u32, hit: &dyn Fn(u32) -> bool| {
            (0..n).filter(|&t| hit(t)).count() as f32 / n.max(1) as f32
        };
        let (bw, bh) = (b[2] - b[0], b[3] - b[1]);
        [
            share(bw, &|t| ink_near(b[0] + t, b[1], 0, -1)),
            share(bw, &|t| ink_near(b[0] + t, b[3] - 1, 0, 1)),
            share(bh, &|t| ink_near(b[0], b[1] + t, -1, 0)),
            share(bh, &|t| ink_near(b[2] - 1, b[1] + t, 1, 0)),
        ]
        .iter()
        .all(|&f| f >= FRAMED)
    };
    let mut keep: Vec<usize> = Vec::new();
    for (i, (b, _)) in found.iter().enumerate() {
        let holder = found
            .iter()
            .enumerate()
            .any(|(j, (c, _))| j != i && contains(b, c))
            && framed(b);
        let worse = found.iter().enumerate().any(|(j, (c, _))| {
            j != i
                && !(holder && contains(b, c))
                && (contains(b, c) || (overlap(b, c) > max_overlap && area(c) < area(b)))
        });
        if !worse && !between(b) {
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

/// Boxes found on the ink, completed by decisions found on its straight lines alone: a line
/// diamond
/// that no ink box overlaps is added, and replaces the ink boxes it contains (the strips of
/// a decision cut by its text); one that partly overlaps an ink box is left out. The label
/// image (box index + 1 per pixel of its white inside) is rebuilt for the merged list.
type Found = (Vec<([u32; 4], Shape)>, Vec<u32>);
fn merge_boxes(ink: Found, lined: Found) -> Found {
    let (a, la) = ink;
    let (b, lb) = lined;
    let inside =
        |o: &[u32; 4], n: &[u32; 4]| o[0] >= n[0] && o[1] >= n[1] && o[2] <= n[2] && o[3] <= n[3];
    let overlaps =
        |o: &[u32; 4], n: &[u32; 4]| o[0] < n[2] && n[0] < o[2] && o[1] < n[3] && n[1] < o[3];
    let mut drop = vec![false; a.len()];
    let mut add = Vec::new();
    for (j, (n, shape)) in b.iter().enumerate() {
        // Only decisions: the case the line mask is for; white enclosed by loop lines is no
        // diamond.
        if *shape != Shape::Diamond {
            continue;
        }
        let partial = a
            .iter()
            .any(|(o, _)| overlaps(o, n) && !inside(o, n) && !inside(n, o));
        let same = a.iter().any(|(o, _)| inside(n, o));
        if partial || same {
            continue;
        }
        for (i, (o, _)) in a.iter().enumerate() {
            if inside(o, n) {
                drop[i] = true;
            }
        }
        add.push(j);
    }
    if add.is_empty() {
        return (a, la);
    }
    let mut out = Vec::new();
    let mut from_a = vec![0u32; a.len() + 1];
    for (i, r) in a.iter().enumerate() {
        if !drop[i] {
            out.push(*r);
            from_a[i + 1] = out.len() as u32;
        }
    }
    let mut from_b = vec![0u32; b.len() + 1];
    for &j in &add {
        out.push(b[j]);
        from_b[j + 1] = out.len() as u32;
    }
    let labels = la
        .iter()
        .zip(&lb)
        .map(|(&x, &y)| match from_b[y as usize] {
            0 => from_a[x as usize],
            k => k,
        })
        .collect();
    (out, labels)
}

/// `found` without the regions marked in `gone`, its label image renumbered.
fn drop_regions(found: Found, gone: &[bool]) -> Found {
    let (regions, labels) = found;
    let mut out = Vec::new();
    let mut from = vec![0u32; regions.len() + 1];
    for (i, r) in regions.into_iter().enumerate() {
        if !gone[i] {
            out.push(r);
            from[i + 1] = out.len() as u32;
        }
    }
    (out, labels.iter().map(|&l| from[l as usize]).collect())
}

/// Decisions found by their geometry (`diamonds`) added to the boxes: each replaces the
/// regions lying mostly inside it (strips of white its text cuts), unless a diamond region
/// already stands there; the white inside it is labelled as its own.
fn add_diamonds(
    found: Found,
    diamonds: &[diamonds::Diamond],
    ink: &[bool],
    w: u32,
    h: u32,
) -> Found {
    let (regions, labels) = found;
    let mut drop = vec![false; regions.len()];
    let mut add: Vec<&diamonds::Diamond> = Vec::new();
    // Pixels of each region inside a diamond, of all its pixels.
    let mut inside = vec![(0usize, 0usize); regions.len()];
    for d in diamonds {
        let b = d.bbox();
        let same = regions.iter().any(|(r, s)| {
            *s == Shape::Diamond && r[0] < b[2] && b[0] < r[2] && r[1] < b[3] && b[1] < r[3] && {
                let (x0, y0, x1, y1) = (
                    r[0].max(b[0]),
                    r[1].max(b[1]),
                    r[2].min(b[2]),
                    r[3].min(b[3]),
                );
                let a = |q: &[u32; 4]| ((q[2] - q[0]) * (q[3] - q[1])) as f32;
                ((x1 - x0) * (y1 - y0)) as f32 > 0.6 * a(r).max(a(&b))
            }
        });
        if same {
            continue;
        }
        for c in inside.iter_mut() {
            *c = (0, 0);
        }
        for y in 0..h {
            for x in 0..w {
                let l = labels[(y * w + x) as usize];
                if l > 0 {
                    let c = &mut inside[l as usize - 1];
                    c.1 += 1;
                    if d.contains(x as f32, y as f32) {
                        c.0 += 1;
                    }
                }
            }
        }
        for (i, &(n_in, n)) in inside.iter().enumerate() {
            if n > 0 && 2 * n_in > n {
                drop[i] = true;
            }
        }
        add.push(d);
    }
    if add.is_empty() {
        return (regions, labels);
    }
    let mut out = Vec::new();
    let mut from = vec![0u32; regions.len() + 1];
    for (i, r) in regions.iter().enumerate() {
        if !drop[i] {
            out.push(*r);
            from[i + 1] = out.len() as u32;
        }
    }
    let mut labels: Vec<u32> = labels.iter().map(|&l| from[l as usize]).collect();
    for d in add {
        let b = d.bbox();
        out.push((b, Shape::Diamond));
        let k = out.len() as u32;
        for y in b[1]..b[3].min(h) {
            for x in b[0]..b[2].min(w) {
                let i = (y * w + x) as usize;
                if !ink[i] && d.contains(x as f32, y as f32) {
                    labels[i] = k;
                }
            }
        }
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

    #[test]
    fn a_misread_box_number_fits_the_sequence() {
        let node = |n: &str, y: u32| Node {
            id: format!("n{n}"),
            shape: Shape::Rect,
            text: "step".into(),
            bbox: [0, y, 10, y + 5],
            voted: true,
            number: Some(n.into()),
        };
        let mut nodes = vec![
            node("300", 0),
            node("310", 10),
            node("390", 20),
            node("330", 30),
            node("340", 40),
        ];
        repair_step_numbers(&mut nodes);
        assert_eq!(nodes[2].number.as_deref(), Some("320"));
        assert_eq!(nodes[2].id, "n320");
        assert_eq!(nodes[1].number.as_deref(), Some("310"));
    }

    #[test]
    fn the_step_is_the_common_rise_not_the_median() {
        // A function box's own number before the steps; two steps misread (US8867847
        // Fig. 12A): the median difference was 30.
        let node = |n: &str, y: u32| Node {
            id: format!("n{n}"),
            shape: Shape::Rect,
            text: "step".into(),
            bbox: [0, y, 10, y + 5],
            voted: true,
            number: Some(n.into()),
        };
        let mut nodes: Vec<Node> = ["1200", "1205", "1910", "1215", "1290", "1225", "1255"]
            .iter()
            .enumerate()
            .map(|(k, n)| node(n, 10 * k as u32))
            .collect();
        repair_step_numbers(&mut nodes);
        let numbers: Vec<&str> = nodes.iter().filter_map(|n| n.number.as_deref()).collect();
        assert_eq!(
            numbers,
            ["1200", "1205", "1210", "1215", "1220", "1225", "1255"]
        );
    }

    #[test]
    fn box_corners_are_not_text() {
        assert_eq!(box_text(&["L", "J", "Train", "model"]), "Train model");
        assert_eq!(
            box_text(&["[", "}", "Make", "predictions"]),
            "Make predictions"
        );
        assert_eq!(box_text(&["[Read", "Tablet}", "Raw"]), "Read Tablet Raw");
        assert_eq!(box_text(&["Step", "A"]), "Step A");
    }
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
            style: Default::default(),
        };
        let text = PageText {
            confidence: None,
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
        assert!(
            m.starts_with("flowchart TD\n    %% okra: uncertain machine reading"),
            "{m}"
        );
        // `--->`: direction by the top rule only, until the writer orients it by the numbers
        // (`repair::step_numbers::orient`).
        assert!(
            m.contains("n802[\"802: Start\"]") && m.contains("n802 ---> n804"),
            "{m}"
        );
    }

    /// A device box drawn around two boxes joined by an arrow; an arrow from the lower one
    /// leaves the device, across its bottom outline, to a box below. (On a page big enough that
    /// the device is no background: under a third of it.)
    fn device() -> (GrayImage, PageText) {
        let mut img = GrayImage::from_pixel(1400, 1200, image::Luma([255]));
        let mut ink = |x: u32, y: u32| img.put_pixel(x, y, image::Luma([0]));
        let mut rect = |x0: u32, y0: u32, x1: u32, y1: u32| {
            for x in x0..x1 {
                for t in 0..3 {
                    ink(x, y0 + t);
                    ink(x, y1 - 1 - t);
                }
            }
            for y in y0..y1 {
                for t in 0..3 {
                    ink(x0 + t, y);
                    ink(x1 - 1 - t, y);
                }
            }
        };
        rect(50, 50, 560, 750);
        rect(150, 150, 450, 250);
        rect(150, 450, 450, 550);
        rect(150, 850, 450, 950);
        // Down from each box to the next, heads at the lower ends; the second line leaves
        // the device across its bottom outline.
        for (y0, y1) in [(250u32, 450u32), (550, 850)] {
            for y in y0..y1 {
                for x in 298..302 {
                    img.put_pixel(x, y, image::Luma([0]));
                }
            }
            for d in 0..20u32 {
                for x in (300 - d)..(300 + d) {
                    img.put_pixel(x, y1 - 20 + d, image::Luma([0]));
                }
            }
        }
        let word = |t: &str, x0: f32, y0: f32| Word {
            text: t.into(),
            x0,
            y0,
            x1: x0 + 60.0,
            y1: y0 + 20.0,
            style: Default::default(),
        };
        let text = PageText {
            confidence: None,
            width: 1400,
            height: 1200,
            paragraphs: vec![Paragraph {
                lines: vec![Line {
                    words: vec![
                        word("Device", 80.0, 70.0),
                        word("Read", 270.0, 190.0),
                        word("Write", 270.0, 490.0),
                        word("Disk", 270.0, 890.0),
                    ],
                }],
            }],
        };
        (img, text)
    }

    #[test]
    fn a_box_around_boxes_holds_them() {
        let (img, text) = device();
        let f = detect(&img, &text).expect("a flowchart");
        let name = |k: usize| f.nodes[k].text.as_str();
        let groups: Vec<(&str, Vec<&str>)> = f
            .groups
            .iter()
            .map(|(g, m)| (name(*g), m.iter().map(|&k| name(k)).collect()))
            .collect();
        assert_eq!(groups, [("Device", vec!["Read", "Write"])]);
        let edges: Vec<(&str, &str)> = f.edges.iter().map(|e| (name(e.from), name(e.to))).collect();
        assert!(edges.contains(&("Read", "Write")), "{edges:?}");
        assert!(edges.contains(&("Write", "Disk")), "{edges:?}");
        assert!(
            !edges.iter().any(|e| e.0 == "Device" || e.1 == "Device"),
            "{edges:?}"
        );
        assert!(f.to_mermaid().contains("subgraph"));
    }

    #[test]
    fn a_page_without_boxes_has_no_flowchart() {
        let img = GrayImage::from_pixel(300, 300, image::Luma([255]));
        let text = PageText {
            confidence: None,
            width: 300,
            height: 300,
            paragraphs: vec![],
        };
        assert_eq!(detect(&img, &text), None);
    }
}
