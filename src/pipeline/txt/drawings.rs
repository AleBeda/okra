//! What the text files say of drawing sheets: the sheet in a line, its charts.

use super::Paragraph;

/// A chart's figure, when the detector titled it with one (`title: FIG. 11`: one chart per
/// figure on a sheet of several), and the chart without that title. The figure is written
/// outside the chart, as its tag (owner: the figure number belongs to the outer level; a
/// chart's title is its own reference number).
pub(super) fn figure_of_chart(m: &str) -> (Option<&str>, &str) {
    let parsed = m.strip_prefix("---\ntitle: ").and_then(|r| {
        let (title, rest) = r.split_once('\n')?;
        let body = rest.strip_prefix("---\n")?;
        title.starts_with("FIG. ").then_some((title, body))
    });
    match parsed {
        Some((title, body)) => (Some(title), body),
        None => (None, m),
    }
}

/// A chart as written: its figure tag first, if it has one, then the mermaid block.
pub(super) fn chart_paragraphs(figure: Option<&str>, chart: String) -> Vec<Paragraph> {
    let mut out = Vec::new();
    if let Some(f) = figure {
        out.push(Paragraph {
            text: format!("[[{f}]]"),
            markers: Vec::new(),
            raw: false,
            office: false,
        });
    }
    out.push(Paragraph {
        text: format!("```mermaid\n{chart}```"),
        markers: Vec::new(),
        raw: true,
        office: false,
    });
    out
}

/// A drawing sheet in one line (ADR-0041): `FIG. 2, FIG. 3. Reference signs: 10 body;
/// 12 first detection unit. Other numerals: 15. Words: Prior Art`.
pub(super) fn describe(s: &crate::pipeline::patent::drawings::Sheet) -> String {
    // Several figures: each with its own reference signs, numerals and words.
    if !s.parts.is_empty() {
        return s
            .parts
            .iter()
            .map(|p| {
                let (note, words) = annotation(&p.words);
                let mut out = vec![format!("{}{note}", tag(&p.figure))];
                let p = crate::pipeline::patent::drawings::Part { words, ..p.clone() };
                let signs: Vec<String> = s
                    .legend
                    .iter()
                    .filter(|(n, _)| p.numerals.contains(n))
                    .map(|(n, t)| format!("{n} {t}"))
                    .collect();
                if !signs.is_empty() {
                    out.push(format!("Reference signs: {}", signs.join("; ")));
                }
                let other: Vec<&str> = p
                    .numerals
                    .iter()
                    .filter(|n| !s.legend.iter().any(|(m, _)| m == *n))
                    .map(String::as_str)
                    .collect();
                if !other.is_empty() {
                    out.push(format!("Other numerals: {}", other.join(", ")));
                }
                if !p.words.is_empty() {
                    out.push(format!("Words: {}", p.words.join(" ")));
                }
                out.join(". ")
            })
            .collect::<Vec<_>>()
            .join(". ");
    }
    let mut parts = Vec::new();
    let (note, words) = annotation(&s.words);
    if !s.figures.is_empty() {
        let tags: Vec<String> = s.figures.iter().map(|f| tag(f)).collect();
        parts.push(format!("{}{note}", tags.join(" ")));
    }
    if !s.legend.is_empty() {
        let signs: Vec<String> = s.legend.iter().map(|(n, t)| format!("{n} {t}")).collect();
        parts.push(format!("Reference signs: {}", signs.join("; ")));
    }
    let other: Vec<&str> = s
        .numerals
        .iter()
        .filter(|n| !s.legend.iter().any(|(m, _)| m == *n))
        .map(String::as_str)
        .collect();
    if !other.is_empty() {
        parts.push(format!("Other numerals: {}", other.join(", ")));
    }
    if !words.is_empty() {
        parts.push(format!("Words: {}", words.join(" ")));
    }
    parts.join(". ")
}

/// A figure label as a tag (owner): `FIG. 3A` → `[[FIG. 3A]]`, searchable apart from the
/// description's "as shown in FIG. 3A".
fn tag(figure: &str) -> String {
    format!("[[{figure}]]")
}

/// A figure's annotation printed with its label (`(Prior Art)`, `PRIOR ART`, `Related Art`,
/// `Conventional Art`), out of the sheet's words: ` (Prior Art)` and the words left.
fn annotation(words: &[String]) -> (String, Vec<String>) {
    for (i, pair) in words.windows(2).enumerate() {
        let a = pair[0].trim_matches(|c: char| !c.is_alphanumeric());
        let b = pair[1].trim_matches(|c: char| !c.is_alphanumeric());
        if b.eq_ignore_ascii_case("art")
            && ["prior", "related", "conventional"]
                .iter()
                .any(|k| a.eq_ignore_ascii_case(k))
        {
            let title = |w: &str| {
                let mut c = w.chars();
                c.next()
                    .map(|f| f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase())
                    .unwrap_or_default()
            };
            let rest = words
                .iter()
                .enumerate()
                .filter(|(k, _)| *k != i && *k != i + 1)
                .map(|(_, w)| w.clone())
                .collect();
            return (format!(" ({} {})", title(a), title(b)), rest);
        }
    }
    (String::new(), words.to_vec())
}

/// What the writer does to a chart the detector found, from the document's description:
/// box words repaired (`repair::vocabulary`), box numbers checked against the numbers the
/// description cites and arrows oriented by them (`repair::step_numbers`); sheets of
/// mirrored or garbled text read as boxes are no charts (`vocabulary::legible`).
pub struct ChartRepair {
    vocab: crate::pipeline::repair::vocabulary::Vocabulary,
    cites: crate::pipeline::repair::step_numbers::Citations,
}

impl ChartRepair {
    pub fn new(description: &[String]) -> Self {
        ChartRepair {
            vocab: crate::pipeline::repair::vocabulary::counts(
                description.iter().map(String::as_str),
            ),
            cites: crate::pipeline::repair::step_numbers::citations(&description.join(" ")),
        }
    }

    /// The chart as written, or `None` for a sheet of garbled text.
    pub fn finish(&self, chart: &str, figure: Option<&str>) -> Option<String> {
        if !crate::pipeline::repair::vocabulary::legible(chart, &self.vocab) {
            return None;
        }
        let m = crate::pipeline::repair::vocabulary::fix_chart(chart, &self.vocab).0;
        Some(crate::pipeline::repair::step_numbers::orient(
            &crate::pipeline::repair::step_numbers::fix_chart(&m, &self.cites, figure).0,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prior_art_goes_with_the_figure_tag() {
        let words: Vec<String> = ["Memory", "ROM", "Prior", "Art"]
            .iter()
            .map(|w| w.to_string())
            .collect();
        let (note, rest) = annotation(&words);
        assert_eq!(note, " (Prior Art)");
        assert_eq!(rest, ["Memory", "ROM"]);
        assert_eq!(tag("FIG. 3A"), "[[FIG. 3A]]");
    }
}
