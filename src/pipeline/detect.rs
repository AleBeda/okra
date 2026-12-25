//! The document's language, first stage: the inputs of the decision (`lang::decide`) gathered
//! from the file name, page 1 and a page in the middle (ADR-0021).

use super::DPI;
use super::engines::Engines;
use super::imaging::raster::PageKind;
use super::imaging::render::{self, Render};
use super::lang::{self, Decision, Lang};
use anyhow::Result;
use std::path::Path;

/// Page 4 (or the last page) is the body page used for the script: page 1 misleads OSD on
/// bilingual front pages (ADR-0021).
const BODY_PAGE: usize = 3;

/// Gathers the inputs of the language decision (ADR-0021) and decides. Only as much as
/// needed: the file name may already name a national office. Also returns page 1's text if
/// it was read (for the document's kind).
pub fn detect_language(
    render: &Render,
    path: &Path,
    info: &render::Info,
    engines: &mut Engines,
) -> Result<(Decision, Option<String>)> {
    let filename = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let mut inp = lang::Input {
        filename,
        ..Default::default()
    };
    let decisive = |office: Option<&str>| office.and_then(lang::office_language).is_some();
    if decisive(lang::office_from_filename(filename)) {
        return Ok((lang::decide(&inp), None));
    }
    let page1 = if info.kinds[0] == PageKind::Digital {
        render.text(path, 0)?
    } else {
        engines
            .recognize(Lang::Eng, &render.image(path, 0)?, DPI)?
            .plain()
    };
    inp.page1 = Some(&page1);
    let body = BODY_PAGE.min(info.pages() - 1);
    let sample;
    if info.kinds[body] == PageKind::Digital {
        sample = render.text(path, body)?;
        inp.body_script = lang::script_of_text(&sample);
    } else {
        // The middle band of a page in the middle of the document (owner): description,
        // without header, footer and their Latin text.
        let band = |image: &image::GrayImage| {
            let (w, h) = image.dimensions();
            image::imageops::crop_imm(image, 0, h / 4, w, h / 2).to_image()
        };
        let n = info.pages();
        let mid = if n >= 4 && info.kinds[n / 2] != PageKind::Digital {
            n / 2
        } else {
            body
        };
        let image = band(&render.image(path, mid)?);
        inp.body_script = engines
            .script(&image, DPI)
            .filter(|(_, c)| *c >= lang::MIN_OSD_CONFIDENCE)
            .map(|(s, _)| s);
        // Unsure on that page: the script most of up to five scanned pages around the
        // middle agree on, each reading however unsure (KR scans: Hangul at 0.03–0.38).
        if inp.body_script.is_none() {
            let mut votes: Vec<lang::Script> = Vec::new();
            let around = (0..n).map(|k| (n / 2 + k) % n).filter(|&i| i > 0);
            for i in around
                .filter(|&i| info.kinds[i] != PageKind::Digital)
                .take(5)
            {
                if let Some((s, _)) = engines.script(&band(&render.image(path, i)?), DPI) {
                    votes.push(s);
                }
            }
            inp.body_script = votes
                .iter()
                .copied()
                .find(|s| 3 * votes.iter().filter(|v| *v == s).count() >= 2 * votes.len().max(3));
        }
        sample = match inp.body_script {
            Some(lang::Script::Latin) => engines.recognize(Lang::Eng, &image, DPI)?.plain(),
            // Traditional or simplified: the full Chinese model reads both.
            Some(lang::Script::Han) => engines.recognize(Lang::ChiTra, &image, DPI)?.plain(),
            Some(lang::Script::Hangul | lang::Script::Japanese) => String::new(),
            // Unsure of the script (OSD's `Other`, or no answer): read as Latin, and the
            // statistics decide or don't (CH 709 536 B1, French, had defaulted to English).
            _ => engines.recognize(Lang::Eng, &image, DPI)?.plain(),
        };
    }
    inp.sample = Some(&sample);
    Ok((lang::decide(&inp), Some(page1)))
}
