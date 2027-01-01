//! Korean spaces and Japanese look-alikes that PaddleOCR gets wrong, put right from the
//! characters beside them (ADR-0222). Pure functions on an OCR'd line. None of the rules finds
//! anything to change in the text of the corpus's born-digital publications (14 Japanese, 412,000
//! characters; the Korean ones write 8 of 9,568 commas and full stops before a syllable without
//! their space).

use super::vocabulary::english;
use crate::pipeline::ocr::{Line, Word};

fn hangul(c: char) -> bool {
    ('\u{AC00}'..='\u{D7A3}').contains(&c)
}

/// Repairs a line in place; whether it changed.
pub fn repair(line: &mut Line) -> bool {
    let changed = korean_spaces(line) | lookalikes(line);
    broken_english(line) || changed
}

/// English words in a line of Chinese, Japanese or Korean that the recogniser wrote in two or
/// three pieces, as their letters are set wide (`Jour nal of Vacuum Sci ence`): joined where the
/// pieces make an English word of five letters or more and are not words themselves.
fn broken_english(line: &mut Line) -> bool {
    let cjk = |w: &Word| w.text.contains(|c| c > '\u{2E80}');
    if !line.words.iter().any(cjk) {
        return false;
    }
    let broken = |run: &[Word]| {
        // `내비게이션(navigat ion)을`: the letters that end the first word and begin the last.
        let letter = |c: char| c.is_ascii_alphabetic();
        let (first, last) = (&run[0].text, &run[run.len() - 1].text);
        let mut pieces = vec![&first[first.trim_end_matches(letter).len()..]];
        pieces.extend(run[1..run.len() - 1].iter().map(|w| w.text.as_str()));
        pieces.push(&last[..last.len() - last.trim_start_matches(letter).len()]);
        let word = |t: &str| english(&t.to_ascii_lowercase());
        let whole = pieces.concat();
        whole.len() >= 5
            && pieces
                .iter()
                .all(|t| !t.is_empty() && t.chars().all(letter))
            && word(&whole)
            && !pieces.iter().all(|t| word(t))
    };
    let words = line.words.len();
    let mut i = 0;
    while i + 1 < line.words.len() {
        let run = |n: usize| line.words.get(i..i + n).is_some_and(broken);
        if let Some(n) = [3, 2].into_iter().find(|&n| run(n)) {
            for w in line.words.drain(i + 1..i + n).collect::<Vec<_>>() {
                line.words[i].text += &w.text;
                line.words[i].x1 = w.x1;
            }
        }
        i += 1;
    }
    line.words.len() != words
}

/// Whether Korean writes a space between the punctuation mark `c`, after `before`, and `next`
/// (`있어서,상기` → `있어서, 상기`, `것이다.예를` → `것이다. 예를`): next to a syllable on either
/// side. Not inside numbers, and not `1.항`.
fn space_after(before: char, c: char, next: char) -> bool {
    let wordy = |c: char| hangul(c) || c.is_ascii_alphanumeric();
    let (left, right) = (
        wordy(before) || ")]".contains(before),
        wordy(next) || next == '(',
    );
    match c {
        ',' | ';' | ':' => left && right && (hangul(before) || hangul(next)),
        '.' => left && right && (hangul(before) || hangul(next) && !before.is_ascii_digit()),
        _ => false,
    }
}

/// The spaces PaddleOCR's Korean recogniser drops after a punctuation mark: on the corpus's 25
/// Korean scans more than half of them.
fn korean_spaces(line: &mut Line) -> bool {
    let words = line.words.len();
    let mut out = Vec::with_capacity(words);
    for w in line.words.drain(..) {
        let cs: Vec<char> = w.text.chars().collect();
        let mut cuts: Vec<usize> = (2..cs.len())
            .filter(|&i| space_after(cs[i - 2], cs[i - 1], cs[i]))
            .collect();
        // `(160),사용자` at a line's start: on its own, the numeral would pass for a label that
        // starts a paragraph.
        if out.is_empty() && cs[0] == '(' {
            cuts.retain(|&i| cs[..i].iter().any(|&c| c.is_alphabetic()));
        }
        if cuts.is_empty() {
            out.push(w);
            continue;
        }
        let pieces = cuts.iter().copied().chain([cs.len()]);
        let pieces = pieces.scan(0, |from, to| {
            Some(cs[std::mem::replace(from, to)..to].iter().collect())
        });
        out.extend(pieces_of(&w, pieces.collect()));
    }
    line.words = out;
    line.words.len() != words
}

/// `word` cut into `pieces`, each with its share of the box (by characters).
pub fn pieces_of(word: &Word, pieces: Vec<String>) -> Vec<Word> {
    let total = word.text.chars().count().max(1) as f32;
    let mut x = word.x0;
    let piece = |text: String| {
        let x0 = x;
        x += (word.x1 - word.x0) * text.chars().count() as f32 / total;
        Word {
            text,
            x0,
            x1: x,
            ..word.clone()
        }
    };
    pieces.into_iter().map(piece).collect()
}

/// A katakana letter.
fn kata(c: char) -> bool {
    ('ァ'..='ヺ').contains(&c)
}

fn kanji(c: char) -> bool {
    ('\u{4E00}'..='\u{9FFF}').contains(&c) || c == '々'
}

/// Characters that differ by a stroke or only by size, told apart by what stands beside them:
/// `デ一夕` → `データ`, `入カ` → `入力`, `開ロ` → `開口`, `第ー` → `第一`. Returns whether any
/// was changed.
fn lookalikes(line: &mut Line) -> bool {
    const MAYBE: &str = "カロー一夕二べぺ口卜才";
    let mut cs: Vec<char> = line.words.iter().flat_map(|w| w.text.chars()).collect();
    if !cs.iter().any(|&c| MAYBE.contains(c)) || !cs.iter().any(|&c| kata(c) || c == 'ー') {
        return false;
    }
    let old = cs.clone();
    // The long-vowel mark first: the others lean on it. `一` is one between katakana (or their
    // look-alikes) and after katakana at a word's end (`ポリマ一は`; not `データ一覧`, `レンズ一つ`).
    let long = |c: char| kata(c) || c == 'ー';
    for i in 1..cs.len() {
        let (p, next) = (cs[i - 1], cs.get(i + 1).copied());
        let inside = (kata(p) || "口夕卜才".contains(p))
            && next.is_some_and(|n| kata(n) || "口夕卜".contains(n));
        let hiragana = |c: char| ('ぁ'..='ん').contains(&c);
        let ends =
            kata(p) && next.is_some_and(|n| hiragana(n) && n != 'つ' || "、。，".contains(n));
        if cs[i] == '一' && (inside || ends) {
            cs[i] = 'ー';
        }
    }
    for i in 0..cs.len() {
        let p = i.checked_sub(1).map(|i| cs[i]);
        let (next, after) = (cs.get(i + 1).copied(), cs.get(i + 2).copied());
        let (pl, nl) = (p.is_some_and(long), next.is_some_and(long));
        let after_kanji = p.is_some_and(kanji);
        cs[i] = match cs[i] {
            '夕' if pl || nl && !after_kanji || next == Some('ー') => 'タ',
            '口' if pl && nl || next == Some('ー') && after.is_some_and(kata) => 'ロ',
            '卜' if pl || nl => 'ト',
            '才' if next == Some('ー') => 'オ',
            '二' if pl && nl => 'ニ',
            'べ' if pl && nl || next == Some('ー') => 'ベ',
            'ぺ' if pl && nl || next == Some('ー') => 'ペ',
            // `数カ所`, `三カ月`, `数カ国` are katakana.
            'カ' if after_kanji && !nl && !next.is_some_and(|n| "所月国年条箇".contains(n)) => {
                '力'
            }
            'ロ' if after_kanji && !nl => '口',
            // A hyphen in a chemical name (`アスコルビン酸ー2ーグルコシド`).
            'ー' if p.is_some_and(|p| p.is_ascii_digit())
                && !next.is_some_and(|n| "般方部例覧体致旦".contains(n)) =>
            {
                '-'
            }
            'ー' if after_kanji && next.is_some_and(|n| n.is_ascii_digit()) => '-',
            'ー' if after_kanji => '一',
            'ー' if (p.is_some_and(|p| !long(p) && ('\u{3001}'..='ん').contains(&p))
                || p.is_some_and(|p| p.is_ascii_digit()))
                && next.is_some_and(kanji) =>
            {
                '一'
            }
            c => c,
        };
    }
    if cs == old {
        return false;
    }
    let mut cs = cs.into_iter();
    for w in &mut line.words {
        let n = w.text.chars().count();
        w.text = cs.by_ref().take(n).collect();
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str) -> Line {
        let words = text.split(' ').enumerate().map(|(i, t)| Word {
            text: t.to_string(),
            x0: 100.0 * i as f32,
            x1: 100.0 * i as f32 + 10.0 * t.chars().count() as f32,
            y0: 0.0,
            y1: 10.0,
            style: Default::default(),
        });
        Line {
            words: words.collect(),
        }
    }

    fn repaired(text: &str) -> String {
        let mut l = line(text);
        repair(&mut l);
        l.text()
    }

    #[test]
    fn korean_punctuation_gets_its_space() {
        for (read, right) in [
            ("있어서,상기 단말은", "있어서, 상기 단말은"),
            ("것이다.예를 들어,UE가", "것이다. 예를 들어, UE가"),
            ("(PLC),알에프 전극;및", "(PLC), 알에프 전극; 및"),
            (
                "참조하면,3GPP (200),(210)은",
                "참조하면, 3GPP (200),(210)은",
            ),
        ] {
            assert_eq!(repaired(read), right);
        }
        // Numbers, sections, labels and other languages keep theirs.
        for same in [
            "2.5배 1,000개",
            "17.1(a),(b) 항",
            "제1.항",
            "a,b;c",
            "図1,図2",
        ] {
            assert_eq!(repaired(same), same);
        }
    }

    #[test]
    fn a_piece_takes_its_share_of_the_box() {
        let mut l = line("있다.예를");
        assert!(repair(&mut l));
        let boxes: Vec<(f32, f32)> = l.words.iter().map(|w| (w.x0, w.x1)).collect();
        assert_eq!(boxes, [(0.0, 30.0), (30.0, 50.0)]);
    }

    #[test]
    fn broken_english_words_are_joined() {
        for (read, want) in [
            (
                "【非特許文献3】 Jour nal of Vacuum Sci ence Technol ogy A 24, 1866",
                "【非特許文献3】 Journal of Vacuum Science Technology A 24, 1866",
            ),
            (
                "내비게이션(na vigat ion)을 유도",
                "내비게이션(navigation)을 유도",
            ),
            ("層 of ten の in form", "層 of ten の in form"),
            ("Jour nal", "Jour nal"),
        ] {
            assert_eq!(repaired(read), want);
        }
    }

    #[test]
    fn japanese_lookalikes_by_their_neighbours() {
        for (read, right) in [
            ("デ一夕を入カする", "データを入力する"),
            ("X線回折パ夕ーン", "X線回折パターン"),
            ("現像口ーラーの開ロ部", "現像ローラーの開口部"),
            ("口一ラ一を露出", "ローラーを露出"),
            ("プ口セス、ポリ卜口ン", "プロセス、ポリトロン"),
            ("データべース、クリー二ング", "データベース、クリーニング"),
            ("第ーのシ一トのー部に、ー方", "第一のシートの一部に、一方"),
            ("才一バ一ラップ", "オーバーラップ"),
            (
                "アスコルビン酸ー2ーグルコシド",
                "アスコルビン酸-2-グルコシド",
            ),
            ("ポリマ一は、衝撃カで", "ポリマーは、衝撃力で"),
            ("8-0977ー般演題", "8-0977一般演題"),
        ] {
            assert_eq!(repaired(read), right);
        }
        for same in [
            "数カ所の入力、三カ月、タービン",
            "データ一覧とレンズ一つ",
            "夕方の出口から一部を",
            "センサー部、サーバへデータを",
            "第一の口径、二つのトナー",
            "すべての一般式",
        ] {
            assert_eq!(repaired(same), same);
        }
    }

    #[test]
    fn lookalikes_are_found_across_words() {
        assert_eq!(repaired("パ 夕ーン"), "パ ターン");
    }
}
