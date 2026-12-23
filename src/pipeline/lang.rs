//! Language detection (ADR-0021). Every language heuristic lives here, as pure functions:
//! the pipeline gathers the inputs (file name, page-1 text, script of a body page, a text
//! sample) and gets back a decision with the evidence that led to it.
//!
//! Evidence, strongest first: the issuing office (decisive for national publications), the
//! script of a body page, statistical language (en/de/fr), Simplified vs Traditional Han
//! from the office. Default English. Each page is then checked against the document's
//! language by its own script (a Korean WO pamphlet ends with an English search report).

use std::fmt;

/// Languages with an OCR model (ADR-0004).
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    Eng,
    Deu,
    Fra,
    Jpn,
    Kor,
    ChiSim,
    ChiTra,
}

impl Lang {
    /// Model code (Tesseract's language codes; also keys the Paddle model table).
    pub fn code(self) -> &'static str {
        match self {
            Lang::Eng => "eng",
            Lang::Deu => "deu",
            Lang::Fra => "fra",
            Lang::Jpn => "jpn",
            Lang::Kor => "kor",
            Lang::ChiSim => "chi_sim",
            Lang::ChiTra => "chi_tra",
        }
    }

    pub fn from_code(code: &str) -> Option<Lang> {
        ALL.into_iter().find(|l| l.code() == code)
    }

    /// Latin-script languages are OCR'd by Tesseract, the others by PaddleOCR (ADR-0004).
    pub fn is_latin(self) -> bool {
        matches!(self, Lang::Eng | Lang::Deu | Lang::Fra)
    }

    fn script(self) -> Script {
        match self {
            Lang::Eng | Lang::Deu | Lang::Fra => Script::Latin,
            Lang::Jpn => Script::Japanese,
            Lang::Kor => Script::Hangul,
            Lang::ChiSim | Lang::ChiTra => Script::Han,
        }
    }
}

const ALL: [Lang; 7] = [
    Lang::Eng,
    Lang::Deu,
    Lang::Fra,
    Lang::Jpn,
    Lang::Kor,
    Lang::ChiSim,
    Lang::ChiTra,
];

impl fmt::Display for Lang {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// Writing system of a page, from Tesseract OSD or from text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Script {
    Latin,
    Hangul,
    Han,
    Japanese,
    Other,
}

impl Script {
    /// From Tesseract OSD's script name.
    pub fn from_osd(name: &str) -> Script {
        match name {
            "Latin" => Script::Latin,
            "Hangul" | "Korean" => Script::Hangul,
            "Han" | "HanS" | "HanT" => Script::Han,
            "Japanese" | "Katakana" | "Hiragana" => Script::Japanese,
            _ => Script::Other,
        }
    }
}

/// OSD script answers below this confidence are ignored. Tesseract's script confidence is
/// small for CJK (Korean body pages 0.2–0.7 at 150 dpi) and ~2 for Latin text; drawing
/// sheets score near 0.
pub const MIN_OSD_CONFIDENCE: f32 = 0.1;

/// A page switches to a CJK script only above this confidence: drawing sheets read
/// "Japanese" at 0.18–0.25 in US, DE and Korean WO documents (2026-11-26), and a wrong CJK
/// engine produces garbage. (Switching a CJK document's drawing sheet to English costs
/// little: reference numerals are Latin.)
pub const MIN_OSD_CONFIDENCE_TO_CJK: f32 = 0.5;

/// Offices whose publications are in one language (ADR-0021). EP and WO publish in
/// several languages, so they're not decisive.
const OFFICES: [(&str, Option<Lang>); 17] = [
    ("US", Some(Lang::Eng)),
    ("GB", Some(Lang::Eng)),
    ("AU", Some(Lang::Eng)),
    ("IN", Some(Lang::Eng)),
    ("SG", Some(Lang::Eng)),
    ("DE", Some(Lang::Deu)),
    ("AT", Some(Lang::Deu)),
    // Several languages each: the text decides.
    ("CH", None),
    ("CA", None),
    ("FR", Some(Lang::Fra)),
    ("JP", Some(Lang::Jpn)),
    ("KR", Some(Lang::Kor)),
    ("CN", Some(Lang::ChiSim)),
    ("TW", Some(Lang::ChiTra)),
    ("EP", None),
    ("WO", None),
    ("PCT", None),
];

fn office_lang(office: &str) -> Option<Option<Lang>> {
    OFFICES.iter().find(|(o, _)| *o == office).map(|(_, l)| *l)
}

/// The language of a national office's publications (`None` for EP, WO and unknown codes).
pub fn office_language(office: &str) -> Option<Lang> {
    office_lang(office).flatten()
}

/// Office from the file name: a known office's code before a publication number, anywhere in
/// the name (owner, 2026-12-14: names vary): `US_9977536_B2.pdf`, `EP3614251A1.pdf`, an EPO
/// citation `D-PCT_KR20201234567A_EP12345678.pdf`, `Cited KR 10-2020-1234567.pdf`. Of
/// several, the first whose office publishes in one language (the citing case `EP…` is
/// none), else the first. EPO file-wrapper names (`17830981-…`) have none.
pub fn office_from_filename(name: &str) -> Option<&'static str> {
    let found = offices_in_name(name);
    found
        .iter()
        .find(|(o, _)| office_language(o).is_some())
        .or(found.first())
        .map(|(o, _)| *o)
}

/// The office that makes a file a patent publication by its name: one publishing in a single
/// language anywhere in it, or any at its start. Not `EP…`/`WO…` further in: an EP application
/// number names a file wrapper's documents of every kind (`2026-08-26_CLMSABEX_EP25914918_5`,
/// a communication alike).
pub fn patent_office_from_filename(name: &str) -> Option<&'static str> {
    let found = offices_in_name(name);
    found
        .iter()
        .find(|(o, start)| *start || office_language(o).is_some())
        .map(|(o, _)| *o)
}

/// Every office code in a file name that stands before a publication number, in order, and
/// whether it starts the name. At
/// the start of the name: the code in either case, then a digit or a separator (`kr_101444091_b1`,
/// `JP_S6295029_A`), also with one capital letter before the number (`TWI938972B`,
/// `TWM670463U`). Elsewhere, after a separator: a number of five digits or more, which may
/// hold separators (`KR 10-2006-0039825`, `US 5,913,228`, `WO 2015/020283`); with a separator
/// between code and number, the code in capitals (not `in 12345678`, `at 25 °C`).
fn offices_in_name(name: &str) -> Vec<(&'static str, bool)> {
    let stem = match name.rfind('.') {
        Some(i)
            if name[i + 1..].len() <= 4
                && name[i + 1..].chars().all(|c| c.is_ascii_alphanumeric()) =>
        {
            &name[..i]
        }
        _ => name,
    };
    let b = stem.as_bytes();
    let sep = |c: u8| matches!(c, b' ' | b'_' | b'-');
    let mut found = Vec::new();
    for i in 0..b.len() {
        if i > 0 && b[i - 1].is_ascii_alphanumeric() {
            continue;
        }
        for (office, _) in OFFICES.iter() {
            let j = i + office.len();
            if j > b.len() || !b[i..j].eq_ignore_ascii_case(office.as_bytes()) {
                continue;
            }
            // A letter the office puts before its number (`TWI938972B`: TIPO's I for
            // inventions, M utility models, D designs) is part of the number.
            // At the name's start in either case, as the code (`twi938972b`).
            let letter = |c: &u8| c.is_ascii_uppercase() || (i == 0 && c.is_ascii_alphabetic());
            let j = if b.get(j).is_some_and(letter) && b.get(j + 1).is_some_and(u8::is_ascii_digit)
            {
                j + 1
            } else {
                j
            };
            let Some(&next) = b.get(j) else { continue };
            let ok = if i == 0 {
                next.is_ascii_digit() || sep(next)
            } else {
                let mut k = j;
                while k < b.len() && sep(b[k]) {
                    k += 1;
                }
                let spaced = k > j;
                let digits = b[k..]
                    .iter()
                    .take_while(|c| c.is_ascii_digit() || sep(**c) || b".,/".contains(c))
                    .filter(|c| c.is_ascii_digit())
                    .count();
                b.get(k).is_some_and(u8::is_ascii_digit)
                    && digits >= 5
                    && (!spaced || b[i..j] == *office.as_bytes())
            };
            if ok {
                found.push((*office, i == 0));
            }
        }
    }
    found
}

/// Office from page-1 text: the first publication number (`KR1020100052378`,
/// `WO 2015/020283`, `TW 1611548`, `FR 3 147 484`) of a known office.
pub fn office_from_text(text: &str) -> Option<&'static str> {
    let chars: Vec<char> = text.chars().collect();
    for i in 0..chars.len() {
        let boundary = i == 0 || !chars[i - 1].is_ascii_alphanumeric();
        if !boundary {
            continue;
        }
        // Not the offices whose codes are common words in capitals (`FILED IN 1998`,
        // `AT 25 °C`, `CA 94043`): their file names name them.
        for (office, _) in OFFICES
            .iter()
            .filter(|(o, _)| !["AU", "IN", "SG", "AT", "CH", "CA"].contains(o))
        {
            let n = office.len();
            if i + n >= chars.len() || chars[i..i + n].iter().copied().ne(office.chars()) {
                continue;
            }
            let mut j = i + n;
            if chars[j] == ' ' {
                j += 1;
            }
            if chars.get(j).is_some_and(char::is_ascii_digit)
                && chars.get(i + n).is_some_and(|c| !c.is_ascii_alphabetic())
            {
                return Some(office);
            }
        }
    }
    None
}

/// Script of a text (born-digital or OCR'd): the most frequent of Hangul, kana, Han and
/// Latin letters; kana with Han counts as Japanese.
pub fn script_of_text(text: &str) -> Option<Script> {
    let (mut hangul, mut kana, mut han, mut latin) = (0, 0, 0, 0);
    for c in text.chars() {
        match c as u32 {
            0xAC00..=0xD7AF | 0x1100..=0x11FF | 0x3130..=0x318F => hangul += 1,
            0x3040..=0x30FF => kana += 1,
            0x4E00..=0x9FFF | 0x3400..=0x4DBF => han += 1,
            _ if c.is_ascii_alphabetic() => latin += 1,
            _ => {}
        }
    }
    // Japanese text mixes kana and kanji; a few kana per hundred Han characters suffice.
    let japanese = if kana * 10 >= han && kana > 0 {
        kana + han
    } else {
        0
    };
    let best = [
        (hangul, Script::Hangul),
        (japanese, Script::Japanese),
        (han, Script::Han),
        (latin / 3, Script::Latin), // Latin letters per word ≈ CJK characters per word × 3
    ]
    .into_iter()
    .max_by_key(|(n, _)| *n)?;
    (best.0 >= 20).then_some(best.1)
}

/// Statistical language of a Latin text sample (en/de/fr), via whatlang.
pub fn latin_language(sample: &str) -> Option<Lang> {
    let info = whatlang::detect(sample)?;
    match info.lang() {
        whatlang::Lang::Eng => Some(Lang::Eng),
        whatlang::Lang::Deu => Some(Lang::Deu),
        whatlang::Lang::Fra => Some(Lang::Fra),
        _ => None,
    }
}

/// Fewest words a paragraph needs before its own language is trusted.
pub const FOREIGN_MIN_WORDS: usize = 12;
/// whatlang confidence a paragraph's language needs to differ from its page's.
const FOREIGN_MIN_CONFIDENCE: f64 = 0.8;

/// The language of a paragraph that is written in another of the Latin languages than its
/// page (owner, 2026-12-03: a European B1 in English ends with its claims in German and
/// French, on the same pages; read with the English model they lose their umlauts and
/// accents: `ldngs`, `enthélt`). Only for enough words and a confident detection; `None`
/// when the paragraph is in the page's language or can't tell.
pub fn foreign_language(page: Lang, paragraph: &str) -> Option<Lang> {
    if !page.is_latin() || paragraph.split_whitespace().count() < FOREIGN_MIN_WORDS {
        return None;
    }
    let info = whatlang::detect(paragraph)?;
    if !info.is_reliable() || info.confidence() < FOREIGN_MIN_CONFIDENCE {
        return None;
    }
    let lang = match info.lang() {
        whatlang::Lang::Eng => Lang::Eng,
        whatlang::Lang::Deu => Lang::Deu,
        whatlang::Lang::Fra => Lang::Fra,
        _ => return None,
    };
    (lang != page).then_some(lang)
}

/// Inputs gathered by the pipeline.
#[derive(Debug, Default, Clone)]
pub struct Input<'a> {
    pub filename: &'a str,
    /// Latin text of page 1 (OCR'd with the English model, or extracted).
    pub page1: Option<&'a str>,
    /// Script of a body page (not page 1: bilingual front pages mislead OSD).
    pub body_script: Option<Script>,
    /// Text of a body page, for the statistical language of Latin documents.
    pub sample: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Decision {
    pub lang: Lang,
    /// What led to it, strongest evidence first, for the log.
    pub evidence: Vec<String>,
}

/// The document's language (ADR-0021). A national office in the file name decides. An
/// office found in page-1 text is only a hint, because file-wrapper documents cite other
/// offices on page 1 (an English search report citing `JP2017/025880`): it only chooses
/// Traditional over Simplified Han (TW).
/// Common characters written differently in traditional and simplified Chinese.
const TRAD_SIMP: &[(char, char)] = &[
    ('這', '这'),
    ('個', '个'),
    ('們', '们'),
    ('說', '说'),
    ('時', '时'),
    ('發', '发'),
    ('會', '会'),
    ('對', '对'),
    ('現', '现'),
    ('為', '为'),
    ('與', '与'),
    ('實', '实'),
    ('經', '经'),
    ('動', '动'),
    ('種', '种'),
    ('將', '将'),
    ('進', '进'),
    ('過', '过'),
    ('還', '还'),
    ('從', '从'),
    ('關', '关'),
    ('應', '应'),
    ('開', '开'),
    ('長', '长'),
    ('機', '机'),
    ('電', '电'),
    ('處', '处'),
    ('數', '数'),
    ('據', '据'),
    ('號', '号'),
    ('圖', '图'),
    ('層', '层'),
    ('該', '该'),
    ('裝', '装'),
    ('體', '体'),
    ('單', '单'),
    ('區', '区'),
    ('線', '线'),
];

/// Whether a Chinese text is written in traditional characters (`Some(true)`), simplified
/// (`Some(false)`), or can't tell: at least 3 telling characters, and twice as many of
/// one kind as of the other.
pub fn traditional(text: &str) -> Option<bool> {
    let (mut t, mut s) = (0usize, 0usize);
    for c in text.chars() {
        for &(tr, si) in TRAD_SIMP {
            if c == tr {
                t += 1;
            } else if c == si {
                s += 1;
            }
        }
    }
    if t >= 3 && t >= 2 * s {
        Some(true)
    } else if s >= 3 && s >= 2 * t {
        Some(false)
    } else {
        None
    }
}

pub fn decide(input: &Input) -> Decision {
    let mut ev = Vec::new();
    let file_office = office_from_filename(input.filename);
    if let Some(o) = file_office {
        ev.push(format!("office {o} (file name)"));
        if let Some(lang) = office_language(o) {
            ev.push(format!("{o} publishes in {lang}"));
            return Decision { lang, evidence: ev };
        }
    }
    let hint = input.page1.and_then(office_from_text);
    if let Some(o) = hint.filter(|_| file_office.is_none()) {
        ev.push(format!("office {o} on page 1 (hint)"));
    }
    let script = input.body_script;
    if let Some(s) = script {
        ev.push(format!("body page script {s:?}"));
    }
    let lang = match script {
        Some(Script::Hangul) => Some(Lang::Kor),
        Some(Script::Japanese) => Some(Lang::Jpn),
        Some(Script::Han) => {
            // The characters decide where they can (HK, TW and CN text without an office
            // in the file name); else the office hint.
            let trad = input.sample.and_then(traditional);
            if let Some(t) = trad {
                ev.push(format!(
                    "{} characters",
                    if t { "traditional" } else { "simplified" }
                ));
            }
            match trad {
                Some(true) => Some(Lang::ChiTra),
                Some(false) => Some(Lang::ChiSim),
                None if hint == Some("TW") => Some(Lang::ChiTra),
                None => Some(Lang::ChiSim),
            }
        }
        Some(Script::Latin) | Some(Script::Other) | None => {
            let stat = input.sample.and_then(latin_language);
            if let Some(l) = stat {
                ev.push(format!("statistical language {l}"));
            }
            stat
        }
    };
    let lang = lang.unwrap_or_else(|| {
        ev.push("default eng".into());
        Lang::Eng
    });
    Decision { lang, evidence: ev }
}

/// Whether a CJK document's page that OSD moved to another language (`page_language`)
/// takes it, judged by the page read in the document's language: yes when that reading is
/// in the other script, no when it is in the document's own. Drawing sheets with Korean
/// labels beside Latin step numbers read `Latin` or `Han` to OSD (KR 10-2006-0039825,
/// owner 2026-12-14); a search report in English reads Latin with any model. A reading too
/// short to tell, or a script the document's model can't write (kana and Hangul are each
/// only in their own model), leaves OSD's answer standing — unless the model could have
/// written it.
pub fn page_switch_confirmed(doc: Lang, page: Lang, doc_reading: &str) -> bool {
    if doc.is_latin() || page == doc {
        return true;
    }
    let target = page.script();
    let writes = match target {
        Script::Latin | Script::Han | Script::Other => true,
        Script::Hangul | Script::Japanese => doc.script() == target,
    };
    match script_of_text(doc_reading) {
        Some(s) if s == target => true,
        Some(s) if s == doc.script() => false,
        _ => !writes,
    }
}

/// A page's language: the document's, unless the page's own script (OSD, confident) is a
/// different one; then that script's language (Latin pages: English, e.g. a search report).
/// Page 1 always takes the document's language: front pages are bilingual (English
/// bibliographic data, abstract in the publication language).
pub fn page_language(doc: Lang, page: usize, page_script: Option<(Script, f32)>) -> Lang {
    let Some((script, confidence)) = page_script.filter(|_| page > 1) else {
        return doc;
    };
    let needed = if script != Script::Latin {
        MIN_OSD_CONFIDENCE_TO_CJK
    } else {
        MIN_OSD_CONFIDENCE
    };
    if confidence < needed || script == Script::Other || script == doc.script() {
        return doc;
    }
    match script {
        Script::Latin => Lang::Eng,
        Script::Hangul => Lang::Kor,
        Script::Japanese => Lang::Jpn,
        Script::Han if doc == Lang::ChiTra => Lang::ChiTra,
        Script::Han => Lang::ChiSim,
        Script::Other => doc,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paragraphs_in_another_latin_language() {
        // German and French claims of an English B1, as the English model read them.
        let de = "2. Bauelement nach Anspruch 1, gekennzeichnet durch Mittel zum Erzeugen einer Sperrzone, die sich unter der Elektrode erstreckt";
        let fr = "2. Dispositif selon la revendication 1, caractérisé en ce qu'il comprend un autre élément de grille disposé entre les deux électrodes";
        let en = "2. A device as claimed in claim 1 including means for producing a barrier region extending beneath the electrode of the pair";
        assert_eq!(foreign_language(Lang::Eng, de), Some(Lang::Deu));
        assert_eq!(foreign_language(Lang::Eng, fr), Some(Lang::Fra));
        assert_eq!(foreign_language(Lang::Eng, en), None);
        assert_eq!(foreign_language(Lang::Deu, en), Some(Lang::Eng));
        assert_eq!(
            foreign_language(Lang::Eng, "Bauelement nach Anspruch 1"),
            None
        );
        assert_eq!(foreign_language(Lang::Jpn, de), None);
    }

    #[test]
    fn traditional_or_simplified_by_characters() {
        assert_eq!(traditional("這個裝置的電路層與資料處理單元"), Some(true));
        assert_eq!(traditional("这个装置的电路层与数据处理单元"), Some(false));
        assert_eq!(traditional("方法和系统"), None);
    }

    #[test]
    fn offices_from_file_names() {
        assert_eq!(office_from_filename("US_9977536_B2.pdf"), Some("US"));
        assert_eq!(office_from_filename("EP3614251A1.pdf"), Some("EP"));
        assert_eq!(office_from_filename("kr_101444091_b1.pdf"), Some("KR"));
        // TIPO's letter before the number (I inventions, M utility models).
        assert_eq!(office_from_filename("TWI938972B.pdf"), Some("TW"));
        assert_eq!(office_from_filename("TWM670463U.pdf"), Some("TW"));
        assert_eq!(office_from_filename("twi938972b.pdf"), Some("TW"));
        assert_eq!(office_from_filename("Cited TWI938972B.pdf"), Some("TW"));
        assert_eq!(
            office_from_filename("17830981-2019-01-18-DESC-Description.pdf"),
            None
        );
        assert_eq!(office_from_filename("DESCRIPTION.pdf"), None);
    }

    #[test]
    fn page_switches_checked_by_the_documents_reading() {
        let hangul = "사용자 단말 제어부 호 연결 착신 인증정보 입력요청 현재 상태 조회 요청 음성으로 안내 S41 S42 case1";
        let english = "INTERNATIONAL SEARCH REPORT International application No. PCT/KR2014/007321 \
             A. CLASSIFICATION OF SUBJECT MATTER Documentation searched other than minimum";
        // A Korean drawing sheet OSD called Latin or Han stays Korean.
        assert!(!page_switch_confirmed(Lang::Kor, Lang::Eng, hangul));
        assert!(!page_switch_confirmed(Lang::Kor, Lang::ChiSim, hangul));
        // An English search report switches.
        assert!(page_switch_confirmed(Lang::Kor, Lang::Eng, english));
        assert!(page_switch_confirmed(Lang::Jpn, Lang::Eng, english));
        // Too little text: Korean can write Latin and Han, so it keeps the page …
        assert!(!page_switch_confirmed(Lang::Kor, Lang::Eng, "S41"));
        assert!(!page_switch_confirmed(Lang::Kor, Lang::ChiSim, ""));
        // … but can't write kana, so OSD's Japanese stands.
        assert!(page_switch_confirmed(Lang::Kor, Lang::Jpn, ""));
        // Latin documents are not checked.
        assert!(page_switch_confirmed(Lang::Eng, Lang::Jpn, ""));
    }

    #[test]
    fn cited_documents_take_their_own_office() {
        // Named after the citation and the citing EP case (EPO naming, owner 2026-12-14).
        assert_eq!(
            office_from_filename("D-PCT_KR20201234567A_EP12345678.pdf"),
            Some("KR")
        );
        assert_eq!(
            office_from_filename("D-PCT_KR950012345A_EP12345678.pdf"),
            Some("KR")
        );
        assert_eq!(
            office_from_filename("D1_JP2010123456A_EP12345678.pdf"),
            Some("JP")
        );
        assert_eq!(office_from_filename("D2-US_5913228_A.pdf"), Some("US"));
        // Any naming: the code before a number, the first national office first.
        assert_eq!(
            office_from_filename("Cited KR 10-2020-1234567.pdf"),
            Some("KR")
        );
        assert_eq!(
            office_from_filename("EP12345678_kr20201234567a.pdf"),
            Some("KR")
        );
        assert_eq!(
            office_from_filename("prior art US 5,913,228.pdf"),
            Some("US")
        );
        assert_eq!(
            office_from_filename("D-PCT_WO2015020283A1_EP1.pdf"),
            Some("WO")
        );
        // Words that are office codes, before short or spaced numbers in small letters: none.
        assert_eq!(
            office_from_filename("Report filed in 2019 at 25 C.pdf"),
            None
        );
        assert_eq!(office_from_filename("notes in 12345678.pdf"), None);
        assert_eq!(office_from_filename("Brevet de 1975.pdf"), None);
        // An EP number further in names no patent: any document of the wrapper.
        assert_eq!(
            office_from_filename("2026-08-26_CLMSABEX_EP25914918_5.pdf"),
            Some("EP")
        );
        assert_eq!(
            patent_office_from_filename("2026-08-26_CLMSABEX_EP25914918_5.pdf"),
            None
        );
        assert_eq!(
            patent_office_from_filename("D-PCT_KR950010581A_EP1.pdf"),
            Some("KR")
        );
        assert_eq!(patent_office_from_filename("EP3614251A1.pdf"), Some("EP"));
        // A Korean citation is read as Korean whatever its body pages' OSD says.
        let d = decide(&Input {
            filename: "D-PCT_KR950012345A_EP12345678.pdf",
            body_script: Some(Script::Latin),
            ..Default::default()
        });
        assert_eq!(d.lang, Lang::Kor);
        // Office-like letters without a publication number: none.
        assert_eq!(office_from_filename("DE_102019009242_B3.pdf"), Some("DE"));
        assert_eq!(office_from_filename("Drawings-EP1.pdf"), None);
        assert_eq!(office_from_filename("D-Description.pdf"), None);
    }

    #[test]
    fn offices_from_front_pages() {
        // Strings from the English OCR of real front pages (2026-11-26).
        assert_eq!(
            office_from_text("(56) KR1020100052378 A\nKR1020100081575"),
            Some("KR")
        );
        assert_eq!(
            office_from_text("(19) AAA] A alata 7)\n(10) WO 2015/020283 A1"),
            Some("WO")
        );
        assert_eq!(
            office_from_text("TW 1611548 B\nUS 2015/0069480"),
            Some("TW")
        );
        assert_eq!(office_from_text("FR 3 147 484 - A1"), Some("FR"));
        assert_eq!(office_from_text("WORD 12 and EPOCH 3"), None);
        assert_eq!(office_from_text("FILED IN 1998 US 4,003,850"), Some("US"));
        assert_eq!(office_from_filename("AT_521334_B1.pdf"), Some("AT"));
        assert_eq!(office_language("AT"), Some(Lang::Deu));
        assert_eq!(office_language("CH"), None);
    }

    #[test]
    fn national_office_decides() {
        let d = decide(&Input {
            filename: "KR_101444091_B1.pdf",
            body_script: Some(Script::Latin),
            ..Default::default()
        });
        assert_eq!(d.lang, Lang::Kor);
        assert_eq!(d.evidence[0], "office KR (file name)");
    }

    #[test]
    fn wo_and_ep_go_by_script_and_statistics() {
        let wo = decide(&Input {
            filename: "17830981-2018-01-25-A1PAMPHLETXX.pdf",
            page1: Some("(10) WO 2018/016464 A1 JP2017/025880"),
            body_script: Some(Script::Japanese),
            ..Default::default()
        });
        assert_eq!(wo.lang, Lang::Jpn);
        let ep = decide(&Input {
            filename: "EP3614251B1.pdf",
            body_script: Some(Script::Latin),
            sample: Some(
                "Die vorliegende Erfindung betrifft ein mobiles Endgerät und ein Verfahren \
                 zu dessen Steuerung, bei dem die Anzeigeeinheit deaktiviert ist.",
            ),
            ..Default::default()
        });
        assert_eq!(ep.lang, Lang::Deu);
        let unknown = decide(&Input::default());
        assert_eq!(unknown.lang, Lang::Eng);
        // File wrapper: an English search report citing a JP document on page 1.
        let isr = decide(&Input {
            filename: "17830981-2018-01-25-ISRTRAN.pdf",
            page1: Some("(56) JP 2016-123456 A"),
            body_script: Some(Script::Latin),
            sample: Some(
                "The present invention relates to an image display system and a method \
                 for evaluating the eye gaze of the user directed at an image.",
            ),
        });
        assert_eq!(isr.lang, Lang::Eng);
        let tw = decide(&Input {
            filename: "scan.pdf",
            page1: Some("TW 1611548 B"),
            body_script: Some(Script::Han),
            ..Default::default()
        });
        assert_eq!(tw.lang, Lang::ChiTra);
    }

    #[test]
    fn scripts_of_texts() {
        assert_eq!(
            script_of_text(&"등록특허 이동 단말기 ".repeat(5)),
            Some(Script::Hangul)
        );
        assert_eq!(
            script_of_text(&"本発明は、トンネル工事の技術分野に関し".repeat(3)),
            Some(Script::Japanese)
        );
        assert_eq!(
            script_of_text(&"本发明涉及移动终端和响应于施加".repeat(3)),
            Some(Script::Han)
        );
        assert_eq!(
            script_of_text(&"The present disclosure relates ".repeat(4)),
            Some(Script::Latin)
        );
        assert_eq!(script_of_text("12 34"), None);
    }

    #[test]
    fn pages_follow_their_script() {
        // Korean WO pamphlet, English search report page.
        assert_eq!(
            page_language(Lang::Kor, 4, Some((Script::Latin, 5.0))),
            Lang::Eng
        );
        assert_eq!(
            page_language(Lang::Kor, 4, Some((Script::Hangul, 5.0))),
            Lang::Kor
        );
        assert_eq!(
            page_language(Lang::Deu, 4, Some((Script::Latin, 5.0))),
            Lang::Deu
        );
        // Unsure OSD (a drawing sheet): keep the document's language.
        assert_eq!(
            page_language(Lang::Kor, 4, Some((Script::Latin, 0.02))),
            Lang::Kor
        );
        assert_eq!(
            page_language(Lang::ChiTra, 4, Some((Script::Han, 4.0))),
            Lang::ChiTra
        );
    }
}
