//! Chinese, Japanese or Korean quoted in a Latin-script text (PLAN 26: an EPO search opinion
//! quoting a Chinese citation, its translation in brackets). Tesseract's Latin model reads
//! the quoted characters as garbage (`“ £ gLl HlfFT b #yHE F R& AT LUOYEGETFHL.`), in
//! uncertain words that are no English; the words around them stay right. A run of such words
//! is read again from its strip of the page by PaddleOCR's PP-OCRv6 recogniser, which reads
//! Chinese, Japanese and Latin, and the new reading replaces the run when it is mostly CJK
//! and the recogniser is sure of it. Pure functions; `pipeline::cjk_quotes` does the reading.

use super::vocabulary;

/// Tesseract's confidence (0–100) below which a word may be CJK read as Latin.
const UNSURE: f32 = 70.0;
/// Below this, a word counts whatever it reads as: Tesseract makes English words and numbers
/// of CJK characters too (`b`, `AT`, `207`), all but certain they are wrong.
const LOST: f32 = 30.0;
/// Fewest garbage words in a run.
const MIN_WORDS: usize = 3;
/// Least share of letters and digits in a run's characters, separators aside (`,.;:`, quotes,
/// brackets). CJK read as Latin is mostly letters and digits (`#8#, JEFE3, Zi&es,`; a search
/// report's keyword list, `3@ %0, £ EE, ¥ {F, A1,`, is 0.58); a figure's or table's rules and
/// leaders read as marks (`= - - = - -`, `A - - - -«`) are not, and reading them again is wasted
/// (owner, 2026-12-18: no option, filter them).
const MIN_WORDY: f32 = 0.5;
/// Marks that separate words, not made of CJK characters.
const SEPARATORS: &str = "“”\"'()[],.;:，";

/// The share of letters and digits in the words' characters (spaces and separators aside).
fn wordy(words: &[(&str, Option<f32>)]) -> f32 {
    let (mut all, mut alnum) = (0, 0);
    for c in words
        .iter()
        .flat_map(|w| w.0.chars())
        .filter(|c| !c.is_whitespace() && !SEPARATORS.contains(*c))
    {
        all += 1;
        alnum += usize::from(c.is_alphanumeric());
    }
    alnum as f32 / all.max(1) as f32
}

/// A word Tesseract may have made of CJK characters: all but certain to be wrong, or unsure
/// and not an English word or a number.
pub fn garbage(text: &str, conf: Option<f32>) -> bool {
    let Some(conf) = conf else {
        return false;
    };
    if conf >= UNSURE {
        return false;
    }
    let core = text.trim_matches(|c: char| !c.is_alphanumeric());
    if core.is_empty() {
        // Marks alone (`#`, `&`, `—`) inside a run count with it, not on their own.
        return text
            .chars()
            .any(|c| !c.is_alphanumeric() && !SEPARATORS.contains(c));
    }
    if conf < LOST {
        return true;
    }
    if core.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    !vocabulary::english(&core.to_lowercase())
}

/// Runs of garbage words in a line, as word index ranges: at least `MIN_WORDS` of them, or
/// any at the line's start when the line before ended in a run (`continued`: a quote running
/// on, `1E/e48203`), mostly letters and digits (`MIN_WORDY`). Up to two words may bridge two garbage words if short or unsure
/// (garbage read as letters Tesseract half trusts: `R`/63, `A`/50).
pub fn runs(words: &[(&str, Option<f32>)], continued: bool) -> Vec<(usize, usize)> {
    let g = |k: usize| garbage(words[k].0, words[k].1);
    let bridge = |k: usize| {
        let (text, conf) = words[k];
        let core = text.trim_matches(|c: char| !c.is_alphanumeric());
        core.chars().count() <= 2 || conf.is_some_and(|c| c < UNSURE)
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < words.len() {
        if !g(i) {
            i += 1;
            continue;
        }
        let (start, mut end, mut count) = (i, i + 1, 1);
        let mut j = i + 1;
        while j < words.len() {
            if g(j) {
                count += 1;
                end = j + 1;
                j += 1;
                continue;
            }
            // A bridge of one or two words to the next garbage word.
            let span = (1..=2).find(|&n| j + n < words.len() && (j..j + n).all(bridge) && g(j + n));
            match span {
                Some(n) => j += n,
                None => break,
            }
        }
        let long = count >= MIN_WORDS || (continued && start == 0);
        if long && wordy(&words[start..end]) >= MIN_WORDY {
            out.push((start, end));
        }
        i = end.max(i + 1);
    }
    out
}

/// A character of a CJK script (ideographs, kana, hangul, CJK punctuation).
pub fn cjk(c: char) -> bool {
    matches!(c as u32,
        0x3000..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xAC00..=0xD7AF
        | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}

/// PaddleOCR's reading of a run's strip taken in its place: sure, at least three CJK
/// characters, and CJK at least a third of its letters (quotes mix in Latin names and
/// reference signs: `TX1-RX1-TX2构成一组感应组件20`; a strip of Latin garbage, noise or
/// symbols read as a few stray ideographs is not).
pub fn accept(reading: &str, score: f32) -> bool {
    let letters: Vec<char> = reading
        .chars()
        .filter(|c| c.is_alphanumeric() || cjk(*c))
        .collect();
    let n = letters.iter().filter(|c| cjk(**c)).count();
    score >= 0.8 && n >= 3 && 3 * n >= letters.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_of_marks_are_not_read_again() {
        let w = |t: &'static str| (t, Some(20.0));
        // A figure's leaders read as marks: no run.
        let marks = [w("="), w("-"), w("-"), w("=G"), w("-"), w("===")];
        assert!(runs(&marks, false).is_empty());
        // CJK read as Latin: letters and digits with a few marks.
        let garbled = [w("#8#,"), w("JEFE3,"), w("Zi&es,")];
        assert_eq!(runs(&garbled, false), [(0, 3)]);
        // A search report's keyword list: commas do not count.
        let keywords = [
            w("3@"),
            w("%0,"),
            w("£"),
            w("EE,"),
            w("¥"),
            w("{F,"),
            w("A1,"),
        ];
        assert_eq!(runs(&keywords, false), [(0, 7)]);
    }

    #[test]
    fn garbage_runs_in_a_quoting_line() {
        // EP 25914918's search opinion, page 6: a Chinese quote between English text.
        let line: Vec<(&str, Option<f32>)> = vec![
            ("cf.", Some(90.0)),
            ("D2,", Some(91.0)),
            ("§0025:", Some(80.0)),
            ("“", Some(40.0)),
            ("£", Some(30.0)),
            ("gLl", Some(35.0)),
            ("HlfFT", Some(41.0)),
            ("b", Some(20.0)),
            ("#yHE", Some(25.0)),
            ("(the", Some(92.0)),
            ("electronic", Some(95.0)),
            ("device", Some(96.0)),
        ];
        assert_eq!(runs(&line, false), vec![(4, 9)]);
        // Words all but certainly wrong count whatever they read as.
        let lost: Vec<(&str, Option<f32>)> = vec![
            ("the", Some(95.0)),
            ("b", Some(0.0)),
            ("AT", Some(12.0)),
            ("207", Some(21.0)),
        ];
        assert_eq!(runs(&lost, false), vec![(1, 4)]);
        // English read with low confidence is no run.
        let plain: Vec<(&str, Option<f32>)> = ["the", "button", "area", "may", "be"]
            .iter()
            .map(|w| (*w, Some(50.0)))
            .collect();
        assert!(runs(&plain, false).is_empty());
        // Half-trusted letters bridge two garbage words.
        let bridged: Vec<(&str, Option<f32>)> = vec![
            ("“", Some(68.0)),
            ("FRE10.", Some(0.0)),
            ("R", Some(63.0)),
            ("A", Some(50.0)),
            ("17", Some(14.0)),
            ("&", Some(26.0)),
        ];
        assert_eq!(runs(&bridged, false), vec![(1, 6)]);
        // A quote running on: one garbage word at the start of the next line.
        let next: Vec<(&str, Option<f32>)> = vec![("1E/e48203”", Some(10.0)), ("(the", Some(93.0))];
        assert_eq!(runs(&next, true), vec![(0, 1)]);
        assert!(runs(&next, false).is_empty());
    }

    #[test]
    fn a_reading_replaces_the_run_when_mostly_cjk_and_sure() {
        assert!(accept("“电子设备可以是智能手机、电脑、多媒体播放器", 0.93));
        assert!(accept("TX1-RX1-TX2构成一个感测组件20", 0.9));
        assert!(!accept("TX1-RX1-TX2构成一个感测组件20", 0.5));
        assert!(!accept("HlfFT b #yHE", 0.95));
        assert!(!accept("abc de 中", 0.95));
        assert!(!accept("abcdefgh 中文字", 0.95));
    }
}
