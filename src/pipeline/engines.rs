//! OCR engines by language (ADR-0004): Tesseract for Latin scripts, PaddleOCR for CJK, each
//! created on first use; and Tesseract OSD for the script of a page (ADR-0021).
//!
//! Tesseract engines are per worker (small). PaddleOCR engines are shared by all workers in a
//! `PaddlePool` (ADR-0065): each holds 0.4 to 0.7 GB of ONNX Runtime working memory after its
//! first page (ADR-0214), too much for one per worker. One not used for a while is let go
//! (ADR-0212).

use crate::pipeline::chartcache;
use crate::pipeline::kept::{HOLD_LOADS, HOLD_MOST};
use crate::pipeline::lang::{Lang, Script};
use crate::pipeline::ocr::{
    OcrEngine, PageText,
    paddle::{LineReader, Paddle},
    tesseract::Tesseract,
};
use anyhow::Result;
use image::GrayImage;
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::hash::Hash;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

/// At most this many PaddleOCR engines per language, shared by all workers; each gets the
/// cores divided among them as ONNX Runtime threads (ADR-0065).
pub const PADDLE_ENGINES: usize = 4;

/// Things costly to make, lent to one worker at a time: at most `max` per key, made on first
/// use; a worker takes one, or waits while all are lent. One that has been idle for a while
/// is dropped (`Made::hold`).
struct Pool<K: Key, T: Send + 'static> {
    max: usize,
    made: Mutex<Shelf<K, T>>,
    /// One given back, or its place freed. All waiting workers are woken: each may wait for
    /// another key.
    freed: Condvar,
}

trait Key: Copy + Eq + Hash + Send + 'static {}
impl<K: Copy + Eq + Hash + Send + 'static> Key for K {}

struct Shelf<K, T> {
    /// Per key: the idle ones, the last given back at the end, and how many exist.
    things: HashMap<K, (Vec<Made<T>>, usize)>,
    /// A thread waits to drop the idle ones (`Pool::let_go`).
    watched: bool,
}

struct Made<T> {
    thing: T,
    /// How long it is kept when idle, by the time making it took (`HOLD_LOADS`).
    hold: Duration,
    /// Idle until then, it is dropped.
    until: Instant,
}

/// One lent by a `Pool`, given back when dropped.
struct Loan<'a, K: Key, T: Send + 'static> {
    pool: &'a Arc<Pool<K, T>>,
    key: K,
    /// `None` while it is being made.
    made: Option<Made<T>>,
}

impl<K: Key, T: Send + 'static> Pool<K, T> {
    fn new(max: usize) -> Arc<Self> {
        Arc::new(Self {
            max: max.max(1),
            made: Mutex::new(Shelf {
                things: HashMap::new(),
                watched: false,
            }),
            freed: Condvar::new(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Shelf<K, T>> {
        self.made.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The result of `work` on one for `key`: an idle one, a new one while fewer than `max`
    /// exist, else the next one given back.
    fn with<R>(
        self: &Arc<Self>,
        key: K,
        make: impl FnOnce() -> Result<T>,
        work: impl FnOnce(&mut T) -> Result<R>,
    ) -> Result<R> {
        let mut loan = Loan {
            pool: self,
            key,
            made: self.wait_for(key),
        };
        let made = match &mut loan.made {
            Some(m) => m,
            none => {
                let start = Instant::now();
                let thing = make()?;
                none.insert(Made {
                    thing,
                    hold: HOLD_MOST.min(start.elapsed() * HOLD_LOADS),
                    until: start,
                })
            }
        };
        work(&mut made.thing)
    }

    /// An idle one for `key`, or `None` with a place taken for a new one.
    fn wait_for(&self, key: K) -> Option<Made<T>> {
        let mut made = self.lock();
        loop {
            let (idle, count) = made.things.entry(key).or_default();
            if let Some(m) = idle.pop() {
                return Some(m);
            }
            if *count < self.max {
                *count += 1;
                return None;
            }
            made = self.freed.wait(made).unwrap_or_else(|e| e.into_inner());
        }
    }

    /// Drops the idle ones when their time comes, until none is idle or the pool is gone.
    fn let_go(pool: Weak<Self>) {
        while let Some(wait) = pool.upgrade().and_then(|p| p.check(Instant::now())) {
            std::thread::sleep(wait);
        }
    }

    /// Drops those idle for too long at `now`; how long until the next one's time, or `None`
    /// if none is idle.
    fn check(&self, now: Instant) -> Option<Duration> {
        // Dropped last, after the lock: that takes a moment.
        let mut old = Vec::new();
        let mut made = self.lock();
        for (idle, count) in made.things.values_mut() {
            let before = old.len();
            old.extend(idle.extract_if(.., |m| m.until <= now));
            *count -= old.len() - before;
        }
        let next = made.things.values().flat_map(|(idle, _)| idle);
        let next = next.map(|m| m.until).min();
        made.watched = next.is_some();
        next.map(|t| t - now)
    }
}

impl<K: Key, T: Send + 'static> Drop for Loan<'_, K, T> {
    fn drop(&mut self) {
        let watched = {
            let mut made = self.pool.lock();
            let (idle, count) = made.things.entry(self.key).or_default();
            match self.made.take() {
                // Not after a panic in its work, which may have left it half-way.
                Some(mut m) if !std::thread::panicking() => {
                    m.until = Instant::now() + m.hold;
                    idle.push(m);
                }
                _ => *count -= 1,
            }
            std::mem::replace(&mut made.watched, true)
        };
        self.pool.freed.notify_all();
        if !watched {
            let pool = Arc::downgrade(self.pool);
            // Without the thread they only stay longer.
            let _ = std::thread::Builder::new()
                .name("let-go".into())
                .spawn(|| Pool::let_go(pool));
        }
    }
}

/// PaddleOCR engines shared by the workers: at most `max` per language.
pub struct PaddlePool {
    models: PathBuf,
    /// ONNX Runtime threads per engine (`None`: its default, all cores).
    threads: Option<usize>,
    engines: Arc<Pool<Lang, Paddle>>,
    /// Line readers (recognition only) for the spots of Latin pages, by model (`accurate`).
    readers: Arc<Pool<bool, LineReader>>,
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
            threads,
            engines: Pool::new(max),
            readers: Pool::new(max),
        }
    }

    fn recognize(&self, lang: Lang, image: &GrayImage, dpi: u32) -> Result<PageText> {
        self.engines.with(
            lang,
            || Paddle::new(&self.models, lang.code(), self.threads),
            |engine| engine.recognize(image, dpi),
        )
    }

    /// A drawing sheet's regions of text (`Paddle::labels`), by the Latin recogniser.
    fn labels(&self, image: &GrayImage) -> Result<PageText> {
        self.engines.with(
            Lang::Eng,
            || Paddle::new(&self.models, Lang::Eng.code(), self.threads),
            |engine| engine.labels(image),
        )
    }

    /// Line images read by a line reader (taken from the pool like an engine).
    fn read_lines(&self, lines: &[GrayImage], accurate: bool) -> Result<Vec<(String, f32)>> {
        self.readers.with(
            accurate,
            || LineReader::new(&self.models, self.threads, accurate),
            |reader| reader.read(lines),
        )
    }
}

/// Resolution for script detection.
const OSD_DPI: u32 = 150;

/// Tesseract's orientation and script detection of a page.
#[derive(Debug, Clone, Copy)]
pub struct Osd {
    pub script: Script,
    pub confidence: f32,
    /// How far the page's text is turned: 0, 90, 180 or 270.
    pub degrees: i32,
    pub degrees_confidence: f32,
}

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

    /// The Tesseract engine of a Latin language, made on first use.
    fn tesseract(&mut self, lang: Lang) -> Result<&mut Tesseract> {
        Ok(match self.tesseract.entry(lang) {
            Entry::Occupied(e) => e.into_mut(),
            Entry::Vacant(e) => e.insert(Tesseract::new(&self.tessdata, lang.code())?),
        })
    }

    /// A Latin-script page read by PaddleOCR (PP-OCRv5 Latin): the second reading of a page
    /// Tesseract read with low confidence (`ocr::reread`, `--preset accurate`).
    pub fn recognize_paddle(
        &mut self,
        lang: Lang,
        image: &GrayImage,
        dpi: u32,
    ) -> Result<PageText> {
        if let Some(t) = chartcache::ocr_load("page-paddle", lang, dpi, image) {
            return Ok(t);
        }
        let start = std::time::Instant::now();
        let text = self.paddle.recognize(lang, image, dpi);
        self.ocr_time += start.elapsed();
        let text = text?;
        chartcache::ocr_store("page-paddle", lang, dpi, image, &text);
        Ok(text)
    }

    /// A drawing sheet read whole by PaddleOCR (PP-OCRv5 Latin, whatever the document's script:
    /// its digits and `FIG.`), with the confidence of each region (`Paddle::labels`).
    pub fn sheet_labels(&mut self, image: &GrayImage, dpi: u32) -> Result<PageText> {
        if let Some(t) = chartcache::ocr_load("sheet-paddle", Lang::Eng, dpi, image) {
            return Ok(t);
        }
        let start = std::time::Instant::now();
        let text = self.paddle.labels(image);
        self.ocr_time += start.elapsed();
        let text = text?;
        chartcache::ocr_store("sheet-paddle", Lang::Eng, dpi, image, &text);
        Ok(text)
    }

    fn recognize_uncached(&mut self, lang: Lang, image: &GrayImage, dpi: u32) -> Result<PageText> {
        let start = std::time::Instant::now();
        let text = if lang.is_latin() {
            self.tesseract(lang)?.recognize(image, dpi)
        } else {
            self.paddle.recognize(lang, image, dpi)
        };
        self.ocr_time += start.elapsed();
        text
    }

    /// Line images of a Latin page read by PaddleOCR (PP-OCRv5 Latin), recognition only, in
    /// one batch: the non-prose spots (ADR-0105, `repair::spots`).
    pub fn read_lines(&mut self, lines: &[GrayImage], accurate: bool) -> Result<Vec<String>> {
        Ok(self
            .read_lines_scored(lines, accurate)?
            .into_iter()
            .map(|(t, _)| t)
            .collect())
    }

    /// `read_lines` with the recogniser's confidence of each line (0–1).
    pub fn read_lines_scored(
        &mut self,
        lines: &[GrayImage],
        accurate: bool,
    ) -> Result<Vec<(String, f32)>> {
        let start = std::time::Instant::now();
        let read = self.paddle.read_lines(lines, accurate);
        self.ocr_time += start.elapsed();
        read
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
        let text = self.tesseract(lang)?.recognize_sparse(image, dpi)?;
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
        let text = self.tesseract(lang)?.recognize_block(image, dpi)?;
        self.ocr_time += start.elapsed();
        chartcache::ocr_store("block", lang, dpi, image, &text);
        Ok(Some(text))
    }

    /// The image read as one line, in a restricted alphabet unless it is empty
    /// (Tesseract, Latin scripts; `None` for CJK): its words.
    pub fn line_in(
        &mut self,
        lang: Lang,
        image: &GrayImage,
        dpi: u32,
        alphabet: &str,
    ) -> Result<Option<Vec<crate::pipeline::ocr::Word>>> {
        if !lang.is_latin() {
            return Ok(None);
        }
        let start = std::time::Instant::now();
        let words = self.tesseract(lang)?.line_in(image, dpi, alphabet)?;
        self.ocr_time += start.elapsed();
        Ok(Some(words))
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
        let d = self.tesseract(lang)?.digit(image, dpi)?;
        self.ocr_time += start.elapsed();
        Ok(d)
    }

    /// Script of the page image with its confidence; `None` if OSD can't tell (too little
    /// text, e.g. a drawing sheet) or `osd.traineddata` is missing.
    pub fn script(&mut self, image: &GrayImage, dpi: u32) -> Option<(Script, f32)> {
        self.osd(image, dpi).map(|o| (o.script, o.confidence))
    }

    /// Script and orientation of the page image; `None` as for `script`.
    pub fn osd(&mut self, image: &GrayImage, dpi: u32) -> Option<Osd> {
        if self.osd.is_none() {
            self.osd = Some(Tesseract::new(&self.tessdata, "osd").ok()?);
        }
        let start = std::time::Instant::now();
        // OSD is reliable at 150 dpi (ADR-0021 test) and returns noise at 300 dpi.
        let factor = (dpi / OSD_DPI).max(1);
        let small = image::imageops::resize(
            image,
            image.width() / factor,
            image.height() / factor,
            image::imageops::FilterType::Triangle,
        );
        let read = self.osd.as_mut()?.osd(&small, dpi / factor);
        self.ocr_time += start.elapsed();
        let (deg, deg_conf, name, confidence) = read.ok()?;
        Some(Osd {
            script: Script::from_osd(&name),
            confidence,
            degrees: deg,
            degrees_confidence: deg_conf,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

    /// Made in 0.1 s, so kept for 2.5 s when idle: longer than a test takes.
    fn slowly<T>(thing: T) -> Result<T> {
        std::thread::sleep(Duration::from_millis(100));
        Ok(thing)
    }

    #[test]
    fn a_pool_lends_at_most_max_per_key_and_wakes_every_key() {
        let pool = Pool::<u8, usize>::new(2);
        let (made, busy) = (
            AtomicUsize::new(0),
            [AtomicUsize::new(0), AtomicUsize::new(0)],
        );
        std::thread::scope(|s| {
            for i in 0..12 {
                let (pool, made, busy) = (&pool, &made, &busy[i % 2]);
                s.spawn(move || {
                    let make = || slowly(made.fetch_add(1, SeqCst));
                    pool.with((i % 2) as u8, make, |_| {
                        assert!(busy.fetch_add(1, SeqCst) < 2, "more than two lent");
                        std::thread::sleep(Duration::from_millis(5));
                        busy.fetch_sub(1, SeqCst);
                        Ok(())
                    })
                    .unwrap();
                });
            }
        });
        assert!(made.load(SeqCst) <= 4);
    }

    #[test]
    fn an_idle_one_is_let_go_and_its_place_is_free() {
        let pool = Pool::<u8, usize>::new(2);
        let made = AtomicUsize::new(0);
        let number = |key| {
            pool.with(key, || slowly(made.fetch_add(1, SeqCst)), |n| Ok(*n))
                .unwrap()
        };
        // Two at once: the one given back last is taken again, the other stays idle.
        let both = pool.with(0, || slowly(9), |a| Ok((*a, number(0)))).unwrap();
        assert_eq!((both, number(0), number(1)), ((9, 0), 9, 1));
        let now = Instant::now();
        assert!(pool.check(now).unwrap() <= HOLD_MOST);
        assert_eq!(pool.lock().things[&0].1, 2);
        assert_eq!(pool.check(now + HOLD_MOST), None);
        assert!(pool.lock().things.values().all(|(_, count)| *count == 0));
        assert_eq!(number(0), 2);
    }

    #[test]
    fn an_idle_one_is_let_go_by_itself_but_not_while_it_is_lent() {
        let pool = Pool::<u8, ()>::new(1);
        let exist = || pool.lock().things[&0].1;
        for _ in 0..2 {
            // Made at once, it is kept for next to no time.
            let lent = pool.with(
                0,
                || Ok(()),
                |_| {
                    std::thread::sleep(Duration::from_millis(50));
                    Ok(exist())
                },
            );
            assert_eq!(lent.unwrap(), 1);
            let start = Instant::now();
            while exist() > 0 {
                assert!(start.elapsed() < HOLD_MOST, "never let go");
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }

    /// A place not given back would leave the next worker waiting for ever.
    #[test]
    fn a_panic_or_a_failed_start_frees_the_place() {
        let pool = Pool::<u8, u32>::new(1);
        let failed = pool.with(0, || anyhow::bail!("no model"), |_| Ok(()));
        assert!(failed.is_err());
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            pool.with(0, || Ok(1), |_| -> Result<()> { panic!("bug") })
        }));
        assert!(panicked.is_err());
        // A new one, not the one whose work panicked.
        assert_eq!(pool.with(0, || slowly(2), |n| Ok(*n)).unwrap(), 2);
        assert_eq!(pool.with(0, || Ok(3), |n| Ok(*n)).unwrap(), 2);
    }
}
