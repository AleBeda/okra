//! Language decision (ADR-0021) for each PDF given, without OCRing the whole file; with
//! `--pages`, also each image page's OSD script and resulting page language.
//! Usage: cargo run --release --example lang_detect -- [--pages] FILE.pdf...
use okra::pipeline::{DPI, detect_language, engines::Engines, lang, raster};
use std::path::{Path, PathBuf};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let per_page = args.iter().any(|a| a == "--pages");
    let exe_dir = std::env::current_exe()?.parent().unwrap().to_path_buf();
    let up = exe_dir.parent().unwrap().to_path_buf();
    let mut engines = Engines::new(up.join("tessdata"), PathBuf::from("tests/models"));
    let pdfium = raster::bind_pdfium()?;
    for f in args.iter().filter(|a| !a.starts_with("--")) {
        let doc = raster::open(&pdfium, Path::new(f))?;
        let t = std::time::Instant::now();
        let d = detect_language(&doc, Path::new(f), &mut engines)?;
        let name: String = Path::new(f)
            .file_name()
            .unwrap()
            .to_string_lossy()
            .chars()
            .take(40)
            .collect();
        println!(
            "{name:40} {} {:.1}s  {}",
            d.lang,
            t.elapsed().as_secs_f32(),
            d.evidence.join("; ")
        );
        if per_page {
            for (i, page) in doc.pages().iter().enumerate() {
                if raster::has_visible_text(&page) {
                    continue;
                }
                let img = raster::render_gray(&page, DPI)?;
                let s = engines.script(&img, DPI);
                println!(
                    "  p{} {:?} → {}",
                    i + 1,
                    s,
                    lang::page_language(d.lang, i + 1, s)
                );
            }
        }
    }
    Ok(())
}
