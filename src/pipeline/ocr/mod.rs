//! OCR engines and their common result type.

pub mod paddle;
pub mod reread;
pub mod tesseract;

use image::GrayImage;

/// A recognized word. Coordinates are image pixels, origin top-left.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq)]
pub struct Word {
    pub text: String,
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    /// Font of a born-digital word (unknown, all default, for OCR'd words).
    pub style: Style,
}

/// The font of born-digital text, from the PDF (NPL headings, footnotes, code).
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Copy, Default, PartialEq)]
pub struct Style {
    /// Font size in points; 0 if unknown.
    pub size: f32,
    pub bold: bool,
    /// Fixed pitch (`Courier`, `CMTT`, `Consolas` …).
    pub mono: bool,
    /// Struck through or underlined in a marked-up document (PLAN phase 16).
    pub mark: crate::pipeline::content::redline::Mark,
    /// Tesseract's confidence in an OCR'd word (0–100); `None` for born-digital words and
    /// other engines (the line-level re-read, `reread::weak_lines`).
    pub conf: Option<f32>,
}

impl Style {
    /// From a PDF font name and flags: bold and monospace are read from the name too,
    /// because the flags are often missing (`NimbusRomNo9L-Medi`, `CMBX10`, `CMTT9`).
    pub fn from_font(size: f32, name: &str, bold_flag: bool, fixed_flag: bool) -> Style {
        // Subset prefix `ABCDEF+` and case don't matter.
        let n = name.rsplit('+').next().unwrap_or(name).to_ascii_lowercase();
        let bold = bold_flag
            || [
                "bold", "black", "heavy", "semibold", "demi", "-medi", "medium", "-bd", ",bd",
            ]
            .iter()
            .any(|k| n.contains(k))
            || n.starts_with("cmb")
            // Springer's AdvTT fonts: `AdvTTb8864ccf.B`, `.BI` (weight reported as 0).
            || n.ends_with(".b")
            || n.ends_with(".bi");
        let mono = fixed_flag
            || [
                "courier",
                "mono",
                "consolas",
                "menlo",
                "inconsolata",
                "typewriter",
                "lucidaconsole",
            ]
            .iter()
            .any(|k| n.contains(k))
            || n.starts_with("cmtt");
        Style {
            size,
            bold,
            mono,
            ..Default::default()
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, Default, PartialEq)]
pub struct Line {
    pub words: Vec<Word>,
}

impl Line {
    pub fn text(&self) -> String {
        let words: Vec<&str> = self.words.iter().map(|w| w.text.as_str()).collect();
        words.join(" ")
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Paragraph {
    pub lines: Vec<Line>,
}

/// OCR result of one page: paragraphs in reading order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PageText {
    pub width: u32,
    pub height: u32,
    pub paragraphs: Vec<Paragraph>,
    /// Tesseract's word confidences; `None` from other sources. Low on damaged scans (dust,
    /// noise, low resolution): `reread`.
    pub confidence: Option<Confidence>,
}

impl PageText {
    /// The page's lines in reading order.
    pub fn lines(&self) -> impl Iterator<Item = &Line> {
        self.paragraphs.iter().flat_map(|p| &p.lines)
    }

    pub fn lines_mut(&mut self) -> impl Iterator<Item = &mut Line> {
        self.paragraphs.iter_mut().flat_map(|p| &mut p.lines)
    }

    /// The page's words in reading order.
    pub fn words(&self) -> impl Iterator<Item = &Word> {
        self.lines().flat_map(|l| &l.words)
    }

    pub fn words_mut(&mut self) -> impl Iterator<Item = &mut Word> {
        self.lines_mut().flat_map(|l| &mut l.words)
    }

    /// Its text alone, a line a line.
    pub fn plain(&self) -> String {
        self.lines().map(Line::text).collect::<Vec<_>>().join("\n")
    }
}

/// The box `[x0, y0, x1, y1]` around words; `None` without words.
pub fn bounds<'a>(words: impl IntoIterator<Item = &'a Word>) -> Option<[f32; 4]> {
    words
        .into_iter()
        .map(|w| [w.x0, w.y0, w.x1, w.y1])
        .reduce(|a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        })
}

/// A page's word confidences (0–100, weighted by characters).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Confidence {
    /// The mean.
    pub mean: f32,
    /// The mean of the least confident tenth of the characters (local damage: a scratch, a
    /// stain, a badly copied column, which the mean hides).
    pub low: f32,
}

impl Confidence {
    /// From (confidence, characters) per word; `None` without words.
    pub fn of(words: &[(f32, usize)]) -> Option<Self> {
        let total: usize = words.iter().map(|w| w.1).sum();
        if total == 0 {
            return None;
        }
        let mean = words.iter().map(|&(c, n)| c * n as f32).sum::<f32>() / total as f32;
        let mut sorted = words.to_vec();
        sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
        let limit = total as f32 * 0.1;
        let (mut sum, mut taken) = (0.0f32, 0.0f32);
        for (c, n) in sorted {
            let take = (n as f32).min(limit - taken);
            if take <= 0.0 {
                break;
            }
            sum += c * take;
            taken += take;
        }
        Some(Self {
            mean,
            low: if taken > 0.0 { sum / taken } else { mean },
        })
    }
}

/// `base` with the words of `extra` that overlap none of its words added as a paragraph
/// of their own (a second reading of the page that found what the first missed).
pub fn merge_new_words(base: &PageText, extra: &PageText) -> PageText {
    let old: Vec<&Word> = base
        .paragraphs
        .iter()
        .flat_map(|p| &p.lines)
        .flat_map(|l| &l.words)
        .collect();
    let overlaps = |w: &Word| {
        old.iter().any(|o| {
            let x = (w.x1.min(o.x1) - w.x0.max(o.x0)).max(0.0);
            let y = (w.y1.min(o.y1) - w.y0.max(o.y0)).max(0.0);
            x * y > 0.3 * ((w.x1 - w.x0) * (w.y1 - w.y0)).max(1.0)
        })
    };
    let mut out = base.clone();
    for p in &extra.paragraphs {
        let lines: Vec<Line> = p
            .lines
            .iter()
            .map(|l| Line {
                words: l.words.iter().filter(|w| !overlaps(w)).cloned().collect(),
            })
            .filter(|l| !l.words.is_empty())
            .collect();
        if !lines.is_empty() {
            out.paragraphs.push(Paragraph { lines });
        }
    }
    out
}

pub trait OcrEngine {
    fn recognize(&mut self, image: &GrayImage, dpi: u32) -> anyhow::Result<PageText>;
}

#[cfg(test)]
mod tests {
    use super::Style;

    #[test]
    fn bold_from_names() {
        for n in [
            "ABCDEF+NimbusRomNo9L-Medi",
            "CMBX10",
            "Times-Bold",
            "MypfrdAdvTTb8864ccf.B",
        ] {
            assert!(Style::from_font(10.0, n, false, false).bold, "{n}");
        }
        for n in [
            "NimbusRomNo9L-Regu",
            "CMR10",
            "AdvTTb8864ccf.I",
            "URWPalladioL-Roma",
        ] {
            assert!(!Style::from_font(10.0, n, false, false).bold, "{n}");
        }
        assert!(Style::from_font(9.0, "CMTT9", false, false).mono);
    }
}
