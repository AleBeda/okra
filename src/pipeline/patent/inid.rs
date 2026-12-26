//! INID codes on patent front pages (PLAN 18, owner): the numbered labels of the
//! bibliographic fields (WIPO standard ST.9: `(21)` application number, `(22)` filing date,
//! `(72)` inventor …), so that a reader or an AI tool can take each field by a reliable key.
//! OCR garbles the printed codes (`1211` for `[21]`, `@`, `®`, `©` for the circled codes of
//! German and French front pages); where it does, the field's label names the code
//! (`Appl. No.` 21, `Anmeldetag` 22, `Date de dépôt` 22). Pure functions.

use crate::pipeline::ocr::Line;
use std::collections::HashSet;

/// The code of a token printed with both brackets (`(51)`, `[56]`): a field's code as
/// printed, not OCR's guess at one.
pub fn printed(token: &str) -> Option<u32> {
    let t = token.trim_end_matches([',', '.', ':']);
    (t.starts_with(['(', '[', '{']) && t.ends_with([')', ']', '}']))
        .then(|| code_token(t))
        .flatten()
}

/// Whether `n` is an INID code (ST.9): the bibliographic data elements in use.
pub fn valid(n: u32) -> bool {
    matches!(n, 10..=19 | 21..=27 | 30..=34 | 40..=48 | 51..=58 | 60..=68 | 71..=76 | 81..=89)
}

/// The INID code a token prints, in either bracket form and with the brackets OCR mixes up
/// (`(21)`, `[22]`, `{73]`, `(11]`, `[51`): two digits of a valid code inside.
pub fn code_token(token: &str) -> Option<u32> {
    let t = token.trim_end_matches([',', '.', ':']);
    let open = t.starts_with(['(', '[', '{']);
    let close = t.ends_with([')', ']', '}']);
    if !open && !close {
        return None;
    }
    let inner = t
        .trim_start_matches(['(', '[', '{'])
        .trim_end_matches([')', ']', '}']);
    (inner.len() == 2 && inner.chars().all(|c| c.is_ascii_digit()))
        .then(|| inner.parse().ok())
        .flatten()
        .filter(|&n| valid(n))
}

/// Fewest different codes on a front page.
const FRONT_CODES: usize = 5;

/// Whether the lines are a front page's: several of them open with different codes, each with
/// its field after it (`(22) Filing date`, `(22)出願日`, one word to OCR). A numeral in
/// brackets on a drawing stands alone.
pub fn front_page(lines: &[Line]) -> bool {
    let codes: HashSet<u32> = lines
        .iter()
        .filter_map(|l| {
            let text = l.text().replace('（', "(").replace('）', ")");
            let (code, field) = text.trim_start().split_at_checked(4)?;
            (field.chars().filter(|c| c.is_alphabetic()).count() >= 2)
                .then(|| printed(code))
                .flatten()
        })
        .collect();
    codes.len() >= FRONT_CODES
}

/// Field labels and the INID code they name (lower case, as printed after the code), in
/// English, German and French; the longest first where one starts another.
const LABELS: &[(&str, u32)] = &[
    ("united states patent", 19),
    ("deutsches patent- und markenamt", 19),
    ("europäisches patentamt", 19),
    ("european patent office", 19),
    ("république française", 19),
    ("patent no", 10),
    ("publication number", 11),
    ("patent number", 11),
    ("n° de publication", 11),
    ("numéro de publication", 11),
    ("european patent specification", 12),
    ("european patent application", 12),
    ("demande de brevet d'invention", 12),
    ("appl. no", 21),
    ("application number", 21),
    ("aktenzeichen", 21),
    ("n° d'enregistrement national", 21),
    ("numéro de dépôt", 21),
    ("date of filing", 22),
    ("filed", 22),
    ("anmeldetag", 22),
    ("date de dépôt", 22),
    ("unionspriorität", 30),
    ("priority", 30),
    ("priorité", 30),
    ("offenlegungstag", 43),
    ("date de mise à la disposition du public", 43),
    ("publication of the grant", 45),
    ("date of publication", 43),
    ("date of patent", 45),
    ("patented", 45),
    ("int. cl", 51),
    ("int.cl", 51),
    ("int. ci", 51),
    ("u.s. cl", 52),
    ("us. cl", 52),
    ("bezeichnung", 54),
    ("titre", 54),
    ("references cited", 56),
    ("liste des documents cités", 56),
    ("références à d'autres documents nationaux", 60),
    ("abstract", 57),
    ("zusammenfassung", 57),
    ("abrégé", 57),
    ("field of search", 58),
    ("anmelder", 71),
    ("applicant", 71),
    ("déposant", 71),
    ("demandeur", 71),
    ("inventor", 72),
    ("erfinder", 72),
    ("inventeur", 72),
    ("assignee", 73),
    ("proprietor", 73),
    ("titulaire", 73),
    ("vertreter", 74),
    ("mandataire", 74),
    ("attorney", 74),
    ("representative", 74),
    ("designated contracting states", 84),
];

/// Labels printed with either of two codes, told apart by the digit a garbled code kept: US
/// grants `[19] United States Patent` until 2000, `(12) United States Patent` since
/// (`a2y United States Patent`).
const ALTERNATIVES: &[(&str, u32)] = &[("united states patent", 12)];

/// The other code of the label at the start of `s`, if it is printed with either of two.
fn alternative(s: &str) -> Option<u32> {
    let lower = s.to_lowercase();
    ALTERNATIVES
        .iter()
        .find(|&&(label, _)| lower.starts_with(label))
        .map(|&(_, alt)| alt)
}

/// The code a field label at the start of `s` names, if one does (a whole word: `Filed`, not
/// `Filedes`).
fn label_code(s: &str) -> Option<u32> {
    // OCR's curly apostrophe (`N° d’enregistrement`).
    let lower = s.to_lowercase().replace('’', "'");
    LABELS.iter().find_map(|&(label, code)| {
        let rest = lower.strip_prefix(label)?;
        (!rest.starts_with(char::is_alphanumeric)).then_some(code)
    })
}

/// A label of four words or more (`Publication of the grant`, `Designated Contracting
/// States`) marks its field wherever it stands: no running text reads like it, and on
/// two-column front pages OCR often runs it on after the other column's words.
fn long_label(s: &str) -> bool {
    let lower = s.to_lowercase().replace('’', "'");
    LABELS.iter().any(|&(label, _)| {
        label.split_whitespace().count() >= 4
            && lower
                .strip_prefix(label)
                .is_some_and(|rest| !rest.starts_with(char::is_alphanumeric))
    })
}

/// How many words the label at the start of `s` has.
fn label_words(s: &str) -> usize {
    let lower = s.to_lowercase().replace('’', "'");
    LABELS
        .iter()
        .find(|&&(label, _)| {
            lower
                .strip_prefix(label)
                .is_some_and(|rest| !rest.starts_with(char::is_alphanumeric))
        })
        .map_or(1, |&(label, _)| label.split_whitespace().count())
}

/// The code of the label at the start of `s` beside a garbled code: the label's, or its
/// alternative when the garbled code kept the alternative's last digit and not the label's
/// (`a2y` 12, `(9` 19).
fn code_after(garbled: &str, s: &str, code: u32) -> u32 {
    let has = |n: u32| garbled.contains(char::from_digit(n % 10, 10).unwrap_or('?'));
    alternative(s)
        .filter(|&alt| has(alt) && !has(code))
        .unwrap_or(code)
}

/// A US patent number as printed on a grant's front page: `4,041,467`, `10,123,456`.
fn us_number(t: &str) -> bool {
    let groups: Vec<&str> = t.split(',').collect();
    groups.len() == 3
        && (1..=2).contains(&groups[0].len())
        && groups[1..].iter().all(|g| g.len() == 3)
        && groups.iter().all(|g| g.chars().all(|c| c.is_ascii_digit()))
}

/// A token that stands where a code was printed but reads as no code: OCR's garbling of a
/// bracketed or circled code (`1211`, `@`, `®`, `(Z)`, `Z)`), short and with fewer than
/// three letters.
fn garbled(token: &str) -> bool {
    let letters = token.chars().filter(|c| c.is_alphabetic()).count();
    // A real word, however short (`by`, `of`), is no remnant of a code.
    if token.chars().all(char::is_alphabetic) {
        return false;
    }
    // Not a number of five digits or more: a value (`38957`), not a code.
    let number = token.len() > 4 && token.chars().all(|c| c.is_ascii_digit());
    token.chars().count() <= 6 && letters < 3 && !number
}

/// The fields of a front-page paragraph: for each, the byte offset in `text` where its
/// marker goes and its INID code. A printed code marks its field; a garbled one marks it
/// when a label follows it, the code taken from the label; a label opening the paragraph
/// marks its field too. A label after a printed code adds nothing, nor the same code right
/// after its label.
pub fn fields(text: &str) -> Vec<(usize, u32)> {
    let mut tokens: Vec<(usize, &str)> = Vec::new();
    let mut at = 0;
    for piece in text.split_inclusive(char::is_whitespace) {
        let word = piece.trim_end();
        // Not the text pass's stand-ins for markers already there (private-use characters).
        let marker = word.chars().all(|c| ('\u{E000}'..='\u{F8FF}').contains(&c));
        if !word.is_empty() && !marker {
            // A code run into CJK text (`(19)日本国特許庁(JP)`, a JP B2's born-digital front
            // page): the code a token of its own.
            let glued = word.len() > 4
                && word.is_char_boundary(4)
                && code_token(&word[..4]).is_some()
                && word[4..].chars().next().is_some_and(|c| !c.is_ascii());
            if glued {
                tokens.push((at, &word[..4]));
                tokens.push((at + 4, &word[4..]));
            } else {
                tokens.push((at, word));
            }
        }
        at += piece.len();
    }
    let mut out: Vec<(usize, u32)> = Vec::new();
    let mut coded_upto = 0usize; // tokens before this index belong to a coded field start
    for (i, &(off, word)) in tokens.iter().enumerate() {
        // Not part of a marker written out (`[[FIG. 15]]`).
        if word.contains("[[") || word.contains("]]") {
            continue;
        }
        // A code, unless it follows a lower-case word or `FIG.`: a reference numeral in
        // running text (`la lentille (14)`, `an evaluation standard (62)`, `See FIG. 14)`).
        let numeral = i.checked_sub(1).is_some_and(|k| {
            let prev = tokens[k].1;
            prev.chars().next().is_some_and(char::is_lowercase)
                || prev.trim_end_matches('.').eq_ignore_ascii_case("fig")
        });
        // A code with one bracket only (`14)`, `[51`) counts before a field label only: a
        // list item reads the same (`[0179] 14) Invoice account holder`).
        let whole = word.starts_with(['(', '[', '{'])
            && word
                .trim_end_matches([',', '.', ':'])
                .ends_with([')', ']', '}']);
        let labelled = tokens
            .get(i + 1)
            .is_some_and(|&(next, _)| label_code(&text[next..]).is_some());
        if let Some(code) = code_token(word).filter(|_| !numeral && (whole || labelled)) {
            // A code with one bracket only is OCR's guess at a circled code: the label after
            // it is surer (`66) References cited`, printed 56).
            let label = tokens
                .get(i + 1)
                .and_then(|&(next, _)| label_code(&text[next..]));
            let code = match label {
                Some(l) if !whole => l,
                _ => code,
            };
            out.push((off, code));
            coded_upto = i + 2;
            continue;
        }
        // A garbled code opening the paragraph before a US patent number (`(1] 4,041,467`:
        // `[11]` as OCR read it).
        if i == 0
            && code_token(word).is_none()
            && word.starts_with(['(', '['])
            && word.chars().count() <= 4
            && tokens.get(1).is_some_and(|&(_, n)| us_number(n))
        {
            out.push((off, 11));
            coded_upto = 2;
            continue;
        }
        let Some(code) = label_code(&text[off..]) else {
            continue;
        };
        if i < coded_upto {
            continue;
        }
        match i.checked_sub(1).map(|k| tokens[k]) {
            Some((prev_off, prev)) if garbled(prev) && code_token(prev).is_none() => {
                out.push((prev_off, code_after(prev, &text[off..], code)));
            }
            // A label printed with either of two codes needs the code beside it to tell
            // which (`United States Patent (9`; alone it may be `(12)`'s, split off by OCR).
            None if alternative(&text[off..]).is_some() => {
                let after = label_words(&text[off..]);
                if let Some(&(_, next)) = tokens.get(i + after)
                    && garbled(next)
                    && next.starts_with(['(', '[', '{'])
                {
                    out.push((off, code_after(next, &text[off..], code)));
                }
            }
            None => out.push((off, code)),
            Some(_) if long_label(&text[off..]) => out.push((off, code)),
            _ => {}
        }
        coded_upto = i + 1;
    }
    // A code met again right after its field's label (three words at most between): one
    // field, marked once (a French front page read `RÉPUBLIQUE FRANÇAISE (19) N° de
    // publication`, its label and code both 19). Further away it is another field of the same
    // code: an EP front page's `Inventor :` before each inventor, a bilingual WO pamphlet's
    // `(54) Title: …` and `(54) 发明名称: …`.
    let mut kept: Vec<(usize, u32)> = Vec::new();
    out.retain(|&(at, code)| {
        let again = kept
            .iter()
            .any(|&(a, c)| c == code && a < at && text[a..at].split_whitespace().count() <= 3);
        if !again {
            kept.push((at, code));
        }
        !again
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn printed_codes() {
        assert_eq!(code_token("(21)"), Some(21));
        assert_eq!(code_token("[22]"), Some(22));
        assert_eq!(code_token("{73]"), Some(73));
        assert_eq!(code_token("(11]"), Some(11));
        assert_eq!(code_token("(20)"), None);
        assert_eq!(code_token("21"), None);
        assert_eq!(code_token("(2006.01)"), None);
    }

    #[test]
    fn codes_run_into_cjk_text() {
        // JP 7 863 724 B2's born-digital front page.
        let t = "(12)特 許 公 報(B2) (11)特許番号特許第7863724号 (24)登録日 令和8年5月14日";
        let f: Vec<(usize, u32)> = fields(t);
        assert_eq!(f.iter().map(|f| f.1).collect::<Vec<_>>(), [12, 11, 24]);
        assert_eq!(&t[f[1].0..f[1].0 + 4], "(11)");
    }

    #[test]
    fn fields_by_code_and_by_label() {
        // US 3,551,724: `1211` for `[21]`; a printed code; a label after a code adds nothing.
        let t = "[72] Inventor William H. Nevins 1211 Appl. No. 646,602 [22] Filed June 16, 1967";
        let f: Vec<u32> = fields(t).iter().map(|f| f.1).collect();
        assert_eq!(f, [72, 21, 22]);
        let at = fields(t)[1].0;
        assert!(t[at..].starts_with("1211"));
        // DE 2,439,604: circled codes read as `@`, `®`, `(Z)`.
        let t = "@ Aktenzeichen: P 24 39 604.1 @ Anmeldetag: 17. 8.74 ® Anmelder: Wilson Miller (Z) Vertreter: Schorlemer";
        let f: Vec<u32> = fields(t).iter().map(|f| f.1).collect();
        assert_eq!(f, [21, 22, 71, 74]);
        // A label opening a paragraph.
        assert_eq!(fields("Date de dépôt : 12 mai 1979.")[0].1, 22);
        // A short word is no garbled code; a list item is no code.
        assert!(fields("terms arbitrarily chosen by an applicant may exist").is_empty());
        assert!(fields("[0179] 14) Invoice account holder for payment").is_empty());
        assert_eq!(fields("51) Int. Cl. G06F 3/01")[0].1, 51);
        // Reference numerals in running text, figure markers written out.
        assert!(fields("comprenant la lentille (14) et un dioptre").is_empty());
        assert!(fields("on the basis of an evaluation standard (62).").is_empty());
        assert!(fields("(See FIG. 14). When SEQF goes low").is_empty());
        assert!(fields("[[FIG. 15]]. Words: Time Pressure.").is_empty());
        assert_eq!(
            fields("on Jul. 22, 2021. (60) Provisional application")[0].1,
            60
        );
        // Not a label word in running text, nor a word that only starts like one.
        assert!(fields("The patent was filed in 1967 by the inventor.").is_empty());
        assert!(fields("Filedes 3").is_empty());
        // Owner's check of seven front pages (2026-12-12): labels of masthead and EP/FR fields,
        // an alternative code told by the digit kept, a half-bracketed code under its label.
        let codes = |t: &str| fields(t).iter().map(|f| f.1).collect::<Vec<_>>();
        assert_eq!(codes("a2y United States Patent"), [12]);
        assert_eq!(codes("United States Patent (9"), [19]);
        assert!(codes("United States Patent").is_empty());
        assert_eq!(codes("10) Patent No.: US 9,977,536 B2"), [10]);
        assert_eq!(codes("® 66) References cited: FR-A-2302636"), [56]);
        assert_eq!(codes("COURBEVOIE @ N° d’enregistrement national :"), [21]);
        assert_eq!(
            codes("167 Mountain Avenue Publication of the grant of the European patent: 28.05.80"),
            [45]
        );
        assert_eq!(codes("RÉPUBLIQUE FRANÇAISE"), [19]);
        assert_eq!(
            codes("RÉPUBLIQUE FRANÇAISE (19) N° de publication : 3 147 484"),
            [19]
        );
        assert_eq!(
            codes("(54) Title: KEY INTERACTION METHOD (54) 发明名称:按键交互的方法"),
            [54, 54]
        );
        assert_eq!(
            codes("(US) Inventor : Figueroa, Lorraine 434 Main Street (US) Inventor : Patterson"),
            [72, 72]
        );
        assert_eq!(codes("(1] 4,041,467"), [11]);
        assert!(codes("(1] 4.5 g").is_empty());
        assert_eq!(printed("(51)"), Some(51));
        assert_eq!(printed("51)"), None);
        // After a marker's stand-in: the field still starts the paragraph.
        assert_eq!(fields("\u{E000} Anmeldetag: 17. 8.74"), [(4, 22)]);
    }
}
