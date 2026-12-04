//! Explicitly numbered embodiments (owner: `[[embodiment N]]` where each is explained in
//! detail, mostly in documents of Asian applicants): `Embodiment 3`, `第2実施形態`,
//! `実施の形態1`, `实施例一`, `실시예 2`. Pure functions on paragraph texts; `pipeline::txt`
//! places the markers.

/// Words after which an embodiment's number follows.
const NUMBER_AFTER: &[&str] = &[
    "embodiment",
    "実施の形態",
    "実施形態",
    "実施例",
    "实施例",
    "實施例",
    "实施方式",
    "실시예",
    "실시 예",
];

/// Words before which `第N` / `제N` gives an embodiment's number.
const NUMBER_BEFORE: &[&str] = &[
    "実施形態",
    "の実施形態",
    "実施例",
    "の実施例",
    "实施例",
    "實施例",
    "实施方式",
    "실시예",
    " 실시예",
    "실시 예",
];

/// Headings of the detailed description, lower-cased.
const DETAILED: &[&str] = &[
    "detailed description",
    "description of embodiments",
    "description of the embodiments",
    "best mode",
    "mode for carrying out",
    "modes for carrying out",
    "mode for the invention",
    "具体实施方式",
    "具體實施方式",
    "発明を実施するための形態",
    "発明を実施するための最良の形態",
    "실시를 위한",
    "실시하기 위한",
];

/// A number written in ASCII or full-width digits, or Chinese numerals up to 99, at the
/// start of `s` (after spaces): its value and byte length.
fn number(s: &str) -> Option<(u32, usize)> {
    let skipped = s.len() - s.trim_start_matches([' ', '\u{3000}']).len();
    let t = &s[skipped..];
    let mut value = 0u32;
    let mut len = 0;
    for c in t.chars() {
        let d = match c {
            '0'..='9' => c as u32 - '0' as u32,
            '０'..='９' => c as u32 - '０' as u32,
            _ => break,
        };
        value = value * 10 + d;
        len += c.len_utf8();
    }
    if len > 0 {
        let mut after = t[len..].chars();
        let next = after.next();
        // `Embodiment 12a` or `1.5 mm` is no embodiment number.
        let decimal =
            matches!(next, Some('.' | ',')) && after.next().is_some_and(|c| c.is_ascii_digit());
        if next.is_some_and(|c| c.is_ascii_alphanumeric()) || decimal {
            return None;
        }
        return (value > 0).then_some((value, skipped + len));
    }
    let digit = |c: char| "一二三四五六七八九".find(c).map(|i| i as u32 / 3 + 1);
    let cs: Vec<char> = t.chars().take(3).collect();
    let (v, n) = match cs[..] {
        [a, '十', b, ..] if digit(a).is_some() && digit(b).is_some() => {
            (digit(a)? * 10 + digit(b)?, 3)
        }
        [a, '十', ..] if digit(a).is_some() => (digit(a)? * 10, 2),
        ['十', b, ..] if digit(b).is_some() => (10 + digit(b)?, 2),
        ['十', ..] => (10, 1),
        [a, ..] if digit(a).is_some() => (digit(a)?, 1),
        _ => return None,
    };
    let bytes: usize = cs[..n].iter().map(|c| c.len_utf8()).sum();
    Some((v, skipped + bytes))
}

/// The embodiment numbers `text` names explicitly, in order (`Embodiment 2`, `第3実施形態`;
/// not `the second embodiment` nor `embodiments 1 and 2`).
pub fn mentions(text: &str) -> Vec<u32> {
    let lower = text.to_lowercase();
    let mut found: Vec<(usize, u32)> = Vec::new();
    for w in NUMBER_AFTER {
        let mut from = 0;
        while let Some(i) = lower[from..].find(w).map(|i| i + from) {
            let end = i + w.len();
            // A word on its own (`embodiments` and `subembodiment` are not this word).
            let before_ok = !lower[..i].ends_with(|c: char| c.is_ascii_alphabetic());
            if before_ok && let Some((n, _)) = lower.get(end..).and_then(number) {
                found.push((i, n));
            }
            from = end;
        }
    }
    for prefix in ["第", "제"] {
        let mut from = 0;
        while let Some(i) = text[from..].find(prefix).map(|i| i + from) {
            let after = i + prefix.len();
            if let Some((n, len)) = number(&text[after..])
                && NUMBER_BEFORE
                    .iter()
                    .any(|w| text[after + len..].starts_with(w))
            {
                found.push((i, n));
            }
            from = after;
        }
    }
    found.sort_unstable();
    found.dedup();
    found.into_iter().map(|(_, n)| n).collect()
}

/// `text` without a leading paragraph label (`[0118]`, `【0021】`).
fn without_label(text: &str) -> &str {
    let t = text.trim_start();
    match t.split_whitespace().next() {
        Some(first) if crate::pipeline::patent::numbering::label(first).is_some() => {
            t[first.len()..].trim_start()
        }
        _ => t,
    }
}

/// The embodiment `text` is the headline of: a short paragraph that is one embodiment's
/// label (`Embodiment 3.`, `（実施の形態１）`, `[第4実施形態]` with perhaps a short title),
/// or a paragraph that opens with such a label in brackets (`[第4実施形態] 図７で…`, as the
/// Japanese publications set their headlines).
pub fn headline(text: &str) -> Option<u32> {
    let t = without_label(text);
    let opens = "[［【（(〔<＜";
    if let Some(open) = t.chars().next().filter(|c| opens.contains(*c)) {
        let inner = &t[open.len_utf8()..];
        let close = inner.find(['】', '）', ')', '〕', '>', '＞', ']', '］'])?;
        if let [n] = mentions(&inner[..close])[..] {
            let label = &inner[..close];
            if label.chars().count() <= 12 {
                return Some(n);
            }
        }
    }
    // The label with only its closing bracket (`第2実施形態] 上記…`: the opening one went
    // with the paragraph number, `[0097 第2実施形態]`).
    if let Some(close) = t.find(['】', '）', ')', '〕', '>', '＞', ']', '］'])
        && close <= 40
        && starts_with_label(t)
        && let [n] = mentions(&t[..close])[..]
    {
        return Some(n);
    }
    let words = t.split_whitespace().count();
    let chars = t.chars().count();
    let short = words <= 6 && chars <= 40;
    let ends_sentence = t
        .trim_end_matches('.')
        .ends_with(['.', '。', ';', ':', ',', '，', '、']);
    match mentions(t)[..] {
        [n] if short && !ends_sentence && starts_with_label(t) => Some(n),
        _ => None,
    }
}

/// True if `t` begins with an embodiment label (`Embodiment 2`, `第2実施形態`, `실시예 2`).
fn starts_with_label(t: &str) -> bool {
    let lower = t.to_lowercase();
    NUMBER_AFTER.iter().any(|w| lower.starts_with(w)) || t.starts_with('第') || t.starts_with('제')
}

/// Where a headline glued to the end of a paragraph begins (`… can be reduced. Embodiment 3.`,
/// EP 1 725 046 B1: OCR ran each headline into the paragraph before): the byte offset after
/// the paragraph's last sentence end, when what follows is a headline.
pub fn trailing_headline(text: &str) -> Option<usize> {
    let body = text.trim_end();
    let tail_end = body.trim_end_matches('.');
    // After a section heading, without a sentence end between (`Best Mode for Carrying Out
    // the Invention Embodiment 1.`, EP 1 725 046 B1).
    if let Some(at) = body.to_lowercase().rfind("embodiment ")
        && at > 0
        && body.is_char_boundary(at)
        && headline(&body[at..]).is_some()
        && detailed_heading(&body[..at])
    {
        return Some(at);
    }
    let cut = tail_end.rfind(['.', '。', '!', '?', ';', ':'])?;
    let start = cut + tail_end[cut..].chars().next()?.len_utf8();
    let tail = &body[start..];
    let lead = tail.len() - tail.trim_start().len();
    (headline(tail.trim_start()).is_some() && !body[..start].trim().is_empty())
        .then_some(start + lead)
}

/// True if `text` is the heading of the detailed description (`DESCRIPTION OF EMBODIMENTS`,
/// `Best Mode for Carrying Out the Invention`, `具体实施方式`): short, and naming it.
pub fn detailed_heading(text: &str) -> bool {
    let t = without_label(text);
    let lower = t.to_lowercase();
    let short = t.split_whitespace().count() <= 12 && t.chars().count() <= 80;
    short && DETAILED.iter().any(|h| lower.contains(h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_numbers_only() {
        assert_eq!(
            mentions("FIG. 4 is a flowchart according to Embodiment 1 of this application."),
            [1]
        );
        assert_eq!(
            mentions("as in the first embodiment and embodiments 1 and 2"),
            [] as [u32; 0]
        );
        assert_eq!(mentions("第2実施形態では、上記第1実施形態の図15"), [2, 1]);
        assert_eq!(mentions("（実施の形態１）"), [1]);
        assert_eq!(mentions("实施例十二中"), [12]);
        assert_eq!(mentions("제3 실시예에서"), [3]);
        assert_eq!(mentions("Embodiment 1.5 mm"), [] as [u32; 0]);
    }

    #[test]
    fn headlines() {
        assert_eq!(headline("Embodiment 3."), Some(3));
        assert_eq!(headline("[0118] [第4実施形態] 図７で示したように"), Some(4));
        assert_eq!(headline("（実施の形態２）"), Some(2));
        assert_eq!(
            headline("[00133] FIG. 4 is a first flowchart according to Embodiment 1."),
            None
        );
        assert_eq!(
            headline("The following is Embodiment 3 provided in this application."),
            None
        );
        assert_eq!(
            trailing_headline("steps can be reduced. Embodiment 3."),
            Some("steps can be reduced. ".len())
        );
        assert_eq!(trailing_headline("as in Embodiment 3."), None);
        assert_eq!(
            trailing_headline("Best Mode for Carrying Out the Invention Embodiment 1."),
            Some("Best Mode for Carrying Out the Invention ".len())
        );
        assert_eq!(
            headline("第2実施形態] 上記第１実施形態では、選出部"),
            Some(2)
        );
        assert!(detailed_heading("DESCRIPTION OF EMBODIMENTS"));
        assert!(detailed_heading("Best Mode for Carrying Out the Invention"));
        assert!(!detailed_heading(
            "This is described in the detailed description of the embodiments below, with many words."
        ));
    }
}
