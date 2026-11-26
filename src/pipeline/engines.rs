//! OCR engines by language (ADR-0004): Tesseract for Latin scripts, PaddleOCR for CJK, each
//! created on first use; and Tesseract OSD for the script of a page (ADR-0021).

use crate::pipeline::lang::{Lang, Script};
use crate::pipeline::ocr::{OcrEngine, paddle::Paddle, tesseract::Tesseract};
use anyhow::Result;
use image::GrayImage;
use std::collections::HashMap;
use std::path::PathBuf;

/// Resolution for script detection.
const OSD_DPI: u32 = 150;

pub struct Engines {
    /// `<lang>.traineddata` for Tesseract, plus `osd.traineddata`.
    pub tessdata: PathBuf,
    /// Paddle model files (`ocr::paddle::models`).
    pub models: PathBuf,
    /// ONNX Runtime threads per Paddle model (`None`: all cores).
    pub threads: Option<usize>,
    engines: HashMap<Lang, Box<dyn OcrEngine>>,
    osd: Option<Tesseract>,
}

impl Engines {
    pub fn new(tessdata: PathBuf, models: PathBuf) -> Self {
        Self {
            tessdata,
            models,
            threads: None,
            engines: HashMap::new(),
            osd: None,
        }
    }

    /// The engine for `lang`, created on first use.
    pub fn get(&mut self, lang: Lang) -> Result<&mut dyn OcrEngine> {
        if !self.engines.contains_key(&lang) {
            let engine: Box<dyn OcrEngine> = if lang.is_latin() {
                Box::new(Tesseract::new(&self.tessdata, lang.code())?)
            } else {
                Box::new(Paddle::new(&self.models, lang.code(), self.threads)?)
            };
            self.engines.insert(lang, engine);
        }
        Ok(self.engines.get_mut(&lang).unwrap().as_mut())
    }

    /// Script of the page image with its confidence; `None` if OSD can't tell (too little
    /// text, e.g. a drawing sheet) or `osd.traineddata` is missing.
    pub fn script(&mut self, image: &GrayImage, dpi: u32) -> Option<(Script, f32)> {
        if self.osd.is_none() {
            self.osd = Some(Tesseract::new(&self.tessdata, "osd").ok()?);
        }
        // OSD is reliable at 150 dpi (ADR-0021 test) and returns noise at 300 dpi.
        let factor = (dpi / OSD_DPI).max(1);
        let small = image::imageops::resize(
            image,
            image.width() / factor,
            image.height() / factor,
            image::imageops::FilterType::Triangle,
        );
        let (name, confidence) = self.osd.as_mut()?.script(&small, dpi / factor).ok()?;
        Some((Script::from_osd(&name), confidence))
    }
}
