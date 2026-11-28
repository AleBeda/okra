//! Symbol series repair (owner's idea, 2026-11-28): patents and papers write series of short
//! identifiers, a letter or two and a number (`a1`, `a2`, `a3`; `S10`, `S11`; `T3`). OCR
//! misreads a digit as a look-alike letter (`al` for `a1`, `SlO` for `S10`). A token that
//! differs from a member of a series only by such look-alikes becomes that member, when the
//! series has at least two sure members and the corrected number is one of them or next to
//! one. Pure; the repairs are returned as evidence.

use std::collections::{BTreeSet, HashMap};

/// Sure members a series needs before it repairs anything.
const MIN_MEMBERS: usize = 2;
/// A sure member of the series must be this near (in words): the same or nearby paragraphs.
const WINDOW: usize = 400;
/// A member this near (a table row `B3 B4 BS B7`) allows all look-alikes after a capital.
const NEAR: usize = 6;

/// Look-alikes OCR reads for a digit. Not `i` (`Si`, `Bi`, `Li` are words and elements).
/// Without `broad` only `l` and `|`: after a capital, `I`, `O`, `S`, `B`, `Z` make
/// acronyms and country codes (`TI`, `NO`, `BS`, `AZ`).
fn digit_for(c: char, broad: bool) -> Option<char> {
    Some(match c {
        '0'..='9' => c,
        'l' | '|' => '1',
        'I' if broad => '1',
        'O' | 'o' if broad => '0',
        'S' if broad => '5',
        'B' if broad => '8',
        'Z' if broad => '2',
        _ => return None,
    })
}

/// Chemical symbols that read like a misread member (`Cl` among `C1`–`C4` alkyl).
const ELEMENTS: &[&str] = &["Al", "Cl", "Tl", "Fl"];

/// An identifier: 1–2 ASCII letters, then 1–3 digits (`a1`, `S12`).
fn identifier(core: &str) -> Option<(&str, u32)> {
    let split = core.find(|c: char| c.is_ascii_digit())?;
    let (prefix, digits) = core.split_at(split);
    let ok = (1..=2).contains(&prefix.len())
        && prefix.chars().all(|c| c.is_ascii_alphabetic())
        && (1..=3).contains(&digits.len())
        && digits.chars().all(|c| c.is_ascii_digit());
    if !ok {
        return None;
    }
    Some((prefix, digits.parse().ok()?))
}

/// The members a misread token could stand for: the prefix kept, the rest read as digits
/// (as written, zero padding kept), at least one look-alike replaced (`al` → `a`, `1`).
fn readings(core: &str, broad: bool) -> Vec<(String, String)> {
    let chars: Vec<char> = core.chars().collect();
    let mut out = Vec::new();
    for k in 1..=2.min(chars.len().saturating_sub(1)) {
        let (prefix, rest) = chars.split_at(k);
        if !prefix.iter().all(|c| c.is_ascii_alphabetic()) || rest.len() > 3 {
            continue;
        }
        let broad = broad || prefix.iter().all(|c| c.is_ascii_lowercase());
        let digits: Option<String> = rest.iter().map(|&c| digit_for(c, broad)).collect();
        if let Some(d) = digits
            && rest.iter().any(|c| !c.is_ascii_digit())
        {
            out.push((prefix.iter().collect(), d));
        }
    }
    out
}

/// A word split into leading punctuation, core and trailing punctuation (`(al),` → `(`,
/// `al`, `),`).
fn parts(word: &str) -> (&str, &str, &str) {
    let core = word.trim_matches(|c: char| !c.is_alphanumeric() && c != '|');
    let start = word.find(core).unwrap_or(0);
    (&word[..start], core, &word[start + core.len()..])
}

/// Repairs misread series members in `words` (the document's words in reading order);
/// returns each repair as (was, now).
pub fn repair(words: &mut [&mut String]) -> Vec<(String, String)> {
    let mut series: HashMap<String, BTreeSet<u32>> = HashMap::new();
    // Where each series' sure members are (word indices, ascending).
    let mut at: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, w) in words.iter().enumerate() {
        if let Some((p, n)) = identifier(parts(w).1) {
            series.entry(p.to_string()).or_default().insert(n);
            at.entry(p.to_string()).or_default().push(i);
        }
    }
    // Distance from word `i` to the nearest sure member of series `p`.
    let distance = |p: &str, i: usize| {
        at.get(p)
            .and_then(|v| v.iter().map(|&j| j.abs_diff(i)).min())
            .unwrap_or(usize::MAX)
    };
    let mut fixes = Vec::new();
    for i in 0..words.len() {
        let (lead, core, tail) = parts(words[i]);
        if identifier(core).is_some() || ELEMENTS.contains(&core) {
            continue;
        }
        // "et al." is a citation, not a1.
        if i > 0 && parts(words[i - 1]).1.eq_ignore_ascii_case("et") {
            continue;
        }
        let near = |p: &str| distance(p, i) <= NEAR;
        let close: Vec<(String, String)> = readings(core, false)
            .into_iter()
            .chain(readings(core, true).into_iter().filter(|(p, _)| near(p)))
            .collect();
        let fit = close.into_iter().find(|(p, d)| {
            let Ok(n) = d.parse::<u32>() else {
                return false;
            };
            let n = &n;
            distance(p, i) <= WINDOW
                && series.get(p).is_some_and(|s| {
                    s.len() >= MIN_MEMBERS
                        && *n >= 1
                        && (s.contains(n) || s.contains(&(n - 1)) || s.contains(&(n + 1)))
                })
        });
        if let Some((p, d)) = fit {
            let now = format!("{lead}{p}{d}{tail}");
            fixes.push((words[i].clone(), now.clone()));
            *words[i] = now;
        }
    }
    fixes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str) -> (String, Vec<(String, String)>) {
        let mut words: Vec<String> = text.split(' ').map(String::from).collect();
        let mut refs: Vec<&mut String> = words.iter_mut().collect();
        let fixes = repair(&mut refs);
        (words.join(" "), fixes)
    }

    #[test]
    fn misread_members_complete_their_series() {
        let (t, f) = run("the angle al (see a2) differs from a3, and steps SlO, S11, S12 follow");
        assert_eq!(
            t,
            "the angle a1 (see a2) differs from a3, and steps S10, S11, S12 follow"
        );
        assert_eq!(f.len(), 2);
    }

    #[test]
    fn no_series_no_repair() {
        // One sure member only; "et al."; a number far from the series; a real word.
        for text in [
            "the angle al and a2",
            "Smith et al. measured a1, a2 and a3",
            "values a7, a8 then al again",
            "So the steps S1 and S2 were done",
        ] {
            let (_, f) = run(text);
            assert!(f.is_empty(), "{text}: {f:?}");
        }
        // Chemistry: chlorine among C1-C4 alkyl, silicon among steps S1, S2.
        for text in [
            "C1 to C4 alkyl, C2 or Cl substituted",
            "S1 and S2 on Si wafers",
        ] {
            let (_, f) = run(text);
            assert!(f.is_empty(), "{text}: {f:?}");
        }
        // Acronyms and country codes after a capital; members too far away.
        for text in [
            "AU, AZ, BA, BB, BG, BH, BN, BR, BW, BY, BZ, CA; documents A1 and A3",
            "the UI shows TI1 and TI2",
        ] {
            let (_, f) = run(text);
            assert!(f.is_empty(), "{text}: {f:?}");
        }
        let far = format!("a2 a3 {} al", "word ".repeat(WINDOW));
        assert!(run(far.trim()).1.is_empty());
        // In a table row, a capital's look-alike is a member.
        assert_eq!(run("B3 B4 BS B7").0, "B3 B4 B5 B7");
        // Zero padding as written.
        assert_eq!(run("P002 and P003 and POO1").0, "P002 and P003 and P001");
        // Read right once, misread elsewhere: still a member.
        assert_eq!(
            run("values a1, a2 then al again").0,
            "values a1, a2 then a1 again"
        );
    }
}
