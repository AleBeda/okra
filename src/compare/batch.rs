//! The combined report over several documents (`okra compare --pairs LIST`): each line of
//! LIST names a first text, a second text and optionally the decisions saved from its review
//! page, tab-separated (paths relative to LIST; `#` starts a comment). Every pair is compared
//! as alone; the report has a row per document and the totals pooled over all of them:
//! agreement over all words, differences by kind, furniture, claims and paragraph numbers
//! with faults, and where decisions exist each side's estimated errors per 1,000 words.

use super::align::Kind;
use super::decisions::{Counts, wilson};
use super::html::{STYLE, esc, hbars, tile};
use super::structure::Sequence;
use super::{Comparison, compare};
use anyhow::{Context, Result, bail};
use pdfium_render::prelude::Pdfium;
use std::fmt::Write;
use std::path::{Path, PathBuf};

/// One line of the list.
pub struct Pair {
    pub first: PathBuf,
    pub second: PathBuf,
    pub decisions: Option<PathBuf>,
}

/// One document's numbers.
pub struct Row {
    pub name: String,
    pub words: [usize; 2],
    pub equal: usize,
    pub differences: Vec<(Kind, usize)>,
    pub total_differences: usize,
    pub claims: [String; 2],
    pub claim_faults: [usize; 2],
    pub paragraphs: [usize; 2],
    pub paragraph_faults: [usize; 2],
    /// Margin line numbers, page/column numbers and running-header lines on each side.
    pub furniture: [[usize; 3]; 2],
    /// Review: verdict counts and each side's estimated errors.
    pub review: Option<(Counts, f64, f64, bool)>,
}

/// Reads the list of pairs.
pub fn read_list(path: &Path) -> Result<Vec<Pair>> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    let base = path.parent().unwrap_or(Path::new("."));
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim_end();
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').map(str::trim).collect();
        if f.len() < 2 || f[0].is_empty() || f[1].is_empty() {
            bail!(
                "{} line {}: needs a first and a second text, separated by a tab",
                path.display(),
                n + 1
            );
        }
        let p = |s: &str| base.join(s);
        out.push(Pair {
            first: p(f[0]),
            second: p(f[1]),
            decisions: f.get(2).filter(|s| !s.is_empty()).map(|s| p(s)),
        });
    }
    if out.is_empty() {
        bail!("{} lists no pairs", path.display());
    }
    Ok(out)
}

/// Compares every pair and collects its row.
pub fn run(pairs: &[Pair], pdfium: Option<&Pdfium>, drawings: bool) -> Result<Vec<Row>> {
    let mut rows = Vec::new();
    for p in pairs {
        let mut c = compare(&p.first, &p.second, pdfium, drawings)
            .with_context(|| format!("comparing {}", p.first.display()))?;
        if let Some(d) = &p.decisions {
            c.review = Some(super::decisions::load(d, &c)?);
        }
        rows.push(row(&c));
    }
    Ok(rows)
}

fn faults(x: &[Sequence]) -> usize {
    x.iter()
        .map(|q| q.missing.len() + q.duplicates.len() + q.out_of_order)
        .sum()
}

fn row(c: &Comparison) -> Row {
    let al = &c.alignment;
    let side = |i: usize| {
        let x = &c.cleaned[i];
        [
            x.line_numbers,
            x.page_numbers + x.column_numbers,
            x.headers.iter().map(|h| h.1).sum(),
        ]
    };
    Row {
        name: format!("{} · {}", c.sides[0].label, c.sides[1].label),
        words: [al.tokens[0].len(), al.tokens[1].len()],
        equal: al.equal,
        differences: Kind::ALL
            .iter()
            .map(|k| (*k, al.differences.iter().filter(|d| d.kind == *k).count()))
            .collect(),
        total_differences: al.differences.len(),
        claims: [
            super::report::claim_sets(&c.structure[0].claims),
            super::report::claim_sets(&c.structure[1].claims),
        ],
        claim_faults: [
            faults(&c.structure[0].claims),
            faults(&c.structure[1].claims),
        ],
        paragraphs: [
            c.structure[0].paragraphs.count,
            c.structure[1].paragraphs.count,
        ],
        paragraph_faults: [
            faults(std::slice::from_ref(&c.structure[0].paragraphs)),
            faults(std::slice::from_ref(&c.structure[1].paragraphs)),
        ],
        furniture: [side(0), side(1)],
        review: c
            .review
            .as_ref()
            .map(|r| (r.counts, r.first.errors.0, r.second.errors.0, r.exhaustive)),
    }
}

fn agreement(equal: usize, words: [usize; 2]) -> f64 {
    let n = words[0] + words[1];
    if n == 0 {
        1.0
    } else {
        2.0 * equal as f64 / n as f64
    }
}

/// Errors per 1,000 words.
fn per_k(errors: f64, words: usize) -> f64 {
    if words == 0 {
        0.0
    } else {
        1000.0 * errors / words as f64
    }
}

/// The table for the terminal.
pub fn text(rows: &[Row]) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "okra compare: {} documents\n", rows.len());
    let _ = writeln!(
        s,
        "  {:<34} {:>7} {:>7} {:>8} {:>6}  {:<22} {:<22} {:>10}",
        "document (first · second)",
        "words 1",
        "words 2",
        "agree",
        "diffs",
        "claims first",
        "claims second",
        "line nos 2"
    );
    for r in rows {
        let _ = writeln!(
            s,
            "  {:<34} {:>7} {:>7} {:>7.1}% {:>6}  {:<22} {:<22} {:>10}",
            cut(&r.name, 34),
            r.words[0],
            r.words[1],
            100.0 * agreement(r.equal, r.words),
            r.total_differences,
            cut(&with_faults(&r.claims[0], r.claim_faults[0]), 22),
            cut(&with_faults(&r.claims[1], r.claim_faults[1]), 22),
            r.furniture[1][0]
        );
    }
    let t = totals(rows);
    let _ = writeln!(
        s,
        "\n  All: {} + {} words, {:.1} % agree, {} differences ({}).",
        t.words[0],
        t.words[1],
        100.0 * agreement(t.equal, t.words),
        t.differences,
        Kind::ALL
            .iter()
            .zip(&t.by_kind)
            .filter(|(_, n)| **n > 0)
            .map(|(k, n)| format!("{} {n}", k.name()))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let _ = writeln!(
        s,
        "  Claims with faults: first {}, second {}; paragraph numbers with faults: first {}, second {}.",
        t.claim_faults[0], t.claim_faults[1], t.paragraph_faults[0], t.paragraph_faults[1]
    );
    let _ = writeln!(
        s,
        "  Left in (first / second): margin line numbers {} / {}, page or column numbers {} / {}, running headers {} / {}.",
        t.furniture[0][0],
        t.furniture[1][0],
        t.furniture[0][1],
        t.furniture[1][1],
        t.furniture[0][2],
        t.furniture[1][2]
    );
    if t.reviewed > 0 {
        let (p1, l1, h1) = wilson(t.counts.first_wrong(), t.counts.decided());
        let (p2, l2, h2) = wilson(t.counts.second_wrong(), t.counts.decided());
        let _ = writeln!(
            s,
            "  Review ({} document{}, {} differences decided): first wrong in {:.0} % ({:.0}–{:.0} %), ≈ {:.1} errors per 1,000 words; second wrong in {:.0} % ({:.0}–{:.0} %), ≈ {:.1} per 1,000 words.",
            t.reviewed,
            if t.reviewed == 1 { "" } else { "s" },
            t.counts.decided(),
            100.0 * p1,
            100.0 * l1,
            100.0 * h1,
            per_k(t.errors[0], t.reviewed_words[0]),
            100.0 * p2,
            100.0 * l2,
            100.0 * h2,
            per_k(t.errors[1], t.reviewed_words[1])
        );
    }
    s
}

fn with_faults(s: &str, n: usize) -> String {
    if n == 0 {
        s.to_string()
    } else {
        format!("{s} ({n} faults)")
    }
}

fn cut(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(n - 1).collect::<String>())
    }
}

/// Sums over all documents.
struct Totals {
    words: [usize; 2],
    equal: usize,
    differences: usize,
    by_kind: Vec<usize>,
    claim_faults: [usize; 2],
    paragraph_faults: [usize; 2],
    furniture: [[usize; 3]; 2],
    reviewed: usize,
    reviewed_words: [usize; 2],
    counts: Counts,
    errors: [f64; 2],
}

fn totals(rows: &[Row]) -> Totals {
    let mut t = Totals {
        words: [0; 2],
        equal: 0,
        differences: 0,
        by_kind: vec![0; Kind::ALL.len()],
        claim_faults: [0; 2],
        paragraph_faults: [0; 2],
        furniture: [[0; 3]; 2],
        reviewed: 0,
        reviewed_words: [0; 2],
        counts: Counts::default(),
        errors: [0.0; 2],
    };
    for r in rows {
        for i in 0..2 {
            t.words[i] += r.words[i];
            t.claim_faults[i] += r.claim_faults[i];
            t.paragraph_faults[i] += r.paragraph_faults[i];
            for k in 0..3 {
                t.furniture[i][k] += r.furniture[i][k];
            }
        }
        t.equal += r.equal;
        t.differences += r.total_differences;
        for (i, (_, n)) in r.differences.iter().enumerate() {
            t.by_kind[i] += n;
        }
        if let Some((c, e1, e2, _)) = r.review {
            t.reviewed += 1;
            t.reviewed_words[0] += r.words[0];
            t.reviewed_words[1] += r.words[1];
            t.counts.first += c.first;
            t.counts.second += c.second;
            t.counts.both += c.both;
            t.counts.unsure += c.unsure;
            t.counts.bad_snippet += c.bad_snippet;
            t.errors[0] += e1;
            t.errors[1] += e2;
        }
    }
    t
}

/// The combined report as an HTML page.
pub fn page(rows: &[Row]) -> String {
    let t = totals(rows);
    let mut s = String::new();
    let _ = write!(
        s,
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <title>okra compare: {} documents</title><style>{STYLE}</style></head>\
         <body><div class=\"viz-root\"><div class=\"wrap\"><h1>okra compare: {} documents</h1>\
         <p class=\"sub\"><span class=\"sw\" style=\"background:var(--series-1)\"></span>first text (usually okra) &nbsp; \
         <span class=\"sw\" style=\"background:var(--series-2)\"></span>second text</p><div class=\"tiles\">",
        rows.len(),
        rows.len()
    );
    tile(
        &mut s,
        &format!("{:.1} %", 100.0 * agreement(t.equal, t.words)),
        "of all words agree",
        &format!("{} + {} words", t.words[0], t.words[1]),
    );
    tile(
        &mut s,
        &t.differences.to_string(),
        "differences",
        "in all documents",
    );
    tile(
        &mut s,
        &format!("{} / {}", t.claim_faults[0], t.claim_faults[1]),
        "claim numbering faults",
        "first / second",
    );
    tile(
        &mut s,
        &format!("{} / {}", t.furniture[0][0], t.furniture[1][0]),
        "margin line numbers left in",
        "first / second",
    );
    s.push_str("</div>");

    if t.reviewed > 0 {
        let (p1, l1, h1) = wilson(t.counts.first_wrong(), t.counts.decided());
        let (p2, l2, h2) = wilson(t.counts.second_wrong(), t.counts.decided());
        let _ = write!(
            s,
            "<h2>Review</h2><p class=\"sub\">{} document{} reviewed, {} differences decided against the scan: \
             first right {}, second right {}, both wrong {}.</p>\
             <p><b>First</b> wrong in {:.0} % of the differences (95 %: {:.0}–{:.0} %), ≈ {:.1} errors per 1,000 words.<br>\
             <b>Second</b> wrong in {:.0} % (95 %: {:.0}–{:.0} %), ≈ {:.1} errors per 1,000 words.</p>",
            t.reviewed,
            if t.reviewed == 1 { "" } else { "s" },
            t.counts.decided(),
            t.counts.first,
            t.counts.second,
            t.counts.both,
            100.0 * p1,
            100.0 * l1,
            100.0 * h1,
            per_k(t.errors[0], t.reviewed_words[0]),
            100.0 * p2,
            100.0 * l2,
            100.0 * h2,
            per_k(t.errors[1], t.reviewed_words[1])
        );
        let pairs: Vec<(String, f64, f64)> = rows
            .iter()
            .filter_map(|r| {
                r.review.map(|(_, e1, e2, _)| {
                    (r.name.clone(), per_k(e1, r.words[0]), per_k(e2, r.words[1]))
                })
            })
            .collect();
        s.push_str("<p class=\"sub\">Estimated errors per 1,000 words, by document.</p>");
        s.push_str(&grouped(&pairs, 1));
    }

    let _ = write!(
        s,
        "<h2>Agreement by document</h2><p class=\"sub\">Share of words the two texts have in common.</p>"
    );
    let agree: Vec<(String, f64, String)> = rows
        .iter()
        .map(|r| {
            let a = agreement(r.equal, r.words);
            (cut(&r.name, 22), 100.0 * a, format!("{:.1} %", 100.0 * a))
        })
        .collect();
    s.push_str(&hbars(&agree, "var(--series-1)"));

    let _ = write!(
        s,
        "<h2>Margin line numbers left in, by document</h2><p class=\"sub\">Not compared, but they mislead \
         readers and language models.</p>"
    );
    let lines: Vec<(String, f64, f64)> = rows
        .iter()
        .map(|r| {
            (
                r.name.clone(),
                r.furniture[0][0] as f64,
                r.furniture[1][0] as f64,
            )
        })
        .collect();
    s.push_str(&grouped(&lines, 0));

    let _ = write!(s, "<h2>Differences by kind, all documents</h2>");
    let kinds: Vec<(String, f64, String)> = Kind::ALL
        .iter()
        .zip(&t.by_kind)
        .map(|(k, n)| (k.name().to_string(), *n as f64, n.to_string()))
        .collect();
    s.push_str(&hbars(&kinds, "var(--series-1)"));

    let _ = write!(
        s,
        "<h2>Documents</h2><table><tr><th>document</th><th>words</th><th>agree</th><th>differences</th>\
         <th>claims, first</th><th>claims, second</th><th>paragraph numbers</th><th>line numbers left</th>\
         <th>review</th></tr>"
    );
    for r in rows {
        let review = r.review.map_or("–".to_string(), |(c, e1, e2, all)| {
            format!(
                "{} decided{}: first {:.1}, second {:.1} errors / 1,000 words",
                c.decided(),
                if all { " (all)" } else { "" },
                per_k(e1, r.words[0]),
                per_k(e2, r.words[1])
            )
        });
        let _ = write!(
            s,
            "<tr><td>{}</td><td>{} / {}</td><td>{:.1} %</td><td>{}</td><td>{}</td><td>{}</td>\
             <td>{} / {}{}</td><td>{} / {}</td><td>{}</td></tr>",
            esc(&r.name),
            r.words[0],
            r.words[1],
            100.0 * agreement(r.equal, r.words),
            r.total_differences,
            esc(&with_faults(&r.claims[0], r.claim_faults[0])),
            esc(&with_faults(&r.claims[1], r.claim_faults[1])),
            r.paragraphs[0],
            r.paragraphs[1],
            if r.paragraph_faults[0] + r.paragraph_faults[1] > 0 {
                format!(
                    " ({} / {} faults)",
                    r.paragraph_faults[0], r.paragraph_faults[1]
                )
            } else {
                String::new()
            },
            r.furniture[0][0],
            r.furniture[1][0],
            esc(&review)
        );
    }
    let _ = write!(
        s,
        "</table><p class=\"sub\" style=\"margin-top:28px\">okra {}</p></div></div></body></html>",
        esc(crate::version::LONG_VERSION)
    );
    s
}

/// Pairs of bars (first, second) per document, labelled with their values.
fn grouped(rows: &[(String, f64, f64)], decimals: usize) -> String {
    let max = rows
        .iter()
        .map(|r| r.1.max(r.2))
        .fold(0.0, f64::max)
        .max(1e-9);
    let (w, row_h, left) = (920.0, 40.0, 220.0);
    let h = row_h * rows.len() as f64 + 4.0;
    let avail = w - left - 80.0;
    let mut s = format!("<svg viewBox=\"0 0 {w} {h}\" width=\"100%\" role=\"img\">");
    for (i, (label, a, b)) in rows.iter().enumerate() {
        let y = 4.0 + row_h * i as f64;
        let _ = write!(
            s,
            "<text x=\"{}\" y=\"{}\" text-anchor=\"end\">{}</text>",
            left - 8.0,
            y + 20.0,
            esc(&cut(label, 30))
        );
        for (k, (v, color, who)) in [
            (*a, "var(--series-1)", "first"),
            (*b, "var(--series-2)", "second"),
        ]
        .into_iter()
        .enumerate()
        {
            let by = y + 3.0 + 17.0 * k as f64;
            let bw = (avail * v / max).max(if v > 0.0 { 2.0 } else { 0.0 });
            let _ = write!(
                s,
                "<rect x=\"{left}\" y=\"{by}\" width=\"{bw:.1}\" height=\"14\" rx=\"4\" fill=\"{color}\">\
                 <title>{who}: {v:.decimals$}</title></rect>\
                 <text x=\"{:.1}\" y=\"{}\" class=\"muted\">{v:.decimals$}</text>",
                left + bw + 6.0,
                by + 11.0
            );
        }
    }
    s.push_str("</svg>");
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_reads_pairs_relative_to_itself() {
        let dir = std::env::temp_dir().join(format!("okra-pairs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let list = dir.join("pairs.tsv");
        std::fs::write(
            &list,
            "# first\tsecond\tdecisions\na.txt\tb.xml\n\nc.txt\td.pdf\tc.json\n",
        )
        .unwrap();
        let p = read_list(&list).unwrap();
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].second, dir.join("b.xml"));
        assert!(p[0].decisions.is_none());
        assert_eq!(
            p[1].decisions.as_deref(),
            Some(dir.join("c.json").as_path())
        );
        std::fs::write(&list, "only-one-field\n").unwrap();
        assert!(read_list(&list).is_err());
        let _ = std::fs::remove_file(&list);
        let _ = std::fs::remove_dir(&dir);
    }
}
