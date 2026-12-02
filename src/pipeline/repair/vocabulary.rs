//! Words in flowchart boxes repaired from the document's own description (owner: the
//! description names each step in the same words, "at step 1606 the user is registered").
//! OCR of a drawing garbles a word now and then (`anthenticating`, `nser`, `sofiware`,
//! `PERICD`); the description, read from text pages, usually has it right several times.
//! A box word the description lacks is replaced by the one description word an OCR slip
//! away from it, if that word is frequent enough there. Pure functions; the chart itself is
//! Mermaid text, and only its box labels change.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

/// Ordinary English (SCOWL size 60, US and British spellings; `assets/words-en.txt`,
/// licence in `packaging/licenses/scowl-LICENSE.txt`): tells a patent's coined words
/// (`tagmask`, `admask`, owner) from ordinary ones.
const ENGLISH: &str = include_str!("../../../assets/words-en.txt");

/// `word` (lower case) is ordinary English.
pub fn english(word: &str) -> bool {
    static SET: OnceLock<HashSet<&'static str>> = OnceLock::new();
    SET.get_or_init(|| ENGLISH.lines().collect()).contains(word)
}

/// Beginnings and endings (four letters or more, short of the whole word) of English words:
/// a description word that is one is a piece left by a line-end hyphen (`mation` of
/// `infor-mation`), not a coined word. Built once.
fn english_piece(word: &str) -> bool {
    static SET: OnceLock<HashSet<&'static str>> = OnceLock::new();
    SET.get_or_init(|| {
        let mut s = HashSet::new();
        for e in ENGLISH.lines() {
            for k in 4..e.len().saturating_sub(1) {
                s.insert(&e[..k]);
                s.insert(&e[e.len() - k..]);
            }
        }
        s
    })
    .contains(word)
}

/// The coined words of a description: used at least twice, not ordinary English, not an
/// OCR slip of an English word the description has (`mumber`: number), not a piece of one
/// (`tagmask`, `cplist`).
fn coined_words(counts: &HashMap<String, usize>) -> HashSet<String> {
    let english_words: Vec<&str> = counts
        .keys()
        .filter(|k| !k.contains(' ') && english(k))
        .map(String::as_str)
        .collect();
    // Same length, at most two letters apart: the only pairs a look-alike slip can join.
    let close = |a: &str, b: &str| {
        a.len() == b.len() && a.bytes().zip(b.bytes()).filter(|(x, y)| x != y).count() <= 2
    };
    counts
        .iter()
        .filter(|(w, n)| {
            **n >= MIN_COUNT
                && w.len() >= 4
                && !w.contains(' ')
                && !english(w)
                && !english_piece(w)
                && !english_words
                    .iter()
                    .any(|e| close(w, e) && slips(w, e) <= 0.5)
        })
        .map(|(w, _)| w.clone())
        .collect()
}

/// A description's words and word pairs with their counts (as a map), and its coined
/// words, worked out once when first asked for (changing the counts resets them).
#[derive(Debug, Clone, Default)]
pub struct Vocabulary {
    counts: HashMap<String, usize>,
    coined: OnceLock<HashSet<String>>,
}

impl Vocabulary {
    fn coined(&self, word: &str) -> bool {
        self.coined
            .get_or_init(|| coined_words(&self.counts))
            .contains(word)
    }
}

impl std::ops::Deref for Vocabulary {
    type Target = HashMap<String, usize>;
    fn deref(&self) -> &Self::Target {
        &self.counts
    }
}

impl std::ops::DerefMut for Vocabulary {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.coined = OnceLock::new();
        &mut self.counts
    }
}

/// How often a replacement must occur in the description.
const MIN_COUNT: usize = 2;
/// Shortest word repaired (`nser` → `user`).
const MIN_LEN: usize = 4;
/// Highest cost of the slips between a word and its replacement: one ordinary edit, or two
/// look-alike ones.
const MAX_COST: f32 = 1.0;

/// Pairs OCR confuses, each costing half an edit (either way round).
const LOOK_ALIKE: &[(&str, &str)] = &[
    ("m", "n"),
    ("n", "u"),
    ("m", "u"),
    ("rn", "m"),
    ("i", "t"),
    ("i", "l"),
    ("l", "1"),
    ("c", "e"),
    ("o", "0"),
    ("h", "b"),
    ("k", "ll"),
    ("k", "lc"),
    ("h", "i"),
    ("li", "h"),
    ("ii", "n"),
    ("cl", "d"),
    ("f", "t"),
];

/// The description's words, lower case, with how often each occurs; also each pair of
/// neighbouring words (`continue loop`).
pub fn counts<'a>(texts: impl IntoIterator<Item = &'a str>) -> Vocabulary {
    let mut c = HashMap::new();
    for t in texts {
        let words: Vec<String> = t
            .split(|ch: char| !ch.is_alphabetic())
            .filter(|w| !w.is_empty())
            .map(str::to_lowercase)
            .collect();
        for w in words.iter().filter(|w| w.len() >= 2) {
            *c.entry(w.clone()).or_insert(0) += 1;
        }
        // Word pairs, keyed `a b` (no word holds a space): the evidence for a split.
        for pair in words.windows(2) {
            *c.entry(format!("{} {}", pair[0], pair[1])).or_insert(0) += 1;
        }
    }
    Vocabulary {
        counts: c,
        coined: OnceLock::new(),
    }
}

/// Share of a chart's box words a reader can read below which it is no chart but a sheet
/// of mirrored, upside-down or garbled text read as boxes (corpus, 232 charts: all at 0.50
/// or below such sheets; the lowest real chart, US8867847 Fig. 31 with its formulas, 0.59).
const MIN_LEGIBLE: f32 = 0.55;

/// The chart's box texts are legible: at least `MIN_LEGIBLE` of its Latin words (three
/// letters or more) are ordinary English or in the description. Charts with fewer than
/// four such words (numbers, Chinese, Japanese, Korean) are not judged.
pub fn legible(chart: &str, vocab: &Vocabulary) -> bool {
    let mut words = 0usize;
    let mut known = 0usize;
    for line in chart.lines() {
        let t = line.trim_start();
        let (Some(i), Some(j)) = (line.find('"'), line.rfind('"')) else {
            continue;
        };
        if j <= i || t.starts_with("%%") || t.contains("-->") || t.contains("---") {
            continue;
        }
        let label = &line[i + 1..j];
        // Without the box number (`300: …`).
        let text = label.split_once(": ").map_or(label, |(n, rest)| {
            if n.chars().any(|c| c.is_ascii_digit()) && !n.contains(' ') {
                rest
            } else {
                label
            }
        });
        for w in text
            .split(|c: char| !c.is_ascii_alphabetic())
            .filter(|w| w.len() >= 3)
        {
            words += 1;
            let lw = w.to_lowercase();
            if english(&lw) || vocab.contains_key(&lw) {
                known += 1;
            }
        }
    }
    words < 4 || known as f32 >= MIN_LEGIBLE * words as f32
}

/// `chart` (Mermaid) with its box labels' words repaired from `vocab`; also how many words
/// changed.
pub fn fix_chart(chart: &str, vocab: &Vocabulary) -> (String, usize) {
    let mut changed = 0;
    let mut out = String::with_capacity(chart.len());
    for line in chart.split_inclusive('\n') {
        // A node line: `    id["label"]` (any shape); the label is between the first and
        // the last quote.
        let (Some(i), Some(j)) = (line.find('"'), line.rfind('"')) else {
            out.push_str(line);
            continue;
        };
        if j <= i || line.trim_start().starts_with("%%") || line.contains("-->") {
            out.push_str(line);
            continue;
        }
        let label = &line[i + 1..j];
        let fixed = fix_label(label, vocab, &mut changed);
        out.push_str(&line[..=i]);
        out.push_str(&fixed);
        out.push_str(&line[j..]);
    }
    (out, changed)
}

/// `label` with each word the description lacks replaced where `repair` finds one.
fn fix_label(label: &str, vocab: &Vocabulary, changed: &mut usize) -> String {
    let mut out = String::with_capacity(label.len());
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String, changed: &mut usize| {
        if !word.is_empty() {
            match repair(word, vocab).or_else(|| split(word, vocab)) {
                Some(r) => {
                    out.push_str(&r);
                    *changed += 1;
                }
                None => out.push_str(word),
            }
            word.clear();
        }
    };
    for ch in label.chars() {
        if ch.is_alphabetic() {
            word.push(ch);
        } else {
            flush(&mut word, &mut out, changed);
            out.push(ch);
        }
    }
    flush(&mut word, &mut out, changed);
    out
}

/// `word` split in two where OCR glued two of the description's words together
/// (`AdmaskOperation` → `Admask Operation`, `NUMCOARSESTEPSTO` → `NUMCOARSESTEPS TO`): only a
/// long Latin word (ten letters or more) the description lacks, only one way to split it, the
/// longer part a word of five letters or more seen at least twice, and the two parts side by
/// side somewhere in the description (`continue loop`; not `valid ating`, nor `step results`
/// for a program's `STEPRESULTS`).
pub fn split(word: &str, vocab: &Vocabulary) -> Option<String> {
    let chars: Vec<char> = word.chars().collect();
    let lower = word.to_lowercase();
    if chars.len() < 10
        || english(&lower)
        || vocab.contains_key(&lower)
        || !chars.iter().all(char::is_ascii_alphabetic)
    {
        return None;
    }
    let known = |s: &str, min: usize| vocab.get(s).is_some_and(|&n| n >= min);
    let mut found = None;
    for cut in 2..chars.len() - 1 {
        let (a, b): (String, String) =
            (chars[..cut].iter().collect(), chars[cut..].iter().collect());
        let (la, lb) = (a.to_lowercase(), b.to_lowercase());
        let (long, short) = if la.len() >= lb.len() {
            (&la, &lb)
        } else {
            (&lb, &la)
        };
        if long.len() >= 5
            && known(long, MIN_COUNT)
            && known(short, 1)
            && known(&format!("{la} {lb}"), 1)
        {
            if found.is_some() {
                return None;
            }
            found = Some(format!("{a} {b}"));
        }
    }
    found
}

/// The replacement for `word`, if the description lacks it and has exactly one word an OCR
/// slip away, at least `MIN_COUNT` times; in `word`'s case (`PERICD` → `PERIOD`).
pub fn repair(word: &str, vocab: &Vocabulary) -> Option<String> {
    let lower = word.to_lowercase();
    // Latin script only (Korean or Japanese box text is left alone).
    if !lower
        .chars()
        .all(|c| c.is_ascii_lowercase() || ('\u{e0}'..='\u{24f}').contains(&c))
    {
        return None;
    }
    // An ordinary English word is left as read: OCR made a real word of it or read it right
    // (`DRIVER`, `MASTER`, `module` beside a description that says `drive`, `faster`, `modulo`).
    if lower.chars().count() < MIN_LEN
        || vocab.contains_key(&lower)
        || english(&lower)
        || other_form(&lower, vocab)
    {
        return None;
    }
    let mut best: Option<(&str, f32)> = None;
    let mut tie = false;
    for (cand, &n) in vocab.iter().filter(|(k, _)| !k.contains(' ')) {
        if n < MIN_COUNT || cand.len().abs_diff(lower.len()) > 2 || plural_pair(cand, &lower) {
            continue;
        }
        // A coined word has no ordinary neighbours to be confused with: its garbles may
        // be repaired more freely (`Admasll` → `Admask`).
        let free = vocab.coined(cand);
        let dropped_first = lower.chars().count() == cand.chars().count() + 1
            && lower.chars().skip(1).eq(cand.chars());
        if dropped_first || (!free && !safe_edit(word, &lower, cand)) {
            continue;
        }
        let cost = slips(&lower, cand);
        // A short word takes look-alike slips only (`Usts`, a misread `Lists`, is one plain
        // edit from `uses`).
        let max = match (lower.chars().count() <= 5, free) {
            (true, false) => 0.5,
            (false, true) => 1.5,
            _ => MAX_COST,
        };
        if cost > max {
            continue;
        }
        match best {
            Some((_, b)) if cost > b => {}
            Some((_, b)) if cost == b => tie = true,
            _ => {
                best = Some((cand, cost));
                tie = false;
            }
        }
    }
    let (cand, _) = best.filter(|_| !tie)?;
    let upper = word.chars().filter(|c| c.is_uppercase()).count();
    let lower_n = word.chars().filter(|c| c.is_lowercase()).count();
    Some(if upper > lower_n {
        cand.to_uppercase()
    } else if word.chars().next().is_some_and(char::is_uppercase) {
        let mut c = cand.chars();
        c.next()
            .map(|f| f.to_uppercase().chain(c).collect())
            .unwrap_or_default()
    } else {
        cand.to_string()
    })
}

/// An edit OCR plausibly made, not one turning a real word into another: no plain change
/// of the first letter (`MASTER` → `FASTER`) or the last (`DRIVER` → `DRIVE`, `module` →
/// `modulo`), no first letter dropped (`RMINAL`, a cut `TERMINAL`, → `MINAL`). Look-alike
/// slips pass (`nser` → `user`), as do a first letter OCR lost (`DENTIFY` → `IDENTIFY`), a
/// stray last letter of the other case (`INSERTl` → `INSERT`), and any end of a word of eight
/// letters or more.
fn safe_edit(word: &str, lower: &str, cand: &str) -> bool {
    let w: Vec<char> = lower.chars().collect();
    let c: Vec<char> = cand.chars().collect();
    let orig: Vec<char> = word.chars().collect();
    let look = |a: char, b: char| {
        let (a, b) = (a.to_string(), b.to_string());
        LOOK_ALIKE
            .iter()
            .any(|&(x, y)| (x == a && y == b) || (x == b && y == a))
    };
    let (n, m) = (w.len(), c.len());
    // A long word has few real neighbours one letter away: its ends may change too
    // (`Allocata` → `Allocate`, `sdditional` → `additional`).
    if n >= 8 {
        return !(n == m + 1 && w[1..] == c[..]);
    }
    if n == m && w[0] != c[0] && !look(w[0], c[0]) {
        return false;
    }
    if n == m && w[n - 1] != c[m - 1] && w[..n - 1] == c[..m - 1] && !look(w[n - 1], c[m - 1]) {
        return false;
    }
    if n == m + 1 && w[1..] == c[..] {
        return false;
    }
    if n == m + 1 && w[..n - 1] == c[..] {
        let (last, before) = (orig[n - 1], orig[n - 2]);
        if last.is_uppercase() == before.is_uppercase() {
            return false;
        }
    }
    !(m == n + 1 && c[..m - 1] == w[..])
}

/// The description has another form of `word`, so `word` is most likely right as read
/// (`REMOVE` beside `removing`, `ALLOCATE` beside `allocated`): the same word with up to
/// three more letters, or without an ending (`-s`, `-d`, `-ed`, `-ing`).
fn other_form(word: &str, vocab: &HashMap<String, usize>) -> bool {
    let longer = vocab
        .keys()
        .any(|k| k.len() > word.len() && k.len() <= word.len() + 3 && k.starts_with(word));
    let shorter = ["ing", "ed", "es", "s", "d"].iter().any(|end| {
        word.strip_suffix(end).is_some_and(|base| {
            base.len() >= 3 && (vocab.contains_key(base) || vocab.contains_key(&format!("{base}e")))
        })
    });
    longer || shorter
}

/// A singular and its plural are both words: never one for the other.
fn plural_pair(a: &str, b: &str) -> bool {
    let p = |x: &str, y: &str| x.len() == y.len() + 1 && x.starts_with(y) && x.ends_with('s');
    p(a, b) || p(b, a)
}

/// Edit cost from `a` to `b`: insertions, deletions and substitutions cost 1, a look-alike
/// substitution (`LOOK_ALIKE`, also two letters for one) costs 0.5.
fn slips(a: &str, b: &str) -> f32 {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let (n, m) = (a.len(), b.len());
    let mut d = vec![vec![f32::MAX; m + 1]; n + 1];
    d[0][0] = 0.0;
    for i in 0..=n {
        for j in 0..=m {
            let here = d[i][j];
            if here == f32::MAX {
                continue;
            }
            let mut relax = |ii: usize, jj: usize, c: f32| {
                if ii <= n && jj <= m && here + c < d[ii][jj] {
                    d[ii][jj] = here + c;
                }
            };
            relax(i + 1, j, 1.0);
            relax(i, j + 1, 1.0);
            if i < n && j < m {
                relax(i + 1, j + 1, if a[i] == b[j] { 0.0 } else { 1.0 });
            }
            for &(x, y) in LOOK_ALIKE {
                for (p, q) in [(x, y), (y, x)] {
                    let (pl, ql) = (p.chars().count(), q.chars().count());
                    if i + pl <= n
                        && j + ql <= m
                        && a[i..i + pl].iter().copied().eq(p.chars())
                        && b[j..j + ql].iter().copied().eq(q.chars())
                    {
                        relax(i + pl, j + ql, 0.5);
                    }
                }
            }
        }
    }
    d[n][m]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vocab() -> Vocabulary {
        counts([
            "the user is authenticated by authenticating the user number; the user number \
             is a number. software package software communication communication period \
             period which which probe probes probes",
        ])
    }

    #[test]
    fn garbled_box_words_from_the_description() {
        let v = vocab();
        assert_eq!(repair("anthenticating", &v), None, "seen once only");
        let mut v2 = v.clone();
        v2.insert("authenticating".into(), 3);
        assert_eq!(
            repair("anthenticating", &v2).as_deref(),
            Some("authenticating")
        );
        assert_eq!(repair("nser", &v).as_deref(), Some("user"));
        assert_eq!(repair("sofiware", &v).as_deref(), Some("software"));
        assert_eq!(
            repair("commmnication", &v).as_deref(),
            Some("communication")
        );
        assert_eq!(repair("mmmber", &v).as_deref(), Some("number"));
        assert_eq!(repair("PERICD", &v).as_deref(), Some("PERIOD"));
        assert_eq!(repair("WIICH", &v).as_deref(), Some("WHICH"));
        let mut v3 = v.clone();
        v3.insert("direction".into(), 2);
        assert_eq!(repair("piReCTION", &v3).as_deref(), Some("DIRECTION"));
    }

    #[test]
    fn glued_words_split_along_the_description() {
        assert_eq!(
            split("validating", &counts(["valid valid x ating ating"])),
            None
        );
        assert_eq!(
            split("STEPRESULTS", &counts(["step step x results results"])),
            None
        );
        let v = counts(["the admask operation admask operation numcoarsesteps numcoarsesteps to"]);
        assert_eq!(
            split("AdmaskOperation", &v).as_deref(),
            Some("Admask Operation")
        );
        assert_eq!(
            split("NUMCOARSESTEPSTO", &v).as_deref(),
            Some("NUMCOARSESTEPS TO")
        );
        assert_eq!(split("Admask", &v), None);
        let v = counts(["data data base base database"]);
        assert_eq!(split("databasebase", &v), None, "two ways to split");
    }

    #[test]
    fn coined_words_and_english() {
        assert!(english("software") && english("users") && english("driver"));
        assert!(!english("tagmask") && !english("admask"));
        let v = counts(["the admask and the tagmask: admask tagmask cplist cplist"]);
        assert_eq!(repair("Admasll", &v).as_deref(), Some("Admask"));
        assert_eq!(repair("TAGMASR", &v).as_deref(), Some("TAGMASK"));
        assert_eq!(repair("CPLlST", &v).as_deref(), Some("CPLIST"));
        assert_eq!(
            repair("DRIVER", &counts(["drive drive"])),
            None,
            "English stays"
        );
        let v = counts(["number number mumber mumber information mation mation"]);
        assert_eq!(repair("oumber", &v), None, "mumber is a garble of number");
        assert_eq!(
            repair("NITION", &v),
            None,
            "mation is a piece of information"
        );
        assert_eq!(
            repair("근접센서가", &counts(["근접센서를 근접센서를"])),
            None
        );
        assert_eq!(
            repair("SETgTO", &counts(["set to set to"])),
            None,
            "no pair"
        );
        assert_eq!(
            split("specifying", &counts(["speci fying speci fying"])),
            None
        );
    }

    #[test]
    fn a_sheet_of_mirrored_text_is_no_chart() {
        let v = counts(["the cache memory controller"]);
        let real = "flowchart TD\n    n300[\"300: CHECK THE CACHE MEMORY\"]\n    n310[\"310: SIGNAL A MISS\"]\n";
        let mirrored =
            "flowchart TD\n    b1[\"AHOW3IW 3Wv4Hd\"]\n    b2[\"NIVIW AHOW3W HOLvHaS\"]\n";
        let numbers = "flowchart TD\n    b1[\"A63\"]\n    b2[\"A63\"]\n";
        assert!(legible(real, &v));
        assert!(!legible(mirrored, &v));
        assert!(legible(numbers, &v), "too few words to judge");
    }

    #[test]
    fn known_words_and_plurals_stay() {
        let v = vocab();
        assert_eq!(repair("user", &v), None);
        assert_eq!(repair("PROBE", &v), None);
        assert_eq!(repair("zebra", &v), None);
        assert_eq!(repair("Usts", &counts(["uses uses lists"])), None);
        let v = counts([
            "drive drive encoded encoded modulo modulo faster faster minal minal \
             identify identify insert insert",
        ]);
        assert_eq!(repair("DRIVER", &v), None);
        assert_eq!(repair("ENCODER", &v), None);
        assert_eq!(repair("module", &v), None);
        assert_eq!(repair("MASTER", &v), None);
        assert_eq!(repair("RMINAL", &v), None);
        assert_eq!(repair("DENTIFY", &v).as_deref(), Some("IDENTIFY"));
        assert_eq!(repair("INSERTl", &v).as_deref(), Some("INSERT"));
        let v = counts(["allocate allocate additional additional"]);
        assert_eq!(repair("Allocata", &v).as_deref(), Some("Allocate"));
        assert_eq!(repair("sdditional", &v).as_deref(), Some("additional"));
        let v = counts(["removing removed remote remote allocated allocated dividing divided"]);
        assert_eq!(repair("REMOVE", &v), None);
        assert_eq!(repair("ALLOCATE", &v), None);
        assert_eq!(repair("DIVIDE", &v), None);
    }

    #[test]
    fn only_box_labels_change() {
        let v = vocab();
        let chart = "flowchart TD\n    %% okra: nser\n    n1[\"1606: registering the nser\"]\n    n1 --> n2\n";
        let (out, n) = fix_chart(chart, &v);
        assert_eq!(n, 1);
        assert!(out.contains("n1[\"1606: registering the user\"]"));
        assert!(out.contains("%% okra: nser"));
    }
}
