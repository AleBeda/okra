//! Flowchart benchmark (ADR-0042): runs the detector on the pages listed in
//! `tests/data/flowref/README.md` and scores the mermaid against the hand-made references:
//! nodes are matched by their words (Jaccard ≥ 0.34, one to one), then arrows between
//! matched nodes are compared. Prints node recall/precision and arrow precision/recall per
//! chart and in total.
//! Usage: cargo run --release --example flowchart_eval [-- TESSDATA] [--show]
use okra::pipeline::imaging::raster::PageKind;
use okra::pipeline::ocr::{OcrEngine, tesseract::Tesseract};
use okra::pipeline::{DPI, content::flowchart, imaging::dither, imaging::render::Render};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

struct Chart {
    /// (id, words)
    nodes: Vec<(String, HashSet<String>)>,
    /// (from id, to id)
    edges: Vec<(String, String)>,
}

/// The nodes and edges of a mermaid `flowchart` as okra writes it.
fn parse(src: &str) -> Chart {
    let mut c = Chart {
        nodes: Vec::new(),
        edges: Vec::new(),
    };
    for line in src.lines().map(str::trim) {
        if line.starts_with("%%") || line.starts_with("flowchart") || line.is_empty() {
            continue;
        }
        // A weak arrow (`--->`, oriented later by the writer) counts as an arrow.
        let line = &line.replace("--->", "-->");
        if let Some((a, rest)) = line.split_once("-->") {
            let rest = rest.trim();
            let b = match rest.strip_prefix('|') {
                Some(r) => r.split_once('|').map_or("", |(_, b)| b),
                None => rest,
            };
            c.edges.push((a.trim().to_string(), b.trim().to_string()));
        } else if let (Some(i), Some(j)) = (line.find('"'), line.rfind('"')) {
            let id: String = line
                .chars()
                .take_while(|ch| ch.is_alphanumeric() || *ch == '_')
                .collect();
            c.nodes.push((id, words(&line[i + 1..j])));
        }
    }
    c
}

fn words(t: &str) -> HashSet<String> {
    t.split(|ch: char| !ch.is_alphanumeric())
        .filter(|w| w.len() >= 2)
        .map(str::to_lowercase)
        .collect()
}

fn jaccard(a: &HashSet<String>, b: &HashSet<String>) -> f32 {
    let u = a.union(b).count();
    if u == 0 {
        0.0
    } else {
        a.intersection(b).count() as f32 / u as f32
    }
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let show = args.iter().any(|a| a == "--show");
    let tessdata = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .map_or_else(|| PathBuf::from("target/debug/tessdata"), PathBuf::from);
    let refs = Path::new("tests/data/flowref");
    let table = std::fs::read_to_string(refs.join("README.md"))?;
    let render = Render::start()?;
    let mut tess = Tesseract::new(&tessdata, "eng")?;
    let (mut n_ref, mut n_det, mut n_hit, mut e_ref, mut e_det, mut e_hit) = (0, 0, 0, 0, 0, 0);
    for row in table
        .lines()
        .filter(|l| l.starts_with("| ") && l.contains(".mmd"))
    {
        let cells: Vec<&str> = row.split('|').map(str::trim).collect();
        let (file, pdf, page) = (cells[1], cells[2], cells[3].parse::<usize>()?);
        let reference = parse(&std::fs::read_to_string(refs.join(file))?);
        let path = Path::new(pdf);
        let kind = render.info(path)?.kinds[page - 1];
        let img = if kind == PageKind::Overlay {
            render.scan_image(path, page - 1)?
        } else {
            render.image(path, page - 1)?
        };
        let img = if dither::is_dithered(&img) {
            dither::thicken(&img)
        } else {
            img
        };
        let text = tess.recognize(&img, DPI)?;
        let mermaid = flowchart::detect(&img, &text)
            .map(|f| f.to_mermaid())
            .unwrap_or_default();
        if show {
            println!("--- {file}\n{mermaid}");
        }
        let found = parse(&mermaid);
        // Match nodes one to one, best overlap first.
        let mut pairs: Vec<(f32, usize, usize)> = Vec::new();
        for (i, (_, dw)) in found.nodes.iter().enumerate() {
            for (j, (_, rw)) in reference.nodes.iter().enumerate() {
                let s = jaccard(dw, rw);
                if s >= 0.34 {
                    pairs.push((s, i, j));
                }
            }
        }
        pairs.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut map: Vec<Option<usize>> = vec![None; found.nodes.len()];
        let mut taken = vec![false; reference.nodes.len()];
        for (_, i, j) in pairs {
            if map[i].is_none() && !taken[j] {
                map[i] = Some(j);
                taken[j] = true;
            }
        }
        let id_of = |id: &str| {
            found
                .nodes
                .iter()
                .position(|(n, _)| n == id)
                .and_then(|i| map[i])
        };
        let ref_edges: HashSet<(usize, usize)> = reference
            .edges
            .iter()
            .filter_map(|(a, b)| {
                let p = |id: &str| reference.nodes.iter().position(|(n, _)| n == id);
                Some((p(a)?, p(b)?))
            })
            .collect();
        let det_edges: Vec<Option<(usize, usize)>> = found
            .edges
            .iter()
            .map(|(a, b)| Some((id_of(a)?, id_of(b)?)))
            .collect();
        let hits = det_edges
            .iter()
            .flatten()
            .filter(|e| ref_edges.contains(e))
            .count();
        let matched = map.iter().flatten().count();
        println!(
            "{file:<26} nodes {matched}/{} found, {} detected · arrows {hits} right of {} detected, {} in reference",
            reference.nodes.len(),
            found.nodes.len(),
            found.edges.len(),
            ref_edges.len()
        );
        (n_ref, n_det, n_hit) = (
            n_ref + reference.nodes.len(),
            n_det + found.nodes.len(),
            n_hit + matched,
        );
        (e_ref, e_det, e_hit) = (
            e_ref + ref_edges.len(),
            e_det + found.edges.len(),
            e_hit + hits,
        );
    }
    let r = |a: usize, b: usize| if b == 0 { 0.0 } else { a as f32 / b as f32 };
    println!(
        "total: node recall {:.2} precision {:.2} · arrow recall {:.2} precision {:.2}",
        r(n_hit, n_ref),
        r(n_hit, n_det),
        r(e_hit, e_ref),
        r(e_hit, e_det)
    );
    Ok(())
}
