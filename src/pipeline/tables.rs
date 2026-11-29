//! Ruled tables of born-digital documents (docs/NPL.md §7 step 9; standards are full of
//! them): the cell borders are thin vector paths, so the grid is exact. Words are assigned
//! to cells by position, and the text files get the table as a pipe table (Markdown), not
//! as scrambled cell fragments. Pure: rules and words in, tables out.

use crate::pipeline::ocr::Line;

/// A table: its box (x0, y0, x1, y1 in the page image's pixels) and its cells' text, row by
/// row.
#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    pub bbox: [f32; 4],
    pub rows: Vec<Vec<String>>,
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
        let mut rows: Vec<Vec<String>> = cells
            .into_iter()
            .map(|row| {
                row.into_iter()
                    .map(|mut words| {
                        // Lines of a cell top to bottom (a new line when the top moves by
                        // more than half a word's height), words left to right.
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
                                l.into_iter().map(|w| w.2).collect::<Vec<_>>().join(" ")
                            })
                            .collect::<Vec<_>>()
                            .join(" ")
                    })
                    .collect()
            })
            .filter(|row: &Vec<String>| row.iter().any(|c| !c.is_empty()))
            .collect();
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
        for r in &mut rows {
            let kept: Vec<String> = r
                .drain(..)
                .zip(&used)
                .filter(|(_, u)| **u)
                .map(|(c, _)| c)
                .collect();
            *r = kept;
        }
        out.push(Table { bbox, rows });
    }
    out
}

/// A table as a pipe table: the first row as the header, `|` in cells escaped.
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
    let (cx, cy) = ((a.x0 + z.x1) / 2.0, (a.y0 + a.y1) / 2.0);
    cx >= t.bbox[0] && cx <= t.bbox[2] && cy >= t.bbox[1] && cy <= t.bbox[3]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::ocr::Word;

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
