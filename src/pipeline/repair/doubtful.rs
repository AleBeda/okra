//! Words of a Latin-script scan that Tesseract read with doubt (`--preset accurate`,
//! ADR-0223): each is read again, with the word before and after it, by PaddleOCR's line
//! recogniser, which reads signs and symbols better (`121b` read `1215`, `A1` read `Al`, `L1`
//! read `[.1`). A reading counts only where it agrees with Tesseract on the two neighbours.
//! Pure functions; `page::rereading` has the images.

use super::vocabulary::english;

/// Below this confidence (0–100) a word is read again: 3 words in 100, and nearly all the
/// misread ones that have no telling shape.
const SURE: f32 = 85.0;

/// Whether a word is read again: Tesseract was unsure of it, or it has the shape of a sign
/// or a misread one, which it may be sure of (`Al` for the kind code `A1`, at 96). Not a dash,
/// a bullet or a quotation mark alone: `repair::signs` tells them by their ink.
fn doubtful(text: &str, conf: f32) -> bool {
    let ink = |c: char| c.is_alphanumeric() || !c.is_ascii() && !"–—―•◦▪·…“”„‘’«»".contains(c);
    text.chars().any(ink) && (conf < SURE || sign(text))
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
    // The recogniser knows all Latin letters, and doubles hyphens.
    let reading = reading.replace('ł', "l").replace("--", "-");
    let all: Vec<&str> = reading.split_whitespace().collect();
    let start = before.map_or(Some(0), |w| neighbour(w, &all, false))?;
    let end = all.len() - after.map_or(Some(0), |w| neighbour(w, &all, true))?;
    let new = all.get(start..end).filter(|n| !n.is_empty())?;

    let (a, b) = (old.concat(), new.concat());
    let (na, nb) = (a.chars().count(), b.chars().count());
    if nb > 2 * na + 1 || na > 2 * nb + 1 || b.chars().any(|c| c > '\u{2E80}') {
        return None;
    }
    if plain(&a) == plain(&b) {
        // Two words that had run together (`ofthe`); a space in a code is no gain.
        let words = new.iter().all(|w| english(&core(w).to_lowercase()));
        return (new.len() > old.len() && words).then(|| owned(new));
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
    if new.len() == old.len() {
        new = old.iter().zip(&new).map(|(o, n)| word(o, n)).collect();
    }
    (new != old).then_some(new)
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
    let zero = |t: &str| {
        let c: Vec<char> = t.chars().collect();
        c.windows(3)
            .any(|w| w[0] == 'O' && matches!(w[1], '.' | ',') && w[2].is_ascii_digit())
    };
    let keep = plain(old).replace('-', "") == plain(new).replace('-', "")
        // An English word for none, or a digit in a word (`is` read `1S`, `Sato` read `Sat0`).
        || known && !english(&n.to_lowercase())
        || letters && !short && digit(n) && !digit(o)
        // Chlorine, which the recogniser takes for `C1`; `VIII` for `VIIl`; `0.1` for `O.1`.
        || (o, n) == ("Cl", "C1")
        || letters && !short && o.chars().all(char::is_uppercase) && n.contains('l')
        || zero(new) && !zero(old);
    if keep {
        return old.to_string();
    }
    // The recogniser writes straight quotes and hyphens only, and may lose the first.
    let mut out: Vec<char> = new.chars().collect();
    let first = old.chars().next().filter(|c| straight(*c) != *c);
    if first.is_some_and(|q| "“„‘".contains(q)) && new.starts_with(char::is_alphanumeric) {
        out.insert(0, straight(first.unwrap_or('"')));
    }
    if let (Some(q), Some(c)) = (first, out.first_mut())
        && *c == straight(q)
    {
        *c = q;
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
