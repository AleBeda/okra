//! Paragraph-number recognition and repair (ADR-0019): `[0012]`, WO-style `[48]`, JP-style
//! `【0001】` (full-width brackets, possibly full-width digits). Kept as printed, never
//! normalized; only numbers that break the sequence are repaired.

/// A misread number is repaired only if it is within this many character edits of the
/// value its neighbours imply.
const MAX_EDITS: usize = 2;

/// True if `token` is a whole paragraph number: 1–5 digits in `[…]` or `【…】`.
/// A bracketed claim label in a hanging margin column, as FR A1 publications print them:
/// `[Revendication 3]` (also `[Claim 3]`, `[Anspruch 3]`), as one token.
pub fn is_claim_label(token: &str) -> bool {
    // Its closing bracket may be misread as a parenthesis (`[Claim 11)`, PLAN 27).
    let Some(inner) = token
        .strip_prefix('[')
        .and_then(|t| t.strip_suffix(']').or_else(|| t.strip_suffix(')')))
    else {
        return false;
    };
    match inner.split_whitespace().collect::<Vec<_>>()[..] {
        [label, n] => {
            ["revendication", "claim", "anspruch"].contains(&label.to_lowercase().as_str())
                && (1..=3).contains(&n.len())
                && n.chars().all(|c| c.is_ascii_digit())
        }
        _ => false,
    }
}

pub fn is_paragraph_number(token: &str) -> bool {
    let inner = token
        .strip_prefix('[')
        .and_then(|t| t.strip_suffix(']'))
        .or_else(|| token.strip_prefix('【').and_then(|t| t.strip_suffix('】')));
    inner.is_some_and(|d| {
        let n = d.chars().count();
        (1..=5).contains(&n)
            && d.chars()
                .all(|c| c.is_ascii_digit() || ('０'..='９').contains(&c))
    })
}

fn value(token: &str) -> Option<(u32, usize)> {
    let digits: String = token
        .chars()
        .filter_map(|c| match c {
            '0'..='9' => Some(c),
            '０'..='９' => char::from_u32(c as u32 - '０' as u32 + '0' as u32),
            _ => None,
        })
        .collect();
    Some((digits.parse().ok()?, digits.len()))
}

fn edits(a: &str, b: &str) -> usize {
    crate::eval::levenshtein(a, b)
}

/// The token with another number, its brackets and kind of digits kept (`【００５５】`).
fn renumbered(token: &str, n: u32, width: usize) -> String {
    let digit = |c: char| c.is_ascii_digit() || ('０'..='９').contains(&c);
    let wide = token.contains(|c| ('０'..='９').contains(&c));
    let number: String = format!("{n:0width$}")
        .chars()
        .map(|c| match c.to_digit(10) {
            Some(d) if wide => char::from_u32('０' as u32 + d).unwrap_or(c),
            _ => c,
        })
        .collect();
    let open: String = token.chars().take_while(|&c| !digit(c)).collect();
    let close: String = token
        .chars()
        .skip_while(|&c| !digit(c))
        .filter(|&c| !digit(c))
        .collect();
    format!("{open}{number}{close}")
}

/// Repairs for a document's paragraph numbers in reading order: a number whose neighbours
/// agree on the missing value (previous + 1 = next − 1) is replaced by it, zero-padded like
/// the previous number, if it is close to it (`0055 0066 0057` → `0056`); and a leading zero
/// read as another digit is a zero again where that puts the number between the ones with a
/// zero before and after it (`0021 8022 6023 0025`). Returns (index, replacement) pairs.
pub fn repair_sequence(numbers: &[&str]) -> Vec<(usize, String)> {
    let values: Vec<Option<(u32, usize)>> = numbers.iter().map(|t| value(t)).collect();
    let padded = |v: Option<(u32, usize)>| {
        v.filter(|&(n, width)| width >= 4 && n < 10u32.pow(width as u32 - 1))
            .map(|(n, _)| n)
    };
    let mut out = Vec::new();
    let mut before = 0;
    for i in 0..numbers.len() {
        if let Some(n) = padded(values[i]) {
            before = n;
        } else if let Some((b, width)) = values[i].filter(|v| (4..=5).contains(&v.1)) {
            let n = b % 10u32.pow(width as u32 - 1);
            let after = values[i + 1..].iter().find_map(|&v| padded(v));
            if before < n && after.is_some_and(|a| n < a) {
                out.push((i, renumbered(numbers[i], n, width)));
                before = n;
                continue;
            }
        }
        let (Some(&Some((a, width))), Some((b, _)), Some(&Some((c, _)))) = (
            i.checked_sub(1).and_then(|k| values.get(k)),
            values[i],
            values.get(i + 1),
        ) else {
            continue;
        };
        if c != a + 2 || b == a + 1 {
            continue;
        }
        let fixed = renumbered(numbers[i - 1], a + 1, width);
        if edits(numbers[i], &fixed) <= MAX_EDITS {
            out.push((i, fixed));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequence_breaks_are_repaired() {
        let seq = [
            "[0055]", "[0066]", "[0057]", "[00568]", "[0059]", "[0013]", "[0987]", "[0015]",
        ];
        assert_eq!(
            repair_sequence(&seq),
            [(1, "[0056]".to_string()), (3, "[0058]".to_string())]
        );
        // WO style without zeros; a real gap (two numbers missing) is left alone.
        assert_eq!(
            repair_sequence(&["[47]", "[43]", "[49]"]),
            [(1, "[48]".to_string())]
        );
        assert!(repair_sequence(&["[0010]", "[0012]", "[0014]"]).is_empty());
        // A leading zero read as 8, two numbers missing after it.
        assert_eq!(
            repair_sequence(&["[0021]", "[8022]", "[0025]"]),
            [(1, "[0022]".to_string())]
        );
        assert!(repair_sequence(&["[0021]", "[8052]", "[0025]"]).is_empty());
        // Several in a row, and at the start; not a document with a thousand paragraphs.
        assert_eq!(
            repair_sequence(&["[8002]", "[0004]", "[8005]", "[6006]", "[0009]"]),
            [
                (0, "[0002]".to_string()),
                (2, "[0005]".to_string()),
                (3, "[0006]".to_string())
            ]
        );
        assert!(repair_sequence(&["[0999]", "[1000]", "[1001]", "[1003]"]).is_empty());
        // Full-width digits stay so.
        assert_eq!(
            repair_sequence(&["【００５５】", "【００６６】", "【００５７】"]),
            [(1, "【００５６】".to_string())]
        );
    }

    #[test]
    fn recognizes_printed_forms() {
        for t in ["[0012]", "[48]", "【0001】", "【０００１】", "[12345]"] {
            assert!(is_paragraph_number(t), "{t}");
        }
        for t in ["[123456]", "[]", "[a1]", "0012", "[0012", "(0012)", "[1.2]"] {
            assert!(!is_paragraph_number(t), "{t}");
        }
    }
}
