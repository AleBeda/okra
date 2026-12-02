//! Debug view: pdfium's characters on one page that are control characters, generated,
//! or flagged as hyphens, with their neighbours. Usage: cargo run --example pdf_chars -- FILE.pdf PAGE
use okra::pipeline::imaging::raster;

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let pdfium = raster::bind_pdfium()?;
    let doc = raster::open(&pdfium, a[0].as_ref())?;
    let page = doc.pages().get(a[1].parse::<i32>()? - 1)?;
    let text = page.text()?;
    let all = text.chars();
    let chars: Vec<_> = all.iter().collect();
    let s: Vec<char> = chars
        .iter()
        .map(|c| c.unicode_char().unwrap_or('?'))
        .collect();
    for (i, ch) in chars.iter().enumerate() {
        let c = s[i];
        let generated = ch.is_generated().unwrap_or(false);
        if c.is_control() || generated || ch.is_hyphen().unwrap_or(false) {
            let ctx: String = s[i.saturating_sub(8)..(i + 8).min(s.len())]
                .iter()
                .map(|c| if c.is_control() { '¶' } else { *c })
                .collect();
            println!(
                "U+{:04X} gen={generated} hyphen={:?} | {ctx}",
                ch.unicode_value(),
                ch.is_hyphen().ok()
            );
        }
    }
    Ok(())
}
