//! Ruled tables of born-digital documents (docs/NPL.md §7 step 9; standards are full of
//! them): the cell borders are thin vector paths, so the grid is exact. Words are assigned
//! to cells by position, and the text files get the table as a pipe table (Markdown), not
//! as scrambled cell fragments. Pure: rules and words in, tables out.

use crate::pipeline::ocr::{Line, Word};

/// A table: its box (x0, y0, x1, y1 in the page image's pixels) and its cells' text, row by
/// row.
#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    pub bbox: [f32; 4],
    pub rows: Vec<Vec<String>>,
    /// Its rules read from a scanned page's image (`rules::from_image`), not the PDF's paths.
    pub from_image: bool,
    /// How many columns each cell covers (row by row, as `rows`): 1, more for a cell spanning
    /// columns (its text in its first column), 0 for a column it covers.
    pub spans: Vec<Vec<usize>>,
}

/// A rule is at most this thick (pixels at 300 dpi: ~1.5 pt) and this long.
const THIN: f32 = 6.0;
const MIN_LONG: f32 = 10.0;
/// Rules this close (pixels) touch; positions this close are one grid line.
const TOUCH: f32 = 8.0;

fn horizontal(r: &[f32; 4]) -> bool {
    r[3] - r[1] <= THIN && r[2] - r[0] >= MIN_LONG
}

fn vertical(r: &[f32; 4]) -> bool {
    r[2] - r[0] <= THIN && r[3] - r[1] >= MIN_LONG
}

/// Positions merged when closer than `TOUCH`, sorted.
fn cluster(mut v: Vec<f32>) -> Vec<f32> {
    v.sort_by(f32::total_cmp);
    let mut out: Vec<f32> = Vec::new();
    for x in v {
        match out.last_mut() {
            Some(l) if x - *l < TOUCH => {}
            _ => out.push(x),
        }
    }
    out
}

/// Groups of rules that touch (union–find over their boxes, grown by `TOUCH`).
fn groups(rules: &[[f32; 4]]) -> Vec<Vec<usize>> {
    let mut parent: Vec<usize> = (0..rules.len()).collect();
    fn find(p: &mut [usize], i: usize) -> usize {
        let mut i = i;
        while p[i] != i {
            p[i] = p[p[i]];
            i = p[i];
        }
        i
    }
    for i in 0..rules.len() {
        for j in i + 1..rules.len() {
            let (a, b) = (&rules[i], &rules[j]);
            if a[0] - TOUCH <= b[2]
                && b[0] - TOUCH <= a[2]
                && a[1] - TOUCH <= b[3]
                && b[1] - TOUCH <= a[3]
            {
                let (ri, rj) = (find(&mut parent, i), find(&mut parent, j));
                parent[ri] = rj;
            }
        }
    }
    let mut by_root: std::collections::BTreeMap<usize, Vec<usize>> = Default::default();
    for i in 0..rules.len() {
        let r = find(&mut parent, i);
        by_root.entry(r).or_default().push(i);
    }
    by_root.into_values().collect()
}

/// Index of the interval of `edges` holding `x` (between `edges[k]` and `edges[k + 1]`).
fn interval(edges: &[f32], x: f32) -> Option<usize> {
    edges.windows(2).position(|w| x >= w[0] && x < w[1])
}

/// The ruled tables among a page's `rules` (thin path boxes, pixels) filled with the words
/// of `lines`: a group of touching rules with at least three column edges and three row
/// edges (two columns, two rows; a frame around text is not a table). Rows and columns with
/// no text are dropped.
pub fn detect(rules: &[[f32; 4]], lines: &[&Line]) -> Vec<Table> {
    let rules: Vec<[f32; 4]> = rules
        .iter()
        .filter(|r| horizontal(r) || vertical(r))
        .copied()
        .collect();
    let mut out = Vec::new();
    for g in groups(&rules) {
        let xs = cluster(
            g.iter()
                .map(|&i| rules[i])
                .filter(vertical)
                .map(|r| (r[0] + r[2]) / 2.0)
                .collect(),
        );
        let ys = cluster(
            g.iter()
                .map(|&i| rules[i])
                .filter(horizontal)
                .map(|r| (r[1] + r[3]) / 2.0)
                .collect(),
        );
        if xs.len() < 3 || ys.len() < 3 {
            continue;
        }
        let bbox = [xs[0], ys[0], xs[xs.len() - 1], ys[ys.len() - 1]];
        // Words per cell, with their position for reading order.
        let mut cells: Vec<Vec<Vec<(f32, f32, String)>>> =
            vec![vec![Vec::new(); xs.len() - 1]; ys.len() - 1];
        for w in lines.iter().flat_map(|l| &l.words) {
            let (cx, cy) = ((w.x0 + w.x1) / 2.0, (w.y0 + w.y1) / 2.0);
            if let (Some(c), Some(r)) = (interval(&xs, cx), interval(&ys, cy)) {
                cells[r][c].push((w.y0, w.x0, w.text.clone()));
            }
        }
        // A cell spanning columns: where no vertical rule crosses a row at a column edge, the
        // cells on both sides are one, its text in the leftmost (a heading over the table whose
        // column rule starts below it: EP 89908987's `Beispiel Nr.`).
        let verticals: Vec<[f32; 4]> = g.iter().map(|&i| rules[i]).filter(vertical).collect();
        let mut grid_spans: Vec<Vec<usize>> = vec![vec![1; xs.len() - 1]; ys.len() - 1];
        for ((row, band), spans) in cells.iter_mut().zip(ys.windows(2)).zip(&mut grid_spans) {
            let (top, bottom) = (band[0], band[1]);
            for c in (1..xs.len() - 1).rev() {
                let edge = verticals.iter().any(|v| {
                    ((v[0] + v[2]) / 2.0 - xs[c]).abs() <= TOUCH
                        && v[1].max(top) < v[3].min(bottom)
                        && v[3].min(bottom) - v[1].max(top) >= 0.5 * (bottom - top)
                });
                if !edge {
                    let moved = std::mem::take(&mut row[c]);
                    row[c - 1].extend(moved);
                    spans[c - 1] += spans[c];
                    spans[c] = 0;
                }
            }
        }
        // Each cell's lines top to bottom (a new line when the top moves by more than half a
        // word's height), words left to right: (top, text).
        let cell_lines = |mut words: Vec<(f32, f32, String)>| -> Vec<(f32, String)> {
            words.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut lines: Vec<Vec<(f32, f32, String)>> = Vec::new();
            for w in words {
                match lines.last_mut() {
                    Some(l) if (w.0 - l[0].0).abs() < 15.0 => l.push(w),
                    _ => lines.push(vec![w]),
                }
            }
            lines
                .into_iter()
                .map(|mut l| {
                    l.sort_by(|a, b| a.1.total_cmp(&b.1));
                    let top = l[0].0;
                    (
                        top,
                        l.into_iter().map(|w| w.2).collect::<Vec<_>>().join(" "),
                    )
                })
                .collect()
        };
        let mut rows: Vec<Vec<String>> = Vec::new();
        let mut row_spans: Vec<Vec<usize>> = Vec::new();
        for (row, gs) in cells.into_iter().zip(grid_spans) {
            let lines: Vec<Vec<(f32, String)>> = row.into_iter().map(cell_lines).collect();
            // A ruled row whose cells stack several values line by line (a table body with no
            // rules between its rows: EP 0 416 833 B1 Table 3): one row per text line, the
            // lines matched across the cells by their height.
            // Two cells or more stacking short values (numbers, codes): a cell of wrapped prose
            // (a datasheet's descriptions, a list of compound names) stays one cell.
            let stacked = lines
                .iter()
                .filter(|c| {
                    let short = c.iter().filter(|l| l.1.chars().count() <= 12).count();
                    c.len() >= 3 && short * 10 >= c.len() * 8
                })
                .count()
                >= 2;
            if !stacked {
                rows.push(
                    lines
                        .into_iter()
                        .map(|c| c.into_iter().map(|l| l.1).collect::<Vec<_>>().join(" "))
                        .collect(),
                );
                row_spans.push(gs);
                continue;
            }
            let mut tops: Vec<f32> = lines.iter().flatten().map(|l| l.0).collect();
            tops.sort_by(f32::total_cmp);
            let mut bands: Vec<f32> = Vec::new();
            for t in tops {
                if bands.last().is_none_or(|&b| t - b >= 15.0) {
                    bands.push(t);
                }
            }
            // A header's lines above the values (`GTSup` / `(MMIO` / `Offset` / `0030h)` over
            // `0 | X | X`): the bands before the first band of values are one header row.
            let band_cells = |band: f32| -> Vec<String> {
                lines
                    .iter()
                    .map(|c| {
                        c.iter()
                            .filter(|l| l.0 >= band && l.0 - band < 15.0)
                            .map(|l| l.1.clone())
                            .collect::<Vec<_>>()
                            .join(" ")
                    })
                    .collect()
            };
            // A value: short, at most two letters, no parenthesis (`0030h)` ends a header line).
            let value = |t: &str| {
                let letters = t.chars().filter(|c| c.is_alphabetic()).count();
                t.chars().count() <= 8 && letters <= 2 && !t.contains(['(', ')'])
            };
            let values_from = bands.iter().position(|&b| {
                let cells = band_cells(b);
                let filled: Vec<&String> = cells.iter().filter(|c| !c.is_empty()).collect();
                2 * filled.iter().filter(|c| value(c)).count() > filled.len()
            });
            let bands = match values_from {
                Some(k) if k >= 2 => {
                    let header: Vec<String> = (0..lines.len())
                        .map(|c| {
                            bands[..k]
                                .iter()
                                .map(|&b| band_cells(b)[c].clone())
                                .filter(|t| !t.is_empty())
                                .collect::<Vec<_>>()
                                .join(" ")
                        })
                        .collect();
                    rows.push(header);
                    row_spans.push(gs.clone());
                    bands[k..].to_vec()
                }
                _ => bands,
            };
            for band in bands {
                let cells = band_cells(band);
                let filled: Vec<usize> =
                    (0..cells.len()).filter(|&c| !cells[c].is_empty()).collect();
                // A band whose only filled cell is wrapped prose continues the row above
                // (a description column's second line).
                if let [c] = filled[..]
                    && !value(&cells[c])
                    && cells[c].split_whitespace().count() >= 2
                    && let Some(prev) = rows.last_mut()
                    && !prev[c].is_empty()
                {
                    prev[c] = format!("{} {}", prev[c], cells[c]);
                    continue;
                }
                rows.push(cells);
                row_spans.push(gs.clone());
            }
        }
        let (mut rows, mut spans): (Vec<Vec<String>>, Vec<Vec<usize>>) = rows
            .into_iter()
            .zip(row_spans)
            .filter(|(row, _)| row.iter().any(|c| !c.is_empty()))
            .unzip();
        if rows.len() < 2 {
            continue;
        }
        let cols = rows[0].len();
        let used: Vec<bool> = (0..cols)
            .map(|c| rows.iter().any(|r| !r[c].is_empty()))
            .collect();
        if used.iter().filter(|&&u| u).count() < 2 {
            continue;
        }
        // A dropped column covered by a spanning cell narrows it; a spanning cell starting in
        // a dropped column hands its span on.
        for sp in &mut spans {
            for c in (0..cols).filter(|&c| !used[c]) {
                if sp[c] == 0 {
                    if let Some(k) = (0..c).rev().find(|&k| sp[k] > 0) {
                        sp[k] -= 1;
                    }
                } else if sp[c] > 1 && c + 1 < cols {
                    sp[c + 1] = sp[c] - 1;
                }
            }
            let kept: Vec<usize> = sp
                .drain(..)
                .zip(&used)
                .filter(|(_, u)| **u)
                .map(|(s, _)| s)
                .collect();
            *sp = kept;
        }
        for r in &mut rows {
            let kept: Vec<String> = r
                .drain(..)
                .zip(&used)
                .filter(|(_, u)| **u)
                .map(|(c, _)| c)
                .collect();
            *r = kept;
        }
        out.push(Table {
            bbox,
            rows,
            from_image: false,
            spans,
        });
    }
    out
}

/// Shortest rule of an open table, pixels (~ a third of a column).
const OPEN_MIN: f32 = 200.0;
/// The top and bottom rules of an open table are at most this far apart (pixels).
const OPEN_MAX_HEIGHT: f32 = 2400.0;

/// Horizontal rules merged into lines: collinear segments that touch (Springer draws a
/// rule as two halves). (x0, x1, y), sorted by y.
fn rule_lines(rules: &[[f32; 4]]) -> Vec<(f32, f32, f32)> {
    let mut h: Vec<(f32, f32, f32)> = rules
        .iter()
        .filter(|r| horizontal(r))
        .map(|r| (r[0], r[2], (r[1] + r[3]) / 2.0))
        .collect();
    h.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.0.total_cmp(&b.0)));
    let mut out: Vec<(f32, f32, f32)> = Vec::new();
    for (x0, x1, y) in h {
        match out.last_mut() {
            Some(l) if (y - l.2).abs() < TOUCH && x0 <= l.1 + TOUCH => l.1 = l.1.max(x1),
            _ => out.push((x0, x1, y)),
        }
    }
    out
}

/// Words grouped into lines by their vertical centre, top to bottom.
fn rows_of<'a>(ws: &[&'a Word]) -> Vec<Vec<&'a Word>> {
    let mut sorted: Vec<&Word> = ws.to_vec();
    sorted.sort_by(|a, b| (a.y0 + a.y1).total_cmp(&(b.y0 + b.y1)));
    let mut rows: Vec<Vec<&Word>> = Vec::new();
    for w in sorted {
        let cy = (w.y0 + w.y1) / 2.0;
        match rows.last_mut() {
            Some(r) if (cy - (r[0].y0 + r[0].y1) / 2.0).abs() < 0.5 * (w.y1 - w.y0) => r.push(w),
            _ => rows.push(vec![w]),
        }
    }
    rows
}

/// The y of horizontal rules at least half of `width` long (collinear halves joined): the
/// rules that may border a running header or footer.
pub fn wide_rules(rules: &[[f32; 4]], width: f32) -> Vec<f32> {
    rule_lines(rules)
        .into_iter()
        .filter(|l| l.1 - l.0 >= 0.5 * width)
        .map(|l| l.2)
        .collect()
}

/// Tables without vertical rules (most journals: a rule above, often one under the header,
/// one below): a stack of 2–3 equally wide horizontal rules with no vertical rule between.
/// Rows are the words' lines between top and bottom; columns are the white channels that
/// run through every row (wider than `gap`: about a line's height). A row with an empty
/// first column continues the row above; rows above a header rule are one header row.
/// Regions overlapping `taken` (ruled tables) are skipped.
pub fn detect_open(rules: &[[f32; 4]], lines: &[&Line], taken: &[Table]) -> Vec<Table> {
    let verticals: Vec<&[f32; 4]> = rules.iter().filter(|r| vertical(r)).collect();
    let mut lines_h: Vec<(f32, f32, f32)> = rule_lines(rules)
        .into_iter()
        .filter(|l| l.1 - l.0 >= OPEN_MIN)
        .collect();
    lines_h.sort_by(|a, b| a.2.total_cmp(&b.2));
    let words: Vec<&Word> = lines.iter().flat_map(|l| &l.words).collect();
    let same_width = |a: &(f32, f32, f32), b: &(f32, f32, f32)| {
        (a.0 - b.0).abs() < 4.0 * TOUCH && (a.1 - b.1).abs() < 4.0 * TOUCH
    };
    // Words strictly between two y's within an x range.
    let between = |x0: f32, x1: f32, y0: f32, y1: f32| -> Vec<&Word> {
        words
            .iter()
            .copied()
            .filter(|w| {
                let (cx, cy) = ((w.x0 + w.x1) / 2.0, (w.y0 + w.y1) / 2.0);
                cx >= x0 - TOUCH && cx <= x1 + TOUCH && cy > y0 && cy < y1
            })
            .collect()
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < lines_h.len() {
        let top = lines_h[i];
        // The rules below of the same width, within reach.
        let stack: Vec<usize> = (i + 1..lines_h.len())
            .filter(|&j| same_width(&top, &lines_h[j]) && lines_h[j].2 - top.2 <= OPEN_MAX_HEIGHT)
            .take(2)
            .collect();
        let Some(&first) = stack.first() else {
            i += 1;
            continue;
        };
        // top, header rule, bottom — when a third rule of the same width follows with the
        // table's body above it: a header of one or two lines, or a taller one over at least as
        // many rows (US tables: `Kd (uM)` / `BRAF` / `Ex. BRAF V600E …` over five rows), but
        // never with a caption in between (the next table's top rule: US 12 116 349 lost a
        // formulation table to its neighbour).
        let header_rows = rows_of(&between(top.0, top.1, top.2, lines_h[first].2)).len();
        let (mid, bottom) = match stack.get(1) {
            Some(&second) => {
                let body = between(top.0, top.1, lines_h[first].2, lines_h[second].2);
                let body_rows = rows_of(&body);
                let caption = body_rows.iter().any(|r| {
                    let first_word = r
                        .iter()
                        .min_by(|a, b| a.x0.total_cmp(&b.x0))
                        .map_or("", |w| w.text.as_str());
                    ["TABLE", "Table", "Example", "EXAMPLE"].contains(&first_word)
                });
                if !body.is_empty()
                    && !caption
                    && (header_rows <= 2 || body_rows.len() >= header_rows)
                {
                    (Some(first), second)
                } else {
                    (None, first)
                }
            }
            None => (None, first),
        };
        let (x0, x1, y0, y1) = (top.0, top.1, top.2, lines_h[bottom].2);
        let bbox = [x0, y0, x1, y1];
        let crossed = verticals
            .iter()
            .any(|v| v[0] > x0 && v[2] < x1 && v[1] < y1 && v[3] > y0);
        let overlaps = taken
            .iter()
            .any(|t| t.bbox[0] < x1 && t.bbox[2] > x0 && t.bbox[1] < y1 && t.bbox[3] > y0);
        let inside = between(x0, x1, y0, y1);
        if crossed || overlaps || inside.is_empty() {
            i += 1;
            continue;
        }
        let rows = rows_of(&inside);
        // Columns: white channels through every row, wider than about a line's height.
        let mut heights: Vec<f32> = inside.iter().map(|w| w.y1 - w.y0).collect();
        heights.sort_by(f32::total_cmp);
        let gap = 0.8 * heights[heights.len() / 2];
        let mut spans: Vec<(f32, f32)> = inside.iter().map(|w| (w.x0, w.x1)).collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut cols: Vec<(f32, f32)> = Vec::new();
        for (a, z) in spans {
            match cols.last_mut() {
                Some(c) if a <= c.1 + gap => c.1 = c.1.max(z),
                _ => cols.push((a, z)),
            }
        }
        if cols.len() < 2 || rows.len() < 2 {
            i += 1;
            continue;
        }
        let col_of = |w: &Word| {
            let cx = (w.x0 + w.x1) / 2.0;
            cols.iter()
                .position(|c| cx >= c.0 - gap && cx <= c.1 + gap)
                .unwrap_or(0)
        };
        let header_y = mid.map(|m| lines_h[m].2);
        let mut table: Vec<Vec<String>> = Vec::new();
        let mut in_header = header_y.is_some();
        for row in rows {
            let mut cells = vec![String::new(); cols.len()];
            let mut sorted = row.clone();
            sorted.sort_by(|a, b| a.x0.total_cmp(&b.x0));
            for w in sorted {
                let c = &mut cells[col_of(w)];
                if !c.is_empty() {
                    c.push(' ');
                }
                c.push_str(&w.text);
            }
            let below_header = header_y.is_some_and(|y| row[0].y0 > y);
            let joins = match table.last() {
                // Header lines are one row; a row with an empty first column continues.
                Some(_) if in_header && !below_header => true,
                Some(_) => cells[0].is_empty(),
                None => false,
            };
            if below_header && in_header {
                in_header = false;
                table.push(cells);
                continue;
            }
            if joins {
                let last = table.last_mut().unwrap();
                for (l, c) in last.iter_mut().zip(cells) {
                    if !c.is_empty() {
                        if !l.is_empty() {
                            l.push(' ');
                        }
                        l.push_str(&c);
                    }
                }
            } else {
                table.push(cells);
            }
        }
        if table.len() >= 2 {
            let spans = table.iter().map(|r| vec![1; r.len()]).collect();
            out.push(Table {
                bbox,
                rows: table,
                from_image: false,
                spans,
            });
            i = bottom + 1;
        } else {
            i += 1;
        }
    }
    out
}

/// A table as a pipe table: the first row as the header, `|` in cells escaped.
/// A table as text: a pipe table, or an HTML table where cells span columns (pipe tables can't
/// say so; PLAN 15 item 3), its first row as the header.
pub fn table_text(t: &Table) -> String {
    if merged(t) {
        html_table(t)
    } else {
        pipe_table(t)
    }
}

/// Whether a cell spans columns.
pub fn merged(t: &Table) -> bool {
    t.spans.iter().flatten().any(|&s| s > 1)
}

fn html_table(t: &Table) -> String {
    format!("<table>\n{}\n</table>", html_rows(t, true))
}

/// A table's rows as HTML rows, the first as the header if `header` (not when they continue
/// a table from the page before).
pub fn html_rows(t: &Table, header: bool) -> String {
    let esc = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let mut out = Vec::new();
    for (i, (row, spans)) in t.rows.iter().zip(&t.spans).enumerate() {
        let tag = if i == 0 && header { "th" } else { "td" };
        let cells: String = row
            .iter()
            .zip(spans)
            .filter(|(_, s)| **s > 0)
            .map(|(c, &s)| {
                let span = if s > 1 {
                    format!(" colspan=\"{s}\"")
                } else {
                    String::new()
                };
                format!("<{tag}{span}>{}</{tag}>", esc(c))
            })
            .collect();
        out.push(format!("<tr>{cells}</tr>"));
    }
    out.join("\n")
}

pub fn pipe_table(t: &Table) -> String {
    let row = |cells: &[String]| {
        let cells: Vec<String> = cells.iter().map(|c| c.replace('|', "\\|")).collect();
        format!("| {} |", cells.join(" | "))
    };
    let mut out = vec![row(&t.rows[0])];
    out.push(format!("|{}", " --- |".repeat(t.rows[0].len())));
    out.extend(t.rows[1..].iter().map(|r| row(r)));
    out.join("\n")
}

/// Whether a line lies in a table: its centre inside the table's box.
pub fn holds(t: &Table, l: &Line) -> bool {
    let (Some(a), Some(z)) = (l.words.first(), l.words.last()) else {
        return false;
    };
    let cy = (a.y0 + a.y1) / 2.0;
    // From the PDF's rules (exact): the line's middle inside the box.
    if !t.from_image {
        let cx = (a.x0 + z.x1) / 2.0;
        return cx >= t.bbox[0] && cx <= t.bbox[2] && cy >= t.bbox[1] && cy <= t.bbox[3];
    }
    // Every word inside the table's box: a line reaching out of it (prose beside a ruled
    // header) stays in the text, whose words would go into no cell and be lost (US 12 116 349:
    // `(AVICEL PH 102) sachet`).
    cy >= t.bbox[1]
        && cy <= t.bbox[3]
        && l.words.iter().all(|w| {
            // A character's width of slack: cell text touching the frame's rule.
            let cx = (w.x0 + w.x1) / 2.0;
            cx >= t.bbox[0] - 40.0 && cx <= t.bbox[2] + 40.0
        })
}

/// Whether a page carries a table caption (`Table 3`, `TABLE II`, `Tabelle 1`, `Tableau 2`):
/// where a scanned page's ruling lines are worth finding in its image (PLAN 15).
pub fn captioned(lines: &[&Line]) -> bool {
    lines.iter().any(|l| {
        let mut w = l.words.iter().map(|w| w.text.as_str());
        let first = w.next().unwrap_or("").trim_end_matches(['.', ':']);
        let caption = ["table", "tabelle", "tableau", "tab"]
            .iter()
            .any(|c| first.eq_ignore_ascii_case(c));
        caption
            && w.next().is_some_and(|n| {
                let n = n.trim_end_matches(['.', ':', ')']);
                !n.is_empty()
                    && (n.chars().all(|c| c.is_ascii_digit())
                        || n.chars().all(|c| matches!(c, 'I' | 'V' | 'X')))
            })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(t: &str, x: f32, y: f32) -> Word {
        Word {
            text: t.into(),
            x0: x,
            y0: y,
            x1: x + 10.0 * t.chars().count() as f32,
            y1: y + 20.0,
            style: Default::default(),
        }
    }

    #[test]
    fn grid_of_rules_makes_a_table() {
        // Two columns (edges at 0, 300, 600), three rows (edges at 0, 40, 80, 120).
        let mut rules = Vec::new();
        for x in [0.0, 300.0, 600.0] {
            rules.push([x, 0.0, x + 2.0, 120.0]);
        }
        for y in [0.0, 40.0, 80.0, 120.0] {
            rules.push([0.0, y, 600.0, y + 2.0]);
        }
        let lines = [
            Line {
                words: vec![
                    word("Resolution", 10.0, 10.0),
                    word("Frame", 310.0, 10.0),
                    word("rates", 370.0, 10.0),
                ],
            },
            Line {
                words: vec![
                    word("4096", 10.0, 50.0),
                    word("×", 60.0, 50.0),
                    word("2048", 80.0, 50.0),
                    word("24;", 310.0, 50.0),
                    word("25", 350.0, 50.0),
                ],
            },
            Line {
                words: vec![word("3840", 10.0, 90.0), word("50|60", 310.0, 90.0)],
            },
            // Outside the table.
            Line {
                words: vec![word("Note", 10.0, 200.0)],
            },
        ];
        let refs: Vec<&Line> = lines.iter().collect();
        let t = detect(&rules, &refs);
        assert_eq!(t.len(), 1);
        assert_eq!(
            t[0].rows,
            vec![
                vec!["Resolution".to_string(), "Frame rates".into()],
                vec!["4096 × 2048".into(), "24; 25".into()],
                vec!["3840".into(), "50|60".into()],
            ]
        );
        assert_eq!(
            pipe_table(&t[0]),
            "| Resolution | Frame rates |\n| --- | --- |\n| 4096 × 2048 | 24; 25 |\n| 3840 | 50\\|60 |"
        );
        assert!(holds(&t[0], &lines[1]) && !holds(&t[0], &lines[3]));
    }

    #[test]
    fn open_table_between_two_rules() {
        // Rules above and below (each in two halves), no vertical rules.
        let rules = vec![
            [0.0, 0.0, 300.0, 4.0],
            [296.0, 0.0, 700.0, 4.0],
            [0.0, 300.0, 700.0, 304.0],
        ];
        let lines = [
            Line {
                words: vec![
                    word("Feature", 10.0, 20.0),
                    word("Description", 400.0, 20.0),
                ],
            },
            Line {
                words: vec![
                    word("Fixation", 10.0, 80.0),
                    word("duration", 100.0, 80.0),
                    word("Elapsed", 400.0, 80.0),
                    word("time", 480.0, 80.0),
                ],
            },
            Line {
                words: vec![
                    word("Dispersion", 10.0, 140.0),
                    word("Root", 400.0, 140.0),
                    word("mean", 450.0, 140.0),
                ],
            },
            // A wrapped cell: its first column is empty.
            Line {
                words: vec![word("square", 400.0, 180.0)],
            },
            Line {
                words: vec![word("Below", 10.0, 400.0)],
            },
        ];
        let refs: Vec<&Line> = lines.iter().collect();
        let t = detect_open(&rules, &refs, &[]);
        assert_eq!(t.len(), 1);
        assert_eq!(
            t[0].rows,
            vec![
                vec!["Feature".to_string(), "Description".into()],
                vec!["Fixation duration".into(), "Elapsed time".into()],
                vec!["Dispersion".into(), "Root mean square".into()],
            ]
        );
        // With a vertical rule across, it is a ruled table's business.
        let mut ruled = rules.clone();
        ruled.push([350.0, 0.0, 352.0, 300.0]);
        assert!(detect_open(&ruled, &refs, &[]).is_empty());
    }

    #[test]
    fn a_frame_is_not_a_table() {
        let rules = vec![
            [0.0, 0.0, 2.0, 300.0],
            [598.0, 0.0, 600.0, 300.0],
            [0.0, 0.0, 600.0, 2.0],
            [0.0, 298.0, 600.0, 300.0],
        ];
        let lines = [Line {
            words: vec![word("<complexType>", 10.0, 10.0)],
        }];
        let refs: Vec<&Line> = lines.iter().collect();
        assert!(detect(&rules, &refs).is_empty());
    }
}
