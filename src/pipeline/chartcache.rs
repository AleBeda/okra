//! Capture for the fast chart bench (owner, 2026-12-03: the 36-minute regression is mostly
//! OCR, while chart heuristics run after it). Developer tool, off unless asked for:
//!
//! - `OKRA_OCR_CACHE=DIR`: every OCR reading (`Engines::recognize`, `recognize_sparse`,
//!   `recognize_block`) is stored under a hash of its image and settings, and read back
//!   instead of OCR'd the next time the same image is read the same way.
//! - `OKRA_CHART_CACHE=DIR`: each sheet chart detection looks at is saved (its image and
//!   OCR words, `DIR/<doc>/p<N>.png` and `.txt`), and each document's description and
//!   page markers (`DIR/<doc>/doc.txt`), so `examples/chart_bench.rs` can run the chart
//!   stage alone on all of them.
//!
//! OCR results are kept in a plain line format (no extra dependency): `W H`, then `P` for
//! a paragraph, `L` for a line, and one word per line: `x0 y0 x1 y1 size bold mono [conf]`
//! and the text after a tab.

use crate::pipeline::lang::Lang;
use crate::pipeline::ocr::{Line, PageText, Paragraph, Style, Word};
use image::GrayImage;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

fn dir(var: &str, cell: &'static OnceLock<Option<PathBuf>>) -> Option<&'static Path> {
    cell.get_or_init(|| std::env::var_os(var).map(PathBuf::from))
        .as_deref()
}

/// The OCR cache directory, if asked for.
pub fn ocr_dir() -> Option<&'static Path> {
    static D: OnceLock<Option<PathBuf>> = OnceLock::new();
    dir("OKRA_OCR_CACHE", &D)
}

/// The chart capture directory, if asked for.
pub fn chart_dir() -> Option<&'static Path> {
    static D: OnceLock<Option<PathBuf>> = OnceLock::new();
    dir("OKRA_CHART_CACHE", &D)
}

/// The cache file for reading `image` with `how` (method), `lang` and `dpi`.
fn ocr_file(dir: &Path, how: &str, lang: Lang, dpi: u32, image: &GrayImage) -> PathBuf {
    let mut h = blake3::Hasher::new();
    h.update(
        format!(
            "{how} {} {dpi} {} {}",
            lang.code(),
            image.width(),
            image.height()
        )
        .as_bytes(),
    );
    h.update(image.as_raw());
    let key = h.finalize().to_hex().to_string();
    dir.join(&key[..2]).join(format!("{key}.txt"))
}

/// A cached reading, if there is one.
pub fn ocr_load(how: &str, lang: Lang, dpi: u32, image: &GrayImage) -> Option<PageText> {
    let d = ocr_dir()?;
    read_text(&std::fs::read_to_string(ocr_file(d, how, lang, dpi, image)).ok()?)
}

/// Stores a reading (errors ignored: the cache is a convenience).
pub fn ocr_store(how: &str, lang: Lang, dpi: u32, image: &GrayImage, text: &PageText) {
    if let Some(d) = ocr_dir() {
        let f = ocr_file(d, how, lang, dpi, image);
        if let Some(p) = f.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        // Written aside, then renamed: parallel workers may store the same reading.
        let tmp = f.with_extension(format!("{}.part", std::process::id()));
        if std::fs::write(&tmp, write_text(text)).is_ok() {
            let _ = std::fs::rename(&tmp, &f);
        }
    }
}

/// A document's folder name in the chart capture: its folder and file stem
/// (`tests/corpus/us/US8676707.pdf` → `us_US8676707`), spaces as underscores.
pub fn doc_key(path: &Path) -> String {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let parent = path
        .parent()
        .and_then(|p| p.file_name())
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    format!("{parent}_{stem}").replace([' ', '/'], "_")
}

/// What chart detection was given for one sheet.
pub struct Sheet {
    pub image: GrayImage,
    pub text: PageText,
    pub lang: Lang,
    pub ink: u8,
    /// A patent drawing sheet (else an NPL figure, where only an obvious chart counts).
    pub patent: bool,
}

/// Saves sheet `index` (0-based) of document `doc`.
pub fn save_sheet(dir: &Path, doc: &str, index: usize, sheet: &Sheet) {
    let d = dir.join(doc);
    let _ = std::fs::create_dir_all(&d);
    let _ = sheet.image.save(d.join(format!("p{}.png", index + 1)));
    let meta = format!(
        "{} {} {}\n{}",
        sheet.lang.code(),
        sheet.ink,
        sheet.patent,
        write_text(&sheet.text)
    );
    let _ = std::fs::write(d.join(format!("p{}.txt", index + 1)), meta);
}

/// Loads a saved sheet (`p<N>.png` with its `p<N>.txt`).
pub fn load_sheet(png: &Path) -> Option<Sheet> {
    let image = image::open(png).ok()?.to_luma8();
    let meta = std::fs::read_to_string(png.with_extension("txt")).ok()?;
    let (head, rest) = meta.split_once('\n')?;
    let mut h = head.split(' ');
    let lang = Lang::from_code(h.next()?)?;
    let ink = h.next()?.parse().ok()?;
    let patent = h.next()? == "true";
    Some(Sheet {
        image,
        text: read_text(rest)?,
        lang,
        ink,
        patent,
    })
}

/// Separates the charts of one sheet in a `p<N>.vec` file.
const CHART_BREAK: &str = "\n%% okra-bench: next chart\n";

/// Saves the charts read from sheet `index`'s vector drawing (born-digital: not image
/// detection, so the bench takes them as found).
pub fn save_vector(dir: &Path, doc: &str, index: usize, charts: &[String]) {
    let d = dir.join(doc);
    let _ = std::fs::create_dir_all(&d);
    let _ = std::fs::write(
        d.join(format!("p{}.vec", index + 1)),
        charts.join(CHART_BREAK),
    );
}

/// The charts saved by `save_vector`.
pub fn load_vector(file: &Path) -> Option<Vec<String>> {
    let s = std::fs::read_to_string(file).ok()?;
    Some(s.split(CHART_BREAK).map(str::to_string).collect())
}

/// Saves a document's description (text pages, one per line) and its pages' markers and
/// first figure tags (`marker<TAB>figure`), after a line `pages N`.
pub fn save_doc(dir: &Path, doc: &str, description: &[String], pages: &[(String, Option<String>)]) {
    let d = dir.join(doc);
    let _ = std::fs::create_dir_all(&d);
    let mut out = format!("pages {}\n", pages.len());
    for (marker, figure) in pages {
        out += &format!("{marker}\t{}\n", figure.as_deref().unwrap_or(""));
    }
    for line in description {
        out += &line.replace('\n', " ");
        out.push('\n');
    }
    let _ = std::fs::write(d.join("doc.txt"), out);
}

/// A document's description and page markers (`save_doc`).
#[allow(clippy::type_complexity)]
pub fn load_doc(dir: &Path) -> Option<(Vec<String>, Vec<(String, Option<String>)>)> {
    let s = std::fs::read_to_string(dir.join("doc.txt")).ok()?;
    let mut lines = s.lines();
    let n: usize = lines.next()?.strip_prefix("pages ")?.parse().ok()?;
    let pages = (&mut lines)
        .take(n)
        .map(|l| {
            let (m, f) = l.split_once('\t').unwrap_or((l, ""));
            (m.to_string(), (!f.is_empty()).then(|| f.to_string()))
        })
        .collect();
    Some((lines.map(str::to_string).collect(), pages))
}

/// `text` in the line format.
pub fn write_text(text: &PageText) -> String {
    // The size, and Tesseract's confidence when there is one (`reread`).
    let mut out = match text.confidence {
        Some(c) => format!("{} {} {} {}\n", text.width, text.height, c.mean, c.low),
        None => format!("{} {}\n", text.width, text.height),
    };
    for p in &text.paragraphs {
        out += "P\n";
        for l in &p.lines {
            out += "L\n";
            for w in &l.words {
                let conf = w.style.conf.map(|c| format!(" {c}")).unwrap_or_default();
                out += &format!(
                    "{} {} {} {} {} {} {}{conf}\t{}\n",
                    w.x0,
                    w.y0,
                    w.x1,
                    w.y1,
                    w.style.size,
                    w.style.bold,
                    w.style.mono,
                    w.text.replace(['\n', '\t'], " ")
                );
            }
        }
    }
    out
}

/// The line format read back.
pub fn read_text(s: &str) -> Option<PageText> {
    let mut lines = s.lines();
    let mut head = lines.next()?.split(' ');
    let (w, h) = (head.next()?, head.next()?);
    let mut text = PageText {
        confidence: match (head.next(), head.next()) {
            (Some(m), Some(l)) => Some(crate::pipeline::ocr::Confidence {
                mean: m.parse().ok()?,
                low: l.parse().ok()?,
            }),
            _ => None,
        },
        width: w.parse().ok()?,
        height: h.parse().ok()?,
        paragraphs: Vec::new(),
    };
    for line in lines {
        match line {
            "P" => text.paragraphs.push(Paragraph::default()),
            "L" => text.paragraphs.last_mut()?.lines.push(Line::default()),
            _ => {
                let (nums, word) = line.split_once('\t')?;
                let f: Vec<&str> = nums.split(' ').collect();
                // An eighth field: the word's confidence (older caches have none).
                if f.len() != 7 && f.len() != 8 {
                    return None;
                }
                let n = |i: usize| f[i].parse::<f32>().ok();
                text.paragraphs
                    .last_mut()?
                    .lines
                    .last_mut()?
                    .words
                    .push(Word {
                        text: word.to_string(),
                        x0: n(0)?,
                        y0: n(1)?,
                        x1: n(2)?,
                        y1: n(3)?,
                        style: Style {
                            size: n(4)?,
                            bold: f[5] == "true",
                            mono: f[6] == "true",
                            conf: f.get(7).and_then(|c| c.parse().ok()),
                            ..Default::default()
                        },
                    });
            }
        }
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_text_survives_the_line_format() {
        let word = |t: &str, x: f32| Word {
            text: t.into(),
            x0: x,
            y0: 2.5,
            x1: x + 10.0,
            y1: 12.0,
            style: Style {
                size: 9.5,
                bold: true,
                mono: false,
                ..Default::default()
            },
        };
        let text = PageText {
            confidence: None,
            width: 100,
            height: 50,
            paragraphs: vec![
                Paragraph {
                    lines: vec![Line {
                        words: vec![word("Start", 1.0), word("a b", 20.0)],
                    }],
                },
                Paragraph {
                    lines: vec![
                        Line::default(),
                        Line {
                            words: vec![word("802", 40.0)],
                        },
                    ],
                },
            ],
        };
        assert_eq!(read_text(&write_text(&text)), Some(text));
    }

    #[test]
    fn documents_are_keyed_by_folder_and_name() {
        assert_eq!(
            doc_key(Path::new("tests/corpus/us/US8676707.pdf")),
            "us_US8676707"
        );
    }
}
