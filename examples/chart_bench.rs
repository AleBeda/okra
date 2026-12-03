//! The chart stage alone, on sheets captured by a normal run (owner, 2026-12-03: chart
//! heuristics are tested in minutes, not in a 36-minute regression that is mostly OCR).
//!
//! Capture once (OCR cache and sheets; see `okra::pipeline::chartcache`):
//!   OKRA_OCR_CACHE=C/ocr OKRA_CHART_CACHE=C/charts okra process FILE.pdf --mermaid …
//! Then, after each change to the chart code:
//!   cargo run --release --example chart_bench -- C/charts OUT [FILTER] [--tessdata DIR] [--models DIR]
//! with `OKRA_OCR_CACHE=C/ocr` set, so the readings chart detection asks for (arrow labels,
//! turned sheets, boxes read again) come from the cache; only new ones are OCR'd.
//!
//! Charts read from born-digital vector drawings (`p<N>.vec`) are taken as captured: only
//! the writer's repairs run on them.
//!
//! Writes `OUT/<doc>.md` (and the same as `.txt`) per document: each page's marker in page
//! order, its figure tag, and the charts the writer would write, so `scripts/flowchart_score.py
//! OUT` and `scripts/charts_score.py OUT` score them as they score okra's own output.
use okra::pipeline::engines::Engines;
use okra::pipeline::{chartcache, charts_on_sheet, txt::ChartRepair};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .map(PathBuf::from)
    };
    let plain: Vec<&String> = args
        .iter()
        .enumerate()
        .filter(|(i, a)| !a.starts_with("--") && (*i == 0 || !args[i - 1].starts_with("--")))
        .map(|(_, a)| a)
        .collect();
    let (Some(cache), Some(out)) = (plain.first(), plain.get(1)) else {
        anyhow::bail!(
            "usage: chart_bench CACHE_DIR OUT_DIR [FILTER] [--tessdata DIR] [--models DIR]"
        );
    };
    let filter = plain.get(2).map(|s| s.as_str()).unwrap_or("");
    let exe_dir = std::env::current_exe()?
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let tessdata = flag("--tessdata").unwrap_or_else(|| exe_dir.join("tessdata"));
    let models = flag("--models").unwrap_or_else(|| exe_dir.join("models"));
    std::fs::create_dir_all(out)?;
    let start = std::time::Instant::now();

    // Every captured sheet, as (document, page index, file).
    let mut docs: Vec<PathBuf> = std::fs::read_dir(cache)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir() && p.to_string_lossy().contains(filter))
        .collect();
    docs.sort();
    let mut jobs: Vec<(usize, usize, PathBuf)> = Vec::new();
    for (d, doc) in docs.iter().enumerate() {
        for e in std::fs::read_dir(doc)?.filter_map(|e| e.ok()) {
            let p = e.path();
            let name = p
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            let page = |ext: &str| {
                name.strip_prefix('p')
                    .and_then(|n| n.strip_suffix(ext))
                    .and_then(|n| n.parse::<usize>().ok())
            };
            if let Some(n) = page(".png").or(page(".vec")) {
                jobs.push((d, n - 1, p));
            }
        }
    }
    // Charts found per (document, page): the raw mermaid, before the writer's repairs.
    let found: Mutex<Vec<(usize, usize, Vec<String>)>> = Mutex::new(Vec::new());
    let queue = Mutex::new(jobs);
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get());
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| {
                let mut engines = Engines::new(tessdata.clone(), models.clone());
                loop {
                    let Some((d, index, png)) = queue.lock().unwrap().pop() else {
                        break;
                    };
                    // A vector chart (born-digital), taken as found.
                    if png.extension().is_some_and(|e| e == "vec") {
                        let charts = chartcache::load_vector(&png).unwrap_or_default();
                        found.lock().unwrap().push((d, index, charts));
                        continue;
                    }
                    let t0 = std::time::Instant::now();
                    let Some(sheet) = chartcache::load_sheet(&png) else {
                        eprintln!("unreadable: {}", png.display());
                        continue;
                    };
                    let t1 = t0.elapsed();
                    let chart = charts_on_sheet(
                        sheet.patent,
                        &sheet.image,
                        &sheet.text,
                        sheet.ink,
                        &mut engines,
                        sheet.lang,
                        None,
                    );
                    if std::env::var_os("BENCH_TIMES").is_some() {
                        eprintln!(
                            "{} load {:.2} chart {:.2}",
                            png.display(),
                            t1.as_secs_f32(),
                            (t0.elapsed() - t1).as_secs_f32()
                        );
                    }
                    match chart {
                        Ok(c) => found
                            .lock()
                            .unwrap()
                            .push((d, index, c.into_iter().collect())),
                        Err(e) => eprintln!("{}: {e}", png.display()),
                    }
                }
            });
        }
    });
    let found = found.into_inner().unwrap();

    // Per document: the writer's repairs, and the pages in order with their markers.
    let (mut sheets, mut charts) = (0, 0);
    for (d, doc) in docs.iter().enumerate() {
        let Some((description, pages)) = chartcache::load_doc(doc) else {
            eprintln!("no doc.txt (run not finished?): {}", doc.display());
            continue;
        };
        let repair = ChartRepair::new(&description);
        let mut text = String::new();
        for (i, (marker, figure)) in pages.iter().enumerate() {
            text += &format!("[[{marker}]]");
            if let Some(f) = figure {
                text += &format!(" [[{f}]]");
            }
            text += "\n\n";
            for (_, _, raw) in found.iter().filter(|(fd, fi, _)| *fd == d && *fi == i) {
                sheets += 1;
                for m in raw
                    .iter()
                    .filter_map(|m| repair.finish(m, figure.as_deref()))
                {
                    charts += 1;
                    text += &format!("```mermaid\n{m}```\n\n");
                }
            }
        }
        let name = doc
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        std::fs::write(Path::new(out).join(format!("{name}.md")), &text)?;
        std::fs::write(Path::new(out).join(format!("{name}.txt")), &text)?;
    }
    eprintln!(
        "{} documents, {sheets} sheets, {charts} charts in {:.1} s",
        docs.len(),
        start.elapsed().as_secs_f32()
    );
    Ok(())
}
