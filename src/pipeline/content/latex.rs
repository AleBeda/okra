//! Lone display formulas read as LaTeX (PLAN 41, ADR-0203; `--latex`): PaddleOCR's formula
//! model PP-FormulaNet+ L (Apache-2.0), run through oar-ocr as PaddleOCR's text models are.
//! A formula region set apart by white space (`content::isolated`) is cropped from the page
//! and read twice, as cropped and enlarged with a wider margin; a reading is kept only when
//! the two agree and it is a formula (a relation or a structure, and a letter), not a page
//! number or an arrow. Measured on 458 lone formulas of the corpus (PLAN 41): the two views
//! agree on about 3 in 5, of which about 87% are right.
//!
//! The model is an add-on unpacked into the models directory (`formulanet/`), loaded on the
//! first formula and shared by the workers; without it, formulas keep their marker and OCR
//! text. Nothing of this runs without `--latex`.

use crate::addon::Addon;
use crate::pipeline::content::{formulas, isolated};
use crate::pipeline::ocr::Line;
use image::{GrayImage, Rgb, RgbImage, imageops};
use oar_ocr::predictors::{FormulaModelKind, FormulaRecognitionPredictor};
use std::path::Path;
use std::sync::{Mutex, OnceLock};

/// The add-on's directory inside the models directory.
pub const DIR: &str = "formulanet";
/// Its files: the model and its tokenizer.
pub(crate) const FILES: [&str; 2] = ["pp-formulanet_plus-l.onnx", "tokenizer.json"];

/// The add-on this okra reads with: `okra-formula-models-<VERSION>.zip`, on the release
/// tagged `formula-models-<VERSION>`; its number is in `formulanet/VERSION`. Raise it, and
/// publish the add-on again (`scripts/formulanet/package.sh`), only when the model changes.
pub const VERSION: u32 = 1;

/// The formula add-on (`addon`).
pub static ADDON: Addon = Addon {
    name: "formula",
    option: "--latex",
    dir: DIR,
    files: &FILES,
    version: VERSION,
    stem: "formula-models",
    size: "670 MB",
    done: "lone display formulas are now read as LaTeX",
    legacy: |_| None,
};

/// Whether the add-on is in `models`.
pub fn available(models: &Path) -> bool {
    ADDON.available(models)
}

/// Why `--latex` cannot read formulas with `models` (`Addon::problem`); None when the add-on
/// is in place.
pub fn problem(models: &Path) -> Option<Vec<String>> {
    ADDON.problem(models)
}

/// A lone formula read: its region's box on the page (pixels) and its LaTeX.
#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq)]
pub struct Read {
    pub bbox: [f32; 4],
    pub latex: String,
}

/// Each formula region's box: the extent of its words, number included.
pub fn boxes(blocks: &[&[Line]], regions: &formulas::Regions) -> Vec<[f32; 4]> {
    let mut out = vec![[f32::MAX, f32::MAX, f32::MIN, f32::MIN]; regions.numbers.len()];
    for (b, ls) in regions.region.iter().enumerate() {
        for (l, r) in ls.iter().enumerate() {
            let Some(r) = *r else { continue };
            for w in &blocks[b][l].words {
                let e = &mut out[r];
                e[0] = e[0].min(w.x0);
                e[1] = e[1].min(w.y0);
                e[2] = e[2].max(w.x1);
                e[3] = e[3].max(w.y1);
            }
        }
    }
    out
}

/// The page's lone formulas read (`--latex`): the formula regions of its text blocks, those
/// set apart by white space (`isolated`) cropped from `image` and read.
pub fn page(models: &Path, image: &GrayImage, blocks: &[&[Line]]) -> Vec<Read> {
    let regions = formulas::regions(blocks);
    let found: Vec<[f32; 4]> = boxes(blocks, &regions)
        .into_iter()
        .filter(|b| b[2] > b[0] && b[3] > b[1])
        .collect();
    let pixels: Vec<[u32; 4]> = found
        .iter()
        .map(|b| {
            let [x0, y0, x1, y1] = b.map(|v| v.max(0.0) as u32);
            [
                x0.min(image.width()),
                y0.min(image.height()),
                x1.min(image.width()),
                y1.min(image.height()),
            ]
        })
        .collect();
    let mut out = Vec::new();
    for (bbox, iso) in found.iter().zip(isolated::isolate(image, &pixels)) {
        let [x0, y0, x1, y1] = iso.crop;
        if !iso.lone() || x1 <= x0 || y1 <= y0 {
            continue;
        }
        let crop = imageops::crop_imm(image, x0, y0, x1 - x0, y1 - y0).to_image();
        let Some(latex) = read(models, &crop) else {
            // No add-on: no other formula of the page is read either.
            if !available(models) {
                break;
            }
            continue;
        };
        out.push(Read { bbox: *bbox, latex });
    }
    out
}

/// The LaTeX read for the region with box `bbox`: the reading whose box overlaps it most,
/// by more than half of the smaller box.
pub fn lookup<'a>(reads: &'a [Read], bbox: &[f32; 4]) -> Option<&'a str> {
    let area = |b: &[f32; 4]| (b[2] - b[0]).max(0.0) * (b[3] - b[1]).max(0.0);
    reads
        .iter()
        .map(|r| {
            let b = &r.bbox;
            let i = [
                b[0].max(bbox[0]),
                b[1].max(bbox[1]),
                b[2].min(bbox[2]),
                b[3].min(bbox[3]),
            ];
            (area(&i) / area(b).min(area(bbox)).max(1.0), r)
        })
        .filter(|(o, _)| *o > 0.5)
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, r)| r.latex.as_str())
}

/// The second view: the crop enlarged by 1.3 on a 30 px white margin.
fn enlarged(img: &RgbImage) -> RgbImage {
    let (w, h) = img.dimensions();
    let big = imageops::resize(
        img,
        w * 13 / 10,
        h * 13 / 10,
        imageops::FilterType::Triangle,
    );
    let mut out = RgbImage::from_pixel(big.width() + 60, big.height() + 60, Rgb([255; 3]));
    imageops::overlay(&mut out, &big, 30, 30);
    out
}

/// The LaTeX of the lone formula in `img` (its crop from the page), or None: no add-on, the
/// two views disagree, or the reading is no formula. The model is loaded on the first call
/// and shared; calls wait for each other. Without the add-on, it is looked for again at the
/// next formula, so one installed while okra runs is taken; an add-on that fails to load is
/// not tried again.
pub fn read(models: &Path, img: &GrayImage) -> Option<String> {
    let [a, b] = views(models, img)?;
    accept(&a, &b)
}

/// The two views' readings of `img`, as cropped and enlarged (`read`).
pub fn views(models: &Path, img: &GrayImage) -> Option<[String; 2]> {
    static READER: OnceLock<Mutex<FormulaRecognitionPredictor>> = OnceLock::new();
    static LOADING: Mutex<bool> = Mutex::new(false);
    if READER.get().is_none() {
        let mut failed = LOADING.lock().ok()?;
        if READER.get().is_none() {
            if *failed || !available(models) {
                return None;
            }
            let dir = models.join(DIR);
            match FormulaRecognitionPredictor::builder()
                .model_kind(FormulaModelKind::PPFormulaNet)
                .tokenizer_path(dir.join(FILES[1]))
                .build(dir.join(FILES[0]).as_path())
            {
                Ok(p) => {
                    let _ = READER.set(Mutex::new(p));
                }
                Err(_) => {
                    *failed = true;
                    return None;
                }
            }
        }
    }
    let rgb = image::DynamicImage::ImageLuma8(img.clone()).to_rgb8();
    let second = enlarged(&rgb);
    let reader = READER.get()?.lock().ok()?;
    let mut result = reader.predict(vec![rgb, second]).ok()?.formulas.into_iter();
    Some([result.next()?, result.next()?])
}

/// The reading kept from the two views' `a` and `b`: theirs when they agree and it is a
/// formula.
pub fn accept(a: &str, b: &str) -> Option<String> {
    let a = a.trim();
    (bare(a) == bare(b) && formula(a)).then(|| a.to_string())
}

/// Spacing and styling commands, which the two views set differently around the same
/// formula (`\quad(2)`, `\:{\scriptstyle(2)}`, `\eqno_{(1)}`).
const SPACING: [&str; 10] = [
    "\\qquad",
    "\\quad",
    "\\scriptstyle",
    "\\eqno_",
    "\\eqno",
    "\\:",
    "\\;",
    "\\,",
    "\\!",
    "~",
];

/// `latex` without spacing, styling, blanks and the braces that group nothing (`{(2)}`, not
/// a command's or script's argument): what the two views must share.
fn bare(latex: &str) -> String {
    let mut t = latex.to_string();
    for c in SPACING {
        t = t.replace(c, " ");
    }
    let mut out = String::new();
    // Of each open brace: whether it is kept.
    let mut open = Vec::new();
    for c in t.chars().filter(|c| !c.is_whitespace()) {
        let keep = match c {
            // A brace that is printed (`\{ … \}`).
            '{' | '}' if out.ends_with('\\') => true,
            '{' => {
                let argument = out
                    .ends_with(|p: char| p.is_alphabetic() || matches!(p, '_' | '^' | '}' | ']'));
                open.push(argument);
                argument
            }
            '}' => open.pop().unwrap_or(true),
            _ => true,
        };
        if keep {
            out.push(c);
        }
    }
    out
}

/// A formula picture's reading split from its printed number at the end (`… ,\quad(2)`,
/// `\eqno_{(1)}`): the formula, and the number if there is one.
pub fn numbered(latex: &str) -> (String, Option<String>) {
    let t = latex.trim_end();
    let Some(open) = t.rfind('(') else {
        return (t.to_string(), None);
    };
    let tail: String = t[open..]
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '{' | '}'))
        .collect();
    let n = tail.strip_prefix('(').and_then(|r| r.strip_suffix(')'));
    let digits = n.is_some_and(|n| {
        let d = n.trim_end_matches(|c: char| c.is_ascii_lowercase());
        !d.is_empty()
            && d.len() <= 4
            && d.chars().all(|c| c.is_ascii_digit())
            && n.len() - d.len() <= 1
    });
    // Only after spacing (the number set apart), not `f(2)` ending the formula.
    let mut head = t[..open].trim_end().to_string();
    let mut spaced = false;
    loop {
        let before = head.len();
        for c in SPACING.iter().chain(&["{", "_"]) {
            if let Some(h) = head.strip_suffix(c) {
                head = h.trim_end().to_string();
                spaced |= *c != "{" && *c != "_";
            }
        }
        if head.len() == before {
            break;
        }
    }
    if digits && spaced {
        (
            head.trim_end_matches(',').trim_end().to_string(),
            n.map(str::to_string),
        )
    } else {
        (t.to_string(), None)
    }
}

/// Relations, as LaTeX writes them.
const RELATIONS: &[&str] = &[
    "=",
    "<",
    ">",
    "\\leq",
    "\\geq",
    "\\le ",
    "\\ge ",
    "\\neq",
    "\\approx",
    "\\equiv",
    "\\simeq",
    "\\cong",
    "\\propto",
    "\\in",
    "\\leftarrow",
    "\\gets",
    "\\Leftrightarrow",
    "\\Longleftrightarrow",
    "\\subset",
    "\\subseteq",
    "\\ll",
    "\\gg",
    "\\to",
    "\\rightarrow",
    "\\Rightarrow",
    "\\mapsto",
];
/// Structures only a formula has.
const STRUCTURES: &[&str] = &[
    "\\frac",
    "\\sum",
    "\\int",
    "\\prod",
    "\\sqrt",
    "\\lim",
    "\\partial",
    "\\begin{matrix}",
    "\\begin{bmatrix}",
    "\\begin{pmatrix}",
    "\\begin{cases}",
    "^",
    "_",
];

/// Whether `latex` is a formula: a relation or a structure, a letter, and no runaway
/// repetition (a model's degenerate output: `\\ \\ \\ …`, `\quad\quad…`).
pub fn formula(latex: &str) -> bool {
    let shape =
        RELATIONS.iter().any(|r| latex.contains(r)) || STRUCTURES.iter().any(|s| latex.contains(s));
    // A letter outside the commands (`\rightarrow` alone has none).
    let mut letter = false;
    let mut in_command = false;
    for c in latex.chars() {
        if c == '\\' {
            in_command = true;
        } else if !c.is_ascii_alphabetic() {
            in_command = false;
        } else if !in_command {
            letter = true;
        }
    }
    // Commands written over and over: the same one more than 6 times in a row.
    let mut run = 0;
    let mut last = "";
    let mut runaway = false;
    for t in latex.split(['\\', ' ']).filter(|t| !t.is_empty()) {
        if t == last {
            run += 1;
            runaway |= run > 6;
        } else {
            run = 1;
            last = t;
        }
    }
    // Empty lines over and over (`\\ \\ \\`).
    let squeezed: String = latex.chars().filter(|c| !c.is_whitespace()).collect();
    runaway |= squeezed.contains(r"\\\\\\");
    shape && letter && !runaway && latex.chars().filter(|c| !c.is_whitespace()).count() >= 3
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formulas_are_kept_and_other_readings_not() {
        for f in [
            "\\frac{h}{H_{c}}\\geq1.",
            "y_{n}=\\sum_{i=0}^{N-1}a_{i}\\phi(x_{n})",
            "F=80-81^{\\circ}C.",
            "X2\\rightarrow Y2",
            "E(n)=X(2n)",
        ] {
            assert!(formula(f), "{f}");
        }
        for f in [
            "2",
            "15",
            "-6-1",
            "\\sim",
            "\\rightarrow",
            "\\xrightarrow{\\quad}",
            "\\begin{array}{c}\\\\ \\\\ \\\\ \\\\ \\\\ \\\\ \\\\ \\\\ \\\\ x=1\\end{array}",
        ] {
            assert!(!formula(f), "{f}");
        }
    }

    #[test]
    fn a_reading_is_found_by_its_box() {
        let reads = [Read {
            bbox: [100.0, 100.0, 400.0, 150.0],
            latex: "x=1".into(),
        }];
        assert_eq!(lookup(&reads, &[110.0, 98.0, 390.0, 152.0]), Some("x=1"));
        assert_eq!(lookup(&reads, &[100.0, 300.0, 400.0, 350.0]), None);
        assert_eq!(lookup(&[], &[100.0, 100.0, 400.0, 150.0]), None);
    }

    #[test]
    fn the_two_views_must_agree() {
        assert_eq!(
            accept(" E(n)=X(2n) ", "E(n)=X(2n)"),
            Some("E(n)=X(2n)".into())
        );
        assert_eq!(accept("E(n)=X(2n)", "E(n)=X(2m)"), None);
        assert_eq!(accept("2", "2"), None);
        // Spacing and the number's style aside, the same.
        assert_eq!(
            accept(
                "y(f)=H(f)\\quad s(f),\\quad{\\scriptstyle(2)}",
                "y(f)=H(f)\\:s(f),\\quad\\scriptstyle(2)"
            ),
            Some("y(f)=H(f)\\quad s(f),\\quad{\\scriptstyle(2)}".into())
        );
        // Not without scripts or arguments: another formula.
        assert_eq!(accept("x_{12}=y", "x_{1}2=y"), None);
        assert_eq!(accept("x_{2}=y", "x2=y"), None);
    }

    #[test]
    fn a_pictures_number_is_split_from_its_formula() {
        assert_eq!(
            numbered("s(t)=e^{j2\\pi f_{c}t},\\eqno_{(1)}"),
            ("s(t)=e^{j2\\pi f_{c}t}".into(), Some("1".into()))
        );
        assert_eq!(
            numbered("y_{2}(f)=G(f).\\quad{\\scriptstyle(3)}"),
            ("y_{2}(f)=G(f).".into(), Some("3".into()))
        );
        assert_eq!(numbered("y=f(2)"), ("y=f(2)".into(), None));
    }
}
