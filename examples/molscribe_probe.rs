//! Trial reader of chemical structures (PLAN 12, step 2): MolScribe exported to ONNX by
//! `scripts/molscribe/export.py`, run through onnxruntime (`ort`, as PaddleOCR is), greedy
//! decoding with MolScribe's output constraint, the decoded tokens turned into SMILES (no
//! stereo: that comes from the bond predictor, not used here).
//!
//! Usage: cargo run --release --example molscribe_probe -- MODEL_DIR [SUFFIX] IMAGE.png…
//! (MODEL_DIR holds encoder{SUFFIX}.onnx, decoder{SUFFIX}.onnx and vocab.json; SUFFIX `.int8`
//! or empty, default `.int8`). Prints each image's SMILES and the time of each part.

use anyhow::{Context, Result, bail};
use image::{GrayImage, Luma, imageops};
use ort::session::Session;
use ort::value::Tensor;
use std::time::Instant;

const SIZE: u32 = 384;
const PAD: u32 = 5;
const SOS: i64 = 1;
const EOS: i64 = 2;
const PAD_ID: i64 = 0;
const UNK: i64 = 3;
/// The longest sequence MolScribe decodes for `chartok_coords`.
const MAX_LEN: usize = 480;

struct Vocab {
    itos: Vec<String>,
    /// First coordinate token: symbols are below it (after the five special tokens).
    offset: i64,
    maxx: i64,
}

impl Vocab {
    fn load(path: &std::path::Path) -> Result<Vocab> {
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path)?)?;
        let n = |k: &str| v[k].as_i64().with_context(|| format!("{k} in vocab.json"));
        let (offset, maxx) = (n("offset")?, n("maxx")?);
        let mut itos = vec![String::new(); offset as usize];
        for (k, s) in v["itos"].as_object().context("itos")? {
            itos[k.parse::<usize>()?] = s.as_str().unwrap_or_default().to_string();
        }
        Ok(Vocab { itos, offset, maxx })
    }
    fn is_x(&self, t: i64) -> bool {
        (self.offset..self.offset + self.maxx).contains(&t)
    }
    fn is_y(&self, t: i64) -> bool {
        t >= self.offset + self.maxx
    }
    fn is_symbol(&self, t: i64) -> bool {
        (5..self.offset).contains(&t) || t == UNK
    }
    fn is_atom(&self, t: i64) -> bool {
        self.is_symbol(t) && {
            let s = &self.itos[t as usize];
            s.chars().all(char::is_alphabetic) && !s.is_empty()
                || s.starts_with('[')
                || s == "*"
                || s == "<unk>"
        }
    }
    /// Tokens allowed after `t` (MolScribe's `CharTokenizer.get_output_mask`): after an x
    /// coordinate only a y; after a y no coordinate.
    fn allowed(&self, t: i64, next: i64) -> bool {
        if self.is_x(t) {
            self.is_y(next)
        } else if self.is_y(t) {
            next < self.offset
        } else {
            true
        }
    }
    /// The SMILES the tokens spell, coordinates left out (`CharTokenizer.sequence_to_smiles`).
    fn smiles(&self, seq: &[i64]) -> String {
        let sym = |t: i64| self.itos[t as usize].as_str();
        let mut out = String::new();
        let mut i = 0;
        while i < seq.len() {
            let t = seq[i];
            if t == EOS || t == PAD_ID {
                break;
            }
            if self.is_x(t) || self.is_y(t) {
                i += 1;
                continue;
            }
            if !self.is_atom(t) {
                out.push_str(sym(t));
                i += 1;
                continue;
            }
            // An atom: `[…]` whole, `Cl` and `Br` as one.
            let j = if sym(t) == "[" {
                let mut j = i + 1;
                while j < seq.len() && self.is_symbol(seq[j]) {
                    j += 1;
                    if sym(seq[j - 1]) == "]" {
                        break;
                    }
                }
                j
            } else if i + 1 < seq.len()
                && self.is_symbol(seq[i + 1])
                && ((sym(t) == "C" && sym(seq[i + 1]) == "l")
                    || (sym(t) == "B" && sym(seq[i + 1]) == "r"))
            {
                i + 2
            } else {
                i + 1
            };
            for &k in &seq[i..j] {
                out.push_str(sym(k));
            }
            i = if j + 2 < seq.len() && self.is_x(seq[j]) && self.is_y(seq[j + 1]) {
                j + 2
            } else {
                j
            };
        }
        out
    }
}

/// MolScribe's input: white margins cropped (then 5 px of white back), stretched to 384 × 384,
/// grey in three channels normalised as ImageNet's.
fn input(img: &GrayImage) -> Vec<f32> {
    let (w, h) = img.dimensions();
    let ink = |x: u32, y: u32| img.get_pixel(x, y).0[0] != 255;
    let rows: Vec<u32> = (0..h).filter(|&y| (0..w).any(|x| ink(x, y))).collect();
    let cols: Vec<u32> = (0..w).filter(|&x| (0..h).any(|y| ink(x, y))).collect();
    let cropped = match (rows.first(), rows.last(), cols.first(), cols.last()) {
        (Some(&t), Some(&b), Some(&l), Some(&r)) => {
            let mut c =
                GrayImage::from_pixel(r - l + 1 + 2 * PAD, b - t + 1 + 2 * PAD, Luma([255]));
            imageops::replace(
                &mut c,
                &imageops::crop_imm(img, l, t, r - l + 1, b - t + 1).to_image(),
                PAD as i64,
                PAD as i64,
            );
            c
        }
        _ => img.clone(),
    };
    let small = imageops::resize(&cropped, SIZE, SIZE, imageops::FilterType::Triangle);
    let (mean, std) = ([0.485, 0.456, 0.406], [0.229, 0.224, 0.225]);
    let mut out = Vec::with_capacity((3 * SIZE * SIZE) as usize);
    for c in 0..3 {
        out.extend(
            small
                .pixels()
                .map(|p| (p.0[0] as f32 / 255.0 - mean[c]) / std[c]),
        );
    }
    out
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(dir) = args.first().map(std::path::PathBuf::from) else {
        bail!("usage: molscribe_probe MODEL_DIR [SUFFIX] IMAGE.png…");
    };
    let (suffix, images) = match args.get(1) {
        Some(s) if !s.ends_with(".png") => (s.clone(), &args[2..]),
        _ => (".int8".to_string(), &args[1..]),
    };
    let t = Instant::now();
    let vocab = Vocab::load(&dir.join("vocab.json"))?;
    let env = ort::init().build()?;
    let mut enc =
        Session::builder(&env)?.commit_from_file(dir.join(format!("encoder{suffix}.onnx")))?;
    let mut dec =
        Session::builder(&env)?.commit_from_file(dir.join(format!("decoder{suffix}.onnx")))?;
    eprintln!("loaded in {:.1} s", t.elapsed().as_secs_f32());
    for path in images {
        let img = image::open(path)?.to_luma8();
        let t0 = Instant::now();
        let x = Tensor::from_array(([1usize, 3, SIZE as usize, SIZE as usize], input(&img)))?;
        let out = enc.run(ort::inputs!["image" => x])?;
        let (shape, memory) = out["memory"].try_extract_tensor::<f32>()?;
        let mshape: Vec<usize> = shape.iter().map(|&d| d as usize).collect();
        let memory = memory.to_vec();
        drop(out);
        let t1 = Instant::now();
        let mut seq = vec![SOS];
        while seq.len() < MAX_LEN {
            let tokens = Tensor::from_array(([1usize, seq.len()], seq.clone()))?;
            let mem = Tensor::from_array((mshape.clone(), memory.clone()))?;
            let out = dec.run(ort::inputs!["tokens" => tokens, "memory" => mem])?;
            let (_, logits) = out["logits"].try_extract_tensor::<f32>()?;
            let last = *seq.last().unwrap_or(&SOS);
            let next = logits
                .iter()
                .enumerate()
                .filter(|&(k, _)| vocab.allowed(last, k as i64))
                .max_by(|a, b| a.1.total_cmp(b.1))
                .map_or(EOS, |(k, _)| k as i64);
            seq.push(next);
            if next == EOS {
                break;
            }
        }
        let t2 = Instant::now();
        println!(
            "{path}\tenc {:.2}s dec {:.2}s ({} tokens)\t{}",
            (t1 - t0).as_secs_f32(),
            (t2 - t1).as_secs_f32(),
            seq.len(),
            vocab.smiles(&seq[1..])
        );
    }
    Ok(())
}
