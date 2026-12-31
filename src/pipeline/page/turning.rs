//! Landscape drawing sheets, scanned sideways (ADR-0020): read turned, and turned for good when
//! that reading shows more.

use crate::pipeline::engines::{Engines, Osd};
use crate::pipeline::imaging::raster::PageKind;
use crate::pipeline::lang::Lang;
use crate::pipeline::ocr::{self, PageText, reread};
use crate::pipeline::repair::fixups;
use crate::pipeline::{DPI, Plan, kind, layout, patent};
use anyhow::Result;
use image::GrayImage;
use image::imageops::{rotate90, rotate270};

/// A page, turned if it was sideways: its image and text as they are from here on.
pub(super) struct Turned {
    pub image: GrayImage,
    pub text: PageText,
    /// Degrees clockwise it was turned: the output page gets that `/Rotate`.
    pub rotated: u32,
    /// The sheet label as read upright (`3/8` in the header), for a sheet then turned.
    pub label: Option<(u32, u32)>,
    /// The figure labels read upright, for a sheet then turned: a chart can stand sideways
    /// over its upright `FIG. 14` (EP 4 112 079 A1).
    pub figures: Vec<String>,
}

/// What a reading of a page shows, upright or turned: what `why_turn` weighs.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Look {
    /// Words a reader can use (`real_words`).
    words: usize,
    /// Figure labels (`FIG. 3`) of a drawing sheet.
    figures: usize,
    /// A line is a figure label and nothing else.
    figure_line: bool,
    /// The word `FIG.` stands level: wider than tall.
    level_label: bool,
    text_page: bool,
    drawing_sheet: bool,
    /// The sheet's label (`3/8`).
    sheet_label: Option<(u32, u32)>,
    /// The share of its characters in plausible words.
    plausibility: f32,
}

impl Look {
    fn at(text: &PageText) -> Look {
        let l = layout::analyze(text);
        Look {
            words: real_words(text),
            figures: l.drawing.as_ref().map_or(0, |d| d.figures.len()),
            figure_line: l.evidence.figure_line,
            level_label: text
                .words()
                .any(|w| patent::drawings::fig_word(&w.text) && w.x1 - w.x0 > w.y1 - w.y0),
            text_page: l.evidence.text_page,
            drawing_sheet: l.drawing.is_some(),
            sheet_label: l.drawing.as_ref().and_then(|d| d.label),
            plausibility: reread::plausibility(text),
        }
    }

    /// Read as a page of text, but mostly garbage: a sideways circuit diagram's labels read as
    /// many short lines (WO 79/00318: dozens of diagram sheets; layout-model trial, ADR-0128).
    fn garbage(&self) -> bool {
        self.text_page && self.plausibility < reread::GARBAGE
    }
}

/// How a page is tried turned.
#[derive(Debug, PartialEq)]
struct Trial {
    /// Degrees clockwise.
    turns: Vec<u32>,
    /// OSD is sure the page is sideways, and it reads as a drawing sheet or as garbage.
    sure: bool,
    /// OSD is twice as sure.
    very_sure: bool,
}

/// Below this orientation confidence, Tesseract's OSD can't tell (a landscape drawing
/// with an upright header read 0° at 0.88).
const OSD_SURE: f32 = 2.0;

/// Whether a page is read turned, and which ways: one without body text whose script detection
/// finds sideways text, or can't tell (little text); also a drawing sheet whose sideways text
/// OCR read as many garbage lines (a screenshot turned on the sheet passes for a text page)
/// when OSD is sure it is turned (US8676707 sheets 24, 27: 270° at confidence 4–5).
fn trial(osd: Option<Osd>, upright: &Look) -> Option<Trial> {
    let sideways = |o: &Osd| o.degrees == 90 || o.degrees == 270;
    let sure = osd
        .filter(|o| sideways(o) && o.degrees_confidence >= OSD_SURE)
        .filter(|_| upright.drawing_sheet || upright.garbage());
    let may_be = osd.is_none_or(|o| sideways(&o) || o.degrees_confidence < OSD_SURE)
        && (!upright.text_page || upright.garbage());
    if sure.is_none() && !may_be {
        return None;
    }
    Some(Trial {
        // OSD sure of the direction: only its turn (Tesseract's 270 is read upright turned 90°
        // clockwise). Text read upside down passes for words (`AHOW3W 3JNvHA`, FRAME
        // MEMORY), so the wrong turn can read as many as the right one (EP 1 725 046 B1
        // sheets 2 and 47: OSD 270 at 5.0 and 9.3, the 270° turn chosen; PLAN 20).
        turns: sure.map_or(vec![90, 270], |o| vec![(360 - o.degrees as u32) % 360]),
        sure: sure.is_some(),
        very_sure: sure.is_some_and(|o| o.degrees_confidence >= 2.0 * OSD_SURE),
    })
}

/// Why a page is turned.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Why {
    /// Half as many words again, and a figure label the upright reading lacks.
    Label,
    /// OSD is sure, and the turned page reads better and has a figure label.
    SureAndLabel,
    /// OSD is very sure, and the turned page has a new figure label or still is a sheet.
    VerySure,
    /// The upright page reads as garbage, the turned one plainly better.
    Clearer,
    /// A figure label read in one turn only, and none upright.
    OnlyLabel,
    /// The reference numerals read only turned.
    Numerals,
}

/// The turn, of those read (`looks`, with their sure numerals), whose figure label decides: the
/// only reading that has one, and no fewer sure numerals than the others (`Fig. 2` printed a
/// second time across the sheet: EP 1 430 624 B1). Its words need not be
/// more: turned the wrong way a sheet gives more of them, all garbage (US 2015/0090439 A1
/// sheet 3: 25 against 13 with `FIGURE 2C`), and upright its header has more than a drawing with
/// reference signs alone (US 9 041 087 B2 sheets 1 to 13).
fn by_label(upright: &Look, upright_numerals: usize, looks: &[(Look, usize)]) -> Option<usize> {
    if upright.figures > 0 || upright.figure_line {
        return None;
    }
    // Level, or Tesseract turned the page back to read it (US 11 477 434 B2 sheet 15).
    let mut labelled =
        (0..looks.len()).filter(|&i| looks[i].0.figures > 0 && looks[i].0.level_label);
    match (labelled.next(), labelled.next()) {
        // One or two numerals the other way are noise.
        (Some(i), None)
            if looks[i].1 >= upright_numerals && looks.iter().all(|l| l.1 <= looks[i].1.max(2)) =>
        {
            Some(i)
        }
        _ => None,
    }
}

/// Whether the page is turned, from its two readings; `drawings_document`: every page of the
/// document is a drawing sheet (a file wrapper's drawings), turned or not.
fn why_turn(t: &Trial, upright: &Look, turned: &Look, drawings_document: bool) -> Option<Why> {
    let (n, base) = (turned.words, upright.words);
    // A landscape figure's label turns with it: the turn must also find a figure label
    // the upright reading lacks (more "words" alone can be noise read sideways:
    // US6049854 sheet 8; and noise can pass for a sheet label `138/151`: KR B1).
    let new_label = turned.figures > upright.figures;
    if n < 3 {
        return None;
    }
    if 2 * n >= 3 * base.max(1) && new_label {
        return Some(Why::Label);
    }
    // When OSD is sure, a turn that reads more words with a figure label line (`FIG.
    // 24` over a sideways screenshot, which reads as a text page: no sheet, no labels),
    // or with a figure label the upright reading lacks (EP 1 058 924 B1 sheet 49: 20
    // words against 15, `FIG. 6` beside the drawing; PLAN 20).
    let better = n > base || turned.plausibility > upright.plausibility;
    if t.sure && (better && (turned.figure_line || new_label) || n >= base && new_label) {
        return Some(Why::SureAndLabel);
    }
    // OSD very sure (PLAN 34): a figure label the upright reading lacks, or a drawing
    // sheet read with as many words, is enough (EP 1 725 046 B1: Fig. 49, flowchart text
    // read sideways as 65 words against 52, OSD 6.1; Fig. 16, its label not read
    // turned, 27 words against 25, OSD 4.1). Still a drawing sheet turned: not one whose
    // header, upright, read it as a sheet (US 4 041 467 sheet 23, OSD 5.2: turned, its
    // sideways diagram read as more words of garbage and the page as text), unless every
    // page of the document is a sheet.
    let still_a_sheet = turned.drawing_sheet || drawings_document;
    if t.very_sure && (new_label || n >= base && upright.drawing_sheet && still_a_sheet) {
        return Some(Why::VerySure);
    }
    // A page read as garbage upright: a turn that reads plainly more plausible text (a
    // sideways circuit diagram, its label `FIG. 1` read `FIG. |.`: WO 79/00318).
    let clearer = upright.garbage()
        && turned.plausibility >= 0.6
        && turned.plausibility >= upright.plausibility + 0.15;
    (n > base && clearer).then_some(Why::Clearer)
}

/// A landscape drawing sheet of a patent read turned 90° each way (`trial`), and turned when a
/// turn shows more (`why_turn`). Overlay pages too (a drawing under the office's header, the
/// usual digital EP sheet): there only the reading turns, the page itself with `turn_sheets`
/// alone (PLAN 20; `assemble`). `own`: the PDF's own text on such a page.
#[allow(clippy::too_many_arguments)]
pub(super) fn turn(
    engines: &mut Engines,
    plan: &Plan,
    index: usize,
    osd: Option<Osd>,
    lang: Lang,
    image: GrayImage,
    text: PageText,
    own: Option<&PageText>,
) -> Result<Turned> {
    let debug = std::env::var_os("OKRA_DEBUG_TURN").is_some();
    let page = index + 1;
    let upright = Look::at(&text);
    if debug {
        eprintln!("turn p{page}: {osd:?}, upright {upright:?}");
    }
    let as_it_is = |image, text| Turned {
        image,
        text,
        rotated: 0,
        label: None,
        figures: Vec::new(),
    };
    let kind = plan.info.kinds[index];
    let turnable = matches!(kind, PageKind::Scan | PageKind::Overlay);
    let Some(trial) = (turnable && plan.kind.patent())
        .then(|| trial(osd, &upright))
        .flatten()
    else {
        return Ok(as_it_is(image, text));
    };
    // Its figure label and reference signs read as it is: upright, whatever OSD makes of so
    // little text (ADR-0219).
    let upright_numerals = sure_numerals(&text);
    if !trial.sure && upright.figures > 0 && upright_numerals >= 3 {
        return Ok(as_it_is(image, text));
    }
    // A page that stays as it is in the PDF is read turned for the figure label it lacks, in the
    // picture and in the PDF's own text (`도면1`): of 26 such readings in five publications, 23
    // were of sheets that had theirs, for half as much time again.
    if !trial.sure
        && !plan.options.turn_sheets
        && own.is_some_and(|own| {
            let drawing = layout::analyze(own).drawing;
            upright.figures > 0 || drawing.is_some_and(|d| !d.figures.is_empty())
        })
    {
        return Ok(as_it_is(image, text));
    }
    let mut best: Option<(u32, GrayImage, PageText, usize)> = None;
    // A halftone photograph (ADR-0176): its dots hide the figure label from both turns,
    // but sparse reading finds its reference numerals the right way up (WO 2016/001908
    // sheet 3/7: `310`–`340` at confidence 92–96 turned 90°, none upright or at 270°).
    let halftone = halftone(&image);
    let sparse_numerals = |engines: &mut Engines, img: &GrayImage| -> Result<(usize, PageText)> {
        let mut t = engines
            .recognize_sparse(lang, img, DPI)?
            .unwrap_or_default();
        fixups::ocr(&mut t);
        Ok((sure_numerals(&t), t))
    };
    // Any other sheet is read without its line art, its numerals alone (ADR-0219).
    let upright_numerals = if halftone {
        sparse_numerals(engines, &image)?.0
    } else {
        upright_numerals
    };
    let mut looks: Vec<(Look, usize)> = Vec::new();
    let mut labelled: Option<(u32, GrayImage, PageText, usize)> = None;
    let mut by_numerals: Option<(u32, GrayImage, PageText, usize)> = None;
    let mut other_numerals = 0;
    for &turn in &trial.turns {
        let img = if turn == 90 {
            rotate90(&image)
        } else {
            rotate270(&image)
        };
        let mut t = super::sheet::recognize_turned(engines, plan, lang, &img)?;
        fixups::ocr(&mut t);
        let n = real_words(&t);
        let (k, read) = if halftone {
            // The page read with its numerals (they make it a drawing sheet).
            let (k, sparse) = sparse_numerals(engines, &img)?;
            (k, ocr::merge_new_words(&t, &numerals_only(&sparse)))
        } else {
            (sure_numerals(&t), t.clone())
        };
        looks.push((Look::at(&read), k));
        if by_label(&upright, upright_numerals, &looks) == Some(looks.len() - 1) {
            labelled = Some((turn, img.clone(), read.clone(), k));
            // Reference signs beside it: no need to read the page the other way too.
            if k >= 3 {
                break;
            }
        }
        if by_numerals.as_ref().is_none_or(|b| k > b.3) {
            other_numerals = by_numerals.as_ref().map_or(0, |b| b.3);
            by_numerals = Some((turn, img.clone(), read, k));
        } else {
            other_numerals = other_numerals.max(k);
        }
        if debug {
            let read = t.plain().replace('\n', " | ");
            eprintln!("turn p{page}: {turn}° {:?}, text {read:.120}", Look::at(&t));
        }
        if best.as_ref().is_none_or(|b| n > b.3) {
            best = Some((turn, img, t, n));
        }
    }
    let drawings_document =
        kind::drawings_document(plan.path.file_name().and_then(|n| n.to_str()).unwrap_or(""));
    let why = best
        .as_ref()
        .and_then(|b| why_turn(&trial, &upright, &Look::at(&b.2), drawings_document));
    let labelled = labelled.filter(|_| by_label(&upright, upright_numerals, &looks).is_some());
    let (why, turned) = match (why, best, by_numerals) {
        _ if labelled.is_some() => (Why::OnlyLabel, labelled.expect("just seen")),
        (Some(why), Some(best), _) => (why, best),
        // A drawing sheet, or any page OSD is sure is sideways: Tesseract reads a page of text
        // on its side too, and an upright table of gene sequences showed more sure numbers so
        // (WO 2018/175733 p. 88: OSD 0° at 1.4; its sideways tables, p. 326: 270° at 14).
        (None, _, Some(b))
            if b.3 >= 3
                && b.3 >= 2 * upright_numerals.max(1)
                && b.3 >= 2 * other_numerals.max(1)
                && (halftone || trial.sure || layout::analyze(&b.2).drawing.is_some()) =>
        {
            (Why::Numerals, b)
        }
        _ => {
            if debug {
                eprintln!("turn p{page}: {trial:?}: not turned");
            }
            return Ok(as_it_is(image, text));
        }
    };
    // On a line of its own, not `… are illustrated in Figure 2.` under a sideways table.
    let figures = layout::analyze(&text)
        .drawing
        .filter(|_| upright.level_label && upright.figure_line)
        .map_or_else(Vec::new, |d| d.figures);
    let (rotated, image, text, _) = turned;
    if debug {
        eprintln!("turn p{page}: {trial:?}: turned {rotated}°, {why:?}");
    }
    Ok(Turned {
        image,
        text,
        rotated,
        label: upright.sheet_label,
        figures,
    })
}

/// A page that is mostly a halftone photograph: smoothed, at least a quarter of it mid-grey
/// (a line drawing's strokes blur into a few per cent; PLAN 33).
pub(super) fn halftone(image: &image::GrayImage) -> bool {
    let small = image::imageops::resize(
        image,
        (image.width() / 4).max(1),
        (image.height() / 4).max(1),
        image::imageops::FilterType::Triangle,
    );
    let mid = small
        .pixels()
        .filter(|p| (48..=208).contains(&p.0[0]))
        .count();
    4 * mid >= small.pixels().len()
}

/// The words of `text` read surely as reference numerals: two to four digits, perhaps in
/// brackets, at confidence 90 or more (a halftone's dots read as `7`, `2%` below that).
fn sure_numerals(text: &PageText) -> usize {
    text.words()
        .filter(|w| {
            let digits = w.text.trim_matches(['(', ')']);
            (2..=4).contains(&digits.len())
                && digits.chars().all(|c| c.is_ascii_digit())
                && w.style.conf.is_some_and(|c| c >= 90.0)
        })
        .count()
}

/// A page's reference numerals alone (`10`, `110a`), each a line of its own: two digits
/// or more, read with some confidence (a lone `3` or `4` is mostly a speck or a hatching),
/// on lines of numerals only (not a header's date, `Apr. 11, 2000 Sheet 1 of 11`).
pub(super) fn numerals_only(text: &PageText) -> PageText {
    // A numeral in brackets, `(310)`, as printed beside a photograph, is the numeral (also
    // with one bracket lost: `310)`).
    let bare = |t: &str| -> String {
        let t = t.strip_prefix('(').unwrap_or(t);
        t.strip_suffix(')').unwrap_or(t).to_string()
    };
    let words: Vec<ocr::Word> = text
        .lines()
        .filter(|l| {
            l.words
                .iter()
                .all(|w| patent::drawings::is_numeral(&bare(&w.text)))
        })
        .flat_map(|l| &l.words)
        .filter(|w| {
            let t = bare(&w.text);
            patent::drawings::is_numeral(&t)
                && t.chars().take_while(char::is_ascii_digit).count() >= 2
                && w.style.conf.is_some_and(|c| c >= 60.0)
        })
        .map(|w| ocr::Word {
            text: bare(&w.text),
            ..w.clone()
        })
        .collect();
    PageText {
        paragraphs: words
            .into_iter()
            .map(|w| ocr::Paragraph {
                lines: vec![ocr::Line { words: vec![w] }],
            })
            .collect(),
        ..text.clone()
    }
}

/// `text` in the frame of its page turned clockwise by `turn` (0, 90 or 270; the image turned
/// by `rotate90` or `rotate270`): each word's box moved, the reading order kept.
pub(in crate::pipeline) fn turned(mut text: PageText, turn: u32) -> PageText {
    let (w, h) = (text.width as f32, text.height as f32);
    if turn != 90 && turn != 270 {
        return text;
    }
    for word in text.words_mut() {
        let (x0, y0, x1, y1) = (word.x0, word.y0, word.x1, word.y1);
        (word.x0, word.y0, word.x1, word.y1) = if turn == 90 {
            (h - y1, x0, h - y0, x1)
        } else {
            (y0, w - x1, y1, w - x0)
        };
    }
    (text.width, text.height) = (text.height, text.width);
    text
}

/// Words a reader can use (at least three letters or digits, one a letter): what a page
/// read the right way up has more of than one read sideways.
fn real_words(t: &PageText) -> usize {
    t.words()
        .filter(|w| {
            let alnum = w.text.chars().filter(|c| c.is_alphanumeric()).count();
            alnum >= 3 && w.text.chars().any(char::is_alphabetic)
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_figure_label_in_one_turn_decides() {
        let upright = Look {
            sheet_label: Some((3, 21)),
            ..sheet(6, 0)
        };
        let (label, garbage) = (
            Look {
                level_label: true,
                ..sheet(1, 2)
            },
            sheet(25, 0),
        );
        assert_eq!(by_label(&upright, 0, &[(label, 1), (garbage, 0)]), Some(0));
        assert_eq!(by_label(&upright, 0, &[(garbage, 0), (label, 1)]), Some(1));
        // Labels both ways, one upright, more signs another way, `FIG.` on its side.
        assert_eq!(by_label(&upright, 0, &[(label, 1), (label, 1)]), None);
        assert_eq!(by_label(&sheet(6, 1), 0, &[(label, 1), (garbage, 0)]), None);
        assert_eq!(by_label(&upright, 2, &[(label, 1), (garbage, 0)]), None);
        assert_eq!(by_label(&upright, 0, &[(label, 0), (garbage, 5)]), None);
        assert_eq!(by_label(&upright, 0, &[(label, 0), (garbage, 2)]), Some(0));
        assert_eq!(
            by_label(&upright, 0, &[(sheet(1, 2), 3), (garbage, 0)]),
            None
        );
    }

    fn osd(degrees: i32, degrees_confidence: f32) -> Option<Osd> {
        Some(Osd {
            script: crate::pipeline::lang::Script::Latin,
            confidence: 5.0,
            degrees,
            degrees_confidence,
        })
    }

    /// A drawing sheet read with `words` words and `figures` figure labels.
    fn sheet(words: usize, figures: usize) -> Look {
        Look {
            words,
            figures,
            figure_line: figures > 0,
            drawing_sheet: true,
            plausibility: 0.7,
            ..Default::default()
        }
    }

    /// A page of text, `plausibility` of it words.
    fn text(words: usize, plausibility: f32) -> Look {
        Look {
            words,
            text_page: true,
            plausibility,
            ..Default::default()
        }
    }

    #[test]
    fn which_pages_are_tried_turned() {
        // A page of text is not, whatever OSD says of its direction.
        assert_eq!(trial(osd(90, 9.0), &text(300, 0.95)), None);
        // A sheet OSD finds upright is not; one it can't tell is tried both ways.
        assert_eq!(trial(osd(0, 5.0), &sheet(10, 1)), None);
        for unsure in [None, osd(0, 0.88), osd(270, 1.5)] {
            let t = trial(unsure, &sheet(10, 0)).unwrap();
            assert_eq!(
                (t.turns, t.sure, t.very_sure),
                (vec![90, 270], false, false)
            );
        }
        // OSD sure: its turn alone (EP 1 725 046 B1 sheet 2: 270 at 5.0).
        let t = trial(osd(270, 5.0), &sheet(10, 0)).unwrap();
        assert_eq!((t.turns, t.sure, t.very_sure), (vec![90], true, true));
        let t = trial(osd(90, 2.5), &sheet(10, 0)).unwrap();
        assert_eq!((t.turns, t.sure, t.very_sure), (vec![270], true, false));
        // A diagram read as a page of garbage (WO 79/00318).
        assert!(trial(osd(270, 3.0), &text(40, 0.3)).unwrap().sure);
    }

    #[test]
    fn why_a_sheet_is_turned() {
        let unsure = trial(None, &sheet(0, 0)).unwrap();
        let sure = trial(osd(270, 3.0), &sheet(0, 0)).unwrap();
        let very_sure = |c| trial(osd(270, c), &sheet(0, 0)).unwrap();
        let why = |t: &Trial, upright, turned| why_turn(t, &upright, &turned, false);

        // OSD can't tell: half as many words again and a new figure label; more words alone
        // can be noise read sideways (US6049854 sheet 8).
        assert_eq!(why(&unsure, sheet(20, 0), sheet(30, 1)), Some(Why::Label));
        assert_eq!(why(&unsure, sheet(20, 0), sheet(29, 1)), None);
        assert_eq!(why(&unsure, sheet(20, 0), sheet(60, 0)), None);
        assert_eq!(why(&unsure, sheet(0, 0), sheet(2, 1)), None);

        // EP 1 058 924 B1 sheet 49: 20 words against 15, `FIG. 6` beside the drawing.
        let (upright, turned) = (sheet(15, 0), sheet(20, 1));
        assert_eq!(why(&sure, upright, turned), Some(Why::SureAndLabel));
        assert_eq!(why(&unsure, upright, turned), None);
        // US8676707 sheets 24 and 27: a screenshot, turned a page of text under `FIG. 24`.
        let turned = Look {
            figure_line: true,
            ..text(80, 0.9)
        };
        assert_eq!(why(&sure, sheet(60, 0), turned), Some(Why::SureAndLabel));

        // EP 1 725 046 B1, OSD very sure: Fig. 49 with a new label, Fig. 16 without.
        assert_eq!(
            why(&very_sure(6.1), sheet(65, 0), sheet(52, 1)),
            Some(Why::VerySure)
        );
        let (upright, turned) = (sheet(25, 0), sheet(27, 0));
        assert_eq!(why(&very_sure(4.1), upright, turned), Some(Why::VerySure));
        assert_eq!(why(&sure, upright, turned), None);
        // US 4 041 467 sheet 23, OSD 5.2: turned, its diagram reads as a page of text; no
        // sheet any more, unless every page of the document is one.
        let turned = text(70, 0.6);
        assert_eq!(why(&very_sure(5.2), sheet(40, 1), turned), None);
        assert_eq!(
            why_turn(&very_sure(5.2), &sheet(40, 1), &turned, true),
            Some(Why::VerySure)
        );

        // WO 79/00318: garbage upright, plainly better turned, `FIG. 1` misread.
        let garbage = text(30, 0.3);
        assert_eq!(why(&unsure, garbage, text(45, 0.7)), Some(Why::Clearer));
        assert_eq!(why(&unsure, garbage, text(45, 0.4)), None);
        assert_eq!(why(&unsure, text(30, 0.55), text(45, 0.75)), None);
    }

    #[test]
    fn a_halftones_sure_numerals() {
        let word = |t: &str, conf: f32| ocr::Word {
            text: t.into(),
            x0: 0.0,
            y0: 0.0,
            x1: 1.0,
            y1: 1.0,
            style: ocr::Style {
                conf: Some(conf),
                ..Default::default()
            },
        };
        // WO 2016/001908 sheet 3/7 read sparse: its labels, and its dots read as numbers.
        let words = [
            word("7", 82.0),
            word("57", 50.0),
            word("310)", 92.0),
            word("320", 96.0),
            word("7%", 73.0),
            word("330", 96.0),
            word("340", 96.0),
            word("2016", 95.0),
            word("12345", 95.0),
            word("74", 56.0),
        ];
        let text = PageText {
            width: 100,
            height: 100,
            paragraphs: vec![ocr::Paragraph {
                lines: words
                    .into_iter()
                    .map(|w| ocr::Line { words: vec![w] })
                    .collect(),
            }],
            confidence: None,
        };
        // `2016` counts too: a year in the header is read upright and turned alike.
        assert_eq!(sure_numerals(&text), 5);
        // The labels kept as numerals, `310)` without the bracket OCR left of `(310)`.
        let kept: Vec<String> = numerals_only(&text)
            .words()
            .map(|w| w.text.clone())
            .collect();
        assert_eq!(kept, ["310", "320", "330", "340", "2016"]);
    }

    #[test]
    fn a_turned_sheets_own_text_follows_the_image() {
        let word = |x0, y0, x1, y1| ocr::Word {
            text: "EP".into(),
            x0,
            y0,
            x1,
            y1,
            style: Default::default(),
        };
        let text = PageText {
            width: 100,
            height: 200,
            paragraphs: vec![ocr::Paragraph {
                lines: vec![ocr::Line {
                    words: vec![word(10.0, 5.0, 30.0, 15.0)],
                }],
            }],
            confidence: None,
        };
        let w = |t: &PageText| {
            let w = &t.paragraphs[0].lines[0].words[0];
            (t.width, t.height, [w.x0, w.y0, w.x1, w.y1])
        };
        // Turned clockwise (`rotate90`): the top edge becomes the right edge.
        assert_eq!(
            w(&turned(text.clone(), 90)),
            (200, 100, [185.0, 10.0, 195.0, 30.0])
        );
        // Counter-clockwise (`rotate270`): the top edge becomes the left edge.
        assert_eq!(
            w(&turned(text.clone(), 270)),
            (200, 100, [5.0, 70.0, 15.0, 90.0])
        );
        assert_eq!(turned(text.clone(), 0), text);
    }
}
