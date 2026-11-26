//! Debug view: the layout blocks of one cached OCR page (see `ocr_dump`), with their extent
//! and flags. Usage: cargo run --example layout_blocks -- CACHE_DIR/pNNN.tsv
use okra::pipeline::{layout, ocr::tesseract::parse_tsv};

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("usage: layout_blocks PAGE.tsv");
    let tsv = std::fs::read_to_string(path).unwrap();
    let (size, rest) = tsv.split_once('\n').unwrap();
    let d: Vec<u32> = size[6..].split(' ').map(|n| n.parse().unwrap()).collect();
    let l = layout::analyze(&parse_tsv(rest, d[0], d[1]));
    for (i, b) in l.body.iter().enumerate() {
        let ws = b.lines.iter().flat_map(|l| &l.words);
        let x0 = ws.clone().map(|w| w.x0).fold(f32::MAX, f32::min);
        let x1 = ws.clone().map(|w| w.x1).fold(f32::MIN, f32::max);
        let y0 = ws.clone().map(|w| w.y0).fold(f32::MAX, f32::min);
        let first = b.lines[0].text();
        let last = b.lines.last().unwrap().text();
        println!(
            "{i:2} x{x0:.0}-{x1:.0} y{y0:.0} cont={} col={:?} | {} … {}",
            b.continues,
            b.column_label,
            first.chars().take(40).collect::<String>(),
            last.chars()
                .rev()
                .take(25)
                .collect::<String>()
                .chars()
                .rev()
                .collect::<String>()
        );
    }
}
