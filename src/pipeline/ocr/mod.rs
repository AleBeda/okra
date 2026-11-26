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
