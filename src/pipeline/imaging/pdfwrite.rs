//! Writes the invisible OCR text layer into a PDF with lopdf (ADR-0012, ADR-0023).
//!
//! The layer uses a Type0/Identity-H font whose CIDs are UTF-16 code units, mapped to one
//! blank glyph and back to Unicode through a ToUnicode CMap, so it works for every script.
//! Text is written in reading order (paragraph, line, word), so copy and paste and text
//! extraction follow the OCR reading order.

use crate::pipeline::imaging::raster::TextMask;
use crate::pipeline::ocr::PageText;
use anyhow::{Context, Result, bail};
use lopdf::content::Content;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};
use std::path::Path;

const GLYPHLESS_TTF: &[u8] = include_bytes!("../../../assets/glyphless.ttf");
/// Resource name of our font; unusual enough not to clash with existing fonts.
const FONT_NAME: &str = "OkraGlyphless";
/// Glyph advance of the glyphless font, in text space units per 1000 (font /DW).
const GLYPH_WIDTH: f32 = 500.0;

/// What to write on one page.
pub struct Layer<'a> {
    /// 1-based page number.
    pub page: u32,
    pub text: &'a PageText,
    /// Boxes (PDF points) of edit marks drawn as text, to redraw as lines (ADR-0037).
    pub marks: &'a [[f32; 4]],
    /// The page's own visible text as stencils (overlay pages, ADR-0040): all its text is
    /// removed and these are drawn instead, so only the layer is text.
    pub masks: &'a [TextMask],
    /// Printed line numbers as stencils, their text already removed (born-digital pages with
    /// `--reorder-pdf`, ADR-0107): drawn, the page's other text kept.
    pub numbers: &'a [TextMask],
    /// A new page image and its size in points (a straightened scan, ADR-0059): it
    /// replaces the page's content, at that size.
    pub page_image: Option<(&'a Bilevel, (f32, f32))>,
    /// Clockwise degrees to turn the page as shown (a landscape drawing read upright,
    /// ADR-0020): added to its `/Rotate`; the text layer is in the turned page's frame.
    pub rotate: u32,
    /// Text read with the page turned clockwise by these degrees, in that frame, the page shown
    /// as it was: laid along the printed words (a sideways drawing under an upright header).
    pub sideways: Option<(&'a PageText, u32)>,
}

/// Copies `input` to `output`, adding a text layer to each listed page. Old invisible
/// text on those pages (earlier OCR) is removed first (ADR-0002); edit marks drawn as
/// text are redrawn as lines, so they stay visible but are no text (ADR-0037).
/// Returns on how many pages printed line numbers (`Layer::numbers`) were taken out.
pub fn write(input: &Path, layers: &[Layer], output: &Path) -> Result<usize> {
    // Nothing to add (all pages born-digital): the file stays as it is (ADR-0015).
    if layers.is_empty() {
        std::fs::copy(input, output)
            .with_context(|| format!("cannot write {}", output.display()))?;
        return Ok(0);
    }
    let mut numbered = 0;
    let mut doc =
        Document::load(input).with_context(|| format!("cannot parse {}", input.display()))?;
    let font = add_font(&mut doc);
    let pages = doc.get_pages();
    for layer in layers {
        let page_id = *pages.get(&layer.page).context("page number out of range")?;
        if let Some((img, size)) = layer.page_image {
            replace_page(&mut doc, page_id, img, size)?;
        }
        if layer.rotate != 0 {
            let now = inherited(&doc, page_id, b"Rotate")
                .and_then(|o| o.as_i64().ok())
                .unwrap_or(0);
            let page = doc.get_object_mut(page_id)?.as_dict_mut()?;
            page.set("Rotate", (now + layer.rotate as i64).rem_euclid(360));
        }
        let overlay = !layer.masks.is_empty();
        strip_text(&mut doc, page_id, !layer.marks.is_empty(), overlay)?;
        // Line numbers: drawn as stencils only where their text could be taken out.
        let numbers: Vec<TextMask> = if layer.numbers.is_empty() {
            Vec::new()
        } else {
            let boxes: Vec<[f32; 4]> = layer.numbers.iter().map(|m| m.bbox).collect();
            let hit = strip_at(&mut doc, page_id, &boxes)?;
            layer
                .numbers
                .iter()
                .zip(hit)
                .filter(|(_, h)| *h)
                .map(|(m, _)| m.clone())
                .collect()
        };
        numbered += usize::from(!numbers.is_empty());
        if !layer.marks.is_empty() || overlay || !numbers.is_empty() {
            let masks = [layer.masks, &numbers[..]].concat();
            draw_overlay(&mut doc, page_id, layer.marks, &masks)?;
        }
        add_layer(&mut doc, page_id, font, layer.text, 0)?;
        if let Some((text, turn)) = layer.sideways {
            add_layer(&mut doc, page_id, font, text, turn)?;
        }
    }
    add_marker(&mut doc)?;
    doc.compress();
    doc.save(output)
        .with_context(|| format!("cannot write {}", output.display()))?;
    Ok(numbered)
}

/// Whether a PDF is digitally signed (a signature dictionary's `/ByteRange`): rewriting it
/// would break the signature, so `turn_sheets` leaves its born-digital sheets (PLAN 20).
pub fn is_signed(path: &Path) -> bool {
    std::fs::read(path).is_ok_and(|b| b.windows(10).any(|w| w == b"/ByteRange"))
}

/// A page's new image as the PDF holds it (ADR-0059): 1 bit a pixel, ink below mid-grey (scans
/// are bilevel anyway), compressed. Made by the page's worker: the grey image is 8 MB, and
/// every page's is kept until the file is written.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Bilevel {
    width: u32,
    height: u32,
    /// Whether `data` is compressed: not if that makes it no smaller.
    flate: bool,
    /// Saved apart (`resume`).
    #[serde(skip)]
    pub data: Vec<u8>,
}

impl Bilevel {
    pub fn new(img: &image::GrayImage) -> Bilevel {
        let (width, height) = img.dimensions();
        let stride = width.div_ceil(8) as usize;
        let mut bits = vec![0u8; stride * height as usize];
        for (y, row) in img.rows().enumerate() {
            for (x, p) in row.enumerate() {
                // 1 = white in DeviceGray.
                if p.0[0] >= 128 {
                    bits[y * stride + x / 8] |= 0x80 >> (x % 8);
                }
            }
        }
        let mut stream = Stream::new(Dictionary::new(), bits);
        // An error leaves it as it is, as `Document::compress` does.
        let _ = stream.compress();
        Bilevel {
            width,
            height,
            flate: stream.dict.has(b"Filter"),
            data: stream.content,
        }
    }
}

/// Replaces a page's content with `img` filling a page of `size` points (ADR-0059): a new
/// media box, no crop box or rotation, the image and nothing else; the text layer comes after.
fn replace_page(
    doc: &mut Document,
    page_id: ObjectId,
    img: &Bilevel,
    size: (f32, f32),
) -> Result<()> {
    let mut image = Stream::new(
        dictionary! {
            "Type" => "XObject",
            "Subtype" => "Image",
            "Width" => img.width as i64,
            "Height" => img.height as i64,
            "ColorSpace" => "DeviceGray",
            "BitsPerComponent" => 1,
        },
        img.data.clone(),
    );
    if img.flate {
        image.dict.set("Filter", "FlateDecode");
    }
    let image_id = doc.add_object(image);
    let content = format!("q {} 0 0 {} 0 0 cm /OkraPage Do Q\n", size.0, size.1);
    let content_id = doc.add_object(Stream::new(dictionary! {}, content.into_bytes()));
    let page = doc.get_object_mut(page_id)?.as_dict_mut()?;
    page.set(
        "MediaBox",
        vec![
            0.into(),
            0.into(),
            Object::Real(size.0),
            Object::Real(size.1),
        ],
    );
    for key in [
        &b"CropBox"[..],
        b"TrimBox",
        b"BleedBox",
        b"ArtBox",
        b"Rotate",
        b"UserUnit",
    ] {
        page.remove(key);
    }
    page.set("Contents", content_id);
    page.set(
        "Resources",
        dictionary! { "XObject" => dictionary! { "OkraPage" => image_id } },
    );
    Ok(())
}

/// Info dictionary key that marks a file okra wrote (ADR-0007), with the version as value.
pub const MARKER: &[u8] = b"OkraVersion";

/// Sets `/OkraVersion (x.y.z)` in the document's Info dictionary (creating it if needed).
fn add_marker(doc: &mut Document) -> Result<()> {
    let value = Object::string_literal(crate::version::VERSION);
    match doc.trailer.get(b"Info").ok().cloned() {
        Some(Object::Reference(id)) => doc.get_dictionary_mut(id)?.set(MARKER, value),
        Some(Object::Dictionary(mut d)) => {
            d.set(MARKER, value);
            doc.trailer.set("Info", d);
        }
        _ => {
            let id = doc.add_object(dictionary! { MARKER => value });
            doc.trailer.set("Info", id);
        }
    }
    Ok(())
}

/// True if the PDF in `bytes` is okra's output: it carries okra's marker, or okra's text
/// layer. okra writes the Info dictionary uncompressed, so the key usually appears
/// literally. But another program saving the file may drop it: Acrobat rewrites the Info
/// dictionary from the XMP metadata when the file has any (a PDF/A original, partly
/// scanned: EP4290319B1 saved with a comment lost the key and was OCR'd again). The text
/// layer's font, `/OkraGlyphless`, stays in the pages' resources. Either may also be moved
/// into a compressed object stream, where only reading the PDF finds it. Files without
/// object streams are not parsed: there the literal search is enough.
pub fn marked(bytes: &[u8]) -> bool {
    let contains = |needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
    let key = [b"/".as_slice(), MARKER].concat();
    let font = [b"/", FONT_NAME.as_bytes()].concat();
    if contains(&key) || contains(&font) {
        return true;
    }
    if !contains(b"/ObjStm") {
        return false;
    }
    let Ok(doc) = Document::load_mem(bytes) else {
        return false;
    };
    let info = match doc.trailer.get(b"Info") {
        Ok(Object::Reference(id)) => doc.get_dictionary(*id).ok(),
        Ok(Object::Dictionary(d)) => Some(d),
        _ => None,
    };
    info.is_some_and(|d| d.has(MARKER))
        || doc.get_pages().values().any(|&page| {
            doc.get_page_fonts(page)
                .is_ok_and(|fonts| fonts.contains_key(FONT_NAME.as_bytes()))
        })
}

fn add_font(doc: &mut Document) -> ObjectId {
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
    // Every CID maps to glyph 1, the blank glyph.
    let cid_to_gid = doc.add_object(Stream::new(dictionary! {}, [0u8, 1].repeat(65536)));
    let cid_font = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "CIDFontType2", "BaseFont" => "GlyphLessFont",
        "CIDSystemInfo" => dictionary! {
            "Registry" => Object::string_literal("Adobe"),
            "Ordering" => Object::string_literal("Identity"), "Supplement" => 0,
        },
        "FontDescriptor" => descriptor, "DW" => GLYPH_WIDTH as i64, "CIDToGIDMap" => cid_to_gid,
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
    doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type0", "BaseFont" => "GlyphLessFont",
        "Encoding" => "Identity-H", "DescendantFonts" => vec![cid_font.into()],
        "ToUnicode" => to_unicode,
    })
}

/// Removes text-showing operators drawn in render mode 3 (invisible), i.e. old OCR layers.
/// Leaves the content untouched if there are none or the content can't be parsed.
/// Removes invisible text (earlier OCR), with `marks` text drawn in the mark colour, and
/// with `all` every text.
fn strip_text(doc: &mut Document, page_id: ObjectId, marks: bool, all: bool) -> Result<()> {
    let Ok(content) = Content::decode(&doc.get_page_content(page_id)) else {
        return Ok(()); // unparsable content (e.g. odd inline images): keep it as is
    };
    let (kept, removed) = filter_text(content.operations, marks || all, all);
    if removed {
        let bytes = Content { operations: kept }.encode()?;
        doc.change_page_content(page_id, bytes)?;
    }
    Ok(())
}

/// Drops Tj/TJ/'/" operators issued while the text render mode is 3, and with `marks`
/// while the fill colour (`rg`/`g`) is the edit-mark colour. Both are part of the graphics
/// state, so they follow q/Q.
fn filter_text(
    ops: Vec<lopdf::content::Operation>,
    marks: bool,
    all: bool,
) -> (Vec<lopdf::content::Operation>, bool) {
    // (render mode, fill is the mark colour)
    let mut state = (0, false);
    let mut stack = Vec::new();
    let mut removed = false;
    let number = |o: &Object| {
        o.as_float()
            .ok()
            .or_else(|| o.as_i64().ok().map(|i| i as f32))
    };
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let kept = ops
        .into_iter()
        .filter(|op| {
            match op.operator.as_str() {
                "q" => stack.push(state),
                "Q" => state = stack.pop().unwrap_or((0, false)),
                "Tr" => {
                    state.0 = op
                        .operands
                        .first()
                        .and_then(|o| o.as_i64().ok())
                        .unwrap_or(0)
                }
                "rg" => {
                    let c: Vec<f32> = op.operands.iter().filter_map(number).collect();
                    state.1 = c.len() == 3
                        && crate::pipeline::imaging::raster::is_mark_rgb(
                            byte(c[0]),
                            byte(c[1]),
                            byte(c[2]),
                        );
                }
                "g" | "k" | "sc" | "scn" | "cs" => state.1 = false,
                "Tj" | "TJ" | "'" | "\"" if all || state.0 == 3 || (marks && state.1) => {
                    removed = true;
                    return false;
                }
                _ => {}
            }
            true
        })
        .collect();
    (kept, removed)
}

/// A PDF matrix [a b c d e f]; points are row vectors (p' = p × M).
type Matrix = [f32; 6];

const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// `m` × `n`: first `m`, then `n`.
fn mul(m: Matrix, n: Matrix) -> Matrix {
    [
        m[0] * n[0] + m[1] * n[2],
        m[0] * n[1] + m[1] * n[3],
        m[2] * n[0] + m[3] * n[2],
        m[2] * n[1] + m[3] * n[3],
        m[4] * n[0] + m[5] * n[2] + n[4],
        m[4] * n[1] + m[5] * n[3] + n[5],
    ]
}

/// Removes the text-showing operators whose text origin lies in one of `boxes` (left,
/// bottom, right, top in user space, widened by a point): a born-digital page's printed line
/// numbers (ADR-0107). Everything else stays as it was, byte for byte in meaning: the text
/// matrix and the transformation matrix are followed only to place each operator. An
/// operator followed on its line by more text without a new position is kept, as removing
/// it would shift that text. Top-level content only. Returns per box whether its text went.
fn strip_at(doc: &mut Document, page_id: ObjectId, boxes: &[[f32; 4]]) -> Result<Vec<bool>> {
    let mut hit = vec![false; boxes.len()];
    let Ok(content) = Content::decode(&doc.get_page_content(page_id)) else {
        return Ok(hit);
    };
    let ops = content.operations;
    let num = |o: &Object| {
        o.as_float()
            .ok()
            .or_else(|| o.as_i64().ok().map(|i| i as f32))
    };
    let nums = |op: &lopdf::content::Operation| -> Vec<f32> {
        op.operands.iter().filter_map(num).collect()
    };
    // Per show operator: its index, its origin, and whether the text after it on the line
    // (within the text object) starts at a new position.
    let mut shows: Vec<(usize, (f32, f32), bool)> = Vec::new();
    let (mut ctm, mut stack) = (IDENTITY, Vec::new());
    let (mut tm, mut tlm, mut leading) = (IDENTITY, IDENTITY, 0.0f32);
    let mut placed = true; // a new position since the last show
    for (i, op) in ops.iter().enumerate() {
        let next_line = |tlm: &mut Matrix, tm: &mut Matrix, tx: f32, ty: f32| {
            *tlm = mul([1.0, 0.0, 0.0, 1.0, tx, ty], *tlm);
            *tm = *tlm;
        };
        match op.operator.as_str() {
            "q" => stack.push(ctm),
            "Q" => ctm = stack.pop().unwrap_or(IDENTITY),
            "cm" => {
                if let [a, b, c, d, e, f] = nums(op)[..] {
                    ctm = mul([a, b, c, d, e, f], ctm);
                }
            }
            "BT" => {
                (tm, tlm, placed) = (IDENTITY, IDENTITY, true);
            }
            "ET" => {
                if let Some(last) = shows.last_mut() {
                    last.2 = true;
                }
            }
            "Tm" => {
                if let [a, b, c, d, e, f] = nums(op)[..] {
                    (tm, tlm, placed) = ([a, b, c, d, e, f], [a, b, c, d, e, f], true);
                }
            }
            "Td" | "TD" => {
                if let [tx, ty] = nums(op)[..] {
                    if op.operator == "TD" {
                        leading = -ty;
                    }
                    next_line(&mut tlm, &mut tm, tx, ty);
                    placed = true;
                }
            }
            "TL" => leading = nums(op).first().copied().unwrap_or(leading),
            "T*" => {
                next_line(&mut tlm, &mut tm, 0.0, -leading);
                placed = true;
            }
            "Tj" | "TJ" | "'" | "\"" => {
                if op.operator != "Tj" && op.operator != "TJ" {
                    next_line(&mut tlm, &mut tm, 0.0, -leading);
                    placed = true;
                }
                if let Some(last) = shows.last_mut() {
                    last.2 |= placed;
                }
                let o = mul(tm, ctm);
                shows.push((i, (o[4], o[5]), false));
                placed = false;
            }
            _ => {}
        }
    }
    if let Some(last) = shows.last_mut() {
        last.2 = true;
    }
    let mut drop = vec![false; ops.len()];
    for (i, (x, y), free) in shows {
        let inside = boxes
            .iter()
            .position(|&[l, b, r, t]| x >= l - 1.0 && x <= r + 1.0 && y >= b - 1.0 && y <= t + 1.0);
        if let (Some(k), true) = (inside, free) {
            drop[i] = true;
            hit[k] = true;
        }
    }
    if !drop.contains(&true) {
        return Ok(hit);
    }
    // `'` moves to the next line before showing, `"` also sets the spacing: those effects stay.
    let mut kept = Vec::with_capacity(ops.len());
    for (op, gone) in ops.into_iter().zip(drop) {
        if !gone {
            kept.push(op);
            continue;
        }
        use lopdf::content::Operation;
        if op.operator == "\"" && op.operands.len() == 3 {
            kept.push(Operation::new("Tw", vec![op.operands[0].clone()]));
            kept.push(Operation::new("Tc", vec![op.operands[1].clone()]));
        }
        if op.operator == "'" || op.operator == "\"" {
            kept.push(Operation::new("T*", vec![]));
        }
    }
    doc.change_page_content(page_id, Content { operations: kept }.encode()?)?;
    Ok(hit)
}

/// Mark colour for redrawn crosses: edrex's `#c0c0f0`.
const MARK_RGB: [f32; 3] = [0.7529, 0.7529, 0.9412];

/// After the page's content (wrapped in q/Q): the text stencils in black, each image
/// mask stretched over its box, and a cross (two diagonals) in the mark colour in each
/// mark box.
fn draw_overlay(
    doc: &mut Document,
    page_id: ObjectId,
    marks: &[[f32; 4]],
    masks: &[TextMask],
) -> Result<()> {
    let mut c = String::from("Q q 0 g\n");
    let mut xobjects = Dictionary::new();
    for (i, m) in masks.iter().enumerate() {
        let id = doc.add_object(Stream::new(
            dictionary! {
                "Type" => "XObject",
                "Subtype" => "Image",
                "ImageMask" => true,
                "Width" => m.width as i64,
                "Height" => m.height as i64,
                "BitsPerComponent" => 1,
            },
            m.bits.clone(),
        ));
        let name = format!("OkraText{i}");
        xobjects.set(name.as_bytes(), id);
        let [l, b, r, t] = m.bbox;
        c += &format!(
            "q {:.3} 0 0 {:.3} {l:.3} {b:.3} cm /{name} Do Q\n",
            r - l,
            t - b
        );
    }
    if !masks.is_empty() {
        let mut resources = inherited(doc, page_id, b"Resources")
            .and_then(|r| resolve(doc, r).as_dict().ok())
            .cloned()
            .unwrap_or_default();
        let mut existing: Dictionary = resources
            .get(b"XObject")
            .ok()
            .and_then(|x| resolve(doc, x).as_dict().ok())
            .cloned()
            .unwrap_or_default();
        for (k, v) in xobjects.iter() {
            existing.set(k.clone(), v.clone());
        }
        resources.set("XObject", existing);
        doc.get_object_mut(page_id)?
            .as_dict_mut()?
            .set("Resources", resources);
    }
    let [r, g, b] = MARK_RGB;
    c += &format!("{r} {g} {b} RG 1 J 1.2 w\n");
    for [x0, y0, x1, y1] in marks {
        // Inset a little: a glyph box has side bearings.
        let (dx, dy) = ((x1 - x0) * 0.1, (y1 - y0) * 0.1);
        let (a, bb, cc, d) = (x0 + dx, y0 + dy, x1 - dx, y1 - dy);
        c += &format!("{a:.2} {bb:.2} m {cc:.2} {d:.2} l {a:.2} {d:.2} m {cc:.2} {bb:.2} l S\n");
    }
    c += "Q\n";
    let old = doc.get_page_content(page_id);
    let mut bytes = b"q\n".to_vec();
    bytes.extend_from_slice(&old);
    bytes.extend_from_slice(b"\n");
    bytes.extend_from_slice(c.as_bytes());
    doc.change_page_content(page_id, bytes)?;
    Ok(())
}

/// Looks up a page attribute, following /Parent for inheritable ones.
fn inherited<'a>(doc: &'a Document, page_id: ObjectId, key: &[u8]) -> Option<&'a Object> {
    let mut dict = doc.get_dictionary(page_id).ok()?;
    loop {
        if let Ok(v) = dict.get(key) {
            return Some(v);
        }
        dict = doc
            .get_dictionary(dict.get(b"Parent").ok()?.as_reference().ok()?)
            .ok()?;
    }
}

fn resolve<'a>(doc: &'a Document, o: &'a Object) -> &'a Object {
    match o {
        Object::Reference(id) => doc.get_object(*id).unwrap_or(o),
        _ => o,
    }
}

fn number(o: &Object) -> Option<f32> {
    o.as_float()
        .ok()
        .or_else(|| o.as_i64().ok().map(|i| i as f32))
}

/// The visible page box (CropBox, else MediaBox) as [x0, y0, x1, y1].
fn page_box(doc: &Document, page_id: ObjectId) -> Result<[f32; 4]> {
    let b = inherited(doc, page_id, b"CropBox")
        .or_else(|| inherited(doc, page_id, b"MediaBox"))
        .context("page has no MediaBox")?;
    let v: Vec<f32> = resolve(doc, b)
        .as_array()?
        .iter()
        .filter_map(|o| number(resolve(doc, o)))
        .collect();
    if v.len() != 4 {
        bail!("malformed page box");
    }
    Ok([
        v[0].min(v[2]),
        v[1].min(v[3]),
        v[0].max(v[2]),
        v[1].max(v[3]),
    ])
}

/// Matrix from displayed page space (the rendered image's orientation, origin bottom-left,
/// in points) to user space, for a page box and a /Rotate value (clockwise degrees).
/// Returns the matrix and the displayed width and height.
fn display_to_user(b: [f32; 4], rotate: i64) -> ([f32; 6], f32, f32) {
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    match rotate.rem_euclid(360) {
        90 => ([0.0, 1.0, -1.0, 0.0, b[0] + w, b[1]], h, w),
        180 => ([-1.0, 0.0, 0.0, -1.0, b[0] + w, b[1] + h], w, h),
        270 => ([0.0, -1.0, 1.0, 0.0, b[0], b[1] + h], h, w),
        _ => ([1.0, 0.0, 0.0, 1.0, b[0], b[1]], w, h),
    }
}

/// Adds `text` as the page's invisible layer; `turn`: the text's frame is the page as shown,
/// turned clockwise by these degrees.
fn add_layer(
    doc: &mut Document,
    page_id: ObjectId,
    font: ObjectId,
    text: &PageText,
    turn: u32,
) -> Result<()> {
    let rotate = inherited(doc, page_id, b"Rotate")
        .and_then(|o| resolve(doc, o).as_i64().ok())
        .unwrap_or(0);
    let (m, dw, dh) = display_to_user(page_box(doc, page_id)?, rotate + i64::from(turn));
    let content = layer_content(text, m, dw, dh);

    let layer = doc.add_object(Stream::new(dictionary! {}, content.into_bytes()));
    // Wrap the existing content in q/Q so its graphics state can't leak into the layer.
    let pre = doc.add_object(Stream::new(dictionary! {}, b"q\n".to_vec()));
    let post = doc.add_object(Stream::new(dictionary! {}, b"Q\n".to_vec()));
    let page = doc.get_dictionary(page_id)?;
    let mut contents: Vec<Object> = match page.get(b"Contents").map(|c| resolve(doc, c)) {
        Ok(Object::Array(a)) => a.clone(),
        Ok(_) => vec![page.get(b"Contents")?.clone()],
        Err(_) => vec![],
    };
    contents.insert(0, pre.into());
    contents.push(post.into());
    contents.push(layer.into());

    // Give the page its own resource dictionary (a copy of the inherited or referenced
    // one) with our font added.
    let mut resources = inherited(doc, page_id, b"Resources")
        .and_then(|r| resolve(doc, r).as_dict().ok())
        .cloned()
        .unwrap_or_default();
    let mut fonts: Dictionary = resources
        .get(b"Font")
        .ok()
        .and_then(|f| resolve(doc, f).as_dict().ok())
        .cloned()
        .unwrap_or_default();
    fonts.set(FONT_NAME, font);
    resources.set("Font", fonts);

    let page = doc.get_object_mut(page_id)?.as_dict_mut()?;
    page.set("Contents", contents);
    page.set("Resources", resources);
    Ok(())
}

/// Content stream for the layer. Each word is positioned at its box, with font size =
/// line height and horizontal scaling (Tz) stretching it to the box width. Words except
/// the last of a line carry a trailing space that spans the gap to the next word, so
/// extracted text has spaces.
/// One text piece: `text` at (x, y) with font size `size`, horizontally scaled (Tz) to
/// `width`.
fn piece(text: &str, x: f32, width: f32, y: f32, size: f32) -> String {
    let units: Vec<u16> = text.encode_utf16().collect();
    let natural = units.len() as f32 * GLYPH_WIDTH / 1000.0 * size;
    let tz = 100.0 * width.max(0.1) / natural;
    let hex: String = units.iter().map(|u| format!("{u:04X}")).collect();
    format!("{tz:.2} Tz 1 0 0 1 {x:.2} {y:.2} Tm <{hex}> Tj\n")
}

fn layer_content(text: &PageText, m: [f32; 6], dw: f32, dh: f32) -> String {
    let (sx, sy) = (dw / text.width as f32, dh / text.height as f32);
    let mut c = format!(
        "q\n{} {} {} {} {} {} cm\nBT\n3 Tr\n",
        m[0], m[1], m[2], m[3], m[4], m[5]
    );
    for line in text.paragraphs.iter().flat_map(|p| &p.lines) {
        let (Some(top), Some(bottom)) = (
            line.words.iter().map(|w| w.y0).reduce(f32::min),
            line.words.iter().map(|w| w.y1).reduce(f32::max),
        ) else {
            continue;
        };
        let size = ((bottom - top) * sy).max(1.0);
        c += &format!("/{FONT_NAME} {size:.2} Tf\n");
        let y = dh - bottom * sy;
        for (i, w) in line.words.iter().enumerate() {
            // The word's letters fill exactly its box, then a space fills the gap to the next
            // word: viewers that size character boxes by glyph advance (pdfium: Chrome, Edge)
            // highlight the whole word, and extraction still gives "word word".
            c += &piece(&w.text, w.x0 * sx, (w.x1 - w.x0) * sx, y, size);
            if let Some(n) = line.words.get(i + 1) {
                c += &piece(" ", w.x1 * sx, (n.x0 - w.x1) * sx, y, size);
            }
        }
    }
    c += "ET\nQ\n";
    c
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::ocr::{Line, Paragraph, Word};
    use lopdf::content::Operation;

    /// A one-page PDF with okra's marker, saved plainly or with compressed object streams
    /// (as another program may save it again).
    fn marked_pdf(object_streams: bool) -> Vec<u8> {
        okra_pdf(object_streams, true)
    }

    /// A one-page PDF, with okra's marker or without it (dropped by another program), and
    /// okra's text-layer font in the page's resources when the marker is missing.
    fn okra_pdf(object_streams: bool, marker: bool) -> Vec<u8> {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let font = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type0" });
        let resources = if marker {
            dictionary! {}
        } else {
            dictionary! { "Font" => dictionary! { FONT_NAME => font } }
        };
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
            "Resources" => resources,
        });
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages", "Kids" => vec![page_id.into()], "Count" => 1,
            }),
        );
        let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalog);
        if marker {
            add_marker(&mut doc).unwrap();
        }
        let mut out = Vec::new();
        let options = lopdf::SaveOptions::builder()
            .use_object_streams(object_streams)
            .use_xref_streams(object_streams)
            .compression_level(6)
            .build();
        doc.save_with_options(&mut out, options).unwrap();
        out
    }

    #[test]
    fn the_marker_is_found_also_in_a_compressed_object_stream() {
        let plain = marked_pdf(false);
        assert!(marked(&plain));
        let packed = marked_pdf(true);
        let key = b"/OkraVersion";
        assert!(
            !packed.windows(key.len()).any(|w| w == key),
            "the marker is hidden in the object stream"
        );
        assert!(marked(&packed), "found by reading the PDF");
        assert!(!marked(b"%PDF-1.4 no marker /ObjStm"));
    }

    #[test]
    fn okras_text_layer_is_recognised_when_the_marker_was_dropped() {
        // Acrobat rewrites the Info dictionary from the XMP metadata on saving a file that
        // has any, dropping okra's key; the text layer's font stays.
        assert!(marked(&okra_pdf(false, false)));
        let packed = okra_pdf(true, false);
        let font = [b"/", FONT_NAME.as_bytes()].concat();
        assert!(
            !packed.windows(font.len()).any(|w| w == font.as_slice()),
            "the font name is hidden in the object stream"
        );
        assert!(marked(&packed), "found by reading the pages");
    }

    fn apply(m: [f32; 6], x: f32, y: f32) -> (f32, f32) {
        (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
    }

    #[test]
    fn rotation_maps_display_corners_to_user_space() {
        let b = [10.0, 20.0, 110.0, 220.0]; // w 100, h 200
        // Rotate 90 (clockwise): the user top-left corner is displayed at the top right.
        let (m, dw, dh) = display_to_user(b, 90);
        assert_eq!((dw, dh), (200.0, 100.0));
        assert_eq!(apply(m, dw, dh), (10.0, 220.0));
        assert_eq!(apply(m, 0.0, dh), (10.0, 20.0));
        let (m, dw, dh) = display_to_user(b, 180);
        assert_eq!(apply(m, 0.0, 0.0), (110.0, 220.0));
        assert_eq!(apply(m, dw, dh), (10.0, 20.0));
        let (m, dw, _) = display_to_user(b, 270);
        assert_eq!(apply(m, 0.0, 0.0), (10.0, 220.0));
        assert_eq!(apply(m, dw, 0.0), (10.0, 20.0));
        let (m, _, _) = display_to_user(b, 0);
        assert_eq!(apply(m, 0.0, 0.0), (10.0, 20.0));
    }

    #[test]
    fn invisible_text_is_removed_and_render_mode_follows_q() {
        let op = |o: &str, args: Vec<Object>| Operation::new(o, args);
        let ops = vec![
            op("q", vec![]),
            op("Tr", vec![3.into()]),
            op("Tj", vec![Object::string_literal("old ocr")]),
            op("Q", vec![]),
            op("Tj", vec![Object::string_literal("visible")]),
        ];
        let (kept, removed) = filter_text(ops, false, false);
        assert!(removed);
        let names: Vec<&str> = kept.iter().map(|o| o.operator.as_str()).collect();
        assert_eq!(names, ["q", "Tr", "Q", "Tj"]);
    }

    #[test]
    fn mark_coloured_text_is_removed_and_other_text_kept() {
        let op = |o: &str, args: Vec<Object>| Operation::new(o, args);
        let mark: Vec<Object> = vec![0.7529.into(), 0.7529.into(), 0.9412.into()];
        let black: Vec<Object> = vec![0.into(), 0.into(), 0.into()];
        let ops = vec![
            op("q", vec![]),
            op("rg", mark.clone()),
            op("TJ", vec![Object::string_literal("x")]),
            op("Q", vec![]),
            op("rg", black),
            op("Tj", vec![Object::string_literal("edit")]),
            op("rg", mark),
            op("g", vec![0.into()]),
            op("Tj", vec![Object::string_literal("grey")]),
        ];
        let (kept, removed) = filter_text(ops.clone(), true, false);
        assert!(removed);
        let names: Vec<&str> = kept.iter().map(|o| o.operator.as_str()).collect();
        assert_eq!(names, ["q", "rg", "Q", "rg", "Tj", "rg", "g", "Tj"]);
        // Without marks to redraw, nothing is removed.
        assert!(!filter_text(ops, false, false).1);
    }

    #[test]
    fn a_sideways_layer_leaves_the_page_as_shown() {
        let mut doc = Document::load_mem(&marked_pdf(false)).unwrap();
        let page = *doc.get_pages().get(&1).unwrap();
        let font = add_font(&mut doc);
        let text = PageText {
            confidence: None,
            width: 842,
            height: 595,
            paragraphs: Vec::new(),
        };
        add_layer(&mut doc, page, font, &text, 90).unwrap();
        assert!(inherited(&doc, page, b"Rotate").is_none());
        let content = String::from_utf8(doc.get_page_content(page)).unwrap();
        // From the bottom right corner upwards, as on a page with `/Rotate 90`.
        assert!(content.contains("0 1 -1 0 595 0 cm"), "{content}");
    }

    #[test]
    fn layer_writes_words_in_order_with_spaces() {
        let w = |t: &str, x0: f32| Word {
            text: t.into(),
            x0,
            y0: 0.0,
            x1: x0 + 10.0,
            y1: 10.0,
            style: Default::default(),
        };
        let text = PageText {
            confidence: None,
            width: 100,
            height: 100,
            paragraphs: vec![Paragraph {
                lines: vec![Line {
                    words: vec![w("ab", 0.0), w("c", 20.0)],
                }],
            }],
        };
        let c = layer_content(&text, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], 100.0, 100.0);
        // "ab" fills its box (x 0–10), the space the gap (10–20), then "c".
        let ab = c
            .find("100.00 Tz 1 0 0 1 0.00 90.00 Tm <00610062> Tj")
            .unwrap();
        let space = c
            .find("200.00 Tz 1 0 0 1 10.00 90.00 Tm <0020> Tj")
            .unwrap();
        let c_pos = c.find("Tm <0063> Tj").unwrap();
        assert!(ab < space && space < c_pos, "{c}");
        assert!(c.contains("3 Tr"));
    }
}
