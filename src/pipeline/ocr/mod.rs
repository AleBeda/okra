//! OCR engines and their common result type.

pub mod paddle;
pub mod tesseract;

use image::GrayImage;

/// A recognized word. Coordinates are image pixels, origin top-left.
#[derive(Debug, Clone, PartialEq)]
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
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Style {
    /// Font size in points; 0 if unknown.
    pub size: f32,
    pub bold: bool,
    /// Fixed pitch (`Courier`, `CMTT`, `Consolas` …).
    pub mono: bool,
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
        Style { size, bold, mono }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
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
