//! What is compared and what is only counted. Page furniture (running headers, page and
//! column numbers, margin line numbers left in the text) and okra's markup (`[[page 4]]`,
//! drawing-sheet lines, mermaid charts) are taken out before the alignment; furniture is
//! counted with examples, because left in a text it misleads readers and LLMs (owner).

use super::Side;
use std::collections::HashMap;

/// A side's text as compared, page by page, and the furniture taken out of it.
#[derive(Default)]
pub struct Cleaned {
    /// (page label, text to compare).
    pub pages: Vec<(String, String)>,
    /// For each compared page, its index among the side's pages (drawing pages left out).
    pub source: Vec<usize>,
    /// Running header and footer lines (normalised) and how often each occurs.
    pub headers: Vec<(String, usize)>,
    /// Lines that are only a page number (`12`, `- 12 -`).
    pub page_numbers: usize,
    /// Lines that are a column-number pair (`5 6`, US patents).
    pub column_numbers: usize,
    /// Margin line numbers (5, 10, 15 …) left in the text (on lines of their own or in the
    /// sentences), and a few of the latter in context.
    pub line_numbers: usize,
    pub line_number_examples: Vec<String>,
    /// Drawing sheets: okra's drawing-sheet paragraphs (`[[drawing sheet 3/11]] …`), or in
    /// another text, pages that read as drawings (`Sheet 3 of 9`, `FIG. 4` and reference
    /// numerals). Not compared: one side may describe them, the other not.
    pub drawing_sheets: usize,
    pub charts: usize,
}

/// Cleans a side for comparison.
/// Cleans a side for comparison; drawing sheets are left out unless `drawings` (it is hard
/// to say what the right text of a figure is, owner).
pub fn clean(side: &Side, drawings: bool) -> Cleaned {
    let mut out = Cleaned::default();
    let mut pages: Vec<(String, String)> = Vec::new();
    let mut source = Vec::new();
    for (i, (l, t)) in side.pages.iter().enumerate() {
        if !side.okra && is_drawing_page(t) {
            out.drawing_sheets += 1;
            if !drawings {
                continue;
            }
        }
        let text = strip_markup(t, drawings, &mut out);
        pages.push((l.clone(), text));
        source.push(i);
    }
    out.source = source;
    // Running headers: short lines (digits folded) among the top or bottom three of a page
    // that recur on several pages (a body line fragment like `wherein the` recurs too, but
    // not in those places).
    let mut seen: HashMap<String, usize> = HashMap::new();
    for (_, t) in &pages {
        let mut on_page: Vec<String> = edge_lines(t).filter_map(|(_, l)| header_key(l)).collect();
        on_page.sort();
        on_page.dedup();
        for k in on_page {
            *seen.entry(k).or_default() += 1;
        }
    }
    let min_pages = if pages.len() >= 4 { 3 } else { usize::MAX };
    let headers: HashMap<String, usize> =
        seen.into_iter().filter(|(_, n)| *n >= min_pages).collect();
    let mut header_list: Vec<(String, usize)> =
        headers.iter().map(|(k, n)| (k.clone(), *n)).collect();
    header_list.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    out.headers = header_list;
    for (label, text) in pages {
        let edges: Vec<usize> = edge_lines(&text).map(|(i, _)| i).collect();
        let mut kept = Vec::new();
        for (i, line) in text.lines().enumerate() {
            let t = line.trim();
            if edges.contains(&i) && header_key(line).is_some_and(|k| headers.contains_key(&k)) {
                continue;
            }
            if is_line_number(t) {
                out.line_numbers += 1;
                continue;
            }
            if is_page_number(t) {
                out.page_numbers += 1;
                continue;
            }
            if is_column_pair(t) {
                out.column_numbers += 1;
                continue;
            }
            if is_number_run(t) {
                out.line_numbers += t.split_whitespace().count();
                continue;
            }
            kept.push(line);
        }
        // Hyphens at line ends joined while the lines are still there.
        let joined = crate::eval::dehyphenate(&kept.join("\n"));
        let text = drop_line_numbers(&joined, &mut out);
        out.pages.push((label, text));
    }
    out
}

/// A page of a text layer that reads as a drawing sheet: headed `Sheet 3 of 9` (US drawing
/// sheets, however much text a flowchart puts on them), or with `FIG.` and few words, most
/// of them numbers or labels rather than prose (under 40 words of four letters or more).
fn is_drawing_page(text: &str) -> bool {
    let lower = text.to_lowercase();
    let t: Vec<&str> = lower.split_whitespace().collect();
    let number = |w: &str| !w.is_empty() && w.chars().all(|c| c.is_ascii_digit());
    let sheet = t
        .windows(4)
        .any(|w| w[0] == "sheet" && number(w[1]) && w[2] == "of" && number(w[3]));
    let prose = text
        .split_whitespace()
        .filter(|w| w.chars().filter(|c| c.is_alphabetic()).count() >= 4)
        .count();
    sheet || (lower.contains("fig") && prose < 40)
}

/// The top and bottom three non-empty lines of a page, with their line indices.
fn edge_lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let lines: Vec<(usize, &str)> = text
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim().is_empty())
        .collect();
    let n = lines.len();
    lines
        .into_iter()
        .enumerate()
        .filter(move |(k, _)| *k < 3 || *k + 3 >= n)
        .map(|(_, l)| l)
}

/// okra's markup out: the header comment, mermaid charts, drawing-sheet paragraphs (kept,
/// without their tag, with `drawings`), `[[…]]` tags and Markdown escapes.
fn strip_markup(text: &str, drawings: bool, out: &mut Cleaned) -> String {
    let mut kept = Vec::new();
    let mut in_chart = false;
    for line in text.lines() {
        let t = line.trim();
        if in_chart {
            in_chart = t != "```";
            continue;
        }
        if t.starts_with("```") {
            in_chart = true;
            out.charts += 1;
            continue;
        }
        if t.starts_with("<!--") {
            continue;
        }
        let bare = t.trim_start_matches('`');
        if bare.starts_with("[[drawing sheet") {
            out.drawing_sheets += 1;
            if !drawings {
                continue;
            }
        }
        kept.push(remove_tags(line));
    }
    kept.join("\n")
}

/// `[[…]]` tags (with their backticks) out, Markdown escapes and heading marks undone.
fn remove_tags(line: &str) -> String {
    let mut s = String::new();
    let mut rest = line;
    while let Some(i) = rest.find("[[") {
        let Some(e) = rest[i..].find("]]") else { break };
        s.push_str(rest[..i].trim_end_matches('`'));
        rest = rest[i + e + 2..].trim_start_matches('`');
    }
    s.push_str(rest);
    let s = s
        .trim_start_matches('#')
        .replace("\\*", "*")
        .replace("\\_", "_");
    s.replace("\\[", "[").replace("\\]", "]")
}

/// A line's key as a running header: short, with letters, digits folded to `#`.
fn header_key(line: &str) -> Option<String> {
    let t = line.split_whitespace().collect::<Vec<_>>().join(" ");
    let letters = t.chars().filter(|c| c.is_alphabetic()).count();
    if t.len() < 4 || t.len() > 90 || letters < 2 || t.split(' ').count() > 12 {
        return None;
    }
    Some(
        t.chars()
            .map(|c| if c.is_ascii_digit() { '#' } else { c })
            .collect(),
    )
}

/// `12`, `- 12 -`: a line that is only a page number.
fn is_page_number(t: &str) -> bool {
    let core = t.trim_matches(|c: char| c == '-' || c == '–' || c == '—' || c == ' ');
    !core.is_empty() && core.len() <= 3 && core.chars().all(|c| c.is_ascii_digit())
}

/// `5 6`: the column numbers at the top of a US patent page.
fn is_column_pair(t: &str) -> bool {
    let n: Vec<u32> = t
        .split_whitespace()
        .filter_map(|w| w.parse().ok())
        .collect();
    n.len() == 2 && t.split_whitespace().count() == 2 && n[1] == n[0] + 1
}

/// A line of margin line numbers only (`5 10 15`).
fn is_number_run(t: &str) -> bool {
    let w: Vec<&str> = t.split_whitespace().collect();
    w.len() >= 2 && w.iter().all(|x| is_line_number(x))
}

fn is_line_number(w: &str) -> bool {
    w.parse::<u32>()
        .is_ok_and(|n| n % 5 == 0 && (5..=70).contains(&n))
}

/// A word before a number that makes it a reference (`FIG. 10`, `claim 15`, `step 20`).
fn refers(w: &str) -> bool {
    let w = w
        .trim_matches(|c: char| c == ',' || c == '.' || c == ';' || c == '(')
        .to_lowercase();
    w.starts_with("fig")
        || matches!(
            w.as_str(),
            "claim"
                | "claims"
                | "step"
                | "steps"
                | "table"
                | "example"
                | "examples"
                | "page"
                | "pages"
                | "column"
                | "columns"
                | "col"
                | "line"
                | "lines"
                | "no"
                | "nos"
                | "number"
                | "anspruch"
                | "ansprüche"
                | "beispiel"
                | "seite"
                | "spalte"
                | "zeile"
                | "revendication"
                | "revendications"
                | "exemple"
                | "colonne"
                | "ligne"
        )
}

/// Units after a number that make it a quantity, not a margin line number.
const UNITS: &[&str] = &[
    "mg", "g", "kg", "µg", "μg", "ml", "l", "mm", "cm", "m", "nm", "µm", "μm", "min", "minutes",
    "h", "hours", "s", "seconds", "days", "weeks", "mol", "mmol", "parts", "percent", "wt", "ppm",
    "v", "mv", "kv", "a", "ma", "w", "kw", "hz", "khz", "mhz", "ghz", "db", "bar", "psi", "°c",
];

/// Margin line numbers OCR put into the sentences (`the device 5 comprises`): standalone
/// multiples of 5 that rise by 5 at a reading distance (15–400 words apart) in a run of three
/// or more; a lone `5 minutes` stays.
fn drop_line_numbers(text: &str, out: &mut Cleaned) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    // A number with a unit is a quantity (`10 mg … 15 mg … 20 mg` rise by 5 too).
    let unit = |w: Option<&&str>| {
        w.is_some_and(|w| {
            let w = w
                .trim_matches(|c: char| c == ',' || c == '.' || c == ';')
                .to_lowercase();
            UNITS.contains(&w.as_str()) || w.starts_with('%') || w.starts_with('°')
        })
    };
    let cands: Vec<(usize, u32)> = words
        .iter()
        .enumerate()
        .filter_map(|(i, w)| {
            let t = w.trim();
            let referenced = i > 0 && refers(words[i - 1]);
            (is_line_number(t) && !unit(words.get(i + 1)) && !referenced)
                .then(|| (i, t.parse().unwrap()))
        })
        .collect();
    let mut leaked = vec![false; words.len()];
    for (k, &(i, v)) in cands.iter().enumerate() {
        // Follow the run from this candidate.
        let mut run = vec![i];
        let (mut at, mut val) = (i, v);
        for &(j, w) in &cands[k + 1..] {
            if w == val + 5 && (15..=400).contains(&(j - at)) {
                run.push(j);
                at = j;
                val = w;
            }
        }
        if run.len() >= 3 {
            for j in run {
                leaked[j] = true;
            }
        }
    }
    let mut kept = Vec::new();
    for (i, w) in words.iter().enumerate() {
        if leaked[i] {
            out.line_numbers += 1;
            if out.line_number_examples.len() < 5 {
                let from = i.saturating_sub(4);
                let to = (i + 5).min(words.len());
                let ctx: Vec<String> = (from..to)
                    .map(|j| {
                        if j == i {
                            format!("[{}]", words[j].trim())
                        } else {
                            words[j].trim().to_string()
                        }
                    })
                    .collect();
                out.line_number_examples.push(ctx.join(" "));
            }
            continue;
        }
        kept.push(*w);
    }
    kept.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clean_test(s: &Side) -> Cleaned {
        clean(s, false)
    }

    fn side(pages: &[&str]) -> Side {
        Side {
            label: "x".into(),
            okra: false,
            pages: pages
                .iter()
                .enumerate()
                .map(|(i, t)| (format!("page {}", i + 1), t.to_string()))
                .collect(),
        }
    }

    #[test]
    fn furniture_is_counted_and_taken_out() {
        let words = ["alpha", "beta", "gamma", "delta"];
        let body = |n: u32| {
            let w = words[(n / 2) as usize];
            format!(
                "US 5,913,228 A\n{n} {}\n{w} one\n{w} two\nThe device comprises a unit.\n{w} three\n{w} four\n- {n} -",
                n + 1
            )
        };
        let s = side(&[&body(1), &body(3), &body(5), &body(7)]);
        let c = clean(&s, false);
        assert_eq!(c.headers.len(), 1);
        assert_eq!(c.page_numbers, 4);
        assert_eq!(c.column_numbers, 4);
        assert!(
            c.pages
                .iter()
                .all(|(_, t)| t.contains(" two The device comprises a unit. ") && !t.contains("US"))
        );
    }

    #[test]
    fn line_numbers_in_sentences_are_found_in_runs_only() {
        let filler = |n: usize| vec!["word"; n].join(" ");
        let text = format!(
            "{} 5 {} 10 {} 15 {} it takes 5 minutes, then 10 mg, 15 mg and 20 mg; FIG. 5 {} FIG. 10 {} FIG. 15",
            filler(20),
            filler(30),
            filler(30),
            filler(30),
            filler(20),
            filler(20)
        );
        let c = clean_test(&side(&[&text]));
        assert_eq!(c.line_numbers, 3);
        assert!(c.pages[0].1.contains("takes 5 minutes"));
    }

    #[test]
    fn drawing_pages_of_a_text_layer_are_set_apart() {
        let sheet = "U.S. Patent Jun. 15, 1999 Sheet 3 of 9\n12\n14\nReceive Address Signal from the Processor Mask the Address with the Admask Compare the Result with the Admask Generate a Cacheable Signal Provide the Signal to the Cache Controller Logic Mask the Address with the Tagmask Compare the Result Generate Signal Provide Signal Receive Address Signal Mask Compare Result Generate Signal Provide Signal Receive Address Signal from the Processor Mask the Address with the Admask Compare";
        let prose = "The present invention receives an address for a memory location and masks it with the admask";
        let c = clean_test(&side(&[sheet, prose]));
        assert_eq!(c.drawing_sheets, 1);
        assert_eq!(c.pages.len(), 1);
        assert_eq!(c.page_numbers, 0);
    }

    #[test]
    fn okra_markup_is_not_compared() {
        let t = "<!-- x.pdf as text, by okra 0.8.0 -->\n`[[page 2]]` The `[[claim 1]]` text.\n`[[drawing sheet 1/3]]` FIG. 1 words\n```mermaid\nflowchart TD\n```";
        let mut s = side(&[t]);
        s.okra = true;
        let c = clean(&s, false);
        assert_eq!(c.pages[0].1.trim(), "The text.");
        assert_eq!((c.drawing_sheets, c.charts), (1, 1));
    }
}
