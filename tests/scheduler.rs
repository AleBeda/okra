//! The scheduler (ADR-0030): strict directory priority, dropping a directory's files, clearing
//! the queue, holding, resuming, failures. The pages are made up (`read_page`), so no OCR;
//! pdfium still opens the files, so the runtime files are needed (`scripts/fetch-runtime.sh`).
//! `tests/inplace.rs` and `tests/process.rs` go through the scheduler with real OCR.

mod common;

use okra::fsops::Retry;
use okra::job::{MAX_ATTEMPTS, Options, Outcome, Skip};
use okra::pipeline::engines::Engines;
use okra::pipeline::imaging::render::Render;
use okra::pipeline::lang::Lang;
use okra::pipeline::{Page, Plan};
use okra::sched::{Config, Event, Scheduler};
use okra::state::{State, Status};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;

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

/// Set once `quit.pdf` may be read past its first page.
static QUIT: AtomicBool = AtomicBool::new(false);

/// A page of text of its own. `bad*.pdf` panics on its last page, as a bug in the pipeline
/// would; `quit*.pdf` is still in work after its first page until `QUIT` is set.
fn made_up(_: &Render, plan: &Plan, index: usize, _: &mut Engines) -> anyhow::Result<Page> {
    let name = plan.path.file_name().unwrap().to_string_lossy();
    if name.starts_with("bad") && index + 1 == plan.info.pages() {
        panic!("a bug");
    }
    while name.starts_with("quit") && index > 0 && !QUIT.load(Relaxed) {
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok(Page::Extracted(format!("Text of page {}.", index + 1)))
}

fn start(dir: &Path, runtime: &Path, cap: usize) -> (Scheduler, std::sync::mpsc::Receiver<Event>) {
    let config = Config {
        cap,
        opts: Options {
            language: Some(Lang::Eng),
            txt: true,
            md: None,
            retry: Retry::default(),
            page: Default::default(),
            log: Default::default(),
            dirs: Default::default(),
        },
        tessdata: runtime.join("tessdata"),
        models: runtime.join("models"),
        pages: Some(dir.join("pages")),
        read_page: made_up,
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
    let Some(rt) = common::runtime() else {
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
            assert!(matches!(o, Outcome::TextOnly { .. }), "{o:?}");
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
    let Some(rt) = common::runtime() else {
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

#[test]
fn holding_moving_and_removing_one_file() {
    let Some(rt) = common::runtime() else {
        return;
    };
    let (d, files) = setup("hold", &["a.pdf", "b.pdf", "c.pdf", "gone.pdf"]);
    make_unique(&files);
    let (sched, events) = start(&d, &rt, 0); // paused
    let ids: Vec<_> = files.iter().map(|f| sched.enqueue(0, f).unwrap()).collect();
    // a held, b moved behind c, gone.pdf deleted: c, then b; a waits, gone.pdf leaves.
    assert_eq!(sched.hold(ids[0]), Some(true));
    assert!(sched.later(ids[1]));
    fs::remove_file(&files[3]).unwrap();
    sched.drop_missing();
    while sched.status().files.len() > 3 {
        std::thread::sleep(Duration::from_millis(5));
    }
    sched.set_cap(1);
    let order: Vec<String> = finished(&events, 3)
        .into_iter()
        .map(|(p, _)| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(order, ["gone.pdf", "c.pdf", "b.pdf"]);
    let held = sched.status().files;
    assert!(
        held.len() == 1 && held[0].held && !held[0].working,
        "{held:?}"
    );
    // The hold is in the state DB: a restart queues it held again.
    let hash = okra::state::hash_file(&files[0]).unwrap();
    sched.quit();
    drop(sched);
    let state = State::open(&d.join("state.sqlite")).unwrap();
    assert_eq!(
        state.find_by_hash(&hash).unwrap().unwrap().status,
        Status::Held
    );
    drop(state);
    let (sched, events) = start(&d, &rt, 1);
    let id = sched.enqueue(0, &files[0]).unwrap();
    std::thread::sleep(Duration::from_secs(2));
    let s = sched.status().files;
    assert!(s.len() == 1 && s[0].held, "{s:?}");
    // Released: processed.
    assert_eq!(sched.hold(id), Some(false));
    let done = finished(&events, 1);
    assert!(
        matches!(done[0].1, Outcome::TextOnly { .. }),
        "{:?}",
        done[0].1
    );
    drop(sched);
    let _ = fs::remove_dir_all(&d);
}

/// PLAN 44: a file quit after its first page resumes from the saved pages at the next start,
/// writes the text an uninterrupted run writes, and its saved pages go once it is written.
#[test]
fn a_quit_file_resumes_from_its_saved_pages() {
    let Some(rt) = common::runtime() else {
        return;
    };
    let (d, _) = setup("resume", &[]);
    let files: Vec<PathBuf> = ["whole.pdf", "quit.pdf"]
        .iter()
        .map(|n| {
            let p = d.join(n);
            fs::copy("tests/data/sample3.pdf", &p).unwrap();
            p
        })
        .collect();
    make_unique(&files);
    let hash = okra::state::hash_file(&files[1]).unwrap();
    let saved = d.join("pages").join(&hash);

    // Uninterrupted, for the text to compare with.
    let (sched, events) = start(&d, &rt, 1);
    sched.enqueue(0, &files[0]);
    assert!(matches!(
        finished(&events, 1)[0].1,
        Outcome::TextOnly { .. }
    ));
    drop(sched);

    // Quit once the first page is done.
    let (sched, events) = start(&d, &rt, 1);
    sched.enqueue(0, &files[1]);
    loop {
        match events
            .recv_timeout(Duration::from_secs(120))
            .expect("stalled")
        {
            Event::PageDone { .. } => break,
            Event::Finished { outcome, .. } => panic!("finished before the quit: {outcome:?}"),
            _ => {}
        }
    }
    sched.quit();
    QUIT.store(true, Relaxed);
    drop(sched);
    assert!(saved.exists(), "no page saved");

    // The next start takes the saved pages.
    let (sched, events) = start(&d, &rt, 1);
    sched.enqueue(0, &files[1]);
    let mut resumed = 0;
    let outcome = loop {
        match events
            .recv_timeout(Duration::from_secs(120))
            .expect("stalled")
        {
            Event::Prepared { resumed: r, .. } => resumed = r,
            Event::Finished { outcome, .. } => break *outcome,
            _ => {}
        }
    };
    assert!(matches!(outcome, Outcome::TextOnly { .. }), "{outcome:?}");
    assert!(resumed >= 1, "nothing resumed");
    let text = |p: &Path| {
        let t = fs::read_to_string(p.with_extension("txt")).unwrap();
        t.lines().skip(1).collect::<Vec<_>>().join("\n")
    };
    assert_eq!(text(&files[1]), text(&files[0]));
    assert!(
        !saved.exists(),
        "saved pages kept after the file was written"
    );
    drop(sched);
    let _ = fs::remove_dir_all(&d);
}

/// A panic is a failed attempt: the file fails like any other, its worker goes on with the
/// next one, and quitting doesn't wait for it.
#[test]
fn a_panic_fails_its_file_only() {
    let Some(rt) = common::runtime() else {
        return;
    };
    let (d, files) = setup("panic", &["bad.pdf", "good.pdf"]);
    make_unique(&files);
    let (sched, events) = start(&d, &rt, 1);
    for f in &files {
        sched.enqueue(0, f);
    }
    let done = finished(&events, 2);
    let outcome = |i: usize| &done.iter().find(|(p, _)| *p == files[i]).unwrap().1;
    assert!(
        matches!(outcome(0), Outcome::Failed { error, attempts: MAX_ATTEMPTS }
            if error == "internal error: a bug"),
        "{:?}",
        outcome(0)
    );
    assert!(
        matches!(outcome(1), Outcome::TextOnly { .. }),
        "{:?}",
        outcome(1)
    );
    sched.quit();
    drop(sched);
    let state = State::open(&d.join("state.sqlite")).unwrap();
    let hash = okra::state::hash_file(&files[0]).unwrap();
    let kept = state.find_by_hash(&hash).unwrap().unwrap();
    assert_eq!(kept.status, Status::Failed);
    let _ = fs::remove_dir_all(&d);
}

/// Files held and released while others are recorded: the state DB and the schedule, each
/// under a lock of its own, were once locked in both orders, and okra stopped for good.
#[test]
fn holding_while_files_are_recorded() {
    let Some(rt) = common::runtime() else {
        return;
    };
    let (d, _) = setup("locks", &[]);
    let files: Vec<PathBuf> = (0..400)
        .map(|i| {
            let p = d.join(format!("x{i}.pdf"));
            fs::write(&p, format!("not a PDF, so it fails at once: {i}")).unwrap();
            p
        })
        .collect();
    let (sched, events) = start(&d, &rt, 0);
    // Never dropped: dropping waits for the workers, for ever if they are stuck.
    let sched: &'static Scheduler = Box::leak(Box::new(sched));
    let ids: Vec<_> = files.iter().map(|f| sched.enqueue(0, f).unwrap()).collect();
    sched.set_cap(8);
    std::thread::spawn(move || {
        let start = std::time::Instant::now();
        while !sched.status().files.is_empty() {
            for &id in &ids {
                if sched.hold(id) == Some(true) {
                    sched.hold(id);
                }
            }
            // Then only now and then: a release forgets the file's failed attempts, so on a
            // slow computer the last file was tried again and again for ever.
            if start.elapsed() > Duration::from_secs(2) {
                std::thread::sleep(Duration::from_secs(1));
            }
        }
    });
    let done = finished(&events, files.len());
    assert!(
        done.iter()
            .all(|(_, o)| matches!(o, Outcome::Failed { .. })),
    );
    let _ = fs::remove_dir_all(&d);
}
