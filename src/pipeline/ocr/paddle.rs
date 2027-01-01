//! PaddleOCR engine (oar-ocr with ONNX Runtime; ADR-0004, ADR-0023, ADR-0028).
//!
//! Paddle returns text lines with one box per character. Characters become words with the
//! born-digital rules (spaces and gaps, never between two CJK characters), and the lines
//! are put in reading order by `layout::order`.

use super::{Line, OcrEngine, PageText, Paragraph, Word};
use crate::pipeline::layout::{digital, order};
use anyhow::{Context, Result};
use image::GrayImage;
use oar_ocr::core::config::OrtSessionConfig;
use oar_ocr::oarocr::{OAROCR, OAROCRBuilder};
use std::path::Path;

/// Paddle models per language (ADR-0004). One table, so a model change is one line.
/// (detector, recognizer, dictionary), file names in the models directory.
pub fn models(lang: &str) -> Option<(&'static str, &'static str, &'static str)> {
    const DET: &str = "pp-ocrv6_medium_det.onnx";
    match lang {
        // Simplified Chinese: PP-OCRv6 tiny, 5–7× faster than medium on dense pages for a
        // small loss (ADR-0067: 4 CN raster copies, char F1 0.9837 vs 0.9852).
        "chi_sim" => Some((DET, "pp-ocrv6_tiny_rec.onnx", "ppocrv6_tiny_dict.txt")),
        // Traditional Chinese and Japanese: PP-OCRv6 small, with medium's dictionary (the
        // tiny one lacks the kana, ADR-0023, and many traditional characters, ADR-0067); as
        // accurate as medium on the JP and TW references and 2.5–4× faster (ADR-0183).
        "chi_tra" | "jpn" => Some((DET, "pp-ocrv6_small_rec.onnx", "ppocrv6_dict.txt")),
        "kor" => Some((
            DET,
            "korean_pp-ocrv5_mobile_rec.onnx",
            "ppocrv5_korean_dict.txt",
        )),
        // Latin scripts: the second reading of a page Tesseract read with low confidence
        // (`ocr::reread`, `--preset accurate`); Tesseract reads them first.
        "eng" | "deu" | "fra" => Some((
            DET,
            "latin_pp-ocrv5_mobile_rec.onnx",
            "ppocrv5_latin_dict.txt",
        )),
        _ => None,
    }
}

/// ONNX Runtime's settings for a model: `threads` (`None`: its default, all cores), and no
/// memory pattern: as fast, and about 0.3 GB less per engine (ADR-0214).
fn session(threads: Option<usize>) -> OrtSessionConfig {
    let config = OrtSessionConfig::new().with_memory_pattern(false);
    match threads {
        Some(n) => config.with_intra_threads(n),
        None => config,
    }
}

pub struct Paddle {
    ocr: OAROCR,
    latin: bool,
}

impl Paddle {
    /// `models_dir` holds the files of `models(lang)`; `lang` uses Tesseract codes
    /// (`kor`, `jpn`, `chi_sim`, `chi_tra`). `threads`: ONNX Runtime threads per model
    /// (`None`: its default, all cores; the scheduler uses 1 per worker).
    pub fn new(models_dir: &Path, lang: &str, threads: Option<usize>) -> Result<Self> {
        let (det, rec, dict) =
            models(lang).with_context(|| format!("no Paddle model for {lang}"))?;
        let path = |f: &str| models_dir.join(f);
        for f in [det, rec, dict] {
            anyhow::ensure!(
                path(f).exists(),
                "Paddle model file missing: {}",
                path(f).display()
            );
        }
        let ocr = OAROCRBuilder::new(path(det), path(rec), path(dict))
            .return_word_box(true)
            .ort_session(session(threads))
            .build()
            .with_context(|| format!("PaddleOCR init ({lang})"))?;
        let latin = matches!(lang, "eng" | "deu" | "fra");
        Ok(Self { ocr, latin })
    }
}

/// A region of text found on a page: its lines, box and confidence (0–1).
type Region = (Vec<Line>, [f32; 4], f32);

impl Paddle {
    fn regions(&self, image: &GrayImage) -> Result<Vec<Region>> {
        let rgb = image::DynamicImage::ImageLuma8(image.clone()).to_rgb8();
        let results = self.ocr.predict(vec![rgb])?;
        let mut out = Vec::new();
        for region in results.into_iter().flat_map(|r| r.text_regions) {
            let Some(text) = region.text.as_deref() else {
                continue;
            };
            let b = &region.bounding_box;
            let bbox = (b.x_min(), b.y_min(), b.x_max(), b.y_max());
            let boxes: Vec<(f32, f32, f32, f32)> = region
                .word_boxes
                .iter()
                .flatten()
                .map(|w| (w.x_min(), w.y_min(), w.x_max(), w.y_max()))
                .collect();
            let mut glyphs = glyphs(text, bbox, &boxes);
            if !self.latin {
                close_up(&mut glyphs);
            }
            out.push((
                digital::lines(&glyphs),
                [bbox.0, bbox.1, bbox.2, bbox.3],
                region.confidence.unwrap_or(0.0),
            ));
        }
        Ok(out)
    }

    /// The regions of text of a drawing sheet, each a paragraph of one line, its words with the
    /// recogniser's confidence. Text that runs up or down the sheet is one word in a box taller
    /// than wide.
    pub fn labels(&self, image: &GrayImage) -> Result<PageText> {
        let mut paragraphs = Vec::new();
        for (lines, [x0, y0, x1, y1], sure) in self.regions(image)? {
            let mut words: Vec<Word> = lines.into_iter().flat_map(|l| l.words).collect();
            if y1 - y0 > x1 - x0 && !words.is_empty() {
                let text = words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>();
                let text = text.join(" ");
                words.truncate(1);
                (words[0].x0, words[0].y0, words[0].x1, words[0].y1) = (x0, y0, x1, y1);
                words[0].text = text;
            }
            for w in &mut words {
                w.style.conf = Some(100.0 * sure);
            }
            if !words.is_empty() {
                paragraphs.push(Paragraph {
                    lines: vec![Line { words }],
                });
            }
        }
        Ok(PageText {
            width: image.width(),
            height: image.height(),
            confidence: None,
            paragraphs,
        })
    }
}

impl OcrEngine for Paddle {
    fn recognize(&mut self, image: &GrayImage, _dpi: u32) -> Result<PageText> {
        let lines = self.regions(image)?.into_iter().flat_map(|(l, ..)| l);
        Ok(order::arrange(
            lines.collect(),
            image.width(),
            image.height(),
        ))
    }
}

/// PaddleOCR's recogniser alone, PP-OCRv5 Latin, for lines already cut out (ADR-0105: the
/// non-prose spots of Latin pages; detection would be wasted work on a single line). Reads a
/// batch of line images at once.
pub struct LineReader {
    rec: oar_ocr::predictors::TextRecognitionPredictor,
}

impl LineReader {
    /// `accurate`: PP-OCRv6 medium (77 MB) instead of PP-OCRv5 Latin (8 MB): one more of the
    /// owner's reviewed spots right, +2.4 % time on ordinary documents (ADR-0105, ADR-0106).
    pub fn new(models_dir: &Path, threads: Option<usize>, accurate: bool) -> Result<Self> {
        // PP-OCRv5 Latin mobile (8 MB): +0.3 % time on ordinary documents, as good as PP-OCRv6
        // medium (77 MB) on the owner's reviewed spots but one (ADR-0105); medium for trials.
        let (rec, dict) = if accurate {
            ("pp-ocrv6_medium_rec.onnx", "ppocrv6_dict.txt")
        } else {
            ("latin_pp-ocrv5_mobile_rec.onnx", "ppocrv5_latin_dict.txt")
        };
        let (rec, dict) = (models_dir.join(rec), models_dir.join(dict));
        for f in [&rec, &dict] {
            anyhow::ensure!(f.exists(), "Paddle model file missing: {}", f.display());
        }
        let rec = oar_ocr::predictors::TextRecognitionPredictor::builder()
            .dict_path(&dict)
            .with_ort_config(session(threads))
            .build(rec.as_path())
            .context("PaddleOCR line reader init")?;
        Ok(Self { rec })
    }

    /// The text of each line image, with the recogniser's confidence (0–1).
    pub fn read(&self, lines: &[GrayImage]) -> Result<Vec<(String, f32)>> {
        if lines.is_empty() {
            return Ok(Vec::new());
        }
        let rgb: Vec<image::RgbImage> = lines
            .iter()
            .map(|l| image::DynamicImage::ImageLuma8(l.clone()).to_rgb8())
            .collect();
        let read = self.rec.predict(rgb)?;
        Ok(read.texts.into_iter().zip(read.scores).collect())
    }
}

/// Characters with boxes: Paddle's per-character boxes if there is one per character,
/// else the line box divided evenly.
fn glyphs(
    text: &str,
    (x0, y0, x1, y1): (f32, f32, f32, f32),
    boxes: &[(f32, f32, f32, f32)],
) -> Vec<digital::Glyph> {
    let chars: Vec<char> = text.chars().collect();
    let even = boxes.len() != chars.len();
    let step = (x1 - x0) / chars.len().max(1) as f32;
    chars
        .iter()
        .enumerate()
        .map(|(i, &c)| {
            let (gx0, gy0, gx1, gy1) = if even {
                (x0 + step * i as f32, y0, x0 + step * (i + 1) as f32, y1)
            } else {
                boxes[i]
            };
            digital::Glyph {
                c,
                x0: gx0,
                y0: gy0,
                x1: gx1,
                y1: gy1,
                style: Default::default(),
                angle: 0.0,
            }
        })
        .collect()
}

/// Latin letters the recogniser wrote without a space stay one word: the boxes of narrow ones
/// (`ti`, `ffi`) leave gaps as wide as a space (`navigat ion` in Korean and Japanese text).
fn close_up(glyphs: &mut [digital::Glyph]) {
    for i in 1..glyphs.len() {
        let (c, x0) = (glyphs[i].c, glyphs[i].x0);
        let before = &mut glyphs[i - 1];
        if before.c.is_ascii_lowercase() && c.is_ascii_lowercase() {
            before.x1 = before.x1.max(x0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_box_is_split_evenly_without_char_boxes() {
        let g = glyphs("ab c", (0.0, 0.0, 40.0, 10.0), &[]);
        assert_eq!(g.len(), 4);
        assert_eq!((g[1].x0, g[1].x1), (10.0, 20.0));
        let words: Vec<String> = digital::lines(&g)
            .into_iter()
            .flat_map(|l| l.words)
            .map(|w| w.text)
            .collect();
        assert_eq!(words, ["ab", "c"]);
    }

    #[test]
    fn narrow_letters_leave_no_space() {
        let boxes = [(0.0, 10.0), (18.0, 22.0), (30.0, 40.0)].map(|(a, b)| (a, 0.0, b, 10.0));
        let words = |close: bool| {
            let mut g = glyphs("tio", (0.0, 0.0, 40.0, 10.0), &boxes);
            if close {
                close_up(&mut g);
            }
            digital::lines(&g)[0].words.len()
        };
        assert_eq!((words(false), words(true)), (3, 1));
    }

    #[test]
    fn model_table() {
        assert_eq!(models("kor").unwrap().1, "korean_pp-ocrv5_mobile_rec.onnx");
        assert!(models("jpn").is_some());
        // Latin scripts: the PP-OCRv5 Latin recogniser, for the second reading (`reread`).
        assert_eq!(models("eng").unwrap().1, "latin_pp-ocrv5_mobile_rec.onnx");
    }
}
