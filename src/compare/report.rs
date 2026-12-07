//! The comparison as text for the terminal: the summary (structure, furniture, agreement,
//! differences by kind) and the list of differences, each with its page and a few words of
//! context on both sides.

use super::Comparison;
use super::align::{Difference, Kind, Token};
use super::structure::Sequence;
use std::fmt::Write;

/// Words of context shown on each side of a difference.
const CONTEXT: usize = 4;

pub fn summary(c: &Comparison) -> String {
    let [a, b] = &c.sides;
    let al = &c.alignment;
    let mut s = String::new();
    let w = 28;
    let _ = writeln!(s, "okra compare");
    let _ = writeln!(
        s,
        "  first:  {}{}",
        a.label,
        if a.okra { " (okra)" } else { "" }
    );
    let _ = writeln!(
        s,
        "  second: {}{}",
        b.label,
        if b.okra { " (okra)" } else { "" }
    );
    let _ = writeln!(s);
    let row = |s: &mut String, name: &str, x: String, y: String| {
        let _ = writeln!(s, "  {name:<w$} {x:<26} {y}");
    };
    row(&mut s, "", "first".into(), "second".into());
    row(
        &mut s,
        "words compared",
        al.tokens[0].len().to_string(),
        al.tokens[1].len().to_string(),
    );
    row(
        &mut s,
        "pages",
        a.pages.len().to_string(),
        b.pages.len().to_string(),
    );
    row(
        &mut s,
        "paragraph numbers",
        seq(&c.structure[0].paragraphs),
        seq(&c.structure[1].paragraphs),
    );
    let claims = |x: &Vec<Sequence>| claim_sets(x);
    row(
        &mut s,
        "claims",
        claims(&c.structure[0].claims),
        claims(&c.structure[1].claims),
    );
    let _ = writeln!(s, "\n  Furniture (taken out before comparing)");
    let [ca, cb] = &c.cleaned;
    let headers = |x: &super::clean::Cleaned| x.headers.iter().map(|h| h.1).sum::<usize>();
    row(
        &mut s,
        "running headers",
        headers(ca).to_string(),
        headers(cb).to_string(),
    );
    row(
        &mut s,
        "page or column numbers",
        ca.page_numbers.to_string(),
        cb.page_numbers.to_string(),
    );
    row(
        &mut s,
        "column numbers",
        ca.column_numbers.to_string(),
        cb.column_numbers.to_string(),
    );
    row(
        &mut s,
        "margin line numbers left",
        ca.line_numbers.to_string(),
        cb.line_numbers.to_string(),
    );
    for (name, x) in [("first", ca), ("second", cb)] {
        for (h, n) in x.headers.iter().take(3) {
            let _ = writeln!(s, "    {name}: header ×{n}: {h}");
        }
        for e in x.line_number_examples.iter().take(3) {
            let _ = writeln!(s, "    {name}: line number in text: … {e} …");
        }
    }
    if ca.drawing_sheets + cb.drawing_sheets + ca.charts + cb.charts > 0 {
        row(
            &mut s,
            "okra drawing sheets, charts",
            format!("{}, {}", ca.drawing_sheets, ca.charts),
            format!("{}, {}", cb.drawing_sheets, cb.charts),
        );
    }
    let _ = writeln!(s, "\n  Agreement");
    let _ = writeln!(
        s,
        "    {:.1} % of words agree ({} equal); {} more written differently (R¹/R1, quotes)",
        100.0 * al.agreement(),
        al.equal,
        al.notation
    );
    let _ = writeln!(s, "    {} differences:", al.differences.len());
    for k in Kind::ALL {
        let ds: Vec<&Difference> = al.differences.iter().filter(|d| d.kind == k).collect();
        if ds.is_empty() {
            continue;
        }
        let (wa, wb): (usize, usize) = ds
            .iter()
            .map(|d| (d.a.len(), d.b.len()))
            .fold((0, 0), |(x, y), (p, q)| (x + p, y + q));
        let _ = writeln!(
            s,
            "      {:<16} {:>6}   ({} words in first, {} in second)",
            k.name(),
            ds.len(),
            wa,
            wb
        );
    }
    if let Some(x) = c.review.as_ref().and_then(|r| r.recheck.as_ref()) {
        let _ = writeln!(
            s,
            "\n  Re-check of the decided spots (saved for another comparison)\n    fixed {}, still wrong {}, still right {}, newly wrong {}, reading something else {}, not found {}",
            x.fixed, x.still_wrong, x.kept, x.broken, x.changed, x.not_found
        );
    } else if let Some(r) = &c.review {
        let _ = writeln!(
            s,
            "\n  Review ({})",
            if r.exhaustive {
                "every difference decided"
            } else {
                "a sample of the differences"
            }
        );
        let k = r.counts;
        let _ = writeln!(
            s,
            "    {} decided: first right {}, second right {}, both wrong {}; can't tell {}, snippet not useful {}",
            k.decided(),
            k.first,
            k.second,
            k.both,
            k.unsure,
            k.bad_snippet
        );
        if k.first_imperfect + k.second_imperfect + k.both_imperfect > 0 {
            let _ = writeln!(
                s,
                "    imperfect: first better but imperfect {}, second better but imperfect {}, both acceptable but imperfect {}",
                k.first_imperfect, k.second_imperfect, k.both_imperfect
            );
        }
        for (name, e) in [("first", &r.first), ("second", &r.second)] {
            let _ = writeln!(
                s,
                "    {name:<6} wrong in {:.0} % of the differences (95 %: {:.0}–{:.0} %): {} {:.0} errors{}",
                100.0 * e.share.0,
                100.0 * e.share.1,
                100.0 * e.share.2,
                if r.exhaustive { "" } else { "≈" },
                e.errors.0,
                if r.exhaustive {
                    String::new()
                } else {
                    format!(" ({:.0}–{:.0})", e.errors.1, e.errors.2)
                }
            );
        }
        for (kind, n, total) in &r.by_kind {
            if n.decided() + n.unsure == 0 {
                continue;
            }
            let _ = writeln!(
                s,
                "      {:<16} {:>4} of {:<5} decided: first right {}, second right {}, both wrong {}",
                kind.name(),
                n.decided(),
                total,
                n.first,
                n.second,
                n.both
            );
        }
    }
    s
}

/// The differences, one per line: number, kind, page, and both sides in context.
pub fn differences(c: &Comparison) -> String {
    let al = &c.alignment;
    let mut s = String::new();
    for (n, d) in al.differences.iter().enumerate() {
        let page = |side: usize, toks: &[Token], r: &std::ops::Range<usize>| {
            let i = r.start.min(toks.len().saturating_sub(1));
            toks.get(i)
                .map(|t| c.cleaned[side].pages[t.page].0.clone())
                .unwrap_or_default()
        };
        let _ = writeln!(
            s,
            "#{} {} ({} | {})",
            n + 1,
            d.kind.name(),
            page(0, &al.tokens[0], &d.a),
            page(1, &al.tokens[1], &d.b)
        );
        let _ = writeln!(s, "  first:  {}", context(&al.tokens[0], &d.a));
        let _ = writeln!(s, "  second: {}", context(&al.tokens[1], &d.b));
    }
    s
}

/// `… before [differing words] after …`, the differing words cut to 30 for long passages.
pub fn context(toks: &[Token], r: &std::ops::Range<usize>) -> String {
    let (before, mid, after) = context_parts(toks, r);
    format!("… {before} [{mid}] {after} …")
}

/// The words before a difference, the differing words (a long passage cut to its ends) and
/// the words after.
pub fn context_parts(toks: &[Token], r: &std::ops::Range<usize>) -> (String, String, String) {
    let words = |r: std::ops::Range<usize>| {
        toks[r]
            .iter()
            .map(|t| t.text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    };
    let before = words(r.start.saturating_sub(CONTEXT)..r.start);
    let after = words(r.end..(r.end + CONTEXT).min(toks.len()));
    let mid = if r.len() > 30 {
        format!(
            "{} … ({} words) … {}",
            words(r.start..r.start + 12),
            r.len(),
            words(r.end - 12..r.end)
        )
    } else {
        words(r.clone())
    };
    (before, mid, after)
}

/// Claim sets: `6 (1–6)`, or `3 sets: 6 (1–6) · 5 (1–5) · 6 (1–6)`.
pub fn claim_sets(x: &[Sequence]) -> String {
    match x {
        [] => "none found".into(),
        [one] => seq(one),
        many => format!(
            "{} sets: {}",
            many.len(),
            many.iter().map(seq).collect::<Vec<_>>().join(" · ")
        ),
    }
}

/// `114, 0001–0114` and what is wrong with it.
pub fn seq(x: &Sequence) -> String {
    if x.count == 0 {
        return "none".into();
    }
    let mut s = format!(
        "{} ({}–{})",
        x.count,
        x.first.unwrap_or(0),
        x.last.unwrap_or(0)
    );
    let mut bad = Vec::new();
    if !x.missing.is_empty() {
        bad.push(format!("{} missing", x.missing.len()));
    }
    if !x.duplicates.is_empty() {
        bad.push(format!("{} doubled", x.duplicates.len()));
    }
    if x.out_of_order > 0 {
        bad.push(format!("{} out of order", x.out_of_order));
    }
    if !bad.is_empty() {
        let _ = write!(s, ", {}", bad.join(", "));
    }
    s
}
