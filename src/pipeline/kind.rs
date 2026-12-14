//! What kind of document a PDF is, decided once per document (docs/NPL.md §7 step 8): a
//! patent publication, non-patent literature (EPO "XP" documents: papers, standards …), or
//! unknown. Heuristics that only make sense for one kind run only there: claims and drawing
//! sheets for patents; headings, footnotes, stamps and syntax code for NPL. Unknown runs
//! everything. Pure: the file name and page 1's text in, the kind and its evidence out.

use crate::pipeline::lang;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Patent,
    /// Non-patent literature.
    Npl,
    /// An office or party document of a file wrapper: a communication, opinion, search
    /// report, reply, form or receipt (owner, 2026-12-06: the patent rules broke them).
    Office,
    Unknown,
}

impl Kind {
    /// Patent heuristics (claims, drawing sheets, flowcharts) apply.
    pub fn patent(self) -> bool {
        matches!(self, Kind::Patent | Kind::Unknown)
    }

    /// NPL heuristics (headings, footnotes, stamps, syntax code) apply.
    pub fn npl(self) -> bool {
        self != Kind::Patent
    }
}

impl std::fmt::Display for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Kind::Patent => "patent",
            Kind::Npl => "non-patent literature",
            Kind::Office => "office or party document",
            Kind::Unknown => "unknown",
        })
    }
}

/// A file name in the one form every name rule reads (owner): lower case, without its
/// extension, any run of spaces, hyphens and underscores one space, so that
/// `WOISA-Written-opinion---Form-237_2.pdf` and `woisa written opinion form 237 2.pdf` are
/// decided alike.
pub fn canonical_name(name: &str) -> String {
    let stem = match name.rfind('.') {
        Some(i)
            if name[i + 1..].len() <= 4
                && name[i + 1..].chars().all(|c| c.is_ascii_alphanumeric()) =>
        {
            &name[..i]
        }
        _ => name,
    };
    stem.to_lowercase()
        .split([' ', '-', '_'])
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether a file is a file wrapper's drawings document (`17830981-2019-01-18-DRAW-Drawings.pdf`):
/// every page a drawing sheet.
pub fn drawings_document(filename: &str) -> bool {
    let name = canonical_name(filename);
    let digits = name.bytes().take_while(u8::is_ascii_digit).count();
    digits == 8 && name.split(' ').nth(4) == Some("draw")
}

/// The EPO's XP number as a file name (`xp 81787270`, `xp002464573`, canonical).
fn xp_name(name: &str) -> bool {
    let n = name.trim_start_matches(|c: char| !c.is_ascii_alphanumeric());
    n.strip_prefix("xp")
        .is_some_and(|rest| rest.trim_start().starts_with(|c: char| c.is_ascii_digit()))
}

/// An ISBN as a file name, as publishers name a book's chapters (`978-3-662-01110-2_17`,
/// canonical `978 3 662 01110 2 17`): 978 or 979, then digits making 13 in all.
fn isbn_name(name: &str) -> bool {
    let mut parts = name.split(' ');
    if !matches!(parts.next(), Some("978" | "979")) {
        return false;
    }
    let mut digits = 3;
    for p in parts {
        if !p.chars().all(|c| c.is_ascii_digit()) || digits >= 13 {
            break;
        }
        digits += p.len();
    }
    digits == 13
}

/// Whether a document is a marked-up version of claims or a description, struck and
/// underlined (PLAN phase 16, ADR-0139): its file name says so (the Register's `HWA` types,
/// `…-CLMS-HWA-Amended claims with annotations`; `annotations`, `marked-up`, `redline`,
/// `tracked changes`) or page 1 does (`Amended claims with annotations`, `CLAIMS (Marked-up
/// Copy)`, their German and French forms). Elsewhere an underline is emphasis or a heading.
pub fn marked_up(filename: &str, page1: Option<&str>) -> bool {
    let name = canonical_name(filename);
    let words: Vec<&str> = name.split(' ').collect();
    // `annotated` or `annotations` alone is a reader's notes (`US_12441865_B2_scanned_annotated`:
    // the lines of its drawings erased); with the amended text named, the Register's copy.
    let amended = [
        "amended",
        "amendment",
        "amendments",
        "claims",
        "description",
    ]
    .iter()
    .any(|w| words.contains(w));
    let named = words.contains(&"hwa")
        || (amended && (words.contains(&"annotations") || words.contains(&"annotated")))
        || words.contains(&"redline")
        || words.contains(&"redlined")
        || name.contains("marked up")
        || name.contains("tracked changes");
    let said = page1.is_some_and(|t| {
        let t = t.to_lowercase();
        [
            "with annotations",
            "marked-up copy",
            "marked up copy",
            "(marked-up",
            "mit anmerkungen",
            "avec annotations",
            "with amendments marked",
        ]
        .iter()
        .any(|m| t.contains(m))
    });
    named || said
}

/// File-wrapper document types (the EPO Register's codes, in the file name) that hold patent
/// text; any other type is an office or party document. Prefixes: `CLMS` covers
/// `CLMSTRAN`, `CLMSABEX`, `CLMS-HWA`; `DESC` covers `DESCABEX`.
const PATENT_TEXT: &[&str] = &[
    "CLMS",
    "DESC",
    "DRAW",
    "ABST",
    "A1PAMPHLET",
    "A2PAMPHLET",
    "A3PAMPHLET",
    "PAMPHLET",
    "PRIODOC",
    "PRIOTRAN",
    "SPEC",
    "EDREX",
    "DREX",
    "ODOCP",
    "IGRAANNEX",
    "IPERAMD",
    "IPEA409ANNEX",
];

/// Words in a file name that name an office document (`WOISA`, WIPO's written opinion).
const OFFICE_WORDS: &[&str] = &[
    "woisa", "wosa", "isr", "iprp", "iper", "isa237", "ipea409", "esop", "esr",
];
/// Phrases in a file name that name one, its words separated by anything (`Written-opinion`).
const OFFICE_PHRASES: &[&str] = &["written opinion", "search report"];

/// INID codes of a patent front page: `(11)`, `(21)`, `(54)` …
const INID: &[&str] = &[
    "(10)", "(11)", "(12)", "(19)", "(21)", "(22)", "(30)", "(43)", "(51)", "(54)", "(57)", "(71)",
    "(72)", "(74)",
];

/// Words of non-patent literature on page 1 (lowercase).
const NPL_WORDS: &[&str] = &[
    "abstract",
    "keywords",
    "index terms",
    "references",
    "doi",
    "iso/iec",
    "3gpp",
    "downloaded by epo",
    "proceedings",
    "journal",
    "conference",
    "university",
    "universität",
    "université",
    "laboratory",
    "laboratories",
    "department",
    "institute",
    "this paper",
    "this article",
    "der artikel",
    "zusammenfassung",
    "résumé",
    "memorandum",
    "tutorial",
];

/// The document's kind and why: the file name decides when it is an XP number or names a
/// patent office (`EP…`, `WO…`); otherwise page 1's text: three or more INID codes make a
/// patent, three or more NPL words (and fewer than two INID codes) non-patent literature.
pub fn decide(filename: &str, page1: Option<&str>) -> (Kind, String) {
    let name = canonical_name(filename);
    let filename = name.as_str();
    if xp_name(filename) {
        return (Kind::Npl, "file name is an XP number".into());
    }
    // An EPO file-wrapper document: `17830981-2019-01-18-CLMS-Claims.pdf`. Its document
    // type decides: patent text (claims, description, drawings, publications, texts for
    // grant, priority and cited patent documents) or an office or party document, where
    // the patent rules made claims of a communication's numbered points (owner).
    let digits = filename.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 8 && filename[8..].starts_with(' ') {
        let code = filename
            .split(' ')
            .nth(4)
            .unwrap_or("")
            .to_ascii_uppercase();
        return if PATENT_TEXT.iter().any(|t| code.starts_with(t)) {
            (
                Kind::Patent,
                format!("file-wrapper document of type {code}: patent text"),
            )
        } else {
            (
                Kind::Office,
                format!("file-wrapper document of type {code}"),
            )
        };
    }
    // Not a file-wrapper document (whose type decides above, whatever its description says:
    // `…-CLMSABEX-Amended claims filed after receipt of (European) search report`): a name
    // that says the document is an office one, though it starts with a patent number
    // (`WO2014161234_WOISA.pdf`, as WIPO's Patentscope names a written opinion; owner).
    let words: Vec<&str> = filename
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let spaced = words.join(" ");
    if let Some(w) = OFFICE_WORDS
        .iter()
        .find(|w| words.contains(w))
        .or_else(|| OFFICE_PHRASES.iter().find(|p| spaced.contains(*p)))
    {
        return (Kind::Office, format!("file name says `{w}`"));
    }
    if let Some(office) = lang::patent_office_from_filename(filename) {
        return (Kind::Patent, format!("file name names office {office}"));
    }
    if isbn_name(filename) {
        return (Kind::Npl, "file name is an ISBN".into());
    }
    let Some(text) = page1 else {
        return (Kind::Unknown, "no page-1 text".into());
    };
    // `(21)`, or `[21]` as old US front pages print them.
    let inid = INID
        .iter()
        .filter(|c| text.contains(*c) || text.contains(&c.replace('(', "[").replace(')', "]")))
        .count();
    let lower = text.to_lowercase();
    let npl = NPL_WORDS.iter().filter(|w| lower.contains(*w)).count();
    // Decisive on their own: the EPO's stamp, a DOI, an ISSN or ISBN.
    let stamp = text
        .lines()
        .any(crate::pipeline::content::sections::epo_stamp);
    let strong = ["downloaded by epo", "doi.org", "doi:", "issn", "isbn"]
        .iter()
        .find(|w| lower.contains(*w));
    if inid >= 3 {
        (Kind::Patent, format!("{inid} INID codes on page 1"))
    } else if let Some(form) = crate::pipeline::patent::forms::form_number(text.split_whitespace())
    {
        // An office form number on page 1 (`Form PCT/ISA/237`): a form or communication,
        // whatever the file is called (`WOISA-Written-opinion---Form-237_2.pdf`, owner).
        (Kind::Office, format!("{form} on page 1"))
    } else if inid < 2 && (stamp || strong.is_some()) {
        let why = if stamp {
            "the EPO's XP stamp"
        } else {
            strong.unwrap()
        };
        (Kind::Npl, format!("{why} on page 1"))
    } else if npl >= 3 && inid < 2 {
        (Kind::Npl, format!("{npl} non-patent words on page 1"))
    } else {
        (
            Kind::Unknown,
            format!("{inid} INID codes, {npl} non-patent words on page 1"),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_decide() {
        assert_eq!(decide("XP_81787270.pdf", None).0, Kind::Npl);
        assert_eq!(decide("XP-002464573.pdf", None).0, Kind::Npl);
        assert_eq!(decide("EP3614251A1.pdf", None).0, Kind::Patent);
        assert_eq!(decide("scan.pdf", None).0, Kind::Unknown);
        assert!(marked_up(
            "17830981-2019-01-18-CLMS-HWA-Amended claims with annotations.pdf",
            None
        ));
        assert!(marked_up(
            "claims.pdf",
            Some("CLAIMS (Marked-up Copy)\n1. A method")
        ));
        assert!(!marked_up(
            "17830981-2019-01-18-CLMS-Claims.pdf",
            Some("1. A method")
        ));
        // A reader's notes, not an amendment.
        assert!(!marked_up("US_12441865_B2_scanned_annotated.pdf", None));
        assert!(marked_up("amended description annotated.pdf", None));
        assert_eq!(decide("978-3-662-01110-2_17.pdf", None).0, Kind::Npl);
        assert_eq!(decide("978-3-662.pdf", None).0, Kind::Unknown);
        // Literature words on an old US front page with bracketed INID codes: a patent.
        let us = "[19] United States Patent [11] 4,003,850 [21] Appl. No. [22] Filed [54] ABSTRACT \
                  University laboratory department";
        assert_ne!(decide("scan.pdf", Some(us)).0, Kind::Npl);
        let memo = "A Tutorial Introduction to the UNIX Text Editor Bell Laboratories ABSTRACT \
                    This memorandum is a tutorial guide";
        assert_eq!(decide("edtut.pdf", Some(memo)).0, Kind::Npl);
        assert_eq!(
            decide("17830981-2019-01-18-CLMS-Claims.pdf", None).0,
            Kind::Patent
        );
        assert_eq!(
            decide(
                "13817261-2020-06-25-EDREXFINAL-Text intended for grant.pdf",
                None
            )
            .0,
            Kind::Patent
        );
        assert_eq!(decide("WO2014161234_WOISA.pdf", None).0, Kind::Office);
        assert_eq!(
            decide("WO2014161234 - Written Opinion.pdf", None).0,
            Kind::Office
        );
        assert_eq!(decide("WO2014161234A1.pdf", None).0, Kind::Patent);
        assert_eq!(decide("ESOP-Written-opinion_2.pdf", None).0, Kind::Office);
        assert!(drawings_document("25927573-2026-10-05-DRAW-Drawings.pdf"));
        assert!(!drawings_document(
            "25759279-2025-09-22-ISA-DRAW26-Substitute sheet.pdf"
        ));
        assert!(!drawings_document(
            "25927573-2026-10-05-DESC-Description.pdf"
        ));
        assert_eq!(decide("EP3614251_ESOP.pdf", None).0, Kind::Office);
        // Spaces, hyphens and underscores are one separator, case doesn't matter (owner).
        for (a, b) in [
            (
                "17830981-2019-01-18-CLMS-Claims.pdf",
                "17830981_2019_01_18_clms claims.PDF",
            ),
            (
                "17830981-2019-01-18-1224-Invitation.pdf",
                "17830981 2019 01 18 1224 invitation.pdf",
            ),
            ("XP-002464573.pdf", "xp_002464573.PDF"),
            ("WO2014161234_WOISA.pdf", "wo2014161234 - woisa.pdf"),
            (
                "Written-opinion---Form-237_2.pdf",
                "WRITTEN_OPINION form 237 2.pdf",
            ),
            ("EP0000655B1.pdf", "ep0000655b1.PDF"),
        ] {
            assert_eq!(decide(a, None), decide(b, None), "{a} / {b}");
        }
        assert_eq!(
            decide("WOISA-Written-opinion---Form-237_2.pdf", None).0,
            Kind::Office
        );
        assert_eq!(
            decide("Written-opinion---Form-237_2.pdf", None).0,
            Kind::Office
        );
        assert_eq!(
            decide(
                "scan_2.pdf",
                Some("Box No. V Reasoned statement\nForm PCT/ISA/237 (Box No. V) (January 2022)")
            )
            .0,
            Kind::Office
        );
        assert_eq!(
            decide("13817261-2017-01-02-CLMSABEX-Amended claims filed after receipt of (European) search report.pdf", None).0,
            Kind::Patent
        );
        // Office and party documents of a file wrapper (owner).
        for name in [
            "01959574-2004-05-11-2906-Annex to the communication.pdf",
            "13817261-2016-05-31-1703-European search opinion.pdf",
            "03700487-2014-06-10-RECEIPT-OLF-(Electronic) Receipt.pdf",
            "19193791-2021-04-14-EXRE3-Reply to communication.pdf",
            "01959574-2003-01-01-ODOCNPL-Cited document.pdf",
        ] {
            assert_eq!(decide(name, None).0, Kind::Office, "{name}");
        }
    }

    #[test]
    fn page_one_decides() {
        let patent = "(19) Europäisches Patentamt (11) EP 3 614 251 A1 (12) EUROPEAN PATENT \
                      APPLICATION (21) Application number (54) MOBILE TERMINAL (57) A mobile";
        assert_eq!(decide("a.pdf", Some(patent)).0, Kind::Patent);
        let paper = "Efficient Typing on Ultrasmall Touch Screens. Abstract Typing on a \
                     smartwatch … Index Terms Consumer electronics. University of Seoul";
        assert_eq!(decide("a.pdf", Some(paper)).0, Kind::Npl);
        assert_eq!(
            decide("a.pdf", Some("Some letter of 2024")).0,
            Kind::Unknown
        );
        let standard = "server date 20180829; downloaded by EPO on 20180829\n3GPP TS 26.118";
        assert_eq!(decide("a.pdf", Some(standard)).0, Kind::Npl);
        assert_eq!(
            decide("a.pdf", Some("XP-002464573\nHIM: A Framework")).0,
            Kind::Npl
        );
    }
}
