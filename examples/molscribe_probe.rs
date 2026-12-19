//! Trial reader of chemical structures (PLAN 12, step 2): okra's own reader
//! (`content::smiles`, as `--smiles` runs it) on images of structures, one SMILES each.
//!
//! Usage: cargo run --release --example molscribe_probe -- MODEL_DIR IMAGE.png…
//! (MODEL_DIR holds the add-on's files: encoder.int8.onnx, context.int8.onnx, step.int8.onnx
//! and vocab.json, as `scripts/molscribe/export.py` writes them). Prints each image's SMILES
//! (`-` if none) and its time.

use anyhow::{Result, bail};
use okra::pipeline::content::smiles::Reader;
use std::time::Instant;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(dir) = args.first().map(std::path::PathBuf::from) else {
        bail!("usage: molscribe_probe MODEL_DIR IMAGE.png…");
    };
    let t = Instant::now();
    let mut reader = Reader::load(&dir)?;
    eprintln!("loaded in {:.1} s", t.elapsed().as_secs_f32());
    for path in &args[1..] {
        let img = image::open(path)?.to_luma8();
        let t = Instant::now();
        let smiles = reader.read(&img)?;
        println!(
            "{path}\t{:.2}s\t{}",
            t.elapsed().as_secs_f32(),
            smiles.as_deref().unwrap_or("-")
        );
    }
    Ok(())
}
