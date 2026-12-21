//! Chemical structures read as SMILES (PLAN 12 step 2, ADR-0170; `--smiles`): MolScribe
//! (MIT) exported to ONNX by `scripts/molscribe/export.py`, run through ONNX Runtime as
//! PaddleOCR is. The structure's box (`content::chem`) is cropped from the page, the encoder
//! reads it once, the decoder writes one token at a time with a cache of the tokens before it
//! (greedy, with MolScribe's output rule), and the tokens are turned into SMILES without
//! RDKit. No stereo: wedges come from MolScribe's bond predictor, not used yet.
//!
//! The model is an add-on unpacked into the models directory (`molscribe/`, 136 MB), loaded on
//! the first structure and shared by the workers; without it, structures keep their marker
//! alone.

use anyhow::{Context, Result};
use image::{GrayImage, Luma, imageops};
use ort::session::Session;
use ort::value::Tensor;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// The add-on's directory inside the models directory.
pub const DIR: &str = "molscribe";
/// Its files (8-bit matrix products).
const FILES: [&str; 4] = [
    "encoder.int8.onnx",
    "context.int8.onnx",
    "step.int8.onnx",
    "vocab.json",
];

const SIZE: u32 = 384;
const PAD: u32 = 5;
const SOS: i64 = 1;
const EOS: i64 = 2;
const PAD_ID: i64 = 0;
const UNK: i64 = 3;
/// The longest sequence MolScribe decodes for `chartok_coords`.
const MAX_LEN: usize = 480;
/// The decoder's layers, heads and their width (the cache's shape: 6 × 1 × 8 × T × 32).
const LAYERS: usize = 6;
const HEADS: usize = 8;
const HEAD_DIM: usize = 32;

/// Whether the add-on is in `models` (all its files).
pub fn available(models: &Path) -> bool {
    FILES.iter().all(|f| models.join(DIR).join(f).is_file())
}

/// Why `--smiles` cannot read structures with `models`, told so the user can fix it, one line
/// each: what to download and where to unzip it, the folder that must hold its files, which
/// are missing there, and a copy found where a download or an unzip often leaves it (the okra
/// folder, a folder inside `models`, the downloads folder; the archive itself not unzipped).
/// None when the add-on is in place.
pub fn problem(models: &Path) -> Option<Vec<String>> {
    if available(models) {
        return None;
    }
    let want = models.join(DIR);
    let mut lines = vec![
        "--smiles needs the chemistry model add-on, which is not installed.".to_string(),
        format!(
            "Download okra-chem-models-{}.zip from https://github.com/AleBeda/okra/releases \
             and unzip it into okra's models folder, {}",
            env!("CARGO_PKG_VERSION"),
            models.display()
        ),
        format!("so that {} holds {}.", want.display(), FILES.join(", ")),
    ];
    let missing: Vec<&str> = FILES
        .iter()
        .filter(|f| !want.join(f).is_file())
        .copied()
        .collect();
    if want.is_dir() {
        lines.push(format!(
            "That folder lacks {}: unzip the archive into {} again.",
            missing.join(", "),
            models.display()
        ));
    }
    let okra_dir = models.parent().map(Path::to_path_buf);
    let downloads = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(|h| PathBuf::from(h).join("Downloads"));
    // Folders that may hold the add-on's `molscribe` folder.
    let mut places: Vec<PathBuf> = Vec::new();
    for dir in [
        Some(models.to_path_buf()),
        okra_dir.clone(),
        downloads.clone(),
    ]
    .into_iter()
    .flatten()
    {
        places.push(dir.join(DIR));
        if let Ok(entries) = std::fs::read_dir(&dir) {
            places.extend(entries.flatten().map(|e| e.path().join(DIR)));
        }
    }
    let complete = |d: &Path| FILES.iter().all(|f| d.join(f).is_file());
    if let Some(found) = places.iter().find(|d| **d != want && complete(d)) {
        lines.push(format!(
            "A copy is in {}: move that `{DIR}` folder into {}.",
            found.display(),
            models.display()
        ));
    } else if let Some(zip) = downloads
        .iter()
        .chain(okra_dir.iter())
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flat_map(|e| e.flatten().map(|e| e.path()))
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("okra-chem-models") && n.ends_with(".zip"))
        })
    {
        lines.push(format!(
            "{} is downloaded but not unzipped: unzip it into {}.",
            zip.display(),
            models.display()
        ));
    }
    Some(lines)
}

/// The SMILES of the structure drawn in `img` (a structure's box cropped from the page), or
/// None: no add-on, or a reading that is no well-formed SMILES. The model is loaded on the
/// first call and shared; calls wait for each other.
pub fn read(models: &Path, img: &GrayImage) -> Option<String> {
    static READER: OnceLock<Option<Mutex<Reader>>> = OnceLock::new();
    let reader = READER.get_or_init(|| {
        available(models)
            .then(|| Reader::load(&models.join(DIR)).ok())
            .flatten()
            .map(Mutex::new)
    });
    let mut reader = reader.as_ref()?.lock().ok()?;
    reader.read(img).ok().flatten()
}

/// MolScribe's tokens: symbols, then x and y coordinate bins.
struct Vocab {
    itos: Vec<String>,
    /// First coordinate token: symbols are below it (after the five special tokens).
    offset: i64,
    maxx: i64,
}

impl Vocab {
    fn parse(json: &str) -> Result<Vocab> {
        let v: serde_json::Value = serde_json::from_str(json)?;
        let n = |k: &str| v[k].as_i64().with_context(|| format!("{k} in vocab.json"));
        let (offset, maxx) = (n("offset")?, n("maxx")?);
        let mut itos = vec![String::new(); offset as usize];
        for (k, s) in v["itos"].as_object().context("itos in vocab.json")? {
            let k: usize = k.parse()?;
            if k < itos.len() {
                itos[k] = s.as_str().unwrap_or_default().to_string();
            }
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

/// Abbreviations a drawing writes for a group (MolScribe's `constants.SUBSTITUTIONS`, MIT):
/// the group as SMILES from the atom that bonds to the structure.
const ABBREVIATIONS: [(&str, &str); 75] = [
    ("NO2", "[N+](=O)[O-]"),
    ("O2N", "[N+](=O)[O-]"),
    ("CHO", "C(=O)"),
    ("OHC", "C(=O)"),
    ("CO2Et", "C(=O)OCC"),
    ("COOEt", "C(=O)OCC"),
    ("OAc", "OC(=O)C"),
    ("NHAc", "NC(=O)C"),
    ("Ac", "C(=O)C"),
    ("OBz", "OC(=O)c1ccccc1"),
    ("Bz", "C(=O)c1ccccc1"),
    ("OBn", "OCc1ccccc1"),
    ("Bn", "Cc1ccccc1"),
    ("NHBoc", "NC(=O)OC(C)(C)C"),
    ("NBoc", "NC(=O)OC(C)(C)C"),
    ("Boc", "C(=O)OC(C)(C)C"),
    ("Cbm", "C(=O)N"),
    ("Cbz", "C(=O)OCc1ccccc1"),
    ("Cy", "C1CCCCC1"),
    ("Fmoc", "C(=O)OCC1c(cccc2)c2c3c1cccc3"),
    ("Mes", "c1c(C)cc(C)cc(C)1"),
    ("OMs", "OS(=O)(=O)C"),
    ("Ms", "S(=O)(=O)C"),
    ("Ph", "c1ccccc1"),
    ("PMB", "Cc1ccc(OC)cc1"),
    ("Py", "c1ncccc1"),
    ("SEM", "CC[Si](C)(C)C"),
    ("Suc", "C(=O)CCC(=O)O"),
    ("TBS", "[Si](C)(C)C(C)(C)C"),
    ("TBZ", "C(=S)c1ccccc1"),
    ("OTf", "OS(=O)(=O)C(F)(F)F"),
    ("Tf", "S(=O)(=O)C(F)(F)F"),
    ("TFA", "C(=O)C(F)(F)F"),
    ("TMS", "[Si](C)(C)C"),
    ("Ts", "S(=O)(=O)c1ccc(C)cc1"),
    ("OMe", "OC"),
    ("MeO", "OC"),
    ("SMe", "SC"),
    ("MeS", "SC"),
    ("NMe", "NC"),
    ("MeN", "NC"),
    ("Me", "C"),
    ("OEt", "OCC"),
    ("EtO", "OCC"),
    ("Et", "CC"),
    ("C2H5", "CC"),
    ("Pr", "CCC"),
    ("nPr", "CCC"),
    ("n-Pr", "CCC"),
    ("Bu", "CCCC"),
    ("nBu", "CCCC"),
    ("n-Bu", "CCCC"),
    ("iPr", "C(C)C"),
    ("i-Pr", "C(C)C"),
    ("iBu", "CC(C)C"),
    ("i-Bu", "CC(C)C"),
    ("OiBu", "OCC(C)C"),
    ("OtBu", "OC(C)(C)C"),
    ("tBu", "C(C)(C)C"),
    ("t-Bu", "C(C)(C)C"),
    ("CF3", "C(F)(F)F"),
    ("F3C", "C(F)(F)F"),
    ("NCF3", "NC(F)(F)F"),
    ("F3CN", "NC(F)(F)F"),
    ("OCF3", "OC(F)(F)F"),
    ("F3CO", "OC(F)(F)F"),
    ("CCl3", "C(Cl)(Cl)Cl"),
    ("CO2H", "C(=O)O"),
    ("HO2C", "C(=O)O"),
    ("COOH", "C(=O)O"),
    ("CN", "C#N"),
    ("NC", "C#N"),
    ("OCH3", "OC"),
    ("H3CO", "OC"),
    ("SO3H", "S(=O)(=O)O"),
];

/// The elements, for bracket atoms (`[Na+]`, `[13CH3]`); aromatic ones in lower case.
const ELEMENTS: &str = "H He Li Be B C N O F Ne Na Mg Al Si P S Cl Ar K Ca Sc Ti V Cr Mn Fe Co \
     Ni Cu Zn Ga Ge As Se Br Kr Rb Sr Y Zr Nb Mo Tc Ru Rh Pd Ag Cd In Sn Sb Te I Xe Cs Ba La Ce \
     Pr Nd Pm Sm Eu Gd Tb Dy Ho Er Tm Yb Lu Hf Ta W Re Os Ir Pt Au Hg Tl Pb Bi Po At Rn Fr Ra Ac \
     Th Pa U Np Pu Am Cm Bk Cf Es Fm Md No Lr Rf Db Sg Bh Hs Mt Ds Rg Cn Nh Fl Mc Lv Ts Og b c n \
     o p s se as te";

/// Whether the inside of a bracket is an atom: isotope, element, hydrogens, charge, class.
fn bracket_atom(inside: &str) -> bool {
    let rest = inside.trim_start_matches(|c: char| c.is_ascii_digit());
    let Some(symbol) = ELEMENTS
        .split_whitespace()
        .filter(|e| rest.starts_with(e))
        .max_by_key(|e| e.len())
    else {
        return rest.starts_with('*') && tail(&rest[1..]);
    };
    tail(&rest[symbol.len()..])
}

/// A bracket atom's end after its element: hydrogens (`H`, `H2`), a charge (`+`, `-2`, `++`),
/// a class (`:3`).
fn tail(t: &str) -> bool {
    let t = t.trim_start_matches('@');
    let t = t
        .strip_prefix('H')
        .map_or(t, |r| r.trim_start_matches(|c: char| c.is_ascii_digit()));
    let t = t.trim_start_matches(['+', '-']);
    let t = t.trim_start_matches(|c: char| c.is_ascii_digit());
    t.is_empty()
        || t.strip_prefix(':')
            .is_some_and(|c| c.chars().all(|c| c.is_ascii_digit()))
}

/// A group's SMILES written to bond on both sides through its first atom: the rest of the
/// group in a branch after the first atom's own branches (`OC` → `O(C)`, `c1ccccc1` →
/// `c1(ccccc1)`, `C(=O)OCC` → `C(=O)(OCC)`), so the atoms after it still bond to that atom.
fn as_atom(group: &str) -> String {
    let b = group.as_bytes();
    // The first atom: a bracket atom, a two-letter one (`Cl`, `Br`) or one letter.
    let mut i = if group.starts_with('[') {
        group.find(']').map_or(group.len(), |e| e + 1)
    } else if group.starts_with("Cl") || group.starts_with("Br") {
        2
    } else {
        1
    };
    // Its ring closures, then its branches.
    while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'%') {
        i += 1;
    }
    while i < b.len() && b[i] == b'(' {
        let mut depth = 0;
        while i < b.len() {
            depth += match b[i] {
                b'(' => 1,
                b')' => -1,
                _ => 0,
            };
            i += 1;
            if depth == 0 {
                break;
            }
        }
    }
    if i >= group.len() {
        group.to_string()
    } else {
        format!("{}({})", &group[..i], &group[i..])
    }
}

/// MolScribe's tokens as SMILES (what its post-processing does with RDKit, as far as text
/// allows): its decoder's stereo marks kept (`@`, `@@`, `/`, `\`: right in 76 of 79 readings
/// checked against the USPTO's files, ADR-0178; its bond predictor is not used); punctuation OCR'd with an atom label dropped (`[OH,]`,
/// `[Br;]`); abbreviations expanded (`[OMe]`); variable groups as `*`, named by CXSMILES atom
/// labels (ADR-0177): an R group as its R-group reference (`[R2]` → `*` labelled `_R2`), others
/// as printed (`[X]`, `[Ar]`, `[N(Pri)2]`): `C*.*C |$;_R2;X;$|`.
fn tidy(raw: &str) -> String {
    let mut labels: Vec<(usize, String)> = Vec::new();
    let mut out = String::new();
    let mut rest = raw;
    while let Some(open) = rest.find('[') {
        out += &rest[..open];
        let Some(close) = rest[open..].find(']') else {
            out += &rest[open..];
            return out;
        };
        let inside = rest[open + 1..open + close]
            .trim_end_matches([',', '.', ';', ':'])
            .to_string();
        let group = ABBREVIATIONS.iter().find(|(a, _)| *a == inside);
        out += &if bracket_atom(&inside) {
            format!("[{inside}]")
        } else if let Some((_, smiles)) = group {
            as_atom(smiles)
        } else {
            let label = match inside
                .strip_prefix('R')
                .filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
            {
                Some(n) => format!("_R{n}"),
                // `$`, `;` and `|` would end the label or the extension.
                None => inside
                    .replace(['$', ';', '|'], "")
                    .split_whitespace()
                    .collect(),
            };
            if !label.is_empty() {
                labels.push((atoms(&out), label));
            }
            "*".to_string()
        };
        rest = &rest[open + close + 1..];
    }
    out += rest;
    if labels.is_empty() {
        return out;
    }
    let mut names = vec![String::new(); atoms(&out)];
    for (i, label) in labels {
        names[i] = label;
    }
    format!("{out} |${}$|", names.join(";"))
}

/// The atoms written in `smiles` so far: bracket atoms, `*`, and the organic subset (`Cl` and
/// `Br` one atom each, aromatic lower case); bonds, branches, ring closures and `.` are none.
fn atoms(smiles: &str) -> usize {
    let b = smiles.as_bytes();
    let (mut n, mut i) = (0, 0);
    while i < b.len() {
        match b[i] {
            b'[' => {
                n += 1;
                i += smiles[i..].find(']').map_or(b.len() - i, |k| k + 1);
                continue;
            }
            b'%' => i += 2,
            b'C' if b.get(i + 1) == Some(&b'l') => {
                n += 1;
                i += 1;
            }
            b'B' if b.get(i + 1) == Some(&b'r') => {
                n += 1;
                i += 1;
            }
            b'*' | b'B' | b'C' | b'N' | b'O' | b'P' | b'S' | b'F' | b'I' | b'b' | b'c' | b'n'
            | b'o' | b'p' | b's' => n += 1,
            _ => {}
        }
        i += 1;
    }
    n
}

/// Whether `s` is well-formed SMILES as far as can be told without chemistry: not empty, no
/// unknown token, brackets and parentheses balanced, every ring-closure number closed.
fn well_formed(s: &str) -> bool {
    if s.is_empty() || s.contains("<unk>") || s.contains('<') {
        return false;
    }
    let (mut depth, mut open) = (0i32, [false; 100]);
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            // A bracket atom: its digits are isotopes and counts, no ring closures.
            '[' => {
                if !chars.by_ref().any(|c| c == ']') {
                    return false;
                }
            }
            ']' => return false,
            '%' => {
                let (a, b) = (chars.next(), chars.next());
                match (
                    a.and_then(|a| a.to_digit(10)),
                    b.and_then(|b| b.to_digit(10)),
                ) {
                    (Some(a), Some(b)) => {
                        let n = (10 * a + b) as usize;
                        open[n] = !open[n];
                    }
                    _ => return false,
                }
            }
            d if d.is_ascii_digit() => {
                let n = d.to_digit(10).unwrap_or(0) as usize;
                open[n] = !open[n];
            }
            _ => {}
        }
    }
    depth == 0 && !open.iter().any(|&o| o)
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

/// The model: encoder, the memory's keys and values, one decoder step.
pub struct Reader {
    vocab: Vocab,
    encoder: Session,
    context: Session,
    step: Session,
}

impl Reader {
    /// The model in `dir` (the add-on's files), in the ONNX Runtime environment PaddleOCR
    /// shares (one per process).
    pub fn load(dir: &Path) -> Result<Reader> {
        let env = oar_ocr::core::inference::initialize_ort_environment()?;
        let session = |name: &str| -> Result<Session> {
            let path: PathBuf = dir.join(name);
            Session::builder(&env)?
                .commit_from_file(&path)
                .with_context(|| format!("loading {}", path.display()))
        };
        Ok(Reader {
            vocab: Vocab::parse(&std::fs::read_to_string(dir.join("vocab.json"))?)?,
            encoder: session(FILES[0])?,
            context: session(FILES[1])?,
            step: session(FILES[2])?,
        })
    }

    /// The SMILES of the structure in `img`; None if the reading is no well-formed SMILES or
    /// runs to MolScribe's length limit.
    pub fn read(&mut self, img: &GrayImage) -> Result<Option<String>> {
        let x = Tensor::from_array(([1usize, 3, SIZE as usize, SIZE as usize], input(img)))?;
        let out = self.encoder.run(ort::inputs!["image" => x])?;
        let (shape, memory) = out["memory"].try_extract_tensor::<f32>()?;
        let shape: Vec<usize> = shape.iter().map(|&d| d as usize).collect();
        let memory = Tensor::from_array((shape, memory.to_vec()))?;
        drop(out);
        let out = self.context.run(ort::inputs!["memory" => memory])?;
        let extract = |name: &str| -> Result<(Vec<usize>, Vec<f32>)> {
            let (s, v) = out[name].try_extract_tensor::<f32>()?;
            Ok((s.iter().map(|&d| d as usize).collect(), v.to_vec()))
        };
        let (memory_keys, memory_values) = (
            Tensor::from_array(extract("memory_keys")?)?,
            Tensor::from_array(extract("memory_values")?)?,
        );
        drop(out);
        let mut seq = vec![SOS];
        let mut past: (Vec<f32>, Vec<f32>) = (Vec::new(), Vec::new());
        while seq.len() < MAX_LEN {
            let shape = [LAYERS, 1, HEADS, seq.len() - 1, HEAD_DIM];
            let last = *seq.last().unwrap_or(&SOS);
            let out = self.step.run(ort::inputs![
                "token" => Tensor::from_array(([1usize, 1], vec![last]))?,
                "position" => Tensor::from_array(([1usize], vec![(seq.len() - 1) as i64]))?,
                "past_keys" => Tensor::from_array((shape, std::mem::take(&mut past.0)))?,
                "past_values" => Tensor::from_array((shape, std::mem::take(&mut past.1)))?,
                "memory_keys" => &memory_keys,
                "memory_values" => &memory_values,
            ])?;
            let (_, logits) = out["logits"].try_extract_tensor::<f32>()?;
            let next = logits
                .iter()
                .enumerate()
                .filter(|&(k, _)| self.vocab.allowed(last, k as i64))
                .max_by(|a, b| a.1.total_cmp(b.1))
                .map_or(EOS, |(k, _)| k as i64);
            past = (
                out["keys"].try_extract_tensor::<f32>()?.1.to_vec(),
                out["values"].try_extract_tensor::<f32>()?.1.to_vec(),
            );
            seq.push(next);
            if next == EOS {
                let smiles = tidy(&self.vocab.smiles(&seq[1..]));
                let plain = smiles.split(" |").next().unwrap_or_default();
                return Ok(well_formed(plain).then_some(smiles));
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small vocabulary as MolScribe's: specials, symbols, then 4 x and 4 y bins.
    fn vocab() -> Vocab {
        let symbols = [
            "C", "l", "B", "r", "O", "N", "(", ")", "=", "1", "[", "H", "]", "+",
        ];
        let mut itos: Vec<String> = ["<pad>", "<sos>", "<eos>", "<unk>", "<mask>"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        itos.extend(symbols.iter().map(|s| s.to_string()));
        let offset = itos.len() as i64;
        Vocab {
            itos,
            offset,
            maxx: 4,
        }
    }

    fn tokens(v: &Vocab, s: &[&str]) -> Vec<i64> {
        s.iter()
            .map(|t| match t.strip_prefix('x') {
                Some(n) if !n.is_empty() => v.offset + n.parse::<i64>().unwrap(),
                _ => match t.strip_prefix('y') {
                    Some(n) if !n.is_empty() => v.offset + v.maxx + n.parse::<i64>().unwrap(),
                    _ => v.itos.iter().position(|x| x == t).unwrap() as i64,
                },
            })
            .collect()
    }

    #[test]
    fn tokens_spell_smiles() {
        let v = vocab();
        // Atoms carry coordinates; `Cl` and `[NH3+]` are one atom each.
        let seq = tokens(
            &v,
            &[
                "C", "x1", "y2", "(", "=", "O", "x0", "y1", ")", "C", "l", "x3", "y3", "[", "N",
                "H", "+", "]", "x2", "y0", "<eos>",
            ],
        );
        assert_eq!(v.smiles(&seq), "C(=O)Cl[NH+]");
        // After an x only a y; after a y no coordinate.
        let (x, y) = (v.offset, v.offset + v.maxx);
        assert!(v.allowed(x, y) && !v.allowed(x, 6) && !v.allowed(y, x) && v.allowed(y, 6));
    }

    #[test]
    fn tokens_tidied_to_smiles() {
        for (raw, smiles) in [
            ("C[C@@H](F)/C=C/C", "C[C@@H](F)/C=C/C"),
            ("CC1=C([Br;])SC=C1[NH2,]", "CC1=C([Br])SC=C1[NH2]"),
            ("C1([OMe])C(OC)=CC=C[C]1", "C1(O(C))C(OC)=CC=C[C]1"),
            ("[OMe]C1=CC=CC=C1", "O(C)C1=CC=CC=C1"),
            ("[Ph]C(=O)[CO2Et]", "c1(ccccc1)C(=O)C(=O)(OCC)"),
            ("C[R2].[X]C[N(Pri)2]", "C*.*C* |$;_R2;X;;N(Pri)2$|"),
            (
                "[R1]C1=CC=C([R12])C=C1Cl",
                "*C1=CC=C(*)C=C1Cl |$_R1;;;;;_R12;;;$|",
            ),
            ("[Na+].[13CH3][O-]", "[Na+].[13CH3][O-]"),
        ] {
            assert_eq!(tidy(raw), smiles, "{raw}");
            assert!(well_formed(smiles.split(" |").next().unwrap()), "{smiles}");
        }
    }

    #[test]
    fn where_the_add_on_belongs() {
        let root = std::env::temp_dir().join(format!("okra-smiles-{}", std::process::id()));
        let models = root.join("models");
        std::fs::create_dir_all(&models).unwrap();
        let p = problem(&models).unwrap().join("\n");
        assert!(p.contains(&models.join(DIR).display().to_string()), "{p}");
        // Unzipped into the okra folder instead of `models`: found, and where to move it.
        let stray = root.join(DIR);
        std::fs::create_dir_all(&stray).unwrap();
        for f in FILES {
            std::fs::write(stray.join(f), "").unwrap();
        }
        let p = problem(&models).unwrap().join("\n");
        assert!(
            p.contains(&format!("A copy is in {}", stray.display())),
            "{p}"
        );
        // In place: no problem.
        std::fs::rename(&stray, models.join(DIR)).unwrap();
        assert_eq!(problem(&models), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn readings_that_are_no_smiles() {
        for s in [
            "CC(=O)Oc1ccccc1C(=O)O",
            "[NH3+]CC",
            "C%12CC%12",
            "c1ccc2ccccc2c1",
        ] {
            assert!(well_formed(s), "{s}");
        }
        for s in ["", "CC(=O", "C1CC", "C)C(", "C<unk>C", "C[NH3"] {
            assert!(!well_formed(s), "{s}");
        }
    }
}
