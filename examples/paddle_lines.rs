//! Trial tool (PLAN item 14, owner: PaddleOCR for the spots Tesseract reads badly — Greek,
//! formulas, symbols): reads line images with each PaddleOCR recogniser in MODELS (PP-OCRv5
//! English and Latin, PP-OCRv6 tiny and medium) and with Tesseract, and prints the readings
//! side by side.
//!
//! Usage: cargo run --release --example paddle_lines -- MODELS TESSDATA LINE.png...

use oar_ocr::prelude::*;
use okra::pipeline::ocr::{OcrEngine, tesseract::Tesseract};
use std::path::PathBuf;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [models, tessdata, images @ ..] = &args[..] else {
        anyhow::bail!("usage: paddle_lines MODELS TESSDATA LINE.png...");
    };
    let m = PathBuf::from(models);
    let det = m.join("pp-ocrv6_medium_det.onnx");
    let recs = [
        (
            "v5 en",
            "en_pp-ocrv5_mobile_rec.onnx",
            "ppocrv5_en_dict.txt",
        ),
        (
            "v5 latin",
            "latin_pp-ocrv5_mobile_rec.onnx",
            "ppocrv5_latin_dict.txt",
        ),
        ("v6 tiny", "pp-ocrv6_tiny_rec.onnx", "ppocrv6_tiny_dict.txt"),
        ("v6 medium", "pp-ocrv6_medium_rec.onnx", "ppocrv6_dict.txt"),
    ];
    let mut engines = Vec::new();
    for (name, rec, dict) in recs {
        engines.push((
            name,
            OAROCRBuilder::new(det.clone(), m.join(rec), m.join(dict)).build()?,
        ));
    }
    let mut tess = Tesseract::new(tessdata.as_ref(), "eng")?;
    for path in images {
        let img = image::open(path)?;
        println!("== {path}");
        let t = tess.recognize(&img.to_luma8(), 300)?;
        let text: Vec<String> = t
            .paragraphs
            .iter()
            .flat_map(|p| &p.lines)
            .map(|l| l.text())
            .collect();
        println!("  {:<10} {}", "tesseract", text.join(" / "));
        for (name, ocr) in &engines {
            let res = ocr.predict(vec![img.to_rgb8()])?;
            let text: Vec<String> = res
                .into_iter()
                .flat_map(|r| r.text_regions)
                .filter_map(|r| r.text.as_deref().map(str::to_string))
                .collect();
            println!("  {name:<10} {}", text.join(" / "));
        }
    }
    Ok(())
}
