//! OCR engines by language (ADR-0004): Tesseract for Latin scripts, PaddleOCR for CJK, each
//! created on first use; and Tesseract OSD for the script of a page (ADR-0021).
//!
//! Tesseract engines are per worker (small). PaddleOCR engines are shared by all workers in a
//! `PaddlePool` (ADR-0065): each holds ~0.9 GB of ONNX Runtime working memory after its
//! first page, so one per worker made a CJK file use 12–14 GB.

use crate::pipeline::chartcache;
use crate::pipeline::lang::{Lang, Script};
use crate::pipeline::ocr::{OcrEngine, PageText, paddle::Paddle, tesseract::Tesseract};
use anyhow::Result;
use image::GrayImage;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};

/// At most this many PaddleOCR engines per language, shared by all workers; each gets the
/// cores divided among them as ONNX Runtime threads (ADR-0065).
pub const PADDLE_ENGINES: usize = 4;

/// PaddleOCR engines shared by the workers: at most `max` per language, created on first
/// use; a worker takes one for a page and gives it back, or waits while all are busy.
pub struct PaddlePool {
    models: PathBuf,
    max: usize,
    /// ONNX Runtime threads per engine (`None`: its default, all cores).
    threads: Option<usize>,
    /// Per language: the idle engines, and how many exist.
    engines: Mutex<HashMap<Lang, (Vec<Paddle>, usize)>>,
    freed: Condvar,
}

impl PaddlePool {
    /// A pool for `workers` workers: `PADDLE_ENGINES` engines at most (fewer for fewer
    /// workers), the workers' cores divided among them.
    pub fn for_workers(models: PathBuf, workers: usize) -> Arc<Self> {
        let workers = workers.max(1);
        let max = PADDLE_ENGINES.min(workers);
        Arc::new(Self::new(models, max, Some(workers.div_ceil(max))))
    }

    pub fn new(models: PathBuf, max: usize, threads: Option<usize>) -> Self {
        Self {
            models,
            max: max.max(1),
            threads,
            engines: Mutex::new(HashMap::new()),
            freed: Condvar::new(),
        }
    }

    fn recognize(&self, lang: Lang, image: &GrayImage, dpi: u32) -> Result<PageText> {
        let mut engine = self.take(lang)?;
        let result = engine.recognize(image, dpi);
        self.lock().entry(lang).or_default().0.push(engine);
        self.freed.notify_one();
        result
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<Lang, (Vec<Paddle>, usize)>> {
        self.engines.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// An idle engine for `lang`, a new one while fewer than `max` exist, else the next one
    /// given back.
    fn take(&self, lang: Lang) -> Result<Paddle> {
        let mut engines = self.lock();
        loop {
            let (idle, count) = engines.entry(lang).or_default();
            if let Some(engine) = idle.pop() {
                return Ok(engine);
            }
            if *count < self.max {
                *count += 1;
                drop(engines);
                let made = Paddle::new(&self.models, lang.code(), self.threads);
                if made.is_err() {
                    self.lock().entry(lang).or_default().1 -= 1;
                    self.freed.notify_one();
                }
                return made;
            }
            engines = self.freed.wait(engines).unwrap_or_else(|e| e.into_inner());
        }
    }
}

/// Resolution for script detection.
const OSD_DPI: u32 = 150;

pub struct Engines {
    /// `<lang>.traineddata` for Tesseract, plus `osd.traineddata`.
    pub tessdata: PathBuf,
    /// Paddle model files (`ocr::paddle::models`).
    pub models: PathBuf,
    tesseract: HashMap<Lang, Tesseract>,
    paddle: Arc<PaddlePool>,
    osd: Option<Tesseract>,
    /// Time spent in OCR engines (Tesseract or Paddle) by this thread.
    pub ocr_time: std::time::Duration,
}

impl Engines {
    /// Engines for one thread, with a PaddleOCR engine of its own (all cores).
    pub fn new(tessdata: PathBuf, models: PathBuf) -> Self {
        let paddle = Arc::new(PaddlePool::new(models.clone(), 1, None));
        Self::with_paddle(tessdata, models, paddle)
    }

    /// Engines for one of several workers, sharing `paddle`.
    pub fn with_paddle(tessdata: PathBuf, models: PathBuf, paddle: Arc<PaddlePool>) -> Self {
        Self {
            tessdata,
            models,
            tesseract: HashMap::new(),
            paddle,
            osd: None,
            ocr_time: std::time::Duration::ZERO,
        }
    }

    /// The text of `image` in `lang`: Tesseract (this thread's, created on first use) for
    /// Latin scripts, a shared PaddleOCR engine for CJK.
    pub fn recognize(&mut self, lang: Lang, image: &GrayImage, dpi: u32) -> Result<PageText> {
        if let Some(t) = chartcache::ocr_load("page", lang, dpi, image) {
            return Ok(t);
        }
        let text = self.recognize_uncached(lang, image, dpi)?;
        chartcache::ocr_store("page", lang, dpi, image, &text);
        Ok(text)
    }

    fn recognize_uncached(&mut self, lang: Lang, image: &GrayImage, dpi: u32) -> Result<PageText> {
        let start = std::time::Instant::now();
        let text = if lang.is_latin() {
            if !self.tesseract.contains_key(&lang) {
                let t = Tesseract::new(&self.tessdata, lang.code())?;
                self.tesseract.insert(lang, t);
            }
            self.tesseract.get_mut(&lang).unwrap().recognize(image, dpi)
        } else {
            self.paddle.recognize(lang, image, dpi)
        };
        self.ocr_time += start.elapsed();
        text
    }

    /// The page read again in sparse-text mode, for Latin scripts (Tesseract; PaddleOCR
    /// finds isolated lines anyway): `None` for CJK.
    pub fn recognize_sparse(
        &mut self,
        lang: Lang,
        image: &GrayImage,
        dpi: u32,
    ) -> Result<Option<PageText>> {
        if !lang.is_latin() {
            return Ok(None);
        }
        if let Some(t) = chartcache::ocr_load("sparse", lang, dpi, image) {
            return Ok(Some(t));
        }
        let start = std::time::Instant::now();
        if !self.tesseract.contains_key(&lang) {
            let t = Tesseract::new(&self.tessdata, lang.code())?;
            self.tesseract.insert(lang, t);
        }
        let text = self
            .tesseract
            .get_mut(&lang)
            .unwrap()
            .recognize_sparse(image, dpi)?;
        self.ocr_time += start.elapsed();
        chartcache::ocr_store("sparse", lang, dpi, image, &text);
        Ok(Some(text))
    }

    /// A margin strip read as one block (Tesseract, Latin scripts); `None` for CJK.
    pub fn recognize_block(
        &mut self,
        lang: Lang,
        image: &GrayImage,
        dpi: u32,
    ) -> Result<Option<PageText>> {
        if !lang.is_latin() {
            return Ok(None);
        }
        if let Some(t) = chartcache::ocr_load("block", lang, dpi, image) {
            return Ok(Some(t));
        }
        let start = std::time::Instant::now();
        if !self.tesseract.contains_key(&lang) {
            let t = Tesseract::new(&self.tessdata, lang.code())?;
            self.tesseract.insert(lang, t);
        }
        let text = self
            .tesseract
            .get_mut(&lang)
            .unwrap()
            .recognize_block(image, dpi)?;
        self.ocr_time += start.elapsed();
        chartcache::ocr_store("block", lang, dpi, image, &text);
        Ok(Some(text))
    }

    /// One glyph read as a digit, with its confidence (Tesseract, Latin scripts; `None`
    /// for CJK or no digit).
    pub fn digit(
        &mut self,
        lang: Lang,
        image: &GrayImage,
        dpi: u32,
    ) -> Result<Option<(char, f32)>> {
        if !lang.is_latin() {
            return Ok(None);
        }
        let start = std::time::Instant::now();
        if !self.tesseract.contains_key(&lang) {
            let t = Tesseract::new(&self.tessdata, lang.code())?;
            self.tesseract.insert(lang, t);
        }
        let d = self.tesseract.get_mut(&lang).unwrap().digit(image, dpi)?;
        self.ocr_time += start.elapsed();
        Ok(d)
    }

    /// Script of the page image with its confidence; `None` if OSD can't tell (too little
    /// text, e.g. a drawing sheet) or `osd.traineddata` is missing.
    pub fn script(&mut self, image: &GrayImage, dpi: u32) -> Option<(Script, f32)> {
        self.osd(image, dpi).map(|o| (o.0, o.1))
    }

    /// Script and orientation of the page image: (script, confidence, orientation in
    /// degrees, its confidence); `None` as for `script`.
    pub fn osd(&mut self, image: &GrayImage, dpi: u32) -> Option<(Script, f32, i32, f32)> {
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
        let (deg, deg_conf, name, confidence) =
            self.osd.as_mut()?.osd(&small, dpi / factor).ok()?;
        Some((Script::from_osd(&name), confidence, deg, deg_conf))
    }
}
