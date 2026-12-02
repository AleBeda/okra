//! Per page: pinholes per ink pixel (`dither::pinhole_ratio`, ×1000), to calibrate dither
//! detection (`docs/DITHERING.md`). Usage: cargo run --release --example dither_probe -- FILE.pdf
use okra::pipeline::{imaging::dither, imaging::render::Render};
use std::path::Path;

fn main() -> anyhow::Result<()> {
    let path = std::env::args().nth(1).unwrap();
    let render = Render::start()?;
    let info = render.info(Path::new(&path))?;
    let runs: Vec<String> = (0..info.pages())
        .map(|i| {
            let img = render.image(Path::new(&path), i).unwrap();
            dither::pinhole_ratio(&img).map_or("-".into(), |r| format!("{:.1}", r * 1000.0))
        })
        .collect();
    println!("{}", runs.join(" "));
    Ok(())
}
