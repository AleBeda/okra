//! Claims (ADR-0043): which paragraphs start a claim, and its number. A claim set is a run
//! of paragraphs numbered 1, 2, 3 … in order (paragraphs in between are the claim's own
//! sub-items; up to two missing numbers in a row, OCR misses, are tolerated); a new 1 starts another set
//! (EP B1: English, German, French). A run counts if a claims heading comes just before
//! it, or if it has at least two claims and refers back to a claim. Pure functions over
//! the paragraph texts.

/// Headings that open a claims section, lower-cased.
const HEADINGS: &[&str] = &[
    "claims",
    "claim",
    "what is claimed is",
    "we claim",
    "i claim",
    "patentansprüche",
    "schutzansprüche",
    "ansprüche",
    "revendications",
    "特許請求の範囲",
    "청구범위",
    "청구의 범위",
    "权利要求书",
    "申请专利范围",
];

/// Words of a back-reference to a claim, lower-cased.
const REFERENCES: &[&str] = &[
    "claim",
    "anspruch",
    "ansprüche",
    "revendication",
    "請求項",
    "청구항",
    "权利要求",
];

/// How many claim numbers in a row OCR may have missed within a run.
const MISSING: u32 = 2;

/// How many characters into a paragraph a CJK claim label may start.
const LABEL_REACH: usize = 12;

/// How many paragraphs before a run a claims heading may be.
const HEADING_REACH: usize = 3;

/// For each paragraph, the number of the claim it starts, if it does.
pub fn claim_starts(texts: &[&str]) -> Vec<Option<u32>> {
    let numbers: Vec<Option<u32>> = texts.iter().map(|t| leading_number(t)).collect();
    let mut out = vec![None; texts.len()];
    let mut i = 0;
    while i < texts.len() {
        if numbers[i] != Some(1) {
            i += 1;
            continue;
        }
        // Follow the run from this "1".
        let mut run = vec![(i, 1u32)];
        let mut j = i + 1;
        while j < texts.len() {
            let expected = run.last().unwrap().1 + 1;
            match numbers[j] {
                Some(1) => break,
                Some(n) if (expected..=expected + MISSING).contains(&n) => run.push((j, n)),
                _ => {}
            }
            j += 1;
        }
        let headed = texts[i.saturating_sub(HEADING_REACH)..i]
            .iter()
            .any(|t| is_heading(t));
        let refers = run.iter().any(|&(k, _)| {
            REFERENCES
                .iter()
                .any(|r| texts[k].to_lowercase().contains(r))
        });
        if headed || (run.len() >= 2 && refers) {
            for &(k, n) in &run {
                out[k] = Some(n);
            }
            i = run.last().unwrap().0 + 1;
        } else {
            i += 1;
        }
    }
    out
}

/// A claims heading: the whole paragraph is one (`CLAIMS`, `What is claimed is:`).
fn is_heading(text: &str) -> bool {
    let t = text
        .trim()
        .trim_end_matches([':', '：', '.'])
        .trim()
        .to_lowercase();
    HEADINGS.contains(&t.as_str())
}

/// The claim number a paragraph starts with: `1.`, `1 .`, `1)`, `Claim 1`, `1.一种`,
/// `【請求項１】`, `청구항 1`; full-width digits folded.
pub fn leading_number(text: &str) -> Option<u32> {
    let t: String = text
        .trim_start()
        .chars()
        .map(|c| match c {
            '０'..='９' => char::from_u32(c as u32 - '０' as u32 + '0' as u32).unwrap(),
            '．' => '.',
            _ => c,
        })
        .collect();
    let digits = |s: &str| -> Option<(u32, usize)> {
        let n = s.chars().take_while(char::is_ascii_digit).count();
        if !(1..=3).contains(&n) {
            return None;
        }
        Some((s[..n].parse().ok()?, n))
    };
    for prefix in ["Claim ", "CLAIM "] {
        if let Some(rest) = t.strip_prefix(prefix) {
            return digits(rest.trim_start()).map(|(n, _)| n);
        }
    }
    // The CJK claim labels are unambiguous, also a few characters in (a heading glued on
    // by OCR: `특허청구의범위청구항1 …`).
    for label in ["【請求項", "청구항"] {
        if let Some(i) = t.find(label)
            && t[..i].chars().count() <= LABEL_REACH
        {
            return digits(t[i + label.len()..].trim_start()).map(|(n, _)| n);
        }
    }
    let (n, len) = digits(&t)?;
    let rest = &t[len..];
    let rest = rest.strip_prefix(' ').unwrap_or(rest);
    let rest = rest.strip_prefix(['.', ')'])?;
    // Something must follow: a word (`1. A method`) or CJK text (`1.一种`).
    let next = rest.trim_start().chars().next()?;
    (next.is_alphabetic() || next == '(' || next == '[').then_some(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers() {
        assert_eq!(
            leading_number("1. A wireless keyboard (1), comprising:"),
            Some(1)
        );
        assert_eq!(leading_number("12 . The method of claim 1"), Some(12));
        assert_eq!(leading_number("3) Verfahren nach Anspruch 1"), Some(3));
        assert_eq!(leading_number("1.一种移动终端"), Some(1));
        assert_eq!(leading_number("【請求項１２】前記…"), Some(12));
        assert_eq!(leading_number("청구항 3 제1항에 있어서"), Some(3));
        assert_eq!(leading_number("Claim 2: The device"), Some(2));
        assert_eq!(
            leading_number("특허성구의범위청구항1 디스플레이부;"),
            Some(1)
        );
        for t in [
            "[0012] The device",
            "2023. The year",
            "10 bits wide",
            "FIG. 1",
            "1.5 mm",
        ] {
            assert_eq!(leading_number(t), None, "{t}");
        }
    }

    #[test]
    fn runs_with_heading_or_references() {
        let texts = [
            "[0050] Steps: 1. first", // a numbered list in the description, not claims
            "1. Measure the value.",
            "2. Store it.",
            "CLAIMS",
            "1. A wireless keyboard, comprising:",
            "a body (10);",
            "2. The wireless keyboard according to claim 1, wherein …",
            "4. The wireless keyboard according to claim 2.", // 3 missed by OCR
            "Patentansprüche",
            "1. Tastatur, umfassend:",
            "2. Tastatur nach Anspruch 1.",
            "Abstract",
        ];
        let got = claim_starts(&texts);
        assert_eq!(
            got,
            [
                None,
                None,
                None,
                None,
                Some(1),
                None,
                Some(2),
                Some(4),
                None,
                Some(1),
                Some(2),
                None
            ]
        );
        // No heading, but back-references: still claims.
        let texts = [
            "1. A method.",
            "2. The method of claim 1.",
            "3. The method of claim 2.",
        ];
        assert_eq!(claim_starts(&texts), [Some(1), Some(2), Some(3)]);
    }
}
