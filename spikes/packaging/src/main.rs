//! Packaging spike (throwaway). Renders one PDF page with pdfium, OCRs it with Tesseract
//! or PaddleOCR (oar-ocr), and writes an invisible text layer onto that page with lopdf.
//!
//! Usage:
//!   packaging-spike tess   IN.pdf PAGE TESSDATA_DIR LANG OUT.pdf
//!   packaging-spike paddle IN.pdf PAGE DET.onnx REC.onnx DICT.txt OUT.pdf
//! PAGE is 1-based. pdfium is loaded from the executable's directory, then the system.

use lopdf::{Document, Object, Stream, dictionary};
use pdfium_render::prelude::*;
use std::error::Error;
use std::path::Path;
use std::time::Instant;

const DPI: f32 = 300.0;
const GLYPHLESS_TTF: &[u8] = include_bytes!("../assets/glyphless.ttf");

/// A recognized word or line in image pixels (origin top-left).
struct Word {
    text: String,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
}

type Res<T> = Result<T, Box<dyn Error>>;

fn main() -> Res<()> {
    let a: Vec<String> = std::env::args().collect();
    let (input, page) = (Path::new(&a[2]), a[3].parse::<u16>()?);
    let t = Instant::now();
    let img = render(input, page)?;
    eprintln!("render: {}x{} in {:?}", img.width(), img.height(), t.elapsed());
    let t = Instant::now();
    let (words, out) = match a[1].as_str() {
        "tess" => (ocr_tesseract(&img, &a[4], &a[5])?, &a[6]),
        "paddle" => (ocr_paddle(&img, &a[4], &a[5], &a[6])?, &a[7]),
        _ => return Err("mode must be tess or paddle".into()),
    };
    eprintln!("ocr: {} boxes in {:?}", words.len(), t.elapsed());
    write_text_layer(input, page, &words, img.width(), img.height(), Path::new(out))?;
    eprintln!("wrote {out}");
    Ok(())
}

fn render(input: &Path, page: u16) -> Res<image::RgbImage> {
    let exe_dir = std::env::current_exe()?.parent().unwrap().to_path_buf();
    let pdfium = Pdfium::new(
        Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path(&exe_dir))
            .or_else(|_| Pdfium::bind_to_system_library())?,
    );
    let doc = pdfium.load_pdf_from_file(input, None)?;
    let p = doc.pages().get(page as i32 - 1)?;
    let w = (p.width().value * DPI / 72.0).round() as i32;
    let cfg = PdfRenderConfig::new().set_target_width(w);
    Ok(p.render_with_config(&cfg)?.as_image()?.into_rgb8())
}

fn ocr_tesseract(img: &image::RgbImage, tessdata: &str, lang: &str) -> Res<Vec<Word>> {
    let api = tesseract_rs::TesseractAPI::new();
    api.init(tessdata, lang)?;
    let (w, h) = (img.width() as i32, img.height() as i32);
    api.set_image(img.as_raw(), w, h, 3, 3 * w)?;
    api.set_source_resolution(DPI as i32)?;
    api.recognize()?;
    // TSV: level page block par line word left top width height conf text; level 5 = word.
    let tsv = api.get_tsv_text(0)?;
    Ok(tsv
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            if f.len() < 12 || f[0] != "5" || f[11].trim().is_empty() {
                return None;
            }
            let n = |i: usize| f[i].parse::<f32>().ok();
            let (x, y, bw, bh) = (n(6)?, n(7)?, n(8)?, n(9)?);
            Some(Word {
                text: f[11].to_string(),
                x0: x,
                y0: y,
                x1: x + bw,
                y1: y + bh,
            })
        })
        .collect())
}

fn ocr_paddle(img: &image::RgbImage, det: &str, rec: &str, dict: &str) -> Res<Vec<Word>> {
    let ocr = oar_ocr::oarocr::OAROCRBuilder::new(det, rec, dict).build()?;
    let results = ocr.predict(vec![img.clone()])?;
    Ok(results
        .into_iter()
        .flat_map(|r| r.text_regions)
        .filter_map(|r| {
            let b = &r.bounding_box;
            Some(Word {
                text: r.text?.to_string(),
                x0: b.x_min(),
                y0: b.y_min(),
                x1: b.x_max(),
                y1: b.y_max(),
            })
        })
        .collect())
}

/// Adds a Type0/Identity-H glyphless font (every CID → GID 1, blank glyph, width 500)
/// with a ToUnicode CMap mapping CID = UTF-16 code unit, then one invisible (Tr 3)
/// text object per word, horizontally scaled (Tz) to the word's box.
fn write_text_layer(
    input: &Path,
    page: u16,
    words: &[Word],
    img_w: u32,
    img_h: u32,
    out: &Path,
) -> Res<()> {
    let mut doc = Document::load(input)?;
    let page_id = *doc.get_pages().get(&(page as u32)).ok_or("no such page")?;
    let mb = doc
        .get_dictionary(page_id)?
        .get(b"MediaBox")?
        .as_array()?
        .iter()
        .map(|o| o.as_float().or_else(|_| o.as_i64().map(|i| i as f32)))
        .collect::<Result<Vec<f32>, _>>()?;
    let (ox, oy, pw, ph) = (mb[0], mb[1], mb[2] - mb[0], mb[3] - mb[1]);
    let (sx, sy) = (pw / img_w as f32, ph / img_h as f32);

    let font_file = doc.add_object(Stream::new(
        dictionary! { "Length1" => GLYPHLESS_TTF.len() as i64 },
        GLYPHLESS_TTF.to_vec(),
    ));
    let descriptor = doc.add_object(dictionary! {
        "Type" => "FontDescriptor", "FontName" => "GlyphLessFont", "Flags" => 5,
        "FontBBox" => vec![0.into(), 0.into(), 500.into(), 1000.into()],
        "ItalicAngle" => 0, "Ascent" => 1000, "Descent" => 0, "CapHeight" => 1000,
        "StemV" => 80, "FontFile2" => font_file,
    });
    let cid_to_gid = doc.add_object(Stream::new(
        dictionary! {},
        [0u8, 1].repeat(65536), // every CID → glyph 1
    ));
    let cid_font = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "CIDFontType2", "BaseFont" => "GlyphLessFont",
        "CIDSystemInfo" => dictionary! { "Registry" => Object::string_literal("Adobe"),
            "Ordering" => Object::string_literal("Identity"), "Supplement" => 0 },
        "FontDescriptor" => descriptor, "DW" => 500, "CIDToGIDMap" => cid_to_gid,
    });
    let to_unicode = doc.add_object(Stream::new(
        dictionary! {},
        b"/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\n\
endcodespacerange\n1 beginbfrange\n<0000> <FFFF> <0000>\nendbfrange\nendcmap\n\
CMapName currentdict /CMap defineresource pop\nend\nend\n"
            .to_vec(),
    ));
    let font = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type0", "BaseFont" => "GlyphLessFont",
        "Encoding" => "Identity-H", "DescendantFonts" => vec![cid_font.into()],
        "ToUnicode" => to_unicode,
    });

    // Text content: one BT/ET per word; font size = box height, Tz stretches to box width.
    let mut c = String::from("q\nBT\n3 Tr\n");
    for w in words {
        let units: Vec<u16> = w.text.encode_utf16().collect();
        if units.is_empty() {
            continue;
        }
        let size = ((w.y1 - w.y0) * sy).max(1.0);
        let natural = units.len() as f32 * 0.5 * size;
        let tz = 100.0 * (w.x1 - w.x0) * sx / natural;
        let (x, y) = (ox + w.x0 * sx, oy + ph - w.y1 * sy);
        let hex: String = units.iter().map(|u| format!("{u:04X}")).collect();
        c += &format!("/FOcr {size:.2} Tf {tz:.2} Tz 1 0 0 1 {x:.2} {y:.2} Tm <{hex}> Tj\n");
    }
    c += "ET\nQ\n";
    let content = doc.add_object(Stream::new(dictionary! {}, c.into_bytes()));
    // Wrap existing content in q/Q so its graphics state can't leak into ours.
    let pre = doc.add_object(Stream::new(dictionary! {}, b"q\n".to_vec()));
    let post = doc.add_object(Stream::new(dictionary! {}, b"Q\n".to_vec()));

    let page_dict = doc.get_dictionary(page_id)?.clone();
    let mut contents: Vec<Object> = match page_dict.get(b"Contents")? {
        Object::Array(a) => a.clone(),
        o => vec![o.clone()],
    };
    contents.insert(0, pre.into());
    contents.push(post.into());
    contents.push(content.into());

    // Resources may be inline or referenced; add /Font /FOcr.
    let res_id = match page_dict.get(b"Resources") {
        Ok(Object::Reference(id)) => *id,
        Ok(Object::Dictionary(d)) => doc.add_object(d.clone()),
        _ => doc.add_object(dictionary! {}),
    };
    let res = doc.get_object_mut(res_id)?.as_dict_mut()?;
    let mut fonts = match res.get(b"Font") {
        Ok(Object::Dictionary(d)) => d.clone(),
        _ => dictionary! {}, // (a referenced font dict would be dropped; fine for the spike)
    };
    fonts.set("FOcr", font);
    res.set("Font", fonts);

    let p = doc.get_object_mut(page_id)?.as_dict_mut()?;
    p.set("Contents", contents);
    p.set("Resources", res_id);
    doc.compress();
    doc.save(out)?;
    Ok(())
}
