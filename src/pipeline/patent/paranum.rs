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

/// Repairs for a document's paragraph numbers in reading order: a number whose neighbours
/// agree on the missing value (previous + 1 = next − 1) is replaced by it, zero-padded like
/// the previous number, if it is close to it (`0055 0066 0057` → `0056`). Returns
/// (index, replacement) pairs.
pub fn repair_sequence(numbers: &[&str]) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for i in 1..numbers.len().saturating_sub(1) {
        let (Some((a, width)), Some((b, _)), Some((c, _))) = (
            value(numbers[i - 1]),
            value(numbers[i]),
            value(numbers[i + 1]),
        ) else {
            continue;
        };
        if c != a + 2 || b == a + 1 {
            continue;
        }
        let fixed = numbers[i - 1].replace(&format!("{a:0width$}"), &format!("{:0width$}", a + 1));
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
