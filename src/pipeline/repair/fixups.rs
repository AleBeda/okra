//! Post-correction heuristics (ADR-0033): small, context-checked repairs of recurring
//! Tesseract misreads in patents, and the document evidence for keeping real hyphens at
//! line ends. Pure functions; each repair is narrow enough to be safe without a dictionary.

use crate::pipeline::ocr::PageText;
use crate::pipeline::patent::numbering;
use std::collections::{HashMap, HashSet};

/// Line numbers printed before every line, zero-padded and running on from line to line
/// (`00071 reich dazwischen …`, `00072 die von …`: WO 93/13365 A1, owner's review): when eight
/// or more lines start with one, running up by one to three a line (blank lines are numbered
/// too), they are removed, and lines left empty with them. Both readings pass here,
/// so neither keeps them as text or as paragraph numbers (`[00085]`).
fn running_line_numbers(page: &mut PageText) -> usize {
    let number = |w: &str| {
        (4..=5).contains(&w.len()) && w.starts_with('0') && w.chars().all(|c| c.is_ascii_digit())
    };
    let lines: Vec<&crate::pipeline::ocr::Line> = page
        .paragraphs
        .iter()
        .flat_map(|p| &p.lines)
        .filter(|l| !l.words.is_empty())
        .collect();
    let mut found: Vec<(f32, u32)> = lines
        .iter()
        .filter(|l| number(&l.words[0].text))
        .filter_map(|l| Some((l.words[0].y0, l.words[0].text.parse().ok()?)))
        .collect();
    // Their own column (Tesseract reads it as a block of one-word lines) or each line's
    // first word: zero-padded and running on is specific enough, whatever their share.
    if found.len() < 8 {
        return 0;
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    let running = found
        .windows(2)
        .filter(|w| (1..=3).contains(&w[1].1.saturating_sub(w[0].1)))
        .count();
    if 10 * running < 8 * (found.len() - 1) {
        return 0;
    }
    let mut removed = 0;
    for p in &mut page.paragraphs {
        for l in &mut p.lines {
            if l.words.first().is_some_and(|w| number(&w.text)) {
                l.words.remove(0);
                removed += 1;
            }
        }
        p.lines.retain(|l| !l.words.is_empty());
    }
    page.paragraphs.retain(|p| !p.lines.is_empty());
    removed
}

/// Repairs OCR misreads in place; returns how many words were changed.
/// - running line numbers removed (`running_line_numbers`).
/// - `¢)` / `(¢)` → `c)` / `(c)`: a claim or list step "c)" (a cent sign before a
///   parenthesis doesn't occur in patents).
/// - `™` closing a quotation opened by `“` on the same line → `”` (`“admask™` →
///   `“admask”`).
/// - paragraph numbers with a misread bracket (`numbering::mend_labels`).
/// - `;,` after a word or reference numerals → `;` (`semicolon_comma`).
/// - Korean spaces and Japanese look-alikes (`cjk::repair`).
pub fn ocr(page: &mut PageText) -> usize {
    let mut changed = running_line_numbers(page) + numbering::mend_labels(page);
    for line in page.paragraphs.iter_mut().flat_map(|p| p.lines.iter_mut()) {
        changed += usize::from(super::cjk::repair(line));
        // Small-formula repairs (`log,(4` → `log₂(4`): `formula_fixes`.
        let mut i = 0;
        while i < line.words.len() {
            let next = line.words.get(i + 1).map(|w| w.text.clone());
            if let Some((fixed, joined)) =
                super::formulas::log_word(&line.words[i].text, next.as_deref())
            {
                line.words[i].text = fixed;
                if joined {
                    let gone = line.words.remove(i + 1);
                    line.words[i].x1 = line.words[i].x1.max(gone.x1);
                }
                changed += 1;
            }
            i += 1;
        }
        let mut open = false;
        for w in &mut line.words {
            let mut text = match w.text.as_str() {
                "¢)" => "c)".to_string(),
                "(¢)" => "(c)".to_string(),
                t => t.to_string(),
            };
            if let Some(t) = semicolon_comma(&text) {
                text = t;
            }
            // `0001]`: a paragraph number whose opening bracket OCR dropped (KR scans).
            let digits = text.chars().take_while(char::is_ascii_digit).count();
            if (4..=5).contains(&digits) && text[digits..].starts_with(']') {
                text.insert(0, '[');
            }
            let mut fixed = String::with_capacity(text.len());
            for c in text.chars() {
                match c {
                    '“' => open = true,
                    '”' => open = false,
                    '™' if open => {
                        open = false;
                        fixed.push('”');
                        continue;
                    }
                    _ => {}
                }
                fixed.push(c);
            }
            text = fixed;
            if text != w.text {
                w.text = text;
                changed += 1;
            }
        }
    }
    changed
}

/// A semicolon read with a comma after it (`layer (124);,`, `thereof;, and`: Tesseract's
/// `eng` model, a clean `;` on the scan): the comma goes, after a lower-case word or reference
/// numerals in brackets (two digits or more: `(22);,`, `208);,`), a word of three letters or
/// more. Not after one or two letters (`max(w;, 0)`: `wᵢ`, the subscript read `;`), in a word with a
/// capital (a chemical formula whose subscript 3 was read `;`: `POCl;,`, `Al,O;,`) nor after
/// one digit in brackets (`S(0);,` for `S(O)₂,`), where the comma is the text's.
fn semicolon_comma(word: &str) -> Option<String> {
    let core = word.strip_suffix(";,")?;
    if core.chars().any(char::is_uppercase) {
        return None;
    }
    let numerals = core
        .strip_suffix(')')
        .map(|c| c.chars().rev().take_while(char::is_ascii_digit).count() >= 2)
        .unwrap_or(false);
    // A word of three letters or more (`thereof;,`); `max(w;, 0)` is `wᵢ` with its subscript
    // read `;`, and the comma is the text's.
    let lower = core.chars().rev().take_while(|c| c.is_lowercase()).count() >= 3;
    (numerals || lower).then(|| format!("{core};"))
}

fn hangul(c: char) -> bool {
    ('\u{AC00}'..='\u{D7AF}').contains(&c)
}

/// The Hangul words written in the middle of a line in the document (neither first nor last
/// on it, where a word may be a fragment), without surrounding punctuation, and how often each
/// syllable of them ends a word, begins one, or occurs at all: the evidence for `hangul_space`.
#[derive(Debug, Default)]
pub struct HangulWords {
    words: HashSet<String>,
    ends: HashMap<char, usize>,
    begins: HashMap<char, usize>,
    all: HashMap<char, usize>,
}

pub fn hangul_words<'a>(lines: impl IntoIterator<Item = &'a str>) -> HangulWords {
    let mut out = HangulWords::default();
    for line in lines {
        let words: Vec<&str> = line.split_whitespace().collect();
        for w in words.iter().skip(1).take(words.len().saturating_sub(2)) {
            let w = trim(w);
            if !w.chars().any(hangul) {
                continue;
            }
            for c in w.chars().filter(|&c| hangul(c)) {
                *out.all.entry(c).or_default() += 1;
            }
            if let Some(c) = w.chars().last().filter(|&c| hangul(c)) {
                *out.ends.entry(c).or_default() += 1;
            }
            if let Some(c) = w.chars().next().filter(|&c| hangul(c)) {
                *out.begins.entry(c).or_default() += 1;
            }
            out.words.insert(w.to_string());
        }
    }
    out
}

/// Whether a Korean line ending in the word `a` and the next line starting with `b` meet
/// between two words (a space) or inside one (Korean breaks words at any syllable at a line
/// end, without a hyphen): inside one when the document writes `a` and `b` together
/// elsewhere (`정` / `보를`: `정보를`); two words when it writes both apart and never
/// together (`시스템의` / `개념도`). Otherwise by the syllables either side of the break: two
/// words when `a`'s last syllable mostly ends the document's words and `b`'s first mostly
/// begins them, more than not (`참고로` / `통합되어`: `로` ends words; `측정` / `하여`: `하`
/// mostly does not begin them). Against KIPO's text of three publications, 12 % of the
/// breaks were wrong by the words alone, 3 % with the syllables (OCR'd copies: 20 % → 8 %).
pub fn hangul_space(a: &str, b: &str, words: &HangulWords) -> bool {
    let (a, b) = (trim(a), trim(b));
    let glued = format!("{a}{b}");
    if words.words.contains(&glued) {
        return false;
    }
    if words.words.contains(a) && words.words.contains(b) {
        return true;
    }
    let (Some(last), Some(first)) = (a.chars().last(), b.chars().next()) else {
        return false;
    };
    // Shares, smoothed so a syllable the document never writes elsewhere counts as even.
    let share = |n: Option<&usize>, of: Option<&usize>| {
        (*n.unwrap_or(&0) as f64 + 1.0) / (*of.unwrap_or(&0) as f64 + 2.0)
    };
    let ends = share(words.ends.get(&last), words.all.get(&last));
    let begins = share(words.begins.get(&first), words.all.get(&first));
    ends * begins > (1.0 - ends) * (1.0 - begins)
}

/// How the document spaces Hangul: how often two syllables meet across a space (the last
/// of a word, the first of the next on its line) and inside a word, how often a syllable is
/// a word on its own and how often it ends a longer word. The evidence for `hangul_split`.
#[derive(Debug, Default)]
pub struct HangulSpacing {
    apart: HashMap<(char, char), usize>,
    together: HashMap<(char, char), usize>,
    alone: HashMap<char, usize>,
    ends: HashMap<char, usize>,
}

pub fn hangul_spacing<'a>(lines: impl IntoIterator<Item = &'a str>) -> HangulSpacing {
    let mut out = HangulSpacing::default();
    for line in lines {
        let words: Vec<&str> = line.split_whitespace().map(trim).collect();
        for w in &words {
            let cs: Vec<char> = w.chars().collect();
            for p in cs.windows(2) {
                if hangul(p[0]) && hangul(p[1]) {
                    *out.together.entry((p[0], p[1])).or_default() += 1;
                }
            }
            match cs[..] {
                [c] if hangul(c) => *out.alone.entry(c).or_default() += 1,
                [_, .., c] if hangul(c) => *out.ends.entry(c).or_default() += 1,
                _ => {}
            }
        }
        for p in words.windows(2) {
            if let (Some(a), Some(b)) = (p[0].chars().last(), p[1].chars().next())
                && hangul(a)
                && hangul(b)
            {
                *out.apart.entry((a, b)).or_default() += 1;
            }
        }
    }
    out
}

/// An OCR'd word of Hangul cut where words OCR ran together meet (PLAN 37): OCR keeps most
/// spaces but drops narrow ones (`포함할수있다` for `포함할 수 있다`, `데이터및` for
/// `데이터 및`). Between two syllables when the document writes them apart at least twice as
/// often as together (three times or more in all); a last syllable only where the document
/// writes it as a word of its own more often than it ends one (`수`, not the particles `이`,
/// `가`, `도`, which also begin words: `단말기에도`). Surrounding punctuation stays with the
/// first and last piece; a word with anything but Hangul inside is left alone. Against
/// KIPO's text of four publications, OCR'd from image-only copies: 1,081 spaces wrong → 620.
pub fn hangul_split(word: &str, s: &HangulSpacing) -> Vec<String> {
    let core = trim(word);
    let cs: Vec<char> = core.chars().collect();
    if cs.len() < 2 || !cs.iter().all(|&c| hangul(c)) {
        return vec![word.to_string()];
    }
    let get = |m: &HashMap<(char, char), usize>, k| *m.get(&k).unwrap_or(&0);
    let cut = |x: usize| {
        let last = cs[cs.len() - 1];
        if x == cs.len() - 1 && s.alone.get(&last).unwrap_or(&0) <= s.ends.get(&last).unwrap_or(&0)
        {
            return false;
        }
        let k = (cs[x - 1], cs[x]);
        let (apart, together) = (get(&s.apart, k), get(&s.together, k));
        apart + together >= 3 && apart > 2 * together
    };
    let cuts: Vec<usize> = (1..cs.len()).filter(|&x| cut(x)).collect();
    if cuts.is_empty() {
        return vec![word.to_string()];
    }
    let at = word.find(core).unwrap_or(0);
    let (pre, post) = (&word[..at], &word[at + core.len()..]);
    let mut out = Vec::new();
    let mut from = 0;
    for x in cuts.into_iter().chain([cs.len()]) {
        out.push(cs[from..x].iter().collect::<String>());
        from = x;
    }
    out[0] = format!("{pre}{}", out[0]);
    let n = out.len() - 1;
    out[n] = format!("{}{post}", out[n]);
    out
}

/// How often each word is written inside a line in the document, lower-cased, without
/// surrounding punctuation; a line's last word is left out if it ends with a hyphen (a
/// line-end split such as `embodi-`), and so is the first word of the line after it (the
/// split's other half, `ment`). The evidence for `keep_hyphen`.
pub fn word_counts<'a>(lines: impl IntoIterator<Item = &'a str>) -> HashMap<String, usize> {
    let mut out = HashMap::new();
    let mut continued = false;
    for line in lines {
        let words: Vec<&str> = line.split_whitespace().collect();
        let split_after = words.last().is_some_and(|w| w.ends_with(['-', '–']));
        for (i, w) in words.iter().enumerate() {
            if (i + 1 == words.len() && split_after) || (i == 0 && continued) {
                continue;
            }
            let w = trim(w);
            if !w.is_empty() {
                *out.entry(w.to_lowercase()).or_default() += 1;
            }
        }
        continued = split_after;
    }
    out
}

/// Whether the hyphen between `stem` (the line ends `stem-`) and `next` (the next line
/// starts with it) is real: the document writes `stem-next` inside a line more often than
/// `stemnext` (`discontiguously-arranged` 9 : 0 keeps it; EP's `knock-knock` 2 :
/// `knockknock` 20 doesn't). When the document writes neither form and `by_halves` (a
/// language that hyphenates compounds, English and French; German writes them joined, so
/// `Licht-` `quelle` is a split), a long compound of two words the document writes on their
/// own keeps its hyphen (`time-varying`); anything else is a split word (`charac-teristics`).
pub fn keep_hyphen(
    counts: &HashMap<String, usize>,
    stem: &str,
    next: &str,
    by_halves: bool,
) -> bool {
    let (a, b) = (trim(stem).to_lowercase(), trim(next).to_lowercase());
    let n = |w: &str| counts.get(w).copied().unwrap_or(0);
    let (hyphenated, joined) = (n(&format!("{a}-{b}")), n(&format!("{a}{b}")));
    if hyphenated + joined > 0 {
        return hyphenated > joined;
    }
    by_halves && compound_of_words(&a, &b, |w| n(w) > 0)
}

/// A compound's least length in letters, and a half's: shorter strings are more often a
/// word split at the line end (`pro-cess`, `in-formation`) than two words.
const COMPOUND_LETTERS: usize = 10;
const HALF_LETTERS: usize = 3;

/// English first halves of compounds written solid (`understanding`, `outside`,
/// `somewhere`): with these, two words don't make a hyphenated compound.
const SOLID_PREFIXES: &[&str] = &[
    "under", "over", "out", "with", "some", "any", "every", "where", "there", "here", "through",
    "back", "after", "fore", "down", "up", "in", "on", "be", "for", "what", "when", "how",
];

/// Whether `a-b` reads as two words: long enough, and both halves are words (`known`).
fn compound_of_words(a: &str, b: &str, known: impl Fn(&str) -> bool) -> bool {
    let letters = |w: &str| w.chars().filter(|c| c.is_alphabetic()).count();
    letters(a) + letters(b) >= COMPOUND_LETTERS
        && letters(a) >= HALF_LETTERS
        && letters(b) >= HALF_LETTERS
        && !SOLID_PREFIXES.contains(&a)
        && known(a)
        && known(b)
}

/// A word without leading and trailing punctuation (quotes, brackets, commas).
fn trim(w: &str) -> &str {
    w.trim_matches(|c: char| !c.is_alphanumeric() && c != '-')
        .trim_end_matches('-')
        .trim_start_matches('-')
}

#[cfg(test)]
mod tests {
    #[test]
    fn hangul_runs_cut_where_the_document_spaces_them() {
        let lines = [
            "이 장치는 포함할 수 있다 또한 개선할 수 있다 그리고",
            "구현할 수 있다 데이터 및 정보 데이터 및 신호 데이터 및 영상",
            "단말기에도 적용 단말기에도 적용 이러한 장치 도면 도면 도면",
        ];
        let s = hangul_spacing(lines);
        assert_eq!(hangul_split("저장할수있다.", &s), ["저장할", "수", "있다."]);
        assert_eq!(hangul_split("(데이터및", &s), ["(데이터", "및"]);
        // `도` ends a word here (`단말기에도`) more than it stands alone: not cut off.
        assert_eq!(hangul_split("수신기에도", &s), ["수신기에도"]);
        assert_eq!(hangul_split("장치는", &s), ["장치는"]);
        assert_eq!(hangul_split("LTE수", &s), ["LTE수"]);
    }

    #[test]
    fn korean_line_ends_by_the_documents_words() {
        let words = super::hangul_words([
            "방송 관련된 정보를 수신한다",
            "통신 시스템의 개념도 이다",
            "이 시스템의 구성",
        ]);
        // Written together elsewhere: one word broken at the line end.
        assert!(!super::hangul_space("정", "보를", &words));
        // Both written apart, never together: two words.
        assert!(super::hangul_space("시스템의", "개념도", &words));
        // Neither: by the syllables. `에` begins no word here and `모` none either…
        assert!(!super::hangul_space("모듈", "에서", &words));
        // … `의` ends words (`시스템의`) and `관` begins one (`관련된`): two words.
        assert!(super::hangul_space("기술의", "관점", &words));
        // `정` ends none, `보` begins none: one word.
        assert!(!super::hangul_space("방송정", "보", &words));
    }

    #[test]
    fn a_paragraph_number_gets_its_opening_bracket_back() {
        let mut p = crate::pipeline::ocr::PageText {
            confidence: None,
            width: 100,
            height: 100,
            paragraphs: vec![crate::pipeline::ocr::Paragraph {
                lines: vec![crate::pipeline::ocr::Line {
                    words: ["0001]", "본", "12345]x", "2024]"]
                        .iter()
                        .map(|t| crate::pipeline::ocr::Word {
                            text: t.to_string(),
                            x0: 0.0,
                            y0: 0.0,
                            x1: 1.0,
                            y1: 1.0,
                            style: Default::default(),
                        })
                        .collect(),
                }],
            }],
        };
        super::ocr(&mut p);
        let t: Vec<&str> = p.paragraphs[0].lines[0]
            .words
            .iter()
            .map(|w| w.text.as_str())
            .collect();
        assert_eq!(t, ["[0001]", "본", "[12345]x", "[2024]"]);
    }

    use super::*;
    use crate::pipeline::ocr::{Line, Paragraph, Word};

    #[test]
    fn running_line_numbers_are_removed() {
        // WO 93/13365 A1: every line numbered, blank lines too.
        let rows: Vec<Vec<String>> = (71..84)
            .map(|n| match n {
                78 => vec![format!("{n:05}")],
                _ => vec![format!("{n:05}"), "reich".into(), "dazwischen".into()],
            })
            .collect();
        let refs: Vec<Vec<&str>> = rows
            .iter()
            .map(|r| r.iter().map(String::as_str).collect())
            .collect();
        let lines: Vec<&[&str]> = refs.iter().map(Vec::as_slice).collect();
        let mut p = page(&lines);
        assert_eq!(running_line_numbers(&mut p), 13);
        let left: Vec<String> = p.paragraphs[0].lines.iter().map(|l| l.text()).collect();
        assert_eq!(left.len(), 12);
        assert!(left.iter().all(|t| t == "reich dazwischen"));
        // Not numbers that don't run on.
        let mut q = page(&[
            &["00071", "a"],
            &["00500", "b"],
            &["00093", "c"],
            &["00012", "d"],
        ]);
        assert_eq!(running_line_numbers(&mut q), 0);
    }

    fn page(lines: &[&[&str]]) -> PageText {
        let word = |t: &&str| Word {
            text: t.to_string(),
            x0: 0.0,
            y0: 0.0,
            x1: 1.0,
            y1: 1.0,
            style: Default::default(),
        };
        PageText {
            confidence: None,
            width: 1,
            height: 1,
            paragraphs: vec![Paragraph {
                lines: lines
                    .iter()
                    .map(|l| Line {
                        words: l.iter().map(word).collect(),
                    })
                    .collect(),
            }],
        }
    }

    fn texts(p: &PageText) -> Vec<Vec<String>> {
        p.paragraphs[0]
            .lines
            .iter()
            .map(|l| l.words.iter().map(|w| w.text.clone()).collect())
            .collect()
    }

    #[test]
    fn claim_steps_and_closing_quotes() {
        let mut p = page(&[
            &["¢)", "determining", "(¢)", "a", "¢"],
            &["an", "“admask™", "and", "a", "“tag", "mask™."],
            &["Brand™", "and", "“quoted”", "Mark™"],
        ]);
        assert_eq!(ocr(&mut p), 4);
        assert_eq!(
            texts(&p),
            [
                vec!["c)", "determining", "(c)", "a", "¢"],
                vec!["an", "“admask”", "and", "a", "“tag", "mask”."],
                vec!["Brand™", "and", "“quoted”", "Mark™"],
            ]
        );
    }

    #[test]
    fn hyphens_kept_only_with_evidence() {
        let c = word_counts([
            "within discontiguously-arranged cacheable space",
            "this “prior-art” method of embodi-",
            "a knockknock, knockknock or “knock-knock”",
        ]);
        assert!(keep_hyphen(&c, "discontiguously", "arranged,", true));
        assert!(keep_hyphen(&c, "“prior", "Art", true));
        assert!(!keep_hyphen(&c, "embodi", "ment", true));
        assert!(!keep_hyphen(&c, "“knock", "knock”", true));
    }

    #[test]
    fn compounds_seen_once_by_their_halves() {
        let c = word_counts([
            "a time signal varying slowly, the characteristics of the motion",
            "in the information field, a process of formation",
        ]);
        // Neither form elsewhere: two known words, long enough.
        assert!(keep_hyphen(&c, "time", "varying", true));
        // A half is not a word, or the whole is short: a split word.
        assert!(!keep_hyphen(&c, "charac", "teristics", true));
        assert!(!keep_hyphen(&c, "in", "formation", true));
        assert!(!keep_hyphen(&c, "pro", "cess", true));
        // A solid-compound prefix.
        let u = word_counts(["under a standing wave"]);
        assert!(!keep_hyphen(&u, "under", "standing", true));
        // The line-start half of a split is not a word of the document.
        let f = word_counts(["the function-", "ality of the function"]);
        assert!(!f.contains_key("ality"));
        // Not in a language that writes compounds joined.
        assert!(!keep_hyphen(&c, "time", "varying", false));
        assert!(!c.contains_key("embodi"));
    }
}

/// Whether `a` and `b` differ by one inserted, deleted or replaced character.
fn one_edit(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let (s, l) = if a.len() <= b.len() {
        (&a, &b)
    } else {
        (&b, &a)
    };
    if l.len() - s.len() > 1 || a == b {
        return false;
    }
    let p = s.iter().zip(l.iter()).take_while(|(x, y)| x == y).count();
    if s.len() == l.len() {
        s[p + 1..] == l[p + 1..]
    } else {
        s[p..] == l[p + 1..]
    }
}

/// `a` is `b` with a plural `s` (`PROBES`, `probes`).
fn plural_of(a: &str, b: &str) -> bool {
    a.len() == b.len() + 1 && a.starts_with(b) && a.ends_with(['S', 's'])
}

/// A word OCR garbled by one letter, repaired from the same page (owner: consistency): a
/// word of five or more letters seen once on the page, with exactly one word one letter
/// away that the page has at least twice (`POQINTS` beside two `POINTS`: US8867847
/// FIG. 3). `counts`: the page's words and how often each occurs.
pub fn page_word(word: &str, counts: &HashMap<String, usize>) -> Option<String> {
    let core = word.trim_matches(|c: char| !c.is_alphanumeric());
    if core.chars().count() < 5
        || !core.chars().all(char::is_alphabetic)
        || counts.get(core).copied().unwrap_or(0) > 1
    {
        return None;
    }
    let mut near = counts
        .iter()
        .filter(|(w, n)| **n >= 2 && w.chars().all(char::is_alphabetic) && one_edit(core, w))
        // A singular and its plural are both words (`PROBE SPACING` beside two `PROBES`:
        // US8867847 FIG. 3).
        .filter(|(w, _)| !plural_of(w, core) && !plural_of(core, w));
    let (best, _) = near.next()?;
    if near.next().is_some() {
        return None;
    }
    Some(word.replacen(core, best, 1))
}

#[cfg(test)]
mod page_word_tests {
    use super::*;

    #[test]
    fn a_garbled_word_from_the_page() {
        let counts: HashMap<String, usize> =
            [("POINTS", 3), ("POQINTS", 1), ("BOUNDARY", 3), ("MODEL", 3)]
                .iter()
                .map(|(w, n)| (w.to_string(), *n))
                .collect();
        assert_eq!(page_word("POQINTS", &counts), Some("POINTS".into()));
        assert_eq!(page_word("POINTS", &counts), None);
        let counts: HashMap<String, usize> = [("PROBES", 2), ("PROBE", 1)]
            .iter()
            .map(|(w, n)| (w.to_string(), *n))
            .collect();
        assert_eq!(page_word("PROBE", &counts), None);
        assert_eq!(page_word("MODE", &counts), None);
        assert!(
            one_edit("POQINTS", "POINTS") && one_edit("MODEL", "MODAL") && !one_edit("AB", "BA")
        );
    }

    #[test]
    fn a_comma_after_a_semicolon() {
        for (w, fixed) in [
            ("(124);,", "(124);"),
            ("thereof;,", "thereof;"),
            ("208);,", "208);"),
        ] {
            assert_eq!(semicolon_comma(w).as_deref(), Some(fixed), "{w}");
        }
        for w in [
            "POCl;,", "Al,O;,", "S(0);,", "F3;,", "Q;,", "(124);", "and,", "max(w;,",
        ] {
            assert_eq!(semicolon_comma(w), None, "{w}");
        }
    }
}
