//! Debug view: a page's objects (type, bounds in points, text, fill colour), form
//! XObjects expanded. Usage: cargo run --example page_objects -- FILE.pdf PAGE
use okra::pipeline::imaging::raster;
use pdfium_render::prelude::*;

fn show(o: &PdfPageObject, depth: usize) {
    let b = o.bounds().ok();
    let r = b
        .map(|b| {
            format!(
                "x{:.0}-{:.0} y{:.0}-{:.0}",
                b.left().value,
                b.right().value,
                b.bottom().value,
                b.top().value
            )
        })
        .unwrap_or_default();
    let pad = "  ".repeat(depth);
    let color = o
        .fill_color()
        .ok()
        .map(|c| format!("#{:02x}{:02x}{:02x}", c.red(), c.green(), c.blue()))
        .unwrap_or_default();
    if let Some(t) = o.as_text_object() {
        println!(
            "{pad}TEXT {r} {color} size={:.1} mode={:?} {:?}",
            t.scaled_font_size().value,
            t.render_mode(),
            t.text()
        );
    } else if let Some(i) = o.as_image_object() {
        let px = i.width().ok().zip(i.height().ok());
        println!("{pad}IMAGE {r} px={px:?}");
    } else if let Some(form) = o.as_x_object_form_object() {
        println!("{pad}FORM {r}");
        for c in form.as_range().filter_map(|i| form.get(i).ok()) {
            show(&c, depth + 1);
        }
    } else {
        println!(
            "{pad}{:?} {r} {color} stroke={:?}",
            o.object_type(),
            o.stroke_color()
                .ok()
                .map(|c| (c.red(), c.green(), c.blue()))
        );
    }
}

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let pdfium = raster::bind_pdfium()?;
    let doc = raster::open(&pdfium, a[0].as_ref())?;
    let page = doc.pages().get(a[1].parse::<i32>()? - 1)?;
    println!("page {}x{}", page.width().value, page.height().value);
    for o in page.objects().iter() {
        show(&o, 0);
    }
    Ok(())
}
