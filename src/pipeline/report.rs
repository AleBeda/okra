//! What the per-file log (`X.okra.log`, owner) and the log file's block say about a
//! document's text beyond the page counts: paragraphs, claims, embodiments, tables and
//! formulas counted in the finished text, and each chart as okra judged it. Pure functions;
//! `pipeline::assemble` collects, `job` writes.

use crate::compare::structure::{okra_claims, sets};
use crate::pipeline::patent::numbering::paragraph_numbers;

/// Counts in a document's finished text.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Figures {
    pub paragraphs: usize,
    /// Claims per set (`[[claim N]]` restarting at 1: an EP B1's three languages).
    pub claim_sets: Vec<usize>,
    pub embodiments: usize,
    pub tables: usize,
    pub formulas: usize,
}

/// The counts of okra's `text` (its `.txt` output).
pub fn figures(text: &str) -> Figures {
    // Not the first line: it declares the markers (`[[embodiment N]] marks …`).
    let text = text.split_once('\n').map_or("", |(_, rest)| rest);
    let count = |marker: &str| text.matches(marker).count();
    Figures {
        paragraphs: paragraph_numbers(text).len(),
        claim_sets: sets(&okra_claims(text)).iter().map(Vec::len).collect(),
        embodiments: count("[[embodiment "),
        tables: count("[[table"),
        formulas: count("[[formula"),
    }
}

/// A chart as okra wrote it, read back from its mermaid block's comment: `(boxes, arrows,
/// doubts)`, the doubts being okra's own (`3 without an arrow`, `1 without readable text`;
/// none: complete by okra's rule).
pub fn chart(mermaid: &str) -> Option<(usize, usize, Option<String>)> {
    let comment = mermaid.lines().find_map(|l| {
        l.trim()
            .strip_prefix("%% okra: ")
            .filter(|c| c.contains("flowchart"))
    })?;
    let inner = &comment[comment.find('(')? + 1..comment.find(')')?];
    let mut parts = inner.split(", ");
    let number = |p: Option<&str>| p?.split_whitespace().next()?.parse::<usize>().ok();
    let boxes = number(parts.next())?;
    let arrows = number(parts.next())?;
    let doubts: Vec<&str> = parts.collect();
    let doubts =
        (!doubts.is_empty()).then(|| doubts.join(", ").trim_start_matches("boxes ").to_string());
    Some((boxes, arrows, doubts))
}

/// One line describing a chart for the log: `FIG. 3: 9 boxes, 8 arrows, complete by okra's
/// rule` or `…, boxes 2 without an arrow`.
pub fn chart_line(figure: Option<&str>, mermaid: &str) -> Option<String> {
    let (boxes, arrows, doubts) = chart(mermaid)?;
    let what = match doubts {
        None => "complete by okra's rule (every box connected and readable)".to_string(),
        Some(d) => format!("boxes {d}"),
    };
    let fig = figure.map(|f| format!("{f}: ")).unwrap_or_default();
    Some(format!("{fig}{boxes} boxes, {arrows} arrows, {what}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_in_the_text() {
        let text = "<!-- [[embodiment N]] marks … [[table]] -->\n[[page 1]] [0001] a\n[0002] b [[table]]\n[[claim 1]] 1. x\n[[claim 2]] 2. y\n\
                    [[claim 1]] 1. x\n[[embodiment 1]] [0003] c [[formula (1)]]\n";
        assert_eq!(
            figures(text),
            Figures {
                paragraphs: 3,
                claim_sets: vec![2, 1],
                embodiments: 1,
                tables: 1,
                formulas: 1,
            }
        );
    }

    #[test]
    fn charts_read_back() {
        let complete = "flowchart TD\n    %% okra: uncertain machine reading of a flowchart drawing (9 boxes, 8 arrows); box texts are OCR\n    n1[\"x\"]";
        assert_eq!(chart(complete), Some((9, 8, None)));
        assert_eq!(
            chart_line(Some("FIG. 3"), complete).unwrap(),
            "FIG. 3: 9 boxes, 8 arrows, complete by okra's rule (every box connected and readable)"
        );
        let doubts = "flowchart TD\n    %% okra: flowchart read from the PDF's drawing (7 boxes, 5 connectors, boxes 2 without an arrow, 1 without readable text); box texts";
        assert_eq!(
            chart(doubts),
            Some((
                7,
                5,
                Some("2 without an arrow, 1 without readable text".into())
            ))
        );
        assert_eq!(chart("flowchart BT\n    c1[\"claim 1\"]"), None);
    }
}
