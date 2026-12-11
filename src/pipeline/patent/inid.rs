//! INID codes on patent front pages (PLAN 18, owner): the numbered labels of the
//! bibliographic fields (WIPO standard ST.9: `(21)` application number, `(22)` filing date,
//! `(72)` inventor …), so that a reader or an AI tool can take each field by a reliable key.
//! OCR garbles the printed codes (`1211` for `[21]`, `@`, `®`, `©` for the circled codes of
//! German and French front pages); where it does, the field's label names the code
//! (`Appl. No.` 21, `Anmeldetag` 22, `Date de dépôt` 22). Pure functions.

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

/// Field labels and the INID code they name (lower case, as printed after the code), in
/// English, German and French; the longest first where one starts another.
const LABELS: &[(&str, u32)] = &[
    ("patent number", 11),
    ("n° de publication", 11),
    ("numéro de publication", 11),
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
    ("titulaire", 73),
    ("vertreter", 74),
    ("mandataire", 74),
    ("attorney", 74),
];

/// The code a field label at the start of `s` names, if one does (a whole word: `Filed`, not
/// `Filedes`).
fn label_code(s: &str) -> Option<u32> {
    let lower = s.to_lowercase();
    LABELS.iter().find_map(|&(label, code)| {
        let rest = lower.strip_prefix(label)?;
        (!rest.starts_with(char::is_alphanumeric)).then_some(code)
    })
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
/// marks its field too. A label after a printed code adds nothing.
pub fn fields(text: &str) -> Vec<(usize, u32)> {
    let mut tokens: Vec<(usize, &str)> = Vec::new();
    let mut at = 0;
    for piece in text.split_inclusive(char::is_whitespace) {
        let word = piece.trim_end();
        // Not the text pass's stand-ins for markers already there (private-use characters).
        let marker = word.chars().all(|c| ('\u{E000}'..='\u{F8FF}').contains(&c));
        if !word.is_empty() && !marker {
            tokens.push((at, word));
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
            out.push((off, code));
            coded_upto = i + 2;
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
                out.push((prev_off, code));
            }
            None => out.push((off, code)),
            _ => {}
        }
        coded_upto = i + 1;
    }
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
        // After a marker's stand-in: the field still starts the paragraph.
        assert_eq!(fields("\u{E000} Anmeldetag: 17. 8.74"), [(4, 22)]);
    }
}
