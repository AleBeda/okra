//! Words of a Latin-script scan that Tesseract read with doubt (`--preset accurate`,
//! ADR-0223): each is read again, with the word before and after it, by PaddleOCR's line
//! recogniser, which reads signs and symbols better (`121b` read `1215`, `A1` read `Al`, `L1`
//! read `[.1`). A reading counts only where it agrees with Tesseract on the two neighbours.
//! Pure functions; `page::rereading` has the images.

use super::vocabulary::english;
use crate::pipeline::patent::paranum::is_paragraph_number;

/// Below this confidence (0–100) a word is read again: 3 words in 100, and nearly all the
/// misread ones that have no telling shape.
const SURE: f32 = 85.0;

/// Whether a word is read again: Tesseract was unsure of it, or it has the shape of a sign
/// or a misread one, which it may be sure of (`Al` for the kind code `A1`, at 96). Not a dash,
/// a bullet or a quotation mark alone: `repair::signs` tells them by their ink.
fn doubtful(text: &str, conf: f32) -> bool {
    let ink = |c: char| c.is_alphanumeric() || !c.is_ascii() && !"–—―•◦▪·…“”„‘’«»".contains(c);
    // A paragraph number is right as it is, and the recogniser drops digits of it (`[003]` for
    // `[0023]`); a raised or lowered number is another repair's work (`log₂`).
    let small = |c: char| matches!(c, '²' | '³' | '¹' | '⁰'..='₎');
    text.chars().any(ink)
        && !is_paragraph_number(text)
        && !text.contains(small)
        && (conf < SURE || sign(text))
}

/// The shape of a sign: letters and digits, a capital and an `l` or `I`, a full stop or comma
/// before a digit, a capital after a small letter, a mark inside a word or a rare one.
fn sign(text: &str) -> bool {
    let c: Vec<char> = core(text).chars().collect();
    let any = |f: fn(&char) -> bool| c.iter().any(f);
    let inner = |w: &[char]| {
        w[0].is_ascii_lowercase() && w[1].is_ascii_uppercase()
            || w.len() == 3
                && matches!(w[1], '!' | '?')
                && w[0].is_alphabetic()
                && w[2].is_alphabetic()
    };
    let bare = text.trim_start_matches(['[', '{', '|', '(']);
    text.contains(['¢', '£', '|', '{', '}', '\\', '~', '_', '®', '©', '™'])
        || any(|c| c.is_ascii_alphabetic()) && any(|c| c.is_ascii_digit())
        || matches!(c[..], [a, 'l' | 'I'] if a.is_ascii_uppercase())
        || bare.starts_with(['.', ','])
            && bare
                .trim_start_matches(['.', ','])
                .starts_with(|c: char| c.is_ascii_digit())
        || c.windows(2).any(inner)
        || c.windows(3).any(inner)
}

/// The runs of words to read again in a line, as ranges: words with Tesseract's confidence,
/// `None` for those of another engine, the PDF's own, or struck through.
pub fn runs(words: &[(&str, Option<f32>)]) -> Vec<std::ops::Range<usize>> {
    let mut out: Vec<std::ops::Range<usize>> = Vec::new();
    for (i, (text, conf)) in words.iter().enumerate() {
        if !conf.is_some_and(|c| doubtful(text, c)) {
            continue;
        }
        match out.last_mut().filter(|r| r.end == i) {
            Some(r) => r.end += 1,
            None => out.push(i..i + 1),
        }
    }
    out
}

/// The words to write for `old` after a reading of them with their neighbours; `None` to
/// keep them.
pub fn settle(
    before: Option<&str>,
    old: &[&str],
    after: Option<&str>,
    reading: &str,
) -> Option<Vec<String>> {
    // The recogniser knows all Latin letters, doubles hyphens and writes `30°c`.
    let reading = reading.replace('ł', "l").replace("--", "-");
    let reading = reading.replace("°c", "°C");
    let all: Vec<&str> = reading.split_whitespace().collect();
    let start = before.map_or(Some(0), |w| neighbour(w, &all, false))?;
    let end = all.len() - after.map_or(Some(0), |w| neighbour(w, &all, true))?;
    let new = all.get(start..end).filter(|n| !n.is_empty())?;

    let (a, b) = (old.concat(), new.concat());
    let (na, nb) = (a.chars().count(), b.chars().count());
    let degree = a.contains("°C") && !b.contains('°');
    if nb > 2 * na + 1 || na > 2 * nb || degree || b.chars().any(|c| c > '\u{2E80}') {
        return None;
    }
    if plain(&a) == plain(&b) {
        // Two words that had run together (`ofthe`); a space in a code is no gain.
        return (new.len() > old.len() && words(new)).then(|| owned(new));
    }
    // More words: none of marks alone but a dash, and a plain word only into words (`Giovanni`
    // read `Gio-: vanni`).
    let mark = |w: &&str| *w != "-" && !w.contains(char::is_alphanumeric);
    let plain_word = old.iter().all(|w| core(w).chars().all(char::is_alphabetic));
    if new.len() > old.len() && (new.iter().any(mark) || plain_word && !words(new)) {
        return None;
    }
    // Spaces the recogniser lost (`C22C38/16`) put back.
    let mut new = owned(new);
    if na == nb && new.len() < old.len() {
        let mut rest = b.chars();
        new = old
            .iter()
            .map(|w| rest.by_ref().take(w.chars().count()).collect())
            .collect();
    }
    // Fewer words, and not the same: letters or a word lost (`(43) International` read
    // `Interatonal`).
    if new.len() < old.len() {
        return None;
    }
    if new.len() == old.len() {
        new = old.iter().zip(&new).map(|(o, n)| word(o, n)).collect();
    }
    (new != old).then_some(new)
}

/// Whether all are English words.
fn words(all: &[&str]) -> bool {
    all.iter().all(|w| english(&core(w).to_lowercase()))
}

/// How many of the reading's words at its start (or end) are the neighbour `want`; `None`
/// when they are not. A neighbour of marks alone is only counted.
fn neighbour(want: &str, read: &[&str], at_end: bool) -> Option<usize> {
    let letters = |t: &str| -> String {
        let kept = t.chars().filter(|c| c.is_alphanumeric());
        kept.flat_map(char::to_lowercase).collect()
    };
    let part = |n: usize| match at_end {
        true => read[read.len() - n..].concat(),
        false => read[..n].concat(),
    };
    let want = letters(want);
    if want.is_empty() {
        return Some((!read.is_empty() && letters(&part(1)).is_empty()) as usize);
    }
    (1..=read.len().min(3)).find(|&n| letters(&part(n)) == want)
}

/// One word by the other reading, or as it was.
fn word(old: &str, new: &str) -> String {
    let (o, n) = (core(old), core(new));
    let digit = |t: &str| t.contains(|c: char| c.is_ascii_digit());
    let letters = o.chars().all(char::is_alphabetic);
    let short = o.chars().count() < 3;
    let known = english(&o.to_lowercase()) && (!short || o.chars().all(char::is_lowercase));
    let keep = plain(old).replace('-', "") == plain(new).replace('-', "")
        // An English word for none, or a digit in a word (`is` read `1S`, `Sato` read `Sat0`).
        || known && !english(&n.to_lowercase())
        || letters && !short && digit(n) && !digit(o)
        || alike(o) == alike(n) && trusted(o, n)
        // One of two equal letters lost (`(ii)` for `(iii)`), or an apostrophe.
        || n.len() < o.len() && once(o) == once(n)
        || o.contains(['\'', '’']) && plain(o).replace('\'', "") == n
        // The hyphen at a line's end lost; a speck or a table's line read as a mark.
        || old.ends_with('-') && !new.ends_with('-')
        || new.starts_with('.') && !old.starts_with('.')
        || new.replace(['|', '_', '~', '•', '·'], "") == old;
    if keep {
        return old.to_string();
    }
    // The recogniser writes straight quotes and hyphens only, and may lose the first.
    let mut out: Vec<char> = new.chars().collect();
    let first = old.chars().next().filter(|c| straight(*c) != *c);
    match (first, out.first()) {
        (Some(q), Some(&c)) if c == straight(q) => out[0] = q,
        (Some(q @ ('“' | '„' | '‘')), Some(c)) if c.is_alphanumeric() => out.insert(0, q),
        _ => {}
    }
    let trail = |c: &char| !matches!(c, '.' | ',' | ';' | ':' | ')');
    let last = old.chars().rfind(trail).filter(|c| straight(*c) != *c);
    if let (Some(q), Some(i)) = (last, out.iter().rposition(trail))
        && i > 0
        && out[i] == straight(q)
    {
        out[i] = q;
    }
    out.into_iter().collect()
}

/// The text with the characters that look alike made one: `0` and `O`; `1`, `l`, `I` and `i`.
fn alike(text: &str) -> String {
    text.replace('0', "O").replace(['l', 'I', 'i'], "1")
}

/// Whether `old`, which `new` differs from only in characters that look alike, has a form that
/// is right more often: a letter and a number (`T1`, `f1`, `O2`), chlorine (`AlCl`, and
/// `Int.Cl.`), `WO` and `O-ring`, `VIII`, `g/l`, `l'une`, `0.1`, `methyl]` and `quinoline-4-ol`.
fn trusted(old: &str, new: &str) -> bool {
    let digit = |c: char| c.is_ascii_digit();
    let sign = |t: &str| {
        let letter = |c: char| c.is_ascii_alphabetic() && !matches!(c, 'l' | 'I' | 'i');
        let number = t.strip_prefix(letter);
        number.is_some_and(|n| !n.is_empty() && n.chars().all(digit))
    };
    let decimal = |t: &str| {
        t.strip_prefix('0')
            .is_some_and(|r| r.starts_with(['.', ',']))
    };
    let chars: Vec<(char, char)> = old.chars().zip(new.chars()).collect();
    let small_l = chars
        .windows(2)
        .any(|w| w[0].0.is_lowercase() && w[1] == ('l', 'I'));
    sign(old)
        || small_l
        || old.ends_with("-ol")
        || old.contains("Cl") && !new.contains("Cl")
        || old.len() > 1 && !old.contains(digit) && new.contains('0')
        || old.len() > 2 && old.chars().all(|c| c.is_ascii_uppercase()) && new.contains('l')
        || old.ends_with("/l")
        || old.starts_with("l'")
        || decimal(old)
}

/// The text with each run of one character written once: the recogniser may read `iii` as `ii`.
fn once(text: &str) -> String {
    let mut c: Vec<char> = text.chars().collect();
    c.dedup();
    c.into_iter().collect()
}

/// A word without the marks around it.
fn core(text: &str) -> &str {
    text.trim_matches(|c: char| ".,;:!?()[]\"'“”‘’".contains(c))
}

fn straight(c: char) -> char {
    match c {
        '“' | '”' | '„' => '"',
        '‘' | '’' => '\'',
        '–' | '—' | '―' => '-',
        c => c,
    }
}

fn plain(text: &str) -> String {
    text.chars().map(straight).collect()
}

fn owned(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| w.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_read_again() {
        let words = [
            ("camera", Some(96.0)),
            ("1215", Some(62.0)),
            ("and", Some(95.0)),
            ("Al", Some(96.0)),
            ("[.1,", Some(91.0)),
            ("(121a)", Some(94.0)),
            ("θ", None),
            ("—", Some(20.0)),
            ("[0023]", Some(40.0)),
            ("log₂(4", Some(70.0)),
        ];
        assert_eq!(runs(&words), [1..2, 3..6]);
        for t in [
            "2001",
            "(Fig.",
            "60%",
            "“first",
            "«durée»",
            "O’Brien",
            "USA",
        ] {
            assert!(!doubtful(t, 95.0), "{t}");
        }
        for t in ["spl!t", "detaiIed", "N¢", "G01S", "C1,", "Bl"] {
            assert!(doubtful(t, 95.0), "{t}");
        }
    }

    /// `before|old|after` and the reading: the words written, or `-` for those there were.
    #[test]
    fn readings_settled() {
        for (line, reading, want) in [
            // US 9 977 536 B2, US 12 800 000 B2, US 10 000 000 B2.
            ("camera|1215|and", "camera 121b and", "121b"),
            ("area|Al|of", "area A1 of", "A1"),
            ("layer|[.1|is", "layer L1 is", "L1"),
            ("direction|D6|of", "direction Dθ of", "Dθ"),
            (
                "for|parenteral.|administration",
                "for parenteral administration",
                "parenteral",
            ),
            // EP 0 197 648 B1: a figure too many.
            ("module|(14086)|is", "module (1406) is", "(1406)"),
            ("direction|DO.|", "direction Dθ.", "Dθ."),
            ("|GO1S|7/00", "G01S 7/00", "G01S"),
            // The neighbours disagree: a reading of something else.
            ("camera|1215|and", "camera 121b is", "-"),
            ("camera|1215|and", "amera", "-"),
            // No gain, or a loss.
            ("the|“upstream”|edge", "the \"upstream\" edge", "-"),
            ("signal|is|a", "signal 1S a", "-"),
            ("by|Sato|et", "by Sat0 et", "-"),
            ("with|Cl|or", "with C1 or", "-"),
            ("formula|VIII|as", "formula VIIl as", "-"),
            ("a|0.1N|NaOH", "a O.1N NaOH", "-"),
            ("the|H-2|receptor", "the H--2 receptor", "-"),
            ("the|H-2|receptor", "the H2 receptor", "-"),
            ("an|alkylthio|group", "an alkyłthio group", "-"),
            ("a ratio|2—4|to", "a ratio 2-4 to", "-"),
            ("37|°C|for", "37 C for", "-"),
            ("an|O-ring|seal", "an 0-ring seal", "-"),
            ("EP|O|197", "EP 0 197", "0"),
            ("depth|T1|of", "depth Ti of", "-"),
            ("lever|l5|is", "lever 15 is", "15"),
            ("framing|“f1”,|and", "framing “fl”, and", "-"),
            ("ondes|O2|en", "ondes 02 en", "-"),
            ("and|AlCl,|in", "and AlCi, in", "-"),
            ("60|g/l|of", "60 g/1 of", "-"),
            ("ppm|quinoline-4-ol.|In", "ppm quinoline-4-o1. In", "-"),
            (
                "|4-[(3-methoxyphenyl)methyl]piperidine|is",
                "4-[(3-methoxyphenyl)methyI]piperidine is",
                "-",
            ),
            ("from|-toll|to", "from -tol1 to", "-tol1"),
            ("|(iii)|The", "(ii) The", "-"),
            ("de|l'hydrogène|et", "de I'hydrogène et", "-"),
            ("|L'invention|porte", "Linvention porte", "-"),
            ("claim|24.|The", "claim .24. The", "-"),
            ("is|at-|", "is at.", "-"),
            ("the|HC1|salt", "the HCl salt", "HCl"),
            ("to|-30°C|after", "to -30°c after", "-"),
            ("(51)|Int.Cl.|H01L", "(51) Int.C1. H01L", "-"),
            ("claims|7-8|and", "claims |7-8 and", "-"),
            (
                "00598|(43) International|Publication",
                "00598 Interatonal Publication",
                "-",
            ),
            // Quotes, dashes and spaces kept or put back; joined words parted.
            ("a|“knockknock™|in", "a knockknock\" in", "“knockknock\""),
            ("the|—PR?|group", "the -B group", "—B"),
            ("a|“tap weght”|of", "a \"tap weight\" of", "“tap weight”"),
            (
                "Cl.|C22C 3B/16|(2013.01)",
                "Cl. C22C38/16 (2013.01)",
                "C22C 38/16",
            ),
            ("end|ofthe|spring", "end of the spring", "of the"),
            ("is|cqualto|it", "is equal to it", "equal to"),
            (
                "BONARDI,|Giovanni|(deceased)",
                "BONARDI, Gio-: vanni (deceased)",
                "-",
            ),
            (
                "is|7/02(2019.07)|and",
                "is 7/02 (2019.01) and",
                "7/02 (2019.01)",
            ),
            ("No.|H01L|29/78", "No. H 01 L 29/78", "-"),
        ] {
            let p: Vec<&str> = line.split('|').collect();
            let side = |t: &'static str| (!t.is_empty()).then_some(t);
            let old: Vec<&str> = p[1].split(' ').collect();
            let got = settle(side(p[0]), &old, side(p[2]), reading);
            let got = got.map_or("-".to_string(), |w| w.join(" "));
            assert_eq!(got, want, "{line}: {reading}");
        }
    }
}
