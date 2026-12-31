//! A scanned page read: its language, its first reading by Tesseract, the doubtful parts read
//! again by PaddleOCR (`--preset accurate`), and in marked-up documents the lines through and
//! under the words.

use super::sheet;
use crate::pipeline::content::redline;
use crate::pipeline::engines::{Engines, Osd};
use crate::pipeline::imaging::raster::PageKind;
use crate::pipeline::lang::{self, Lang};
use crate::pipeline::layout;
use crate::pipeline::ocr::{self, PageText, reread};
use crate::pipeline::repair::fixups;
use crate::pipeline::{DPI, Plan, Preset};
use anyhow::Result;
use image::GrayImage;

/// A page as read, and what the later steps and the log want to know about the reading.
pub(super) struct Reading {
    pub text: PageText,
    pub lang: Lang,
    pub osd: Option<Osd>,
    pub low_confidence: bool,
    /// Read again whole by PaddleOCR: whether its reading was kept.
    pub reread: Option<bool>,
}

pub(super) fn read(
    engines: &mut Engines,
    plan: &Plan,
    index: usize,
    image: &GrayImage,
) -> Result<Reading> {
    let osd = engines.osd(image, DPI);
    // A CJK document's page whose own text sits over scanned figures keeps the document's
    // language: the figures' Latin step numbers and `Yes`/`No` made OSD read them as English
    // (JP7674683B2 pages 61, 64).
    let cjk_overlay = plan.info.kinds[index] == PageKind::Overlay && !plan.language.lang.is_latin();
    let lang = if plan.forced || cjk_overlay {
        plan.language.lang
    } else {
        lang::page_language(
            plan.language.lang,
            index + 1,
            osd.map(|o| (o.script, o.confidence)),
        )
    };
    let (mut text, lang, rules) = first_reading(engines, plan, image, lang)?;

    // Not a page with an office form number: PaddleOCR garbles a form's table (a WO
    // pamphlet's search report annex, `PCT/ISA/210`: owner's review).
    let form = super::page_form(&text).is_some();
    let low_confidence = lang.is_latin() && reread::needed(&text) && !form;
    let mut again = None;
    if plan.options.preset == Preset::Accurate {
        if low_confidence {
            again = read_again(engines, image, lang, &mut text);
        }
        // A drawing sheet's doubtful labels get a look of their own (`sheet::skipped_signs`).
        let sheet = plan.kind.patent() && layout::analyze(&text).drawing.is_some();
        if lang.is_latin() && again != Some(true) && !form && !sheet {
            read_weak_lines(engines, image, &mut text);
        }
    }
    fixups::ocr(&mut text);
    // A patent's front page: lines read across its column gutter split (PLAN 29).
    if index == 0 && plan.kind.patent() {
        layout::order::split_gutter(&mut text);
    }
    if let Some(rules) = &rules {
        mark_words(plan, lang, rules, &mut text);
    }
    Ok(Reading {
        text,
        lang,
        osd,
        low_confidence,
        reread: again,
    })
}

/// Tesseract's reading, in the language it turned out to be, and the lines through and under
/// words: found in documents that have them (`Plan::reads_marks`) and erased in the copy OCR
/// reads (PLAN phase 16); the PDF shows the scan as it is.
fn first_reading(
    engines: &mut Engines,
    plan: &Plan,
    image: &GrayImage,
    lang: Lang,
) -> Result<(PageText, Lang, Option<Vec<redline::Rule>>)> {
    // A marked-up document's light grey insertions, darkened for OCR (PLAN 55); the PDF shows
    // the scan as it is.
    let dark = plan.marked_up.then(|| redline::darkened(image)).flatten();
    let mut marked = plan
        .reads_marks()
        .then(|| redline::rules(dark.as_ref().unwrap_or(image)))
        .filter(|r| !r.is_empty());
    // An office or party document: the page read with every line erased first (struck
    // words are unreadable under their line); only lines that end with the words they mark
    // are kept (a form's field lines and a table's rules run on). When some are not, the page
    // is read again with only those erased, or as it is: a form reads as before.
    let mut first = None;
    if !plan.marked_up
        && let Some(rules) = &marked
    {
        let t = engines.recognize(lang, &redline::erased(image, rules), DPI)?;
        let words: Vec<&ocr::Word> = t.words().collect();
        let kept = redline::fitted(rules, &words);
        if kept.len() == rules.len() {
            first = Some(t);
        } else {
            marked = (!kept.is_empty()).then_some(kept);
        }
    }
    let erased = marked
        .as_ref()
        .map(|rules| redline::erased(dark.as_ref().unwrap_or(image), rules));
    let read_image = erased.as_ref().or(dark.as_ref()).unwrap_or(image);
    // A CJK document's page OSD moved to another language is read in the document's first,
    // and keeps it unless that reading is in the other script (`lang::page_switch_confirmed`).
    let doc_lang = plan.language.lang;
    if lang != doc_lang && !doc_lang.is_latin() {
        let own = engines.recognize(doc_lang, read_image, DPI)?;
        if !lang::page_switch_confirmed(doc_lang, lang, &own.plain()) {
            return Ok((own, doc_lang, marked));
        }
    }
    let text = match first {
        Some(t) => t,
        None => sheet::recognize(engines, plan, lang, read_image)?,
    };
    Ok((text, lang, marked))
}

/// A Latin-script scan Tesseract read with low confidence (dust, noise, low resolution) read
/// again by PaddleOCR; the more plausible reading is kept (`ocr::reread`), and whether it is
/// PaddleOCR's is returned. Its failure keeps Tesseract's reading.
/// Text pages only: a drawing sheet's scattered labels always read with low confidence
/// (US 4 041 467: 117 drawing sheets among its 122 low-confidence pages).
fn read_again(
    engines: &mut Engines,
    image: &GrayImage,
    lang: Lang,
    text: &mut PageText,
) -> Option<bool> {
    let second = engines.recognize_paddle(lang, image, DPI).ok()?;
    let keep = reread::prefer_second(text, &second);
    if keep {
        *text = second;
    }
    Some(keep)
}

/// Lines Tesseract read with low confidence on a page that otherwise reads well (a scratch
/// or blotch over a few lines): each read again on its own by PaddleOCR's line recogniser,
/// kept where clearly more plausible (`reread::better_line`).
/// `OKRA_NO_LINE_REREAD`: off, for measuring it (scripts/degrade.sh, local damage).
fn read_weak_lines(engines: &mut Engines, image: &GrayImage, text: &mut PageText) {
    if std::env::var_os("OKRA_NO_LINE_REREAD").is_some() {
        return;
    }
    let weak = reread::weak_lines(text);
    if weak.is_empty() {
        return;
    }
    let (w, h) = image.dimensions();
    let crops: Vec<GrayImage> = weak
        .iter()
        .map(|&(pi, li)| {
            let words = &text.paragraphs[pi].lines[li].words;
            let [x0, y0, x1, y1] = ocr::bounds(words).unwrap_or_default();
            let m = 0.15 * (y1 - y0);
            let (cx0, cy0) = ((x0 - m).max(0.0) as u32, (y0 - m).max(0.0) as u32);
            let cx1 = ((x1 + m) as u32).min(w.saturating_sub(1)).max(cx0 + 1);
            let cy1 = ((y1 + m) as u32).min(h.saturating_sub(1)).max(cy0 + 1);
            image::imageops::crop_imm(image, cx0, cy0, cx1 - cx0, cy1 - cy0).to_image()
        })
        .collect();
    let Ok(reads) = engines.read_lines(&crops, true) else {
        return;
    };
    for (&(pi, li), read) in weak.iter().zip(&reads) {
        let line = &mut text.paragraphs[pi].lines[li];
        if let Some(better) = reread::better_line(line, read) {
            *line = better;
        }
    }
}

/// Each word struck through, underlined or plain (PLAN phase 16).
fn mark_words(plan: &Plan, lang: Lang, rules: &[redline::Rule], text: &mut PageText) {
    if plan.marked_up {
        for l in text.lines_mut() {
            let words = std::mem::take(&mut l.words);
            l.words = words.into_iter().flat_map(redline::spaced).collect();
        }
    }
    let marks = redline::marks(rules, &text.words().collect::<Vec<_>>());
    for (w, m) in text.words_mut().zip(marks) {
        w.style.mark = m;
    }
    // The bars of struck `e`s went with the strike (PLAN 55).
    if lang == Lang::Eng {
        let struck = |w: &ocr::Word| w.style.mark == redline::Mark::Struck;
        let seen = text
            .words()
            .filter(|w| !struck(w))
            .map(|w| {
                w.text
                    .trim_matches(|c: char| !c.is_alphabetic())
                    .to_lowercase()
            })
            .collect();
        for w in text.words_mut().filter(|w| struck(w)) {
            if let Some(t) = redline::barred(&w.text, &seen) {
                w.text = t;
            }
        }
    }
}
