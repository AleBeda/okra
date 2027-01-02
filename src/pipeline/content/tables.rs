//! Ruled tables of born-digital documents (docs/NPL.md §7 step 9; standards are full of
//! them): the cell borders are thin vector paths, so the grid is exact. Words are assigned
//! to cells by position, and the text files get the table as a pipe table (Markdown), not
//! as scrambled cell fragments. Pure: rules and words in, tables out.

use crate::pipeline::ocr::{Line, Word};

/// A table: its box (x0, y0, x1, y1 in the page image's pixels) and its cells' text, row by
/// row.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq)]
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
pub(super) const THIN: f32 = 6.0;
const MIN_LONG: f32 = 10.0;
/// Rules this close (pixels) touch; positions this close are one grid line.
const TOUCH: f32 = 8.0;
/// Vertical rules closer than this (1.7 mm) are a double rule, no column between them.
const DOUBLE: f32 = 20.0;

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

/// Whether a vertical rule at `x` runs along half of the height between `band`'s two edges.
fn crossed(verticals: &[[f32; 4]], x: f32, band: &[f32]) -> bool {
    verticals.iter().any(|v| {
        ((v[0] + v[2]) / 2.0 - x).abs() <= TOUCH
            && v[1].max(band[0]) < v[3].min(band[1])
            && v[3].min(band[1]) - v[1].max(band[0]) >= 0.5 * (band[1] - band[0])
    })
}

/// The lines a ruled grid lacks where a column holds several (EP 0 777 732 B1's Table 1:
/// `Days  n  Mean  Std. Error  p` under `WEIGHT CHANGE`): white channels through every text
/// line under its first ruled row, four lines or more, each part filled in half of them at
/// least. Its first row's lower lines are parted too where they leave the channels white; a
/// heading over several parts is then a row of its own.
fn unprinted(xs: &[f32], ys: &[f32], verticals: &[[f32; 4]], lines: &[&Line]) -> Vec<[f32; 4]> {
    let middle = |w: &Word| ((w.x0 + w.x1) / 2.0, (w.y0 + w.y1) / 2.0);
    let edge =
        |k: usize, band: &[f32]| k == 0 || k == xs.len() - 1 || crossed(verticals, xs[k], band);
    let mut out = Vec::new();
    for c in 0..xs.len() - 1 {
        // The ruled rows in which the column is a cell of its own, from the first with text.
        let cells: Vec<(&[f32], Vec<Vec<&Word>>)> = ys
            .windows(2)
            .filter(|band| edge(c, band) && edge(c + 1, band))
            .map(|band| {
                let inside: Vec<&Word> = lines
                    .iter()
                    .flat_map(|l| &l.words)
                    .filter(|w| {
                        let (x, y) = middle(w);
                        x >= xs[c] && x < xs[c + 1] && y >= band[0] && y < band[1]
                    })
                    .collect();
                (band, rows_of(&inside))
            })
            .skip_while(|(_, l)| l.is_empty())
            .collect();
        let Some(((head_band, head), body)) = cells.split_first() else {
            continue;
        };
        let body_lines: Vec<&Vec<&Word>> = body.iter().flat_map(|(_, l)| l).collect();
        let mut words: Vec<&Word> = body_lines.iter().copied().flatten().copied().collect();
        let gap = gap_of(&words);
        let parts = x_groups(&words, gap);
        let filled = |p: &(f32, f32)| {
            let n = body_lines
                .iter()
                .filter(|l| l.iter().any(|w| w.x0 >= p.0 && w.x1 <= p.1))
                .count();
            2 * n >= body_lines.len()
        };
        if body_lines.len() < 4 || parts.len() < 2 || !parts.iter().all(filled) {
            continue;
        }
        // The first row's lines from this one down leave the channels white.
        let mut own = head.len();
        while own > 0 {
            let with: Vec<&Word> = words.iter().chain(&head[own - 1]).copied().collect();
            if x_groups(&with, gap).len() != parts.len() {
                break;
            }
            words = with;
            own -= 1;
        }
        let top = if own == 0 {
            head_band[0]
        } else if own == head.len() {
            head_band[1]
        } else {
            let y = (middle(head[own - 1][0]).1 + middle(head[own][0]).1) / 2.0;
            out.push([xs[c], y, xs[c + 1], y]);
            y
        };
        for p in x_groups(&words, gap).windows(2) {
            let x = (p[0].1 + p[1].0) / 2.0;
            if top < head_band[1] {
                out.push([x, top, x, head_band[1]]);
            }
            out.extend(body.iter().map(|(band, _)| [x, band[0], x, band[1]]));
        }
    }
    out
}

/// The ruled tables among a page's `rules` (thin path boxes, pixels) filled with the words
/// of `lines`: a group of touching rules with at least three column edges and three row
/// edges (two columns, two rows; a frame around text is not a table). A frame with column
/// rules but none between its rows is a table when its cells give values beside names line
/// by line (`aligned`; EP 0 609 533 B1: `Eisenoxid-Gehalt (Gew.-%)` … beside `0,5 - 50` …),
/// three rows or more. Rows and columns with no text are dropped.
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
        // A frame with column rules and no rule between its rows.
        let unruled_rows = xs.len() >= 3 && ys.len() == 2;
        if xs.len() < 3 || (ys.len() < 3 && !unruled_rows) {
            continue;
        }
        let bbox = [xs[0], ys[0], xs[xs.len() - 1], ys[ys.len() - 1]];
        let mut verticals: Vec<[f32; 4]> = g.iter().map(|&i| rules[i]).filter(vertical).collect();
        // Lines the grid lacks.
        let missing = unprinted(&xs, &ys, &verticals, lines);
        let (across, down): (Vec<[f32; 4]>, _) = missing.into_iter().partition(|r| r[1] == r[3]);
        let xs = cluster(xs.into_iter().chain(down.iter().map(|r| r[0])).collect());
        let ys = cluster(ys.into_iter().chain(across.iter().map(|r| r[1])).collect());
        verticals.extend(down);
        // Words per cell, with their position for reading order.
        let mut cells: Vec<Vec<Vec<(f32, f32, String)>>> =
            vec![vec![Vec::new(); xs.len() - 1]; ys.len() - 1];
        for w in lines.iter().flat_map(|l| &l.words) {
            let (cx, cy) = ((w.x0 + w.x1) / 2.0, (w.y0 + w.y1) / 2.0);
            // A rule OCR read as a letter: a `|` on it, or anything between a double rule's two.
            let on_rule = w.text.chars().all(|c| c == '|')
                && xs.iter().any(|x| (x - cx).abs() <= 2.0 * TOUCH);
            if let (Some(c), Some(r)) = (interval(&xs, cx), interval(&ys, cy))
                && !on_rule
                && xs[c + 1] - xs[c] >= DOUBLE
            {
                cells[r][c].push((w.y0, w.x0, w.text.clone()));
            }
        }
        // A cell spanning columns: where no vertical rule crosses a row at a column edge, the
        // cells on both sides are one, its text in the leftmost (a heading over the table whose
        // column rule starts below it: EP 89908987's `Beispiel Nr.`).
        let mut grid_spans: Vec<Vec<usize>> = vec![vec![1; xs.len() - 1]; ys.len() - 1];
        for ((row, band), spans) in cells.iter_mut().zip(ys.windows(2)).zip(&mut grid_spans) {
            for c in (1..xs.len() - 1).rev() {
                if !crossed(&verticals, xs[c], band) {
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
        for (r, (row, gs)) in cells.into_iter().zip(grid_spans).enumerate() {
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
            // A first column of entry numbers, one per line, beside entries wrapped over lines
            // (EP 89908987: `11` … `15` beside compound names, each with its melting point):
            // each number starts a row, and the other cells' lines go to the number at or
            // above them. Plain numbers only: a datasheet stacks a bit range over an offset
            // (`2` / `+00`, `19:0` / `+04`) in one entry.
            let key = |t: &str| {
                let n = t.strip_suffix('.').unwrap_or(t);
                (1..=4).contains(&n.len()) && n.chars().all(|c| c.is_ascii_digit())
            };
            let keyed = lines.len() >= 2
                && lines[0].len() >= 2
                && lines[0].iter().all(|l| key(&l.1))
                && lines[1..].iter().any(|c| c.len() >= lines[0].len());
            // Values beside names, line by line (`aligned`), unless the first column numbers
            // the entries.
            // Cells that hold the same lines at the same heights are rows too, however long
            // the lines: in a frame with no rules between its rows, three cells of two lines or
            // more (EP 0 893 409 B1: `Wavelength:` / `Transmission (%):` beside `350 nm` / `86`
            // …); in any ruled row, two cells of four lines or more (EP 0 880 564 B1: thirteen
            // filters, `Benzophénone-3` … beside `UVINUL M-40` … and `BASF` …), more than
            // cells of wrapped text are likely to share.
            let filled: Vec<&Vec<(f32, String)>> = lines.iter().filter(|c| !c.is_empty()).collect();
            let n = filled.first().map_or(0, |c| c.len());
            let same = filled.iter().all(|c| {
                c.len() == n
                    && c.iter()
                        .zip(filled[0].iter())
                        .all(|(a, b)| (a.0 - b.0).abs() < 15.0)
            });
            let even = same
                && ((unruled_rows && filled.len() >= 3 && n >= 2) || (filled.len() >= 2 && n >= 4));
            // Numbers one above the other in three cells or more, the other cells' lines at their
            // heights (EP 0 777 732 B1: `10` / `9` and `-6.38` / `-0.14` … beside `protein` /
            // `vehicle` and a single `1-5`): rows, two being enough. Not a value over its error
            // in parentheses (`59%` / `(9.0%)`).
            let number = |t: &str| {
                t.contains(|c: char| c.is_ascii_digit())
                    && !t.contains('(')
                    && t.chars().filter(|c| c.is_alphabetic()).count() <= 1
            };
            let tall = lines.iter().map(Vec::len).max().unwrap_or(0);
            let columns: Vec<&Vec<(f32, String)>> = lines
                .iter()
                .filter(|c| c.len() == tall && c.iter().all(|l| number(&l.1)))
                .collect();
            let figures = r > 0
                && tall >= 2
                && columns.len() >= 3
                && lines
                    .iter()
                    .flatten()
                    .all(|l| columns[0].iter().any(|m| (m.0 - l.0).abs() < 15.0));
            let stacked = stacked
                || even
                || figures
                || ((r > 0 || unruled_rows) && !keyed && aligned(&lines));
            if !stacked && keyed {
                let tops: Vec<f32> = lines[0].iter().map(|l| l.0).collect();
                for (k, &top) in tops.iter().enumerate() {
                    let next = tops.get(k + 1).copied().unwrap_or(f32::MAX);
                    let row: Vec<String> = lines
                        .iter()
                        .map(|c| {
                            c.iter()
                                .filter(|l| (k == 0 || l.0 >= top - 15.0) && l.0 < next - 15.0)
                                .map(|l| l.1.clone())
                                .collect::<Vec<_>>()
                                .join(" ")
                        })
                        .collect();
                    rows.push(row);
                    row_spans.push(gs.clone());
                }
                continue;
            }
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
        // A frame's rows read from its lines: three, or two across three columns or more.
        let columns = rows
            .first()
            .map_or(0, |r| r.iter().filter(|c| !c.is_empty()).count());
        if rows.len() < 2 || (unruled_rows && rows.len() < 3 && columns < 3) {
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

/// A ruled row whose body has no rules between its rows, one cell of values beside a cell of
/// names (EP 2 423 290 B1's prescriptions: `1-Menthol` … `Peppermint type flavor (mfd. by
/// Takasago …)` beside `30.0` … `balance`): a cell of three short lines or more (at most 12
/// characters each, two thirds of them values: numbers, grades, signs), each at the height
/// of a line of another cell with about as many lines (at most half as many again: not a
/// description wrapped over many lines beside a few bit ranges). Not in a table's first
/// row, whose header cells wrap line by line too (`Admixtures` / `(weight %)`). A name wrapped over two
/// lines then continues its row (the band splitting joins a lone line of words). Two stacked
/// values (a datasheet's `2` / `+00` in one entry) are not enough.
fn aligned(cells: &[Vec<(f32, String)>]) -> bool {
    // A value: a number (one letter at most: `30.0`, `10%`, `2.5 x 105`), a grade (`A`, `++`)
    // or a sign; not a word of a wrapped phrase (a paper's `Intel` / `RealSense` / `depth` /
    // `camera`, one word a line), a name with digits (a datasheet's `GPIO[17]#`, `G1/S4`), nor
    // an item of a bulleted list (`• G3`).
    // A quantity with its unit counts too (EP 0 893 409 B1's formulations: `10 parts by
    // weight` beside `Powder`), up to twice as long.
    let quantity = |t: &str| t.starts_with(|c: char| c.is_ascii_digit()) && t.chars().count() <= 24;
    let value = |t: &str| {
        let bullet = t.starts_with(['•', '·', '*']) && t.chars().count() > 2;
        let letters = t.chars().filter(|c| c.is_alphabetic()).count();
        !bullet && (letters <= 1 || t.chars().count() <= 2 || quantity(t))
    };
    cells.iter().enumerate().any(|(i, c)| {
        c.len() >= 3
            && c.iter()
                .all(|l| l.1.chars().count() <= 12 || quantity(&l.1))
            && 3 * c.iter().filter(|l| value(&l.1)).count() >= 2 * c.len()
            && cells.iter().enumerate().any(|(j, o)| {
                j != i
                    && 2 * o.len() <= 3 * c.len()
                    && c.iter().all(|l| o.iter().any(|m| (m.0 - l.0).abs() < 15.0))
            })
    })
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
        if let Some((t, last)) = ruled_rows(&lines_h, i, &verticals, taken, &between) {
            out.push(t);
            i = last + 1;
            continue;
        }
        // top, header rule, bottom — when a third rule of the same width follows with the
        // table's body above it: a header of one or two lines, or a taller one over a body set
        // in columns: two rows of several cells, or a first one with words and the rest under
        // its second column (a standard's definition table, each entry's text wrapped over
        // several lines; not a numbered heading over prose), not a chart's frame (axis
        // labels over a line of tick numbers and the axis title) (US tables: `Kd (uM)` / `BRAF` / `Ex. BRAF V600E …` over five rows; US
        // 12 116 349 Table 2: eight header lines over five rows), but never with a caption in
        // between nor prose (the next table's top rule: US 12 116 349 lost a formulation table
        // to its neighbour).
        // A caption between the top rule and the table (US 12 116 349 Table 2: four centred
        // lines of prose, the rule under them read shorter): its lines stay text, the table
        // starts below them; only a caption between two rules is no table at all.
        let head = rows_of(&between(top.0, top.1, top.2, lines_h[first].2));
        let lead = head
            .iter()
            .take_while(|r| caption_line(r, top.0, top.1))
            .count();
        if lead > 0 && lead == head.len() {
            i += 1;
            continue;
        }
        let header_rows = head.len() - lead;
        // Below the caption's last line (its words' centres): never above the top rule, where
        // born-digital word boxes, which include the line spacing, would reach (a standard's
        // `using the following structure:` taken into its table).
        let y_start = match lead {
            0 => top.2,
            k => {
                head[k - 1]
                    .iter()
                    .map(|w| (w.y0 + w.y1) / 2.0)
                    .fold(top.2, f32::max)
                    + 1.0
            }
        };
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
                    && (header_rows <= 2 || {
                        let multi: Vec<&Vec<&Word>> = body_rows
                            .iter()
                            .filter(|r| x_groups(r, gap_of(&body)).len() >= 2)
                            .collect();
                        multi.len() >= 2
                            || body_rows.first().is_some_and(|r| {
                                let gap = gap_of(&body);
                                let g = x_groups(r, gap);
                                g.len() >= 2
                                    && r.iter().any(|w| {
                                        w.text.chars().filter(|c| c.is_alphabetic()).count() >= 2
                                    })
                                    && body_rows[1..]
                                        .iter()
                                        .flatten()
                                        .all(|w| w.x0 >= g[1].0 - gap)
                            })
                    })
                {
                    (Some(first), second)
                } else {
                    (None, first)
                }
            }
            None => (None, first),
        };
        let (x0, x1, y0, y1) = (top.0, top.1, y_start, lines_h[bottom].2);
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
        let gap = gap_of(&inside);
        let cols = x_groups(&inside, gap);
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
                Some(last) => cells[0].is_empty() && !own_row(last, &cells),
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

/// A table ruled between its rows (a standard's definition tables: `Name | Definition`, a
/// rule under every entry, an entry's definition wrapped over several lines and paragraphs):
/// from the rule `start` of `lines_h`, four rules or more of its width one below the other,
/// each band between two of them set in two columns or more (a band of prose, a caption or
/// nothing ends the run). One row per band, its words in the table's columns line by line
/// (another row where a band's line fills the first cell anew); the first band the header. With fewer rules, `detect_open`'s top, header and bottom rules
/// read it. Returns the table and the index of its last rule.
fn ruled_rows<'a>(
    lines_h: &[(f32, f32, f32)],
    start: usize,
    verticals: &[&[f32; 4]],
    taken: &[Table],
    between: &dyn Fn(f32, f32, f32, f32) -> Vec<&'a Word>,
) -> Option<(Table, usize)> {
    let top = lines_h[start];
    let same_width = |b: &(f32, f32, f32)| {
        (top.0 - b.0).abs() < 4.0 * TOUCH && (top.1 - b.1).abs() < 4.0 * TOUCH
    };
    let mut chain = vec![start];
    for (j, l) in lines_h.iter().enumerate().skip(start + 1) {
        let last = lines_h[*chain.last().unwrap()];
        if l.2 - last.2 > OPEN_MAX_HEIGHT / 2.0 {
            break;
        }
        if !same_width(l) {
            continue;
        }
        let band = between(top.0, top.1, last.2, l.2);
        let caption = band
            .iter()
            .min_by(|a, b| (a.y0, a.x0).partial_cmp(&(b.y0, b.x0)).unwrap())
            .is_some_and(|w| ["TABLE", "Table", "Example", "EXAMPLE"].contains(&w.text.as_str()));
        if band.is_empty() || caption || x_groups(&band, gap_of(&band)).len() < 2 {
            break;
        }
        chain.push(j);
    }
    if chain.len() < 4 {
        return None;
    }
    let last = *chain.last().unwrap();
    let (x0, x1, y0, y1) = (top.0, top.1, top.2, lines_h[last].2);
    let crossed = verticals
        .iter()
        .any(|v| v[0] > x0 && v[2] < x1 && v[1] < y1 && v[3] > y0);
    let overlaps = taken
        .iter()
        .any(|t| t.bbox[0] < x1 && t.bbox[2] > x0 && t.bbox[1] < y1 && t.bbox[3] > y0);
    let inside = between(x0, x1, y0, y1);
    if crossed || overlaps {
        return None;
    }
    let gap = gap_of(&inside);
    let cols = x_groups(&inside, gap);
    if cols.len() < 2 {
        return None;
    }
    let col_of = |w: &Word| {
        let cx = (w.x0 + w.x1) / 2.0;
        cols.iter()
            .position(|c| cx >= c.0 - gap && cx <= c.1 + gap)
            .unwrap_or(0)
    };
    // One row per band; within a band a line whose first cell is filled starts another row,
    // unless the first cell so far ends with a comma or a hyphen (a list of names, a broken
    // word): a thesis's table ruled between groups of rows (`RQ1`, `RQ2` …).
    let mut rows: Vec<Vec<String>> = Vec::new();
    for w in chain.windows(2) {
        let mut band: Vec<Vec<String>> = Vec::new();
        for line in rows_of(&between(x0, x1, lines_h[w[0]].2, lines_h[w[1]].2)) {
            let mut line = line.clone();
            line.sort_by(|a, b| a.x0.total_cmp(&b.x0));
            let mut cells = vec![String::new(); cols.len()];
            for word in line {
                let c = &mut cells[col_of(word)];
                if !c.is_empty() {
                    c.push(' ');
                }
                c.push_str(&word.text);
            }
            let new_row = band.last().is_none_or(|r: &Vec<String>| {
                !cells[0].is_empty() && !r[0].ends_with([',', '-', '–'])
            });
            if new_row {
                band.push(cells);
                continue;
            }
            let last = band.last_mut().unwrap();
            for (l, c) in last.iter_mut().zip(cells) {
                if !c.is_empty() {
                    if !l.is_empty() {
                        l.push(' ');
                    }
                    l.push_str(&c);
                }
            }
        }
        rows.extend(band);
    }
    let spans = rows.iter().map(|r| vec![1; r.len()]).collect();
    Some((
        Table {
            bbox: [x0, y0, x1, y1],
            rows,
            from_image: false,
            spans,
        },
        last,
    ))
}

/// Whether a line with an empty first column is a row of its own, not the wrapped rest of the
/// row above: two cells or more, one a quantity under a quantity (EP 0 777 732 B1's medium:
/// `5.25 g/L  (NH4)2SO4` under `Batch:  10 g/L  Yeast extract`).
fn own_row(above: &[String], cells: &[String]) -> bool {
    let quantity = |t: &String| t.starts_with(|c: char| c.is_ascii_digit()) && t.len() <= 24;
    let digit = |t: &String| t.starts_with(|c: char| c.is_ascii_digit());
    cells.iter().filter(|c| !c.is_empty()).count() >= 2
        && above
            .iter()
            .zip(cells)
            .any(|(a, c)| digit(a) && quantity(c))
}

/// The white space that parts columns: 0.8 of the words' median height (about a line's).
fn gap_of(ws: &[&Word]) -> f32 {
    let mut heights: Vec<f32> = ws.iter().map(|w| w.y1 - w.y0).collect();
    heights.sort_by(f32::total_cmp);
    heights.get(heights.len() / 2).map_or(0.0, |h| 0.8 * h)
}

/// The words' x extents merged where less than `gap` apart, left to right: the columns of
/// a table, a single one for prose.
fn x_groups(ws: &[&Word], gap: f32) -> Vec<(f32, f32)> {
    let mut spans: Vec<(f32, f32)> = ws.iter().map(|w| (w.x0, w.x1)).collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<(f32, f32)> = Vec::new();
    for (a, z) in spans {
        match out.last_mut() {
            Some(c) if a <= c.1 + gap => c.1 = c.1.max(z),
            _ => out.push((a, z)),
        }
    }
    out
}

/// A line of a table's caption: three words or more, most of them words (two letters or
/// more), no column gap, over half the width between `x0` and `x1`, centred with a margin
/// on each side. Not a row of values whose word boxes touch (US 12 128 039: `Initial T = 0
/// 25° C./60% RH 2 2 3 3`, boxes spread evenly over the line), nor justified prose between
/// two tables, which fills the width or, its last line, starts at the left (a standard's
/// `… it will be the end of the file.` taken for a caption).
fn caption_line(row: &[&Word], x0: f32, x1: f32) -> bool {
    let width = x1 - x0;
    let g = x_groups(row, gap_of(row));
    let words = row
        .iter()
        .filter(|w| w.text.chars().filter(|c| c.is_alphabetic()).count() >= 2)
        .count();
    let (left, right) = g.first().map_or((0.0, 0.0), |g| (g.0 - x0, x1 - g.1));
    row.len() >= 3
        && 3 * words >= 2 * row.len()
        && g.len() == 1
        && g[0].1 - g[0].0 >= 0.5 * width
        && left.min(right) >= 0.01 * width
        && (left - right).abs() < 0.1 * width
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

/// A grid found without a caption on a scanned page (PLAN 15 item 5) taken for a table: its
/// cells mostly filled (two thirds at least, a cell spanning columns counted once) with text
/// of some length (12 characters on average), and the page around it with prose (`lines`:
/// 15 % of its words or more in lower case, three letters or more). Not the boxes of a
/// drawing that isn't known as one (a rotated sheet, a block diagram inside the description:
/// short labels, many cells empty, the page's words capitals and numerals).
pub fn plausible(t: &Table, lines: &[&Line]) -> bool {
    let cells: Vec<&String> = t
        .rows
        .iter()
        .enumerate()
        .flat_map(|(r, row)| {
            row.iter()
                .enumerate()
                .filter(move |&(c, _)| t.spans.get(r).and_then(|s| s.get(c)) != Some(&0))
                .map(|(_, cell)| cell)
        })
        .collect();
    let filled: Vec<&&String> = cells.iter().filter(|c| !c.trim().is_empty()).collect();
    let chars: usize = filled.iter().map(|c| c.chars().count()).sum();
    let words: Vec<&str> = lines
        .iter()
        .flat_map(|l| l.words.iter().map(|w| w.text.as_str()))
        .collect();
    let lower = words
        .iter()
        .filter(|w| w.chars().count() >= 3 && w.chars().all(char::is_lowercase))
        .count();
    !filled.is_empty()
        && 3 * filled.len() >= 2 * cells.len()
        && chars >= 12 * filled.len()
        && 100 * lower >= 15 * words.len()
}

/// A row cut by a page break (PLAN 15 item 6): `first`, the first row of a table continued
/// on the next page, carries on `last`, the pipe-table line of the previous page's last row,
/// when its first cell is empty and each filled cell starts with a lower-case letter (a
/// standard's `… little-endian byte` / `mark.`). Then the two as one pipe-table line, each
/// cell's text run on. Not a row under a cell spanning rows, whose first cell is empty too
/// but whose text starts a new entry (`Bifidobacterium longum`).
pub fn join_cut_row(last: &str, first: &[String]) -> Option<String> {
    let inner = last.strip_prefix("| ")?.strip_suffix(" |")?;
    let cells: Vec<&str> = inner.split(" | ").collect();
    let filled: Vec<&String> = first.iter().filter(|c| !c.is_empty()).collect();
    let cut = cells.len() == first.len()
        && first.first().is_some_and(String::is_empty)
        && !filled.is_empty()
        && filled
            .iter()
            .all(|c| c.chars().next().is_some_and(char::is_lowercase));
    if !cut {
        return None;
    }
    let joined: Vec<String> = cells
        .iter()
        .zip(first)
        .map(|(a, b)| {
            let b = b.replace('|', "\\|");
            match (a.is_empty(), b.is_empty()) {
                (_, true) => a.to_string(),
                (true, false) => b,
                (false, false) => format!("{a} {b}"),
            }
        })
        .collect();
    Some(format!("| {} |", joined.join(" | ")))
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
    lines.iter().any(|l| caption(l))
}

/// Whether a line starts with a table caption: `Table 3`, `TABLE II`, `Tabelle 1`, `Tableau 2`.
fn caption(l: &Line) -> bool {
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
}

/// A line saying a table goes on from the page before: `(continued)`, `(Fortsetzung)`,
/// `(suite)`, alone on its line (EP 0 777 732 B1 p. 54).
fn continued(l: &Line) -> bool {
    let t = l.text().to_lowercase();
    let t = t.trim().trim_matches(['(', ')', '.', ' ']);
    ["continued", "cont'd", "fortsetzung", "suite"].contains(&t)
}

/// A `(continued)` line right above a ruled table (within 1.5 cm) goes into its box, out of the
/// text, as in a table without rules: the table then joins the one it continues (EP 0 777 732
/// B1's Table 12).
pub fn take_continued(tables: &mut [Table], lines: &[&Line]) {
    for t in tables {
        let above = lines
            .iter()
            .filter_map(|l| {
                let (a, z) = (l.words.first()?, l.words.last()?);
                let (x, y) = ((a.x0 + z.x1) / 2.0, (a.y0 + a.y1) / 2.0);
                (x > t.bbox[0] && x < t.bbox[2] && y < t.bbox[1]).then_some((y, l))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((y, l)) = above
            && t.bbox[1] - y < 180.0
            && continued(l)
        {
            t.bbox[1] = y - 1.0;
        }
    }
}

/// Whether a block's text runs down or up the page (a sideways table on a born-digital
/// page): in most lines of two words or more, the words lie one under the other, not side by
/// side.
fn sideways(lines: &[Line]) -> bool {
    let multi: Vec<&Line> = lines.iter().filter(|l| l.words.len() >= 2).collect();
    let down = multi
        .iter()
        .filter(|l| {
            let xs = l.words.iter().map(|w| w.x0);
            let spread = xs.clone().fold(f32::MIN, f32::max) - xs.fold(f32::MAX, f32::min);
            let ys = l.words.iter().map(|w| w.y0);
            let run = ys.clone().fold(f32::MIN, f32::max) - ys.fold(f32::MAX, f32::min);
            spread < 0.5 * (l.words[0].x1 - l.words[0].x0) && run > spread
        })
        .count();
    !multi.is_empty() && 2 * down > multi.len()
}

/// A line of turned text in reading coordinates: read upwards (EP's landscape tables), the
/// page's y downwards is the line's x backwards, the page's x its y.
fn turn_line(l: &Line) -> Line {
    let mut words: Vec<Word> = l
        .words
        .iter()
        .map(|w| Word {
            x0: -w.y1,
            x1: -w.y0,
            y0: w.x0,
            y1: w.x1,
            ..w.clone()
        })
        .collect();
    words.sort_by(|a, b| a.x0.total_cmp(&b.x0));
    Line { words }
}

/// A block that is a table with neither rules nor caption (EP 2 202 308 B1: `Chain  CDR
/// Mutated residues` over `V-L  1  30, 31, 34` …; EP 0 777 732 B1: `Batch:  10 g/L  Yeast
/// extract` under `Media Composition:`): at most two title lines, then three lines or more,
/// four in five of them in two columns or more, the columns through all of them; short cells
/// (five words at most, the median: not two columns of prose the layout did not part), and
/// no front page's codes (`(21)`) in the first column.
fn grid(block: &[Line]) -> bool {
    let all: Vec<&Word> = block.iter().flat_map(|l| &l.words).collect();
    let gap = gap_of(&all);
    let groups = |l: &Line| x_groups(&l.words.iter().collect::<Vec<_>>(), gap);
    let lead = block.iter().take_while(|l| groups(l).len() < 2).count();
    let body = &block[lead.min(block.len())..];
    if lead > 2 || body.len() < 3 {
        return false;
    }
    let multi: Vec<&Line> = body.iter().filter(|l| groups(l).len() >= 2).collect();
    if 5 * multi.len() < 4 * body.len() {
        return false;
    }
    let words: Vec<&Word> = body.iter().flat_map(|l| &l.words).collect();
    let cols = x_groups(&words, gap);
    if cols.len() < 2 {
        return false;
    }
    let mut cell_words: Vec<usize> = Vec::new();
    for l in &multi {
        for g in groups(l) {
            cell_words.push(
                l.words
                    .iter()
                    .filter(|w| w.x0 >= g.0 - 0.5 && w.x1 <= g.1 + 0.5)
                    .count(),
            );
        }
    }
    cell_words.sort_unstable();
    // `(21)`, or run into its field's name (`(21)出願番号`, a JP front page).
    let inid = |l: &Line| {
        l.words.first().is_some_and(|w| {
            let b = w.text.as_bytes();
            b.len() >= 4
                && b[0] == b'('
                && b[1].is_ascii_digit()
                && b[2].is_ascii_digit()
                && b[3] == b')'
        })
    };
    if cell_words[cell_words.len() / 2] > 5
        || 2 * multi.iter().filter(|l| inid(l)).count() >= multi.len()
    {
        return false;
    }
    // Each line's cells as text.
    let cells: Vec<Vec<String>> = multi
        .iter()
        .map(|l| {
            groups(l)
                .iter()
                .map(|g| {
                    l.words
                        .iter()
                        .filter(|w| w.x0 >= g.0 - 0.5 && w.x1 <= g.1 + 0.5)
                        .map(|w| w.text.as_str())
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .collect()
        })
        .collect();
    let most =
        |f: &dyn Fn(&Vec<String>) -> bool| 2 * cells.iter().filter(|c| f(c)).count() > cells.len();
    // Not a list: bullets or dashes before the items (`•  WO 9522625 A [0009]`, `-  121 g …`).
    let bullet = |c: &Vec<String>| matches!(c[0].as_str(), "•" | "·" | "-" | "–" | "—" | "*" | "o");
    // Nor a front page's classes or citations flowed in two columns (`A23L 27/20 (2016.01)`,
    // `EP-A1- 1 176 135`), nor text with paragraph numbers.
    // Full-width letters and digits as ASCII (`Ａ６３Ｆ 13/80`, a JP front page).
    let ascii = |t: &str| -> String {
        t.chars()
            .map(|c| match c {
                '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
                _ => c,
            })
            .collect()
    };
    let class = |t: &str| {
        let t = &ascii(t);
        let b = t.as_bytes();
        b.len() >= 4
            && b[0].is_ascii_uppercase()
            && b[1].is_ascii_digit()
            && b[2].is_ascii_digit()
            && b[3].is_ascii_uppercase()
            && t.contains('/')
    };
    let cited = |t: &str| {
        let b = t.as_bytes();
        let office = b.len() > 3
            && b[0].is_ascii_uppercase()
            && b[1].is_ascii_uppercase()
            && (b[2] == b'-' || b[2] == b' ')
            && t.chars().any(|c| c.is_ascii_digit());
        office || class(t)
    };
    // A class's parts may lie in cells of their own (`Ａ６３Ｆ  13/80  (2014.01)`).
    let citations = |c: &Vec<String>| {
        2 * c.iter().filter(|t| cited(t)).count() >= c.len() || class(&c.join(" "))
    };
    let numbered = |c: &Vec<String>| {
        c.iter().any(|t| {
            let b = t.as_bytes();
            b.len() >= 6 && b[0] == b'[' && b[1..5].iter().all(|c| c.is_ascii_digit())
        })
    };
    // Nor terms with their definitions (`d:  number average particle size`, `A:  Primary
    // particles are dispersed.`): two columns, the first's cells ending in a colon.
    let defined = |c: &Vec<String>| c.len() == 2 && c[0].ends_with(':');
    // Nor a table of contents (`1.4  Ethics . . . . . . . .  14`): dot leaders.
    let leaders = |c: &Vec<String>| {
        c.iter()
            .any(|t| t.contains(". . .") || t.contains("....") || t.contains('…'))
    };
    // Nor a listing with line numbers (`88  for sleeptime in sleeptimes:`): the first column
    // numbering the lines, rising by one (more where an empty line has no cell), the rest
    // mostly with code punctuation.
    let numbers: Vec<Option<u32>> = cells.iter().map(|c| c[0].parse().ok()).collect();
    let consecutive = numbers.len() >= 3
        && numbers
            .windows(2)
            .all(|p| matches!(p, [Some(a), Some(b)] if *b > *a && *b - *a <= 3));
    // Code: a call written without a space (`os.waitpid(pid, 0)`; not `Silica sol (OSCAL`),
    // an assignment (`¼` is OCR's `=`), a comment, quotes, a colon or brackets.
    let punctuated = |c: &Vec<String>| {
        let t = c[1..].join(" ");
        let call = t
            .as_bytes()
            .windows(2)
            .any(|w| (w[0].is_ascii_alphanumeric() || w[0] == b'_') && w[1] == b'(');
        call || t.contains(['=', ':', '"', ';', '{', '}', '[', ']', '#', '¼'])
    };
    // Nor a reference list in two columns under its heading (`REFERENCES`, a scanned paper).
    let references = cells.iter().flatten().any(|t| {
        ["references", "bibliography", "literatur", "références"]
            .contains(&t.trim_end_matches(':').to_lowercase().as_str())
    });
    let listing = consecutive && most(&punctuated);
    !most(&bullet)
        && !most(&citations)
        && !cells.iter().any(numbered)
        && !most(&defined)
        && !most(&leaders)
        && !listing
        && !references
}

/// Whether a grid found on a scanned page without rules or caption (PLAN 25 a) reads as a
/// table: four rows or more (not a few lines of a running list); short cells (six words at
/// most: a typewritten page's justified line splits at its wide spaces); most cells holding
/// three letters or digits (not the atom labels of a chemical structure, `N | F. | \`); no
/// INID code (a front page's fields, `(22) Date of Filing:`); not two columns one of which
/// holds only marks of three characters or fewer (a bulleted list, `¢ | Notes module 153;`;
/// a column of a US front page's citations, `2004/0068469 | Al`); not mostly capitals (a
/// flowchart's boxes, `GET CURRENT AND PREVIOUS`; a citation's title); not an EPO form's
/// header (`Datum | Blatt`, `Box No. I`); at least half its rows with two cells filled or
/// more (not a sequence listing's entry, `(A) LENGTH: 18 base pairs` alone on its row); not
/// mostly codons, amino acids and numbers (a sequence listing's lines, `AGC TGC | CAC`,
/// `Ser Cys | His`).
pub fn plausible_scanned_grid(t: &Table) -> bool {
    let cells: Vec<&str> = t.rows.iter().flatten().map(|c| c.trim()).collect();
    let filled: Vec<&str> = cells.iter().copied().filter(|c| !c.is_empty()).collect();
    if t.rows.len() < 4 || filled.is_empty() {
        return false;
    }
    let wide = t
        .rows
        .iter()
        .filter(|r| r.iter().filter(|c| !c.trim().is_empty()).count() >= 2)
        .count();
    if 2 * wide < t.rows.len() {
        return false;
    }
    let residue = |w: &str| {
        (w.len() == 3 && w.chars().all(|c| "ACGTU".contains(c)))
            || [
                "Ala", "Arg", "Asn", "Asp", "Cys", "Gln", "Glu", "Gly", "His", "Ile", "Leu", "Lys",
                "Met", "Phe", "Pro", "Ser", "Thr", "Trp", "Tyr", "Val", "Xaa",
            ]
            .contains(&w)
    };
    // Residues, their positions beside them (`Leu 135`).
    let sequence = |c: &str| {
        c.split_whitespace().any(residue)
            && c.split_whitespace()
                .all(|w| residue(w) || w.chars().all(|c| c.is_ascii_digit()))
    };
    if 2 * filled.iter().filter(|c| sequence(c)).count() >= filled.len() {
        return false;
    }
    let inid = |w: &str| {
        w.len() == 4
            && w.starts_with('(')
            && w.ends_with(')')
            && w[1..3].chars().all(|c| c.is_ascii_digit())
    };
    if filled
        .iter()
        .any(|c| c.split_whitespace().count() > 6 || c.split_whitespace().any(inid))
    {
        return false;
    }
    let alnum = |c: &str| c.chars().filter(|c| c.is_alphanumeric()).count();
    if 2 * filled.iter().filter(|c| alnum(c) >= 3).count() < filled.len() {
        return false;
    }
    let width = t.rows.iter().map(Vec::len).max().unwrap_or(0);
    let marks = |col: usize| {
        t.rows
            .iter()
            .all(|r| r.get(col).is_none_or(|c| c.trim().chars().count() <= 3))
    };
    if width == 2 && (marks(0) || marks(1)) {
        return false;
    }
    let lettered: Vec<&str> = filled
        .iter()
        .copied()
        .filter(|c| c.chars().filter(|c| c.is_alphabetic()).count() >= 3)
        .collect();
    let capitals = lettered
        .iter()
        .filter(|c| !c.chars().any(char::is_lowercase))
        .count();
    if !lettered.is_empty() && 3 * capitals >= 2 * lettered.len() {
        return false;
    }
    let form = |c: &str| {
        c.split_whitespace()
            .any(|w| matches!(w, "Datum" | "Blatt" | "Feuille"))
            || c.starts_with("Box No.")
    };
    !filled.iter().any(|c| form(c))
}

/// Tables without any rules (PLAN 15 (b)), columns aligned by white space only: a layout
/// block that starts with a table caption (`Table III`), then title lines in one piece
/// (`Segmentation Scheme for Alpha Interferon`, kept as text), then rows whose words fall
/// into columns parted by white channels running through every row (wider than `gap_of`,
/// about a line's height). Most rows must have two cells or more; a row with an empty first
/// column continues the row above (a cell's text wrapped), as in `detect_open`; the first
/// row is the header. Not a list of tables (a caption on two lines or more under the first).
/// Only captioned blocks: elsewhere columns of words are as often a
/// front page's fields, a list of references or a formula. Blocks overlapping `taken` are
/// skipped.
pub fn detect_unruled(blocks: &[&[Line]], taken: &[Table]) -> Vec<Table> {
    let mut out = Vec::new();
    for (bi, block) in blocks.iter().enumerate() {
        let Some(first) = block.first() else {
            continue;
        };
        let captioned = caption(first) || continued(first);
        if !captioned && !grid(block) {
            continue;
        }
        // A sideways table (a born-digital page set in landscape, EP 0 777 732 B1 Table 3):
        // its words turned into reading order for the columns; the box stays the page's.
        let turned = sideways(block);
        let turn = |l: &Line| if turned { turn_line(l) } else { l.clone() };
        let mut orig: Vec<&Line> = block.iter().collect();
        let mut lines: Vec<Line> = block.iter().map(turn).collect();
        let all: Vec<&Word> = lines.iter().flat_map(|l| &l.words).collect();
        let gap = gap_of(&all);
        let split = |l: &Line| x_groups(&l.words.iter().collect::<Vec<_>>(), gap).len() >= 2;
        // Rows the layout put in blocks of their own (a sideways table's, each with a wrapped
        // cell): the following blocks while their first line falls into columns.
        // Its parts in the table's columns so far: each over one column, none past the
        // table's right side (a paragraph after the table, `[0145]  Brackets indicate …`,
        // splits at its number but runs on across the page; the left side may hold row
        // names under an empty corner: `< 10 g` under `control (n = 41)  GTG (n = 93)`).
        let fits = |lines: &[Line], l: &Line| {
            let lead = 1 + lines[1..].iter().take_while(|l| !split(l)).count();
            let ws: Vec<&Word> = lines[lead.min(lines.len())..]
                .iter()
                .flat_map(|l| &l.words)
                .collect();
            let cols = x_groups(&ws, gap);
            let Some(right) = cols.last() else {
                return true;
            };
            x_groups(&l.words.iter().collect::<Vec<_>>(), gap)
                .iter()
                .all(|g| {
                    g.1 <= right.1 + 2.0 * gap
                        && cols.iter().filter(|c| g.0 < c.1 && g.1 > c.0).count() <= 1
                })
        };
        let mut joined = 0;
        for next in &blocks[bi + 1..] {
            if next
                .first()
                .is_none_or(|l| caption(l) || !split(&turn(l)) || !fits(&lines, &turn(l)))
            {
                break;
            }
            orig.extend(next.iter());
            lines.extend(next.iter().map(turn));
            joined += 1;
        }
        let lines = &lines[..];
        // The caption, and the title lines under it in one piece; without a caption, the
        // title lines over the grid (`Media Composition:`), if any.
        let lead = if captioned {
            1 + lines[1..].iter().take_while(|l| !split(l)).count()
        } else {
            lines.iter().take_while(|l| !split(l)).count()
        };
        let body = &lines[lead..];
        // A list of tables (`Table 34: COMPLETION_WAIT Fields . . . 117`, a caption a line):
        // no table.
        if body.iter().filter(|l| caption(l)).count() >= 2 {
            continue;
        }
        let multi = body.iter().filter(|l| split(l)).count();
        // The other lines short (a cell wrapped: `40` under `39`), or few: not prose.
        let short = body
            .iter()
            .filter(|l| !split(l))
            .all(|l| l.words.len() <= 3);
        if body.len() < 2 || multi < 2 || (5 * multi < 3 * body.len() && !short) {
            continue;
        }
        if !captioned && (body.len() < 3 || 5 * multi < 4 * body.len()) {
            continue;
        }
        let words: Vec<&Word> = body.iter().flat_map(|l| &l.words).collect();
        // Columns through every row; through the rows under the header if a header cell
        // bridges two columns (`# Permutations of all Sequence Variations`).
        let mut cols = x_groups(&words, gap);
        if cols.len() < 2 {
            let rest: Vec<&Word> = body[1..].iter().flat_map(|l| &l.words).collect();
            cols = x_groups(&rest, gap);
        }
        if cols.len() < 2 {
            continue;
        }
        let col_of = |w: &Word| {
            let cx = (w.x0 + w.x1) / 2.0;
            let dist = |c: &(f32, f32)| {
                if cx < c.0 {
                    c.0 - cx
                } else if cx > c.1 {
                    cx - c.1
                } else {
                    0.0
                }
            };
            (0..cols.len())
                .min_by(|&a, &b| dist(&cols[a]).total_cmp(&dist(&cols[b])))
                .unwrap_or(0)
        };
        let mut rows: Vec<Vec<String>> = Vec::new();
        for l in body {
            let mut cells = vec![String::new(); cols.len()];
            let mut sorted: Vec<&Word> = l.words.iter().collect();
            sorted.sort_by(|a, b| a.x0.total_cmp(&b.x0));
            for w in sorted {
                let c = &mut cells[col_of(w)];
                if !c.is_empty() {
                    c.push(' ');
                }
                c.push_str(&w.text);
            }
            let n = rows.len();
            match rows.last_mut() {
                // A cell's text wrapped: the row's first column empty (not under the header).
                Some(last) if n > 1 && cells[0].is_empty() && !own_row(last, &cells) => {
                    for (a, b) in last.iter_mut().zip(cells) {
                        if !b.is_empty() {
                            if !a.is_empty() {
                                a.push(' ');
                            }
                            a.push_str(&b);
                        }
                    }
                }
                _ => rows.push(cells),
            }
        }
        if rows.len() < 2 {
            continue;
        }
        // The box: the rows' words, from the first row's middle to the last's (a born-digital
        // word box includes the line spacing and reaches into the title above).
        let mid = |l: &Line| {
            let n = l.words.len().max(1) as f32;
            l.words.iter().map(|w| (w.y0 + w.y1) / 2.0).sum::<f32>() / n
        };
        // A `(continued)` line goes into the box, out of the text: the table then joins the
        // one it continues (the text writer joins tables only across nothing but a page break).
        let from = if continued(first) { 0 } else { lead };
        let page_words: Vec<&Word> = orig[from..].iter().flat_map(|l| &l.words).collect();
        let x0 = page_words.iter().map(|w| w.x0).fold(f32::MAX, f32::min);
        let x1 = page_words.iter().map(|w| w.x1).fold(f32::MIN, f32::max);
        let bbox = if turned {
            // Turned, the rows run across the page: the box is the rows' words.
            let y0 = page_words.iter().map(|w| w.y0).fold(f32::MAX, f32::min);
            let y1 = page_words.iter().map(|w| w.y1).fold(f32::MIN, f32::max);
            [x0 - 1.0, y0 - 1.0, x1 + 1.0, y1 + 1.0]
        } else {
            // A quarter of a line's height of slack: a skewed scan's first word sits lower
            // than the line's middle, and its line stayed in the text too (US 4,041,467).
            let slack = 0.25 * gap / 0.8;
            let (y0, y1) = (mid(orig[from]) - slack, mid(orig[orig.len() - 1]) + slack);
            [x0 - 1.0, y0, x1 + 1.0, y1]
        };
        if taken.iter().any(|t| {
            t.bbox[0] < bbox[2] && t.bbox[2] > bbox[0] && t.bbox[1] < bbox[3] && t.bbox[3] > bbox[1]
        }) {
            continue;
        }
        // No line of another block inside the box: the table would take it out of the text
        // and put it in no cell (WO 96/05309, a scanned table set sideways: `D7S2185` and
        // its primers lost).
        let inside = |l: &Line| {
            l.words.first().is_some_and(|w| {
                let (cx, cy) = ((w.x0 + w.x1) / 2.0, (w.y0 + w.y1) / 2.0);
                cx >= bbox[0] && cx <= bbox[2] && cy >= bbox[1] && cy <= bbox[3]
            })
        };
        if blocks
            .iter()
            .enumerate()
            .any(|(k, b)| (k < bi || k > bi + joined) && b.iter().any(inside))
        {
            continue;
        }
        let spans = rows.iter().map(|r| vec![1; r.len()]).collect();
        out.push(Table {
            bbox,
            rows,
            from_image: false,
            spans,
        });
    }
    out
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

    /// The rules of a grid: its column and row edges, each drawn over the whole table.
    fn ruled(xs: &[f32], ys: &[f32]) -> Vec<[f32; 4]> {
        let (x1, y1) = (xs[xs.len() - 1], ys[ys.len() - 1]);
        let down = xs.iter().map(|&x| [x, ys[0], x + 2.0, y1]);
        let across = ys.iter().map(|&y| [xs[0], y, x1, y + 2.0]);
        down.chain(across).collect()
    }

    #[test]
    fn a_ruled_column_holding_several_is_parted() {
        // EP 0 777 732 B1's Table 1: no lines between `Days`, `n`, `Mean` and `p`, nor between
        // the two rows of each ruled one.
        let rules = ruled(&[0.0, 200.0, 800.0], &[0.0, 80.0, 160.0, 240.0]);
        let lines = [
            line(&[("WEIGHT", 210.0), ("CHANGE", 280.0)], 10.0),
            line(
                &[
                    ("Group", 10.0),
                    ("Days", 210.0),
                    ("n", 320.0),
                    ("Mean", 450.0),
                    ("p", 700.0),
                ],
                45.0,
            ),
            line(
                &[
                    ("protein", 10.0),
                    ("1-5", 210.0),
                    ("10", 320.0),
                    ("-6.38", 450.0),
                    ("0.001", 700.0),
                ],
                90.0,
            ),
            line(
                &[
                    ("vehicle", 10.0),
                    ("9", 320.0),
                    ("-0.14", 450.0),
                    ("0.244", 700.0),
                ],
                125.0,
            ),
            line(
                &[
                    ("protein", 10.0),
                    ("1-12", 210.0),
                    ("10", 320.0),
                    ("-14.45", 450.0),
                    ("0.707", 700.0),
                ],
                170.0,
            ),
            line(
                &[
                    ("vehicle", 10.0),
                    ("9", 320.0),
                    ("0.98", 450.0),
                    ("0.380", 700.0),
                ],
                205.0,
            ),
        ];
        let refs: Vec<&Line> = lines.iter().collect();
        let t = detect(&rules, &refs);
        assert_eq!(t.len(), 1);
        let rows: Vec<String> = t[0].rows.iter().map(|r| r.join("|")).collect();
        assert_eq!(
            rows,
            [
                "|WEIGHT CHANGE|||",
                "Group|Days|n|Mean|p",
                "protein|1-5|10|-6.38|0.001",
                "vehicle||9|-0.14|0.244",
                "protein|1-12|10|-14.45|0.707",
                "vehicle||9|0.98|0.380",
            ]
        );
        assert_eq!(t[0].spans[0], [1, 4, 0, 0, 0]);
        // Words with no channel through all the lines: one column, each ruled row one.
        let prose = [
            line(&[("Name", 10.0), ("Description", 210.0)], 10.0),
            line(&[("a", 10.0), ("the", 210.0), ("first", 320.0)], 90.0),
            line(&[("of", 210.0), ("two", 260.0), ("signals", 310.0)], 125.0),
            line(&[("b", 10.0), ("the", 210.0), ("second", 320.0)], 170.0),
            line(&[("signal", 210.0), ("at", 300.0), ("rest", 340.0)], 205.0),
        ];
        let refs: Vec<&Line> = prose.iter().collect();
        let t = detect(&rules, &refs);
        assert_eq!(t[0].rows.len(), 3);
        assert_eq!(t[0].rows[1], ["a", "the first of two signals"]);
    }

    #[test]
    fn a_rule_read_as_a_letter_is_no_text() {
        // A scan's frame ruled twice on the right (600 and 612), a letter read between the
        // two, and `|` read on a column's rule; not a `|` inside a cell.
        let rules = ruled(&[0.0, 300.0, 600.0, 612.0], &[0.0, 40.0, 80.0]);
        let lines = [
            line(
                &[("F3", 10.0), ("|", 292.0), ("51", 400.0), ("H", 601.0)],
                10.0,
            ),
            line(
                &[("a", 10.0), ("|", 100.0), ("b", 120.0), ("44", 400.0)],
                50.0,
            ),
        ];
        let refs: Vec<&Line> = lines.iter().collect();
        let t = detect(&rules, &refs);
        assert_eq!(t[0].rows, [["F3", "51"], ["a | b", "44"]]);
    }

    #[test]
    fn a_continued_line_goes_into_the_ruled_table_below_it() {
        let rules = ruled(&[0.0, 300.0, 600.0], &[100.0, 140.0, 180.0]);
        let lines = [
            line(&[("text", 10.0)], 10.0),
            line(&[("(continued)", 250.0)], 60.0),
            line(&[("Group", 10.0), ("WT", 310.0)], 110.0),
            line(&[("12", 10.0), ("17.6", 310.0)], 150.0),
        ];
        let refs: Vec<&Line> = lines.iter().collect();
        let mut t = detect(&rules, &refs);
        take_continued(&mut t, &refs);
        assert!(holds(&t[0], &lines[1]) && !holds(&t[0], &lines[0]));
        // Not with another line between them.
        let mut t = detect(&rules, &refs);
        let between = line(&[("Mice", 250.0)], 80.0);
        take_continued(&mut t, &[&lines[1], &between, &lines[2], &lines[3]]);
        assert!(!holds(&t[0], &lines[1]));
    }

    #[test]
    fn a_line_of_values_under_a_group_name_is_a_row() {
        let above = ["Batch:", "10 g/L", "Yeast extract"].map(String::from);
        let row = |r: [&str; 3]| own_row(&above, &r.map(String::from));
        assert!(row(["", "5.25 g/L", "(NH4)2SO4"]));
        // A name wrapped over two lines, alone or beside another.
        assert!(!row(["", "", "powder"]) && !row(["", "(dry)", "powder"]));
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
    fn row_cut_by_a_page_break() {
        let row = |c: &[&str]| c.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            join_cut_row(
                "| stringUTF16 | UTF16 refers to … byte |",
                &row(&["", "mark."])
            ),
            Some("| stringUTF16 | UTF16 refers to … byte mark. |".to_string())
        );
        // A new row under a cell spanning rows: not joined.
        let new_entry = row(&["", "Bifidobacterium longum", "Accession no. Q84BY1"]);
        assert_eq!(
            join_cut_row("|  | Agrobacterium vitis | NCBI P33910 |", &new_entry),
            None
        );
        // A filled first cell, or other columns: not joined.
        assert_eq!(join_cut_row("| a | b |", &row(&["x", "y"])), None);
        assert_eq!(join_cut_row("| a | b |", &row(&["", "y", "z"])), None);
    }

    #[test]
    fn entry_numbers_split_a_ruled_row() {
        // EP 89908987: a header row, then one ruled row holding entries 11 and 12, each a
        // compound name wrapped over two lines.
        let mut rules = Vec::new();
        for x in [0.0, 100.0, 700.0] {
            rules.push([x, 0.0, x + 2.0, 240.0]);
        }
        for y in [0.0, 40.0, 240.0] {
            rules.push([0.0, y, 700.0, y + 2.0]);
        }
        let line = |ws: Vec<Word>| Line { words: ws };
        let lines = [
            line(vec![
                word("Nr.", 10.0, 10.0),
                word("Verbindung", 110.0, 10.0),
            ]),
            line(vec![
                word("11", 10.0, 50.0),
                word("1-Benzyl-5-decyloxy-", 110.0, 50.0),
            ]),
            line(vec![word("pyridon;", 110.0, 90.0)]),
            line(vec![
                word("12", 10.0, 140.0),
                word("1-Benzyl-2-hydroxy-", 110.0, 140.0),
            ]),
            line(vec![
                word("pyridon,", 110.0, 180.0),
                word("Schmp.", 210.0, 180.0),
            ]),
        ];
        let refs: Vec<&Line> = lines.iter().collect();
        let t = detect(&rules, &refs);
        assert_eq!(t.len(), 1);
        assert_eq!(
            t[0].rows,
            [
                ["Nr.", "Verbindung"],
                ["11", "1-Benzyl-5-decyloxy- pyridon;"],
                ["12", "1-Benzyl-2-hydroxy- pyridon, Schmp."],
            ]
        );
    }

    #[test]
    fn rules_between_rows_make_one_table() {
        // A standard's definition table: a rule under every entry, a definition wrapped over
        // two lines; then prose and the rule of the next table.
        let ys = [0.0, 60.0, 160.0, 220.0, 400.0];
        let rules: Vec<[f32; 4]> = ys.iter().map(|&y| [0.0, y, 700.0, y + 4.0]).collect();
        let line = |ws: Vec<Word>| Line { words: ws };
        let lines = [
            line(vec![
                word("Name", 10.0, 20.0),
                word("Definition", 300.0, 20.0),
            ]),
            line(vec![
                word("minPUSize", 10.0, 80.0),
                word("Describes", 300.0, 80.0),
            ]),
            line(vec![
                word("the", 300.0, 120.0),
                word("minimum.", 340.0, 120.0),
            ]),
            line(vec![
                word("avgPUSize", 10.0, 180.0),
                word("Average.", 300.0, 180.0),
            ]),
            line(vec![word("Then", 10.0, 300.0), word("prose", 60.0, 300.0)]),
        ];
        let refs: Vec<&Line> = lines.iter().collect();
        let t = detect_open(&rules, &refs, &[]);
        assert_eq!(t.len(), 1);
        assert_eq!(
            t[0].rows,
            [
                ["Name", "Definition"],
                ["minPUSize", "Describes the minimum."],
                ["avgPUSize", "Average."],
            ]
        );
        assert!(!holds(&t[0], &lines[4]));
    }

    #[test]
    fn caption_and_tall_header_over_fewer_rows() {
        // Top rule, a centred caption, three header lines, header rule, two rows, bottom rule
        // (US 12 116 349 Table 2: no caption rule found, eight header lines over five rows).
        let rules = vec![
            [0.0, 0.0, 700.0, 4.0],
            [0.0, 200.0, 700.0, 204.0],
            [0.0, 300.0, 700.0, 304.0],
        ];
        let prose = |y: f32| Line {
            words: [
                "Example",
                "1",
                "is",
                "breaking",
                "the",
                "paradoxical",
                "activation",
            ]
            .iter()
            .scan(116.0, |x, t| {
                let w = word(t, *x, y);
                *x = w.x1 + 8.0;
                Some(w)
            })
            .collect(),
        };
        let lines = [
            prose(20.0),
            Line {
                words: vec![word("conc.", 300.0, 80.0)],
            },
            Line {
                words: vec![word("at", 300.0, 120.0), word("Maximum", 550.0, 120.0)],
            },
            Line {
                words: vec![
                    word("Ex.", 10.0, 160.0),
                    word("HCT", 300.0, 160.0),
                    word("effect", 550.0, 160.0),
                ],
            },
            Line {
                words: vec![
                    word("1", 10.0, 220.0),
                    word("6.9", 300.0, 220.0),
                    word("43%", 550.0, 220.0),
                ],
            },
            Line {
                words: vec![
                    word("2", 10.0, 260.0),
                    word("10.6", 300.0, 260.0),
                    word("46%", 550.0, 260.0),
                ],
            },
        ];
        let refs: Vec<&Line> = lines.iter().collect();
        let t = detect_open(&rules, &refs, &[]);
        assert_eq!(t.len(), 1);
        assert_eq!(
            t[0].rows,
            vec![
                vec![
                    "Ex.".to_string(),
                    "conc. at HCT".into(),
                    "Maximum effect".into()
                ],
                vec!["1".into(), "6.9".into(), "43%".into()],
                vec!["2".into(), "10.6".into(), "46%".into()],
            ]
        );
        // The caption stays text.
        assert!(!holds(&t[0], &lines[0]) && holds(&t[0], &lines[1]));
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

    fn line(ws: &[(&str, f32)], y: f32) -> Line {
        Line {
            words: ws.iter().map(|&(t, x)| word(t, x, y)).collect(),
        }
    }

    #[test]
    fn captioned_block_without_rules_is_a_table() {
        let block = [
            line(&[("Table", 250.0), ("III", 310.0)], 0.0),
            line(&[("Segmentation", 200.0), ("Scheme", 330.0)], 30.0),
            line(
                &[
                    ("Segment", 0.0),
                    ("Amino", 200.0),
                    ("Acids", 260.0),
                    ("Alleles", 400.0),
                ],
                60.0,
            ),
            line(&[("1", 0.0), ("1-21", 200.0), ("5", 400.0)], 90.0),
            line(&[("2", 0.0), ("22-51", 200.0), ("10", 400.0)], 120.0),
        ];
        let t = detect_unruled(&[&block[..]], &[]);
        assert_eq!(t.len(), 1);
        assert_eq!(
            t[0].rows,
            vec![
                vec![
                    "Segment".to_string(),
                    "Amino Acids".into(),
                    "Alleles".into()
                ],
                vec!["1".into(), "1-21".into(), "5".into()],
                vec!["2".into(), "22-51".into(), "10".into()],
            ]
        );
        // Caption and title stay text.
        assert!(!holds(&t[0], &block[0]) && !holds(&t[0], &block[1]) && holds(&t[0], &block[2]));
        // Prose that mentions a table is none.
        let prose = [
            line(
                &[
                    ("Table", 0.0),
                    ("III", 60.0),
                    ("and", 100.0),
                    ("Figure", 140.0),
                ],
                0.0,
            ),
            line(
                &[
                    ("give", 0.0),
                    ("the", 50.0),
                    ("precise", 90.0),
                    ("locations", 170.0),
                ],
                30.0,
            ),
        ];
        assert!(detect_unruled(&[&prose[..]], &[]).is_empty());
    }

    #[test]
    fn values_beside_names_split_into_rows() {
        // A box: header row, then one body row whose cells hold three lines each, no rules
        // between them (EP 2 423 290 B1's prescriptions).
        let mut rules = Vec::new();
        for x in [0.0, 300.0, 600.0] {
            rules.push([x, 0.0, x + 2.0, 130.0]);
        }
        for y in [0.0, 40.0, 130.0] {
            rules.push([0.0, y, 600.0, y + 2.0]);
        }
        let lines = [
            line(&[("Components", 10.0), ("Amount", 310.0)], 10.0),
            line(&[("Menthol", 10.0), ("30.0", 310.0)], 50.0),
            line(&[("Glycerin", 10.0), ("1.0", 310.0)], 75.0),
            line(&[("Sorbitol", 10.0), ("balance", 310.0)], 100.0),
        ];
        let refs: Vec<&Line> = lines.iter().collect();
        let t = detect(&rules, &refs);
        assert_eq!(t.len(), 1);
        assert_eq!(
            t[0].rows,
            vec![
                vec!["Components".to_string(), "Amount".into()],
                vec!["Menthol".into(), "30.0".into()],
                vec!["Glycerin".into(), "1.0".into()],
                vec!["Sorbitol".into(), "balance".into()],
            ]
        );
    }

    #[test]
    fn sideways_table_across_blocks() {
        // A landscape table on a portrait page: each line at one x, read upwards (y falls);
        // each row a block of its own, the second SEQ ID wrapped under the first.
        let up = |t: &str, x: f32, y: f32| Word {
            text: t.into(),
            x0: x,
            y0: y - 10.0 * t.chars().count() as f32,
            x1: x + 20.0,
            y1: y,
            style: Default::default(),
        };
        let vline = |ws: &[(&str, f32)], x: f32| Line {
            words: ws.iter().map(|&(t, y)| up(t, x, y)).collect(),
        };
        let b0 = [
            vline(&[("Table", 2000.0), ("3", 1930.0)], 0.0),
            vline(&[("Name", 3000.0), ("Size", 2000.0), ("SEQ", 1000.0)], 40.0),
            vline(
                &[("sWSS1734", 3000.0), ("72", 2000.0), ("39", 1000.0)],
                80.0,
            ),
            vline(&[("40", 1000.0)], 105.0),
        ];
        let b1 = [
            vline(
                &[("sWSS494", 3000.0), ("112", 2000.0), ("41", 1000.0)],
                160.0,
            ),
            vline(&[("42", 1000.0)], 185.0),
        ];
        let t = detect_unruled(&[&b0[..], &b1[..]], &[]);
        assert_eq!(t.len(), 1);
        assert_eq!(
            t[0].rows,
            vec![
                vec!["Name".to_string(), "Size".into(), "SEQ".into()],
                vec!["sWSS1734".into(), "72".into(), "39 40".into()],
                vec!["sWSS494".into(), "112".into(), "41 42".into()],
            ]
        );
        assert!(!holds(&t[0], &b0[0]) && holds(&t[0], &b1[0]));
        // On the next page, under `(continued)`: a table, the line inside its box.
        let b2 = [
            line(&[("(continued)", 250.0)], 0.0),
            line(&[("Name", 0.0), ("Size", 200.0)], 30.0),
            line(&[("sWSS1174", 0.0), ("144", 200.0)], 60.0),
        ];
        let t = detect_unruled(&[&b2[..]], &[]);
        assert_eq!(t.len(), 1);
        assert!(holds(&t[0], &b2[0]));
    }

    #[test]
    fn following_blocks_join_only_in_the_columns() {
        // The header alone under the caption, an empty corner; the rows a block of their
        // own, their names left of every header cell: they join.
        let head = [
            line(&[("Table", 200.0), ("2", 260.0)], 0.0),
            line(&[("control", 200.0), ("GTG", 400.0)], 30.0),
        ];
        let rows = [
            line(&[("<10g", 0.0), ("41", 200.0), ("4", 400.0)], 60.0),
            line(&[(">20g", 0.0), ("0", 200.0), ("74", 400.0)], 90.0),
        ];
        let t = detect_unruled(&[&head[..], &rows[..]], &[]);
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].rows.len(), 3);
        // A paragraph after a table: split at its number, but running on past the table's
        // right side. It stays text and the table keeps its columns.
        let table = [
            line(&[("Table", 0.0), ("IV", 60.0)], 0.0),
            line(&[("1.", 0.0), ("TGTGATCTG", 200.0)], 30.0),
            line(&[("2.", 0.0), ("GGCACAAAT", 200.0)], 60.0),
        ];
        let prose: Vec<(&str, f32)> = std::iter::once(("[0145]", 0.0))
            .chain((0..8).map(|i| ("Brackets", 100.0 + 85.0 * i as f32)))
            .collect();
        let para = [line(&prose, 90.0)];
        let t = detect_unruled(&[&table[..], &para[..]], &[]);
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].rows.len(), 2);
        assert!(!holds(&t[0], &para[0]));
    }

    #[test]
    fn an_epo_summary_of_requirements_is_a_table() {
        // EP 26206547's search opinion, page 1 (PLAN 25 a): no rules (a grey header band),
        // no caption.
        let row = |a: &[(&str, f32)], b: &str, c: &str, y: f32| {
            let mut ws = a.to_vec();
            ws.extend([(b, 940.0), (c, 1190.0)]);
            line(&ws, y)
        };
        let block = [
            line(
                &[
                    ("Requirements", 0.0),
                    ("Legal", 400.0),
                    ("basis", 460.0),
                    ("(EPC)", 520.0),
                    ("Satisfied", 900.0),
                    ("Suggestions", 1150.0),
                ],
                0.0,
            ),
            row(
                &[("Amendments", 0.0), ("Article", 400.0), ("76(1)", 480.0)],
                "no",
                "yes",
                40.0,
            ),
            row(
                &[("Clarity", 0.0), ("Article", 400.0), ("84", 480.0)],
                "no",
                "implicit",
                80.0,
            ),
            row(
                &[
                    ("Novelty", 0.0),
                    ("Article", 400.0),
                    ("54(1)", 480.0),
                    ("and", 540.0),
                    ("(2)", 580.0),
                ],
                "no",
                "no",
                120.0,
            ),
            row(
                &[
                    ("Inventive", 0.0),
                    ("step", 100.0),
                    ("Article", 400.0),
                    ("56", 480.0),
                ],
                "no",
                "no",
                160.0,
            ),
        ];
        let t = detect_unruled(&[&block[..]], &[]);
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].rows.len(), 5);
        assert_eq!(
            t[0].rows[3],
            ["Novelty", "Article 54(1) and (2)", "no", "no"]
        );
    }

    #[test]
    fn a_grid_without_caption_is_a_table_but_not_a_list() {
        // EP 2 202 308 B1: `Chain  CDR  Mutated residues` over its rows, no caption.
        let grid = [
            line(
                &[
                    ("Chain", 0.0),
                    ("CDR", 200.0),
                    ("Mutated", 400.0),
                    ("residues", 480.0),
                ],
                0.0,
            ),
            line(
                &[("V-L", 0.0), ("1", 200.0), ("30,", 400.0), ("31", 440.0)],
                30.0,
            ),
            line(
                &[("V-L", 0.0), ("2", 200.0), ("52,", 400.0), ("53", 440.0)],
                60.0,
            ),
            line(
                &[("V-H", 0.0), ("2", 200.0), ("55,", 400.0), ("56", 440.0)],
                90.0,
            ),
        ];
        let t = detect_unruled(&[&grid[..]], &[]);
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].rows.len(), 4);
        // A title line over it stays out of the table (`Media Composition:`).
        let titled = [
            line(&[("Media", 150.0), ("Composition:", 210.0)], 0.0),
            line(
                &[
                    ("Batch:", 0.0),
                    ("10", 200.0),
                    ("g/L", 230.0),
                    ("Yeast", 400.0),
                ],
                30.0,
            ),
            line(&[("5.25", 200.0), ("g/L", 250.0), ("Glucose", 400.0)], 60.0),
            line(
                &[
                    ("Feed", 0.0),
                    ("I:", 50.0),
                    ("50", 200.0),
                    ("g/L", 230.0),
                    ("Glucose", 400.0),
                ],
                90.0,
            ),
        ];
        let t = detect_unruled(&[&titled[..]], &[]);
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].rows[0][0], "Batch:");
        // Not a list with bullets, a front page's classes, nor terms with definitions.
        let bullets = [
            line(
                &[("•", 0.0), ("WO", 100.0), ("9522625", 130.0), ("A", 210.0)],
                0.0,
            ),
            line(
                &[("•", 0.0), ("US", 100.0), ("5605793", 130.0), ("A", 210.0)],
                30.0,
            ),
            line(
                &[("•", 0.0), ("EP", 100.0), ("0316018", 130.0), ("A", 210.0)],
                60.0,
            ),
        ];
        let classes = [
            line(
                &[
                    ("A23L", 0.0),
                    ("27/20", 50.0),
                    ("A23L", 400.0),
                    ("27/00", 450.0),
                ],
                0.0,
            ),
            line(
                &[
                    ("A61K", 0.0),
                    ("8/37", 50.0),
                    ("A61Q", 400.0),
                    ("5/02", 450.0),
                ],
                30.0,
            ),
            line(
                &[
                    ("C07C", 0.0),
                    ("67/31", 50.0),
                    ("C11B", 400.0),
                    ("9/00", 450.0),
                ],
                60.0,
            ),
        ];
        let terms = [
            line(
                &[
                    ("d:", 0.0),
                    ("number", 100.0),
                    ("average", 170.0),
                    ("size", 250.0),
                ],
                0.0,
            ),
            line(
                &[
                    ("Di:", 0.0),
                    ("size", 100.0),
                    ("of", 150.0),
                    ("particles", 180.0),
                ],
                30.0,
            ),
            line(
                &[
                    ("n:", 0.0),
                    ("number", 100.0),
                    ("of", 170.0),
                    ("particles", 200.0),
                ],
                60.0,
            ),
        ];
        // Nor a table of contents (a thesis's: `1.4  Ethics . . .  14`) …
        let contents: Vec<Line> = [("1.3", "Challenges", "10"), ("1.4", "Ethics", "14")]
            .iter()
            .chain(&[("1.5", "Context", "15")])
            .enumerate()
            .map(|(i, &(n, t, p))| {
                line(
                    &[
                        (n, 0.0),
                        (t, 100.0),
                        (".", 210.0),
                        (".", 225.0),
                        (".", 240.0),
                        (p, 400.0),
                    ],
                    30.0 * i as f32,
                )
            })
            .collect();
        // … nor a listing with line numbers (a book's Python: `88  for sleeptime in …`).
        let listing = [
            line(
                &[
                    ("88", 0.0),
                    ("for", 100.0),
                    ("sleeptime", 140.0),
                    ("in", 240.0),
                    ("sleeptimes:", 270.0),
                ],
                0.0,
            ),
            line(
                &[
                    ("89", 0.0),
                    ("for", 100.0),
                    ("pctsleep", 140.0),
                    ("in", 230.0),
                    ("sleeppcts:", 260.0),
                ],
                30.0,
            ),
            line(&[("90", 0.0), ("print", 100.0)], 60.0),
            line(&[("91", 0.0), ("print", 100.0), ("x(1)", 160.0)], 90.0),
        ];
        // … nor a JP front page's full-width classes in cells of their own, or its fields
        // with the INID code run into their names.
        let wide: Vec<Line> = ["13/80", "13/2145", "13/70"]
            .iter()
            .enumerate()
            .map(|(i, n)| {
                line(
                    &[("Ａ６３Ｆ", 0.0), (n, 100.0), ("(2014.01)", 250.0)],
                    30.0 * i as f32,
                )
            })
            .collect();
        let fields: Vec<Line> = [
            ("(21)出願番号", "特願2025-203292"),
            ("(22)出願日", "令和7年"),
            ("(43)公開日", "令和8年"),
        ]
        .iter()
        .enumerate()
        .map(|(i, &(a, b))| line(&[(a, 0.0), (b, 200.0)], 30.0 * i as f32))
        .collect();
        let refs = [
            line(
                &[("REFERENCES", 0.0), ("[4]", 300.0), ("Weiser", 340.0)],
                0.0,
            ),
            line(
                &[
                    ("[1]", 0.0),
                    ("Abowd", 40.0),
                    ("[5]", 300.0),
                    ("Want", 340.0),
                ],
                30.0,
            ),
            line(
                &[
                    ("[2]", 0.0),
                    ("Dey", 40.0),
                    ("[6]", 300.0),
                    ("Schilit", 340.0),
                ],
                60.0,
            ),
            line(
                &[
                    ("[3]", 0.0),
                    ("Satya", 40.0),
                    ("[7]", 300.0),
                    ("Davies", 340.0),
                ],
                90.0,
            ),
        ];
        for block in [
            &bullets[..],
            &classes[..],
            &terms[..],
            &contents[..],
            &listing[..],
            &wide[..],
            &fields[..],
            &refs[..],
        ] {
            assert!(detect_unruled(&[block], &[]).is_empty());
        }
        // Numbered rows without code punctuation stay a table (`2  Silica sol (OSCAL 1432)`).
        let numbered: Vec<Line> = ["Glucose (anhydrous)", "Silica (OSCAL)", "Water"]
            .iter()
            .enumerate()
            .map(|(i, t)| line(&[(&*(i + 1).to_string(), 0.0), (t, 100.0)], 30.0 * i as f32))
            .collect();
        assert_eq!(detect_unruled(&[&numbered[..]], &[]).len(), 1);
    }

    #[test]
    fn a_frame_with_column_rules_only_is_a_table() {
        // EP 0 609 533 B1: a frame, one rule between the columns, none between the rows;
        // names beside values line by line.
        let mut rules = Vec::new();
        for x in [0.0, 400.0, 600.0] {
            rules.push([x, 0.0, x + 2.0, 200.0]);
        }
        for y in [0.0, 200.0] {
            rules.push([0.0, y, 600.0, y + 2.0]);
        }
        let lines = [
            line(
                &[
                    ("Eisenoxid-Gehalt", 10.0),
                    ("0,5", 410.0),
                    ("-", 450.0),
                    ("50", 470.0),
                ],
                20.0,
            ),
            line(
                &[
                    ("Oberfläche", 10.0),
                    ("10", 410.0),
                    ("-", 440.0),
                    ("150", 460.0),
                ],
                60.0,
            ),
            line(
                &[
                    ("Stampfdichte", 10.0),
                    ("100", 410.0),
                    ("-", 450.0),
                    ("300", 470.0),
                ],
                100.0,
            ),
            line(
                &[("Chloridgehalt", 10.0), ("<", 410.0), ("1", 430.0)],
                140.0,
            ),
        ];
        let refs: Vec<&Line> = lines.iter().collect();
        let t = detect(&rules, &refs);
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].rows.len(), 4);
        assert_eq!(t[0].rows[3], ["Chloridgehalt", "< 1"]);
        // A frame around two lines of text is no table.
        let text = [line(&[("Some", 10.0), ("words", 410.0)], 20.0)];
        let refs: Vec<&Line> = text.iter().collect();
        assert!(detect(&rules, &refs).is_empty());
    }

    #[test]
    fn scanned_grids_that_are_no_tables() {
        let t = |rows: &[&[&str]]| Table {
            bbox: [0.0; 4],
            rows: rows
                .iter()
                .map(|r| r.iter().map(|c| c.to_string()).collect())
                .collect(),
            from_image: true,
            spans: Vec::new(),
        };
        // AU 1996/55572 B2: a table of amino acids.
        assert!(plausible_scanned_grid(&t(&[
            &["SYMBOL", "", "", "AMINO ACID"],
            &["1-Letter", "", "3-Letter", ""],
            &["Y", "Tyr", "", "tyrosine"],
            &["G", "Gly", "", "glycine"],
            &["F", "Phe", "", "phenylalanine"],
        ])));
        // WO 96/05309 A2: a sequence listing, codons over amino acids.
        assert!(!plausible_scanned_grid(&t(&[
            &["100", "", "105", "", "110"],
            &["AGC TGC", "CAC", "TTG", "CCC TGG", "438"],
            &["Ser Cys", "His", "Leu", "Pro Trp 120", ""],
            &["GGG GGT", "GTC", "CTG", "GAA GCT", "486"],
            &["Gly Gly", "Val", "Leu 135", "Glu Ala", ""],
        ])));
        // WO 96/05309 A2: a sequence listing's entry, one field to a row.
        assert!(!plausible_scanned_grid(&t(&[
            &["(2) INFORMATION FOR SEQ ID NO:47:", "", ""],
            &["(i) SEQUENCE CHARACTERISTICS:", "", ""],
            &["(A) LENGTH: 18 base pairs", "", ""],
            &["(B) TYPE: nucleic acid", "", ""],
            &["(C) STRANDEDNESS: single", "", "18"],
        ])));
        // A bulleted list.
        assert!(!plausible_scanned_grid(&t(&[
            &["¢", "Video module 152;"],
            &["¢", "Notes module 153;"],
            &["e", "Map module 154; and/or"],
            &["e", "Online video module 155."],
        ])));
        // A column of a US front page's citations.
        assert!(!plausible_scanned_grid(&t(&[
            &["2004/0068469", "Al"],
            &["2004/0117302", "Al*"],
            &["2004/0128243", "Al"],
            &["2005/0027617", "Al"],
        ])));
        // A flowchart's boxes.
        assert!(!plausible_scanned_grid(&t(&[
            &["2 FINGERS", "ANGULAR VELOCITY"],
            &["DOWN 2", "TO ZERO"],
            &["GET CURRENT AND PREVIOUS", "@'@"],
            &["POSITIONS OF INNERMOST AND N", ""],
        ])));
        // A structure's atom labels.
        assert!(!plausible_scanned_grid(&t(&[
            &["N", "F.", "\\"],
            &["g", "", "A Q | P"],
            &["AN", "0", "N/S\\ H O"],
            &["H", "", "O"],
        ])));
        // A front page's fields; an EPO form's header.
        assert!(!plausible_scanned_grid(&t(&[
            &[
                "Application No: 2014203034 (22)",
                "Date of Filing:",
                "2014.06.04"
            ],
            &["Publication Date: 2014.07.03", "", ""],
            &["Publication Journal Date: 2014.07.03", "", ""],
            &["Accepted Journal Date: 2016.07.03", "", ""],
        ])));
        assert!(!plausible_scanned_grid(&t(&[
            &["Datum", "Blatt", "Anmelde-Nr:"],
            &["Date", "Sheet 2", "Application No:"],
            &["Date", "Feuille", "Demande n°:"],
            &["1", "Clarity and Conciseness.", ""],
        ])));
    }
}
