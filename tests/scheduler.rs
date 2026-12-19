//! The scheduler with real OCR (ADR-0030): strict directory priority, dropping a directory's
//! files, clearing the queue. Needs the runtime files (`scripts/fetch-runtime.sh`).

use okra::fsops::Retry;
use okra::job::{Options, Outcome, Skip};
use okra::pipeline::imaging::render::Render;
use okra::pipeline::lang::Lang;
use okra::sched::{Config, Event, Scheduler};
use okra::state::{State, Status};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn runtime() -> Option<PathBuf> {
    let dir = Path::new(env!("CARGO_BIN_EXE_okra"))
        .parent()?
        .to_path_buf();
    let lib = ["libpdfium.dylib", "pdfium.dll", "libpdfium.so"];
    (lib.iter().any(|l| dir.join(l).exists()) && dir.join("tessdata/eng.traineddata").exists())
        .then_some(dir)
}

fn setup(tag: &str, names: &[&str]) -> (PathBuf, Vec<PathBuf>) {
    let d = std::env::temp_dir().join(format!("okra-sched-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    let files = names
        .iter()
        .map(|n| {
            let p = d.join(n);
            fs::copy("tests/data/sample.pdf", &p).unwrap();
            p
        })
        .collect();
    (d, files)
}

fn start(dir: &Path, runtime: &Path, cap: usize) -> (Scheduler, std::sync::mpsc::Receiver<Event>) {
    let config = Config {
        cap,
        opts: Options {
            language: Some(Lang::Eng),
            txt: true,
            md: None,
            retry: Retry::default(),
            mermaid: false,
            deskew: false,
            preset: Default::default(),
            reorder_pdf: false,
            turn_sheets: false,
            npl_figure_charts: false,
            smiles: false,
            critic_markup: false,
            log: Default::default(),
            dirs: Default::default(),
        },
        tessdata: runtime.join("tessdata"),
        models: runtime.join("models"),
    };
    let state = State::open(&dir.join("state.sqlite")).unwrap();
    // Paths differ per file but contents are equal: dedup would skip all but the first, so
    // each file gets distinct content.
    Scheduler::start(config, state, Render::start().unwrap())
}

/// Makes each copy's content unique (appended comment after %%EOF is ignored by readers).
fn make_unique(files: &[PathBuf]) {
    for (i, f) in files.iter().enumerate() {
        let mut b = fs::read(f).unwrap();
        b.extend_from_slice(format!("\n% copy {i}\n").as_bytes());
        fs::write(f, b).unwrap();
    }
}

fn finished(events: &std::sync::mpsc::Receiver<Event>, n: usize) -> Vec<(PathBuf, Outcome)> {
    let mut out = Vec::new();
    while out.len() < n {
        match events
            .recv_timeout(Duration::from_secs(120))
            .expect("scheduler stalled")
        {
            Event::Finished { path, outcome, .. } => out.push((path, *outcome)),
            Event::Removed { path, .. } => out.push((path, Outcome::Skipped(Skip::Dismissed))),
            _ => {}
        }
    }
    out
}

#[test]
fn higher_directory_goes_first() {
    let Some(rt) = runtime() else {
        eprintln!("skipped: runtime files missing");
        return;
    };
    let (d, files) = setup("prio", &["b1.pdf", "b2.pdf", "a1.pdf"]);
    make_unique(&files);
    let (sched, events) = start(&d, &rt, 0); // paused
    sched.enqueue(1, &files[0]);
    sched.enqueue(1, &files[1]);
    sched.enqueue(0, &files[2]);
    assert!(sched.enqueue(0, &files[2]).is_none(), "queued twice");
    sched.set_cap(1);
    let order: Vec<String> = finished(&events, 3)
        .into_iter()
        .map(|(p, o)| {
            assert!(matches!(o, Outcome::Replaced { .. }), "{o:?}");
            p.file_name().unwrap().to_string_lossy().into_owned()
        })
        .collect();
    assert_eq!(order, ["a1.pdf", "b1.pdf", "b2.pdf"]);
    sched.wait_idle();
    drop(sched);
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn dropping_and_clearing() {
    let Some(rt) = runtime() else {
        eprintln!("skipped: runtime files missing");
        return;
    };
    let (d, files) = setup("clear", &["x.pdf", "y.pdf", "z.pdf"]);
    make_unique(&files);
    let (sched, events) = start(&d, &rt, 0);
    sched.enqueue(0, &files[0]);
    sched.enqueue(1, &files[1]);
    sched.enqueue(1, &files[2]);
    // Directory of rank 1 removed: its files go.
    let dropped = sched.drop_where(|_, rank| rank == 1);
    assert_eq!(dropped.len(), 2);
    // Clearing the queue dismisses x.pdf in the state DB.
    assert_eq!(sched.clear(), vec![files[0].clone()]);
    assert!(sched.status().files.is_empty());
    let removed = finished(&events, 3);
    assert_eq!(removed.len(), 3);
    drop(sched);
    let state = State::open(&d.join("state.sqlite")).unwrap();
    let hash = okra::state::hash_file(&files[0]).unwrap();
    assert_eq!(
        state.find_by_hash(&hash).unwrap().unwrap().status,
        Status::Dismissed
    );
    // Files untouched.
    assert!(!d.join("x.ORIG.pdf").exists() && !d.join("ORIGINALS/x.ORIG.pdf").exists());
    let _ = fs::remove_dir_all(&d);
}
