//! The comparison as one self-contained HTML page (`okra compare --html FILE`): tiles for
//! the headline numbers, three plain charts (agreement page by page along the first text,
//! differences by kind, furniture on each side), the structure details and the list of
//! differences. Inline SVG, no script; light and dark themes follow the viewer's setting.
//! Colours: the reference palette's first two categorical slots (blue, orange), validated
//! for colour-vision deficiencies in both themes; text stays in the text colours.

use super::Comparison;
use super::align::Kind;
use super::report::context_parts;
use super::structure::Sequence;
use std::fmt::Write;

pub(super) const STYLE: &str = r#"
.viz-root { color-scheme: light; --surface-1:#ffffff; --surface-2:#f5f6f7; --text-primary:#191919;
  --text-secondary:#666666; --grid:#e3e5e8; --series-1:#257de0; --series-2:#f47230; }
@media (prefers-color-scheme: dark) { .viz-root { color-scheme: dark; --surface-1:#191919;
  --surface-2:#232425; --text-primary:#efefef; --text-secondary:#9c9c9c; --grid:#333536;
  --series-1:#338ced; --series-2:#e76624; } }
body { margin:0; }
.viz-root { background:var(--surface-1); color:var(--text-primary); min-height:100vh;
  font:15px/1.5 -apple-system, "Segoe UI", Helvetica, Arial, sans-serif; padding:28px 32px; }
.wrap { max-width: 980px; margin: 0 auto; }
h1 { font-size:22px; margin:0 0 4px; } h2 { font-size:17px; margin:32px 0 10px; }
.sub { color:var(--text-secondary); margin:0 0 20px; }
.tiles { display:grid; grid-template-columns:repeat(4,1fr); gap:12px; }
.tile { background:var(--surface-2); border-radius:8px; padding:12px 14px; }
.tile .v { font-size:26px; font-weight:600; } .tile .l { color:var(--text-secondary); font-size:13px; }
.tile .d { font-size:13px; }
svg text { fill: var(--text-primary); font-size:12px; }
svg .muted { fill: var(--text-secondary); }
.legend { display:flex; gap:18px; font-size:13px; color:var(--text-secondary); margin:4px 0 6px; }
.sw { display:inline-block; width:10px; height:10px; border-radius:2px; margin-right:6px; vertical-align:-1px; }
table { border-collapse:collapse; width:100%; font-size:13px; }
th, td { text-align:left; padding:5px 8px; border-bottom:1px solid var(--grid); vertical-align:top; }
th { color:var(--text-secondary); font-weight:500; }
td.nw { white-space: nowrap; }
td.ctx { font-family: ui-monospace, Menlo, Consolas, monospace; font-size:12px; }
mark { background: none; color: inherit; font-weight:700; text-decoration: underline; }
details summary { cursor:pointer; color:var(--text-secondary); margin:6px 0; }
"#;

pub fn page(c: &Comparison) -> String {
    let [a, b] = &c.sides;
    let al = &c.alignment;
    let mut s = String::new();
    let _ = write!(
        s,
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <title>okra compare: {}</title><style>{STYLE}</style></head>\
         <body><div class=\"viz-root\"><div class=\"wrap\">",
        esc(&a.label)
    );
    let _ = write!(
        s,
        "<h1>okra compare</h1><p class=\"sub\"><span class=\"sw\" style=\"background:var(--series-1)\"></span>first: {}{} &nbsp; \
         <span class=\"sw\" style=\"background:var(--series-2)\"></span>second: {}{}</p>",
        esc(&a.label),
        if a.okra { " (okra)" } else { "" },
        esc(&b.label),
        if b.okra { " (okra)" } else { "" }
    );
    // Tiles.
    let claims = |x: &Vec<Sequence>| -> String {
        match x.len() {
            0 => "–".to_string(),
            1 => x[0].count.to_string(),
            _ => x
                .iter()
                .map(|q| q.count.to_string())
                .collect::<Vec<_>>()
                .join("+"),
        }
    };
    let paras = |x: &Sequence| x.count.to_string();
    let _ = write!(s, "<div class=\"tiles\">");
    tile(
        &mut s,
        &format!("{:.1} %", 100.0 * al.agreement()),
        "of words agree",
        &format!("{} equal words", al.equal),
    );
    tile(
        &mut s,
        &al.differences.len().to_string(),
        "differences",
        "listed at the end",
    );
    tile(
        &mut s,
        &format!(
            "{} / {}",
            claims(&c.structure[0].claims),
            claims(&c.structure[1].claims)
        ),
        "claims, first / second",
        &format!(
            "{} / {}",
            claim_faults(&c.structure[0].claims),
            claim_faults(&c.structure[1].claims)
        ),
    );
    tile(
        &mut s,
        &format!(
            "{} / {}",
            paras(&c.structure[0].paragraphs),
            paras(&c.structure[1].paragraphs)
        ),
        "paragraph numbers, first / second",
        &problems_pair(
            Some(&c.structure[0].paragraphs),
            Some(&c.structure[1].paragraphs),
        ),
    );
    let _ = write!(s, "</div>");

    // Agreement page by page.
    let _ = write!(
        s,
        "<h2>Agreement along the first text, page by page</h2>\
         <p class=\"sub\">Share of each page's words that the second text has at the same place. \
         Low bars point to where the texts part: a front page read in another order, a table, \
         a garbled page.</p>"
    );
    s.push_str(&page_chart(c));

    // Differences by kind.
    let _ = write!(
        s,
        "<h2>Differences by kind</h2><p class=\"sub\">Notation alone (R¹/R1, quotes) is not a \
         difference: {} such words.</p>",
        al.notation
    );
    let rows: Vec<(String, f64, String)> = Kind::ALL
        .iter()
        .map(|&k| {
            let ds: Vec<_> = al.differences.iter().filter(|d| d.kind == k).collect();
            let (wa, wb) = ds
                .iter()
                .fold((0, 0), |(x, y), d| (x + d.a.len(), y + d.b.len()));
            (
                k.name().to_string(),
                ds.len() as f64,
                format!("{} ({wa} / {wb} words)", ds.len()),
            )
        })
        .collect();
    s.push_str(&hbars(&rows, "var(--series-1)"));

    // Review, or the re-check of spots decided for another comparison.
    if let Some(x) = c.review.as_ref().and_then(|r| r.recheck.as_ref()) {
        let _ = write!(
            s,
            "<h2>Re-check of decided spots</h2><p class=\"sub\">Decisions saved for another comparison \
             (another okra version), found again by their context.</p><div class=\"tiles\">"
        );
        tile(
            &mut s,
            &x.fixed.to_string(),
            "fixed",
            "judged wrong then, right now",
        );
        tile(
            &mut s,
            &x.still_wrong.to_string(),
            "still wrong",
            "same reading as then",
        );
        tile(
            &mut s,
            &x.broken.to_string(),
            "newly wrong",
            "judged right then, changed now",
        );
        tile(
            &mut s,
            &x.kept.to_string(),
            "still right",
            &format!(
                "{} read something else, {} not found",
                x.changed, x.not_found
            ),
        );
        s.push_str("</div>");
    } else if let Some(r) = &c.review {
        let k = r.counts;
        let _ = write!(
            s,
            "<h2>Review</h2><p class=\"sub\">{} differences decided against the scan{}: first right {}, \
             second right {}, both wrong {}; can't tell {}; snippet not useful {}.</p>",
            k.decided(),
            if r.exhaustive {
                " (all of them: the counts are exact)"
            } else {
                ""
            },
            k.first,
            k.second,
            k.both,
            k.unsure,
            k.bad_snippet
        );
        let row = |name: &str, e: &super::decisions::Estimate, color: &str| {
            format!(
                "<div style=\"margin:8px 0 2px\"><b>{name}</b> wrong in {:.0} % of the differences \
                 (95 %: {:.0}–{:.0} %): {}{:.0} errors{}</div>\
                 <svg viewBox=\"0 0 920 16\" width=\"100%\" role=\"img\" aria-label=\"{name}\">\
                 <rect x=\"0\" y=\"3\" width=\"920\" height=\"10\" rx=\"5\" fill=\"var(--grid)\"/>\
                 <rect x=\"{:.1}\" y=\"1\" width=\"{:.1}\" height=\"14\" rx=\"4\" fill=\"{color}\" opacity=\"0.25\"/>\
                 <rect x=\"0\" y=\"3\" width=\"{:.1}\" height=\"10\" rx=\"5\" fill=\"{color}\"/></svg>",
                100.0 * e.share.0,
                100.0 * e.share.1,
                100.0 * e.share.2,
                if r.exhaustive { "" } else { "≈ " },
                e.errors.0,
                if r.exhaustive {
                    String::new()
                } else {
                    format!(" ({:.0}–{:.0})", e.errors.1, e.errors.2)
                },
                920.0 * e.share.1,
                920.0 * (e.share.2 - e.share.1),
                (920.0 * e.share.0).max(1.0)
            )
        };
        s.push_str(&row("First", &r.first, "var(--series-1)"));
        s.push_str(&row("Second", &r.second, "var(--series-2)"));
        let _ = write!(
            s,
            "<table style=\"margin-top:12px\"><tr><th>kind</th><th>decided</th><th>of</th>\
             <th>first right</th><th>second right</th><th>both wrong</th></tr>"
        );
        for (kind, n, total) in &r.by_kind {
            if n.decided() + n.unsure == 0 {
                continue;
            }
            let _ = write!(
                s,
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                kind.name(),
                n.decided(),
                total,
                n.first,
                n.second,
                n.both
            );
        }
        s.push_str("</table>");
    }

    // Furniture.
    let [ca, cb] = &c.cleaned;
    let headers = |x: &super::clean::Cleaned| x.headers.iter().map(|h| h.1).sum::<usize>();
    let _ = write!(
        s,
        "<h2>Page furniture and leftovers</h2><p class=\"sub\">Taken out before comparing, \
         counted here: left in a text they mislead readers and language models.</p>\
         <div class=\"legend\"><span><span class=\"sw\" style=\"background:var(--series-1)\"></span>first</span>\
         <span><span class=\"sw\" style=\"background:var(--series-2)\"></span>second</span></div>"
    );
    let pairs = [
        ("running headers", headers(ca), headers(cb)),
        ("page or column numbers", ca.page_numbers, cb.page_numbers),
        ("column-number pairs", ca.column_numbers, cb.column_numbers),
        ("margin line numbers", ca.line_numbers, cb.line_numbers),
        ("drawing sheets", ca.drawing_sheets, cb.drawing_sheets),
    ];
    let shown: Vec<(&str, usize, usize)> = pairs.into_iter().filter(|p| p.1 + p.2 > 0).collect();
    if shown.is_empty() {
        s.push_str("<p>None on either side.</p>");
    } else {
        s.push_str(&grouped_bars(&shown));
    }
    let mut ex = String::new();
    for (name, x) in [("first", ca), ("second", cb)] {
        for (h, n) in x.headers.iter().take(4) {
            let _ = write!(
                ex,
                "<tr><td>{name}</td><td>running header ×{n}</td><td class=\"ctx\">{}</td></tr>",
                esc(h)
            );
        }
        for e in x.line_number_examples.iter().take(4) {
            let _ = write!(
                ex,
                "<tr><td>{name}</td><td>line number in a sentence</td><td class=\"ctx\">… {} …</td></tr>",
                mark_number(e)
            );
        }
    }
    if !ex.is_empty() {
        let _ = write!(
            s,
            "<details><summary>Examples</summary><table><tr><th>text</th><th>what</th><th>as found</th></tr>{ex}</table></details>"
        );
    }

    // Structure.
    let _ = write!(
        s,
        "<h2>Structure</h2><table><tr><th></th><th>first</th><th>second</th></tr>"
    );
    let detail = |x: &Vec<Sequence>| -> String {
        if x.is_empty() {
            return "none found".into();
        }
        x.iter().map(describe).collect::<Vec<_>>().join("<br>")
    };
    let _ = write!(
        s,
        "<tr><td>claims</td><td>{}</td><td>{}</td></tr>",
        detail(&c.structure[0].claims),
        detail(&c.structure[1].claims)
    );
    let _ = write!(
        s,
        "<tr><td>paragraph numbers</td><td>{}</td><td>{}</td></tr>",
        describe(&c.structure[0].paragraphs),
        describe(&c.structure[1].paragraphs)
    );
    let _ = write!(
        s,
        "<tr><td>words compared</td><td>{}</td><td>{}</td></tr>",
        al.tokens[0].len(),
        al.tokens[1].len()
    );
    let _ = write!(
        s,
        "<tr><td>pages</td><td>{}</td><td>{}</td></tr></table>",
        a.pages.len(),
        b.pages.len()
    );

    // Differences.
    let _ = write!(
        s,
        "<h2>Differences</h2><details><summary>All {} differences, in reading order</summary>\
         <table><tr><th>#</th><th>kind</th><th>page</th><th>first</th><th>second</th></tr>",
        al.differences.len()
    );
    for (n, d) in al.differences.iter().enumerate() {
        let page = |side: usize, r: &std::ops::Range<usize>| {
            let t = &al.tokens[side];
            t.get(r.start.min(t.len().saturating_sub(1)))
                .map(|t| c.cleaned[side].pages[t.page].0.clone())
                .unwrap_or_default()
        };
        let _ = write!(
            s,
            "<tr><td>{}</td><td class=\"nw\">{}</td><td class=\"nw\">{} | {}</td><td class=\"ctx\">{}</td><td class=\"ctx\">{}</td></tr>",
            n + 1,
            d.kind.name(),
            esc(&page(0, &d.a)),
            esc(&page(1, &d.b)),
            marked(&al.tokens[0], &d.a),
            marked(&al.tokens[1], &d.b)
        );
    }
    let _ = write!(
        s,
        "</table></details><p class=\"sub\" style=\"margin-top:28px\">okra {}</p></div></div></body></html>",
        esc(crate::version::LONG_VERSION)
    );
    s
}

pub(super) fn tile(s: &mut String, value: &str, label: &str, detail: &str) {
    let _ = write!(
        s,
        "<div class=\"tile\"><div class=\"v\">{}</div><div class=\"l\">{}</div><div class=\"d\">{}</div></div>",
        esc(value),
        esc(label),
        esc(detail)
    );
}

/// `ok / 2 missing` for the tile's detail line.
fn problems_pair(a: Option<&Sequence>, b: Option<&Sequence>) -> String {
    let p = |x: Option<&Sequence>| match x {
        None => "–".to_string(),
        Some(q) if q.count == 0 => "none".to_string(),
        Some(q) => {
            let n = q.missing.len() + q.duplicates.len() + q.out_of_order;
            if n == 0 {
                "in order".to_string()
            } else {
                format!("{n} faults")
            }
        }
    };
    format!("{} / {}", p(a), p(b))
}

/// `in order` or `2 faults` over all claim sets.
fn claim_faults(x: &[Sequence]) -> String {
    if x.is_empty() {
        return "none".into();
    }
    let n: usize = x
        .iter()
        .map(|q| q.missing.len() + q.duplicates.len() + q.out_of_order)
        .sum();
    if n == 0 {
        "in order".into()
    } else {
        format!("{n} faults")
    }
}

fn describe(x: &Sequence) -> String {
    if x.count == 0 {
        return "none".into();
    }
    let mut s = format!(
        "{} ({}–{})",
        x.count,
        x.first.unwrap_or(0),
        x.last.unwrap_or(0)
    );
    let list = |v: &[u32]| {
        let shown: Vec<String> = v.iter().take(12).map(|n| n.to_string()).collect();
        format!(
            "{}{}",
            shown.join(", "),
            if v.len() > 12 { ", …" } else { "" }
        )
    };
    if !x.missing.is_empty() {
        let _ = write!(s, "; missing {}", list(&x.missing));
    }
    if !x.duplicates.is_empty() {
        let _ = write!(s, "; doubled {}", list(&x.duplicates));
    }
    if x.out_of_order > 0 {
        let _ = write!(s, "; {} out of order", x.out_of_order);
    }
    s
}

/// Bars of the first text's pages: the share of each page's words outside any difference.
fn page_chart(c: &Comparison) -> String {
    let al = &c.alignment;
    let pages = c.cleaned[0].pages.len();
    let mut total = vec![0usize; pages];
    let mut differing = vec![0usize; pages];
    for t in &al.tokens[0] {
        total[t.page] += 1;
    }
    for d in &al.differences {
        for i in d.a.clone() {
            differing[al.tokens[0][i].page] += 1;
        }
    }
    let (w, h, left, bottom, top) = (920.0, 200.0, 40.0, 26.0, 10.0);
    let n = pages.max(1) as f64;
    let slot = (w - left) / n;
    let bw = (slot - 2.0).clamp(1.0, 28.0);
    let mut s = format!(
        "<svg viewBox=\"0 0 {w} {h}\" width=\"100%\" role=\"img\" aria-label=\"Agreement per page\">"
    );
    for pct in [0, 50, 100] {
        let y = top + (h - top - bottom) * (1.0 - pct as f64 / 100.0);
        let _ = write!(
            s,
            "<line x1=\"{left}\" x2=\"{w}\" y1=\"{y}\" y2=\"{y}\" stroke=\"var(--grid)\"/>\
             <text x=\"{}\" y=\"{}\" text-anchor=\"end\" class=\"muted\">{pct} %</text>",
            left - 6.0,
            y + 4.0
        );
    }
    let label_every = (pages / 20).max(1);
    for p in 0..pages {
        let share = if total[p] == 0 {
            1.0
        } else {
            1.0 - differing[p] as f64 / total[p] as f64
        };
        let bh = (h - top - bottom) * share;
        let x = left + slot * p as f64 + (slot - bw) / 2.0;
        let y = h - bottom - bh;
        let label = &c.cleaned[0].pages[p].0;
        let _ = write!(
            s,
            "<g><title>{}: {:.0} % of {} words agree</title>\
             <rect x=\"{x:.1}\" y=\"{y:.1}\" width=\"{bw:.1}\" height=\"{bh:.1}\" rx=\"{}\" fill=\"var(--series-1)\"/>\
             <rect x=\"{:.1}\" y=\"{top}\" width=\"{slot:.1}\" height=\"{:.1}\" fill=\"transparent\"/></g>",
            esc(label),
            100.0 * share,
            total[p],
            (bw / 2.0).min(4.0),
            left + slot * p as f64,
            h - top - bottom
        );
        if p % label_every == 0 {
            let _ = write!(
                s,
                "<text x=\"{:.1}\" y=\"{}\" text-anchor=\"middle\" class=\"muted\">{}</text>",
                x + bw / 2.0,
                h - 8.0,
                esc(label.trim_start_matches("p. ").trim_start_matches("sheet "))
            );
        }
    }
    s.push_str("</svg>");
    s
}

/// Horizontal bars, one series: (label, value, text at the bar's end).
pub(super) fn hbars(rows: &[(String, f64, String)], color: &str) -> String {
    let max = rows.iter().map(|r| r.1).fold(1.0, f64::max);
    let (w, row_h, left) = (920.0, 26.0, 150.0);
    let h = row_h * rows.len() as f64 + 6.0;
    let avail = w - left - 190.0;
    let mut s = format!(
        "<svg viewBox=\"0 0 {w} {h}\" width=\"100%\" role=\"img\" aria-label=\"Differences by kind\">"
    );
    for (i, (label, v, text)) in rows.iter().enumerate() {
        let y = 4.0 + row_h * i as f64;
        let bw = (avail * v / max).max(if *v > 0.0 { 2.0 } else { 0.0 });
        let _ = write!(
            s,
            "<text x=\"{}\" y=\"{}\" text-anchor=\"end\">{}</text>\
             <rect x=\"{left}\" y=\"{}\" width=\"{bw:.1}\" height=\"{}\" rx=\"4\" fill=\"{color}\"><title>{}: {}</title></rect>\
             <text x=\"{:.1}\" y=\"{}\" class=\"muted\">{}</text>",
            left - 8.0,
            y + 15.0,
            esc(label),
            y + 3.0,
            row_h - 8.0,
            esc(label),
            esc(text),
            left + bw + 6.0,
            y + 15.0,
            esc(text)
        );
    }
    s.push_str("</svg>");
    s
}

/// Pairs of horizontal bars (first, second) per row, labelled with their values.
fn grouped_bars(rows: &[(&str, usize, usize)]) -> String {
    let max = rows.iter().map(|r| r.1.max(r.2)).max().unwrap_or(1).max(1) as f64;
    let (w, row_h, left) = (920.0, 40.0, 190.0);
    let h = row_h * rows.len() as f64 + 4.0;
    let avail = w - left - 80.0;
    let mut s = format!(
        "<svg viewBox=\"0 0 {w} {h}\" width=\"100%\" role=\"img\" aria-label=\"Furniture per side\">"
    );
    for (i, (label, x, y2)) in rows.iter().enumerate() {
        let y = 4.0 + row_h * i as f64;
        let _ = write!(
            s,
            "<text x=\"{}\" y=\"{}\" text-anchor=\"end\">{}</text>",
            left - 8.0,
            y + 20.0,
            esc(label)
        );
        for (k, (v, color, who)) in [
            (*x, "var(--series-1)", "first"),
            (*y2, "var(--series-2)", "second"),
        ]
        .into_iter()
        .enumerate()
        {
            let by = y + 3.0 + 17.0 * k as f64;
            let bw = (avail * v as f64 / max).max(if v > 0 { 2.0 } else { 0.0 });
            let _ = write!(
                s,
                "<rect x=\"{left}\" y=\"{by}\" width=\"{bw:.1}\" height=\"14\" rx=\"4\" fill=\"{color}\"><title>{who}: {v} {}</title></rect>\
                 <text x=\"{:.1}\" y=\"{}\" class=\"muted\">{v}</text>",
                esc(label),
                left + bw + 6.0,
                by + 11.0
            );
        }
    }
    s.push_str("</svg>");
    s
}

/// A difference in context, its words highlighted (an empty side shows a caret).
fn marked(toks: &[super::align::Token], r: &std::ops::Range<usize>) -> String {
    let (before, mid, after) = context_parts(toks, r);
    let mid = if mid.is_empty() {
        "‸".to_string()
    } else {
        esc(&mid)
    };
    format!("… {} <mark>{mid}</mark> {} …", esc(&before), esc(&after))
}

/// A line-number example (`… a b [5] c d …`), the number highlighted.
fn mark_number(s: &str) -> String {
    let e = esc(s);
    match (e.find('['), e.find(']')) {
        (Some(i), Some(j)) if i < j => {
            format!("{}<mark>{}</mark>{}", &e[..i], &e[i + 1..j], &e[j + 1..])
        }
        _ => e,
    }
}

pub(super) fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
