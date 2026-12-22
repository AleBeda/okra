//! Tesseract engine (tesseract-rs, statically linked; ADR-0004, ADR-0023).

use super::{Line, OcrEngine, PageText, Paragraph, Word};
use anyhow::{Context, Result};
use image::GrayImage;
use std::ffi::c_char;
use std::path::Path;
use std::sync::Once;
use tesseract_rs::{TessPageSegMode, TesseractAPI};

unsafe extern "C" {
    /// Leptonica (linked statically through tesseract-rs): where its messages go.
    fn leptSetStderrHandler(handler: Option<extern "C" fn(*const c_char)>);
}

extern "C" fn discard(_message: *const c_char) {}

/// Drops Leptonica's messages. A Leptonica built in its debug configuration (as the
/// Windows CI build was, ADR-0040) prints "Number of remaining pixels = 0" for every
/// connected-component pass, flooding the terminal.
fn silence_leptonica() {
    static ONCE: Once = Once::new();
    // SAFETY: sets a function pointer in Leptonica; `discard` ignores its argument.
    ONCE.call_once(|| unsafe { leptSetStderrHandler(Some(discard)) });
}

pub struct Tesseract {
    api: TesseractAPI,
}

impl Tesseract {
    /// `tessdata` holds `<lang>.traineddata`; `lang` is e.g. "eng" or "deu".
    pub fn new(tessdata: &Path, lang: &str) -> Result<Self> {
        silence_leptonica();
        let api = TesseractAPI::new();
        api.init(tessdata, lang)
            .with_context(|| format!("Tesseract init ({lang}) with {}", tessdata.display()))?;
        // Tesseract's diagnostics ("Invalid resolution", "Detected N diacritics") would
        // clutter the output; send them to the null device.
        let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
        api.set_variable("debug_file", null)?;
        // No adaptive learning (ADR-0064): the legacy classifier, which Tesseract still uses
        // for diacritics, would learn from the pages this engine read before; which pages
        // those are depends on the worker schedule, so the same file gave different text
        // from run to run (`thé` / `the`).
        // Timed on the owner's Windows PC with learning on and off (0.6.2): no difference.
        api.set_variable("classify_enable_learning", "0")?;
        // The library defaults to a single text block, which merges columns; the CLI and
        // the benchmark use automatic page segmentation.
        api.set_page_seg_mode(TessPageSegMode::PSM_AUTO)?;
        Ok(Self { api })
    }
}

impl Tesseract {
    /// Orientation and script detection (needs `osd.traineddata`; create with lang "osd"):
    /// (script name, script confidence). Errors when the page has too little text.
    pub fn script(&mut self, image: &GrayImage, dpi: u32) -> Result<(String, f32)> {
        let (_, _, script, confidence) = self.osd(image, dpi)?;
        Ok((script, confidence))
    }

    /// Orientation and script: (orientation degrees, its confidence, script, its
    /// confidence).
    pub fn osd(&mut self, image: &GrayImage, dpi: u32) -> Result<(i32, f32, String, f32)> {
        let (w, h) = (image.width() as i32, image.height() as i32);
        self.api.set_image(image.as_raw(), w, h, 1, w)?;
        self.api.set_source_resolution(dpi as i32)?;
        Ok(self.api.detect_os()?)
    }

    /// Tesseract's raw TSV for `image` (cached by the layout eval harness).
    pub fn tsv(&mut self, image: &GrayImage, dpi: u32) -> Result<String> {
        let (w, h) = (image.width() as i32, image.height() as i32);
        self.api.set_image(image.as_raw(), w, h, 1, w)?;
        self.api.set_source_resolution(dpi as i32)?;
        self.api.recognize()?;
        Ok(self.api.get_tsv_text(0)?)
    }
}

impl Tesseract {
    /// The page read in sparse-text mode (isolated words anywhere, no layout): finds the
    /// short lines automatic segmentation drops above a large drawing (`5/24`, `FIG. 5`).
    pub fn recognize_sparse(&mut self, image: &GrayImage, dpi: u32) -> Result<PageText> {
        self.recognize_as(image, dpi, TessPageSegMode::PSM_SPARSE_TEXT)
    }

    /// The image read as one block of text: a margin strip of numbers (`2.` `3.` …), in
    /// which sparse mode finds nothing (ADR-0071).
    pub fn recognize_block(&mut self, image: &GrayImage, dpi: u32) -> Result<PageText> {
        self.recognize_as(image, dpi, TessPageSegMode::PSM_SINGLE_BLOCK)
    }

    /// One glyph read as a digit (single-character mode, digits only), with Tesseract's
    /// confidence (0–100): a subscript cut out of a formula word, which OCR of the whole
    /// word turns into a letter or a mark (`C₁-C₃` read as `Ci-Cs`). Two digits read
    /// together come out right but with confidences of 0–46, useless for checking.
    /// `None` if Tesseract finds no digit.
    pub fn digit(&mut self, image: &GrayImage, dpi: u32) -> Result<Option<(char, f32)>> {
        self.api
            .set_page_seg_mode(TessPageSegMode::PSM_SINGLE_CHAR)?;
        self.api
            .set_variable("tessedit_char_whitelist", "0123456789")?;
        let tsv = self.tsv(image, dpi);
        self.api.set_variable("tessedit_char_whitelist", "")?;
        self.api.set_page_seg_mode(TessPageSegMode::PSM_AUTO)?;
        Ok(tsv?.lines().find_map(|row| {
            let f: Vec<&str> = row.split('\t').collect();
            let mut text = f.get(11)?.trim().chars();
            let (d, None) = (text.next()?, text.next()) else {
                return None;
            };
            (f[0] == "5" && d.is_ascii_digit()).then(|| (d, f[10].parse().unwrap_or(0.0)))
        }))
    }

    /// The image read as one line, in a restricted alphabet (and spaces) unless `alphabet`
    /// is empty: a printed line of a sequence listing, in which OCR's full alphabet turns
    /// `c` into `ce` (PLAN 38). Its words, left to right, boxes in the image's pixels.
    pub fn line_in(&mut self, image: &GrayImage, dpi: u32, alphabet: &str) -> Result<Vec<Word>> {
        self.api
            .set_page_seg_mode(TessPageSegMode::PSM_SINGLE_LINE)?;
        self.api.set_variable("tessedit_char_whitelist", alphabet)?;
        let tsv = self.tsv(image, dpi);
        self.api.set_variable("tessedit_char_whitelist", "")?;
        self.api.set_page_seg_mode(TessPageSegMode::PSM_AUTO)?;
        let text = parse_tsv(&tsv?, image.width(), image.height());
        Ok(text
            .paragraphs
            .into_iter()
            .flat_map(|p| p.lines)
            .flat_map(|l| l.words)
            .collect())
    }

    fn recognize_as(
        &mut self,
        image: &GrayImage,
        dpi: u32,
        mode: TessPageSegMode,
    ) -> Result<PageText> {
        self.api.set_page_seg_mode(mode)?;
        let tsv = self.tsv(image, dpi);
        self.api.set_page_seg_mode(TessPageSegMode::PSM_AUTO)?;
        Ok(parse_tsv(&tsv?, image.width(), image.height()))
    }
}

impl OcrEngine for Tesseract {
    fn recognize(&mut self, image: &GrayImage, dpi: u32) -> Result<PageText> {
        let tsv = self.tsv(image, dpi)?;
        Ok(parse_tsv(&tsv, image.width(), image.height()))
    }
}

/// Parses Tesseract's TSV output (level, page, block, par, line, word, left, top, width,
/// height, conf, text). Words (level 5) come in reading order; a new (block, par) starts a
/// paragraph and a new line number starts a line.
pub fn parse_tsv(tsv: &str, width: u32, height: u32) -> PageText {
    let mut page = PageText {
        confidence: None,
        width,
        height,
        paragraphs: Vec::new(),
    };
    let mut last_par = None;
    let mut last_line = None;
    // Word confidences, with their characters (`reread`).
    let mut confidences: Vec<(f32, usize)> = Vec::new();
    for row in tsv.lines() {
        let f: Vec<&str> = row.split('\t').collect();
        if f.len() < 12 || f[0] != "5" || f[11].trim().is_empty() {
            continue;
        }
        let n = |i: usize| f[i].parse::<f32>().unwrap_or(0.0);
        let par = (f[2], f[3]);
        if last_par != Some(par) {
            page.paragraphs.push(Paragraph::default());
            last_par = Some(par);
            last_line = None;
        }
        let paragraph = page.paragraphs.last_mut().unwrap();
        if last_line != Some(f[4]) {
            paragraph.lines.push(Line::default());
            last_line = Some(f[4]);
        }
        let (x, y) = (n(6), n(7));
        if n(10) >= 0.0 {
            confidences.push((n(10), f[11].trim().chars().count()));
        }
        paragraph.lines.last_mut().unwrap().words.push(Word {
            text: f[11].trim().to_string(),
            x0: x,
            y0: y,
            x1: x + n(8),
            y1: y + n(9),
            style: super::Style {
                conf: (n(10) >= 0.0).then(|| n(10)),
                ..Default::default()
            },
        });
    }
    page.confidence = super::Confidence::of(&confidences);
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tsv_groups_paragraphs_and_lines() {
        let tsv = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n\
1\t1\t0\t0\t0\t0\t0\t0\t100\t100\t-1\t\n\
5\t1\t1\t1\t1\t1\t10\t10\t20\t8\t96\t[0012]\n\
5\t1\t1\t1\t1\t2\t35\t10\t20\t8\t96\tThe\n\
5\t1\t1\t1\t2\t1\t10\t20\t20\t8\t96\tdevice\n\
5\t1\t1\t2\t1\t1\t10\t40\t20\t8\t96\tNext\n\
5\t1\t1\t2\t1\t2\t35\t40\t20\t8\t95\t \n";
        let p = parse_tsv(tsv, 100, 100);
        assert_eq!(p.paragraphs.len(), 2);
        assert_eq!(p.paragraphs[0].lines.len(), 2);
        assert_eq!(p.paragraphs[0].lines[0].text(), "[0012] The");
        assert_eq!(p.paragraphs[1].lines[0].text(), "Next");
        assert_eq!(p.paragraphs[0].lines[1].words[0].x1, 30.0);
    }
}
