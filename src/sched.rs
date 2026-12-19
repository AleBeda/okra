//! The scheduler (ADR-0010, ADR-0030): one global priority queue of work items keyed by
//! (directory rank, file arrival, stage), a pool of worker threads capped at N cores (the cap
//! can change while running), progress events and the ETA.
//!
//! Per file: `Prepare` (dedup check, page kinds, language) makes its `Page` items runnable;
//! the last page done queues `Finish` (assemble, backup, replace, state DB). A failed page
//! fails the file; its other pages are dropped (stale generation). A failed file is prepared
//! once more (ADR-0008), then left alone.

use crate::job::{self, Check, MAX_ATTEMPTS, Outcome};
use crate::pipeline::engines::{Engines, PaddlePool};
use crate::pipeline::imaging::raster::PageKind;
use crate::pipeline::imaging::render::Render;
use crate::pipeline::{self, Page, Plan};
use crate::state::State;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

pub type FileId = u64;

/// What the UI and the CLI are told.
#[derive(Debug)]
pub enum Event {
    Queued {
        id: FileId,
        path: PathBuf,
        rank: usize,
    },
    Prepared {
        id: FileId,
        pages: usize,
        ocr_pages: usize,
    },
    PageDone {
        id: FileId,
        done: usize,
        total: usize,
    },
    /// An attempt failed; the file is tried again.
    Retrying { id: FileId, error: String },
    Finished {
        id: FileId,
        path: PathBuf,
        /// Boxed: much larger than the other events.
        outcome: Box<Outcome>,
        /// Processing time and time since queued (`None` if never started).
        times: Option<job::Times>,
    },
    /// Dropped from the queue (directory removed, queue cleared).
    Removed { id: FileId, path: PathBuf },
}

/// A file's progress for the UI.
#[derive(Debug, Clone, PartialEq)]
pub struct FileStatus {
    pub id: FileId,
    pub path: PathBuf,
    pub rank: usize,
    /// `None` until prepared.
    pub pages: Option<usize>,
    pub done: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Status {
    pub files: Vec<FileStatus>,
    /// Estimated time for all known work.
    pub eta: Duration,
    pub cap: usize,
}

/// Page classes with their own speed (ETA).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Class {
    LatinOcr,
    CjkOcr,
    Digital,
}

/// Seconds per page by class, as an exponentially weighted moving average (pure; ADR-0030).
#[derive(Debug, Clone)]
pub struct Eta {
    per_page: HashMap<Class, f64>,
}

/// Weight of the newest measurement.
const EWMA_ALPHA: f64 = 0.2;
/// Page count assumed for files not yet prepared, before any file has been.
const DEFAULT_PAGES: f64 = 30.0;

impl Default for Eta {
    /// Starting values measured on the corpus: Tesseract ~1.5 s, Paddle ~5 s per page and
    /// core, born-digital pages ~0.05 s.
    fn default() -> Self {
        Eta {
            per_page: HashMap::from([
                (Class::LatinOcr, 1.5),
                (Class::CjkOcr, 5.0),
                (Class::Digital, 0.05),
            ]),
        }
    }
}

impl Eta {
    pub fn record(&mut self, class: Class, seconds: f64) {
        let v = self.per_page.entry(class).or_insert(seconds);
        *v = EWMA_ALPHA * seconds + (1.0 - EWMA_ALPHA) * *v;
    }

    pub fn seconds_per_page(&self, class: Class) -> f64 {
        self.per_page[&class]
    }

    /// Time for `remaining` pages by class plus `unprepared` files of `avg_pages` Latin
    /// pages each, on `workers` workers.
    pub fn estimate(
        &self,
        remaining: &HashMap<Class, usize>,
        unprepared: usize,
        avg_pages: Option<f64>,
        workers: usize,
    ) -> Duration {
        let mut total: f64 = remaining
            .iter()
            .map(|(c, n)| *n as f64 * self.seconds_per_page(*c))
            .sum();
        total += unprepared as f64
            * avg_pages.unwrap_or(DEFAULT_PAGES)
            * self.seconds_per_page(Class::LatinOcr);
        Duration::from_secs_f64(total / workers.max(1) as f64)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Stage {
    Finish,
    Prepare,
    Page(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Item {
    rank: usize,
    arrival: u64,
    stage: Stage,
    file: FileId,
    generation: u32,
}

struct Entry {
    path: PathBuf,
    rank: usize,
    arrival: u64,
    generation: u32,
    hash: Option<String>,
    plan: Option<Arc<Plan>>,
    pages: Vec<Option<Page>>,
    done: usize,
    /// Page classes of the pages not done yet.
    classes: Vec<Class>,
    /// `Finish` is running: the file can't be dropped any more.
    finishing: bool,
    /// When it was queued, and when its first step began (ADR-0040).
    queued: Instant,
    started: Option<Instant>,
}

struct Inner {
    queue: BinaryHeap<Reverse<Item>>,
    files: HashMap<FileId, Entry>,
    next_id: FileId,
    cap: usize,
    workers: usize,
    shutdown: bool,
    eta: Eta,
    prepared_pages: (usize, usize),
}

struct Shared {
    inner: Mutex<Inner>,
    /// Workers wait here for work; `wait_idle` for an empty schedule.
    changed: Condvar,
    state: Mutex<State>,
    render: Render,
    opts: Mutex<job::Options>,
    tessdata: PathBuf,
    models: PathBuf,
    /// PaddleOCR engines, shared by the workers (ADR-0065).
    paddle: Arc<PaddlePool>,
    events: Sender<Event>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn opts(&self) -> job::Options {
        self.opts.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn send(&self, e: Event) {
        let _ = self.events.send(e);
    }
}

pub struct Scheduler {
    shared: Arc<Shared>,
    handles: Mutex<Vec<JoinHandle<()>>>,
}

/// Where to find the OCR models and how to process.
pub struct Config {
    pub cap: usize,
    pub opts: job::Options,
    pub tessdata: PathBuf,
    pub models: PathBuf,
}

impl Scheduler {
    /// Starts `config.cap` workers. Events arrive on the returned receiver.
    pub fn start(config: Config, state: State, render: Render) -> (Scheduler, Receiver<Event>) {
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(Shared {
            inner: Mutex::new(Inner {
                queue: BinaryHeap::new(),
                files: HashMap::new(),
                next_id: 1,
                cap: 0,
                workers: 0,
                shutdown: false,
                eta: Eta::default(),
                prepared_pages: (0, 0),
            }),
            changed: Condvar::new(),
            state: Mutex::new(state),
            render,
            opts: Mutex::new(config.opts),
            tessdata: config.tessdata,
            paddle: PaddlePool::for_workers(config.models.clone(), config.cap),
            models: config.models,
            events: tx,
        });
        let s = Scheduler {
            shared,
            handles: Mutex::new(Vec::new()),
        };
        s.set_cap(config.cap);
        (s, rx)
    }

    /// Changes the number of workers; workers above the cap finish their item and park.
    /// 0 pauses the scheduler.
    pub fn set_cap(&self, cap: usize) {
        let mut inner = self.shared.lock();
        inner.cap = cap;
        let mut handles = self.handles.lock().unwrap_or_else(|e| e.into_inner());
        while inner.workers < cap {
            let index = inner.workers;
            inner.workers += 1;
            let shared = self.shared.clone();
            let spawned = std::thread::Builder::new()
                .name(format!("worker-{index}"))
                .spawn(move || worker(shared, index));
            match spawned {
                Ok(h) => handles.push(h),
                Err(_) => {
                    inner.workers -= 1;
                    break;
                }
            }
        }
        drop(inner);
        self.shared.changed.notify_all();
    }

    /// Queues `path` from the directory of `rank` (0 highest). `None` if it is queued or
    /// running already.
    pub fn enqueue(&self, rank: usize, path: &Path) -> Option<FileId> {
        let mut inner = self.shared.lock();
        if inner.files.values().any(|e| e.path == path) {
            return None;
        }
        let id = inner.next_id;
        inner.next_id += 1;
        let arrival = id;
        inner.files.insert(
            id,
            Entry {
                path: path.to_path_buf(),
                rank,
                arrival,
                generation: 0,
                hash: None,
                plan: None,
                pages: Vec::new(),
                done: 0,
                classes: Vec::new(),
                finishing: false,
                queued: Instant::now(),
                started: None,
            },
        );
        inner.queue.push(Reverse(Item {
            rank,
            arrival,
            stage: Stage::Prepare,
            file: id,
            generation: 0,
        }));
        drop(inner);
        self.shared.send(Event::Queued {
            id,
            path: path.to_path_buf(),
            rank,
        });
        self.shared.changed.notify_all();
        Some(id)
    }

    /// Drops queued files matching `pred(path, rank)` (a directory removed from monitoring).
    /// Files already writing their outputs finish. Returns the dropped paths.
    pub fn drop_where(&self, pred: impl Fn(&Path, usize) -> bool) -> Vec<PathBuf> {
        let mut inner = self.shared.lock();
        let ids: Vec<FileId> = inner
            .files
            .iter()
            .filter(|(_, e)| !e.finishing && pred(&e.path, e.rank))
            .map(|(id, _)| *id)
            .collect();
        let mut dropped = Vec::new();
        for id in ids {
            if let Some(e) = inner.files.remove(&id) {
                self.shared.render.close(&e.path);
                self.shared.send(Event::Removed {
                    id,
                    path: e.path.clone(),
                });
                dropped.push(e.path);
            }
        }
        drop(inner);
        self.shared.changed.notify_all();
        dropped
    }

    /// Clears the queue: drops every file not yet writing its outputs and marks it dismissed
    /// in the state DB (taken again only if its content changes; ADR-0007).
    pub fn clear(&self) -> Vec<PathBuf> {
        let dropped = self.drop_where(|_, _| true);
        let state = self.shared.state();
        for p in &dropped {
            if let Ok(hash) = crate::state::hash_file(p) {
                let shown = p.display().to_string();
                let _ = state.dismiss(&shown, &hash);
                let _ = state.log(Some(&shown), "dismissed", "queue cleared");
            }
        }
        dropped
    }

    /// New directory ranks (the directory order changed): `rank(path)` gives a queued file's
    /// new rank, `None` keeps it. Queued work is reordered accordingly.
    pub fn rerank(&self, rank: impl Fn(&Path) -> Option<usize>) {
        let mut inner = self.shared.lock();
        let mut changed = HashMap::new();
        for (id, e) in inner.files.iter_mut() {
            if let Some(r) = rank(&e.path)
                && r != e.rank
            {
                e.rank = r;
                changed.insert(*id, r);
            }
        }
        if changed.is_empty() {
            return;
        }
        let items: Vec<Reverse<Item>> = std::mem::take(&mut inner.queue)
            .into_iter()
            .map(|Reverse(mut i)| {
                if let Some(r) = changed.get(&i.file) {
                    i.rank = *r;
                }
                Reverse(i)
            })
            .collect();
        inner.queue = BinaryHeap::from(items);
    }

    /// New processing options (language, text outputs) for files prepared or finished from
    /// now on.
    pub fn set_options(&self, opts: job::Options) {
        *self.shared.opts.lock().unwrap_or_else(|e| e.into_inner()) = opts;
    }

    /// The models directory (the chemistry add-on's place, `smiles::problem`).
    pub fn models(&self) -> &std::path::Path {
        &self.shared.models
    }

    /// A warning in the log, shown red in the terminal UI.
    pub fn warn(&self, detail: &str) {
        let _ = self.shared.state().log(None, "warning", detail);
    }

    /// The newest `limit` log entries of the state DB.
    pub fn log(&self, limit: usize) -> Vec<crate::state::LogEntry> {
        self.shared.state().recent_log(limit).unwrap_or_default()
    }

    /// Forgets every file in the state DB (ADR-0034); returns how many records.
    pub fn forget_all(&self) -> usize {
        let state = self.shared.state();
        let n = state.forget_all().unwrap_or(0);
        let _ = state.log(None, "forget", &format!("{n} file record(s) forgotten"));
        n
    }

    pub fn clear_log(&self) {
        let _ = self.shared.state().clear_log();
    }

    pub fn status(&self) -> Status {
        let inner = self.shared.lock();
        let mut files: Vec<FileStatus> = inner
            .files
            .iter()
            .map(|(id, e)| FileStatus {
                id: *id,
                path: e.path.clone(),
                rank: e.rank,
                pages: e.plan.as_ref().map(|p| p.info.pages()),
                done: e.done,
            })
            .collect();
        files.sort_by_key(|f| (f.rank, f.id));
        let mut remaining: HashMap<Class, usize> = HashMap::new();
        for e in inner.files.values() {
            for c in &e.classes {
                *remaining.entry(*c).or_default() += 1;
            }
        }
        let unprepared = inner.files.values().filter(|e| e.plan.is_none()).count();
        let (n, pages) = inner.prepared_pages;
        let avg = (n > 0).then(|| pages as f64 / n as f64);
        Status {
            files,
            eta: inner
                .eta
                .estimate(&remaining, unprepared, avg, inner.cap.min(inner.workers)),
            cap: inner.cap,
        }
    }

    /// Blocks until no file is queued or running.
    pub fn wait_idle(&self) {
        let mut inner = self.shared.lock();
        while !inner.files.is_empty() {
            inner = self
                .shared
                .changed
                .wait(inner)
                .unwrap_or_else(|e| e.into_inner());
        }
    }
}

impl Drop for Scheduler {
    fn drop(&mut self) {
        self.shared.lock().shutdown = true;
        self.shared.changed.notify_all();
        let handles = std::mem::take(&mut *self.handles.lock().unwrap_or_else(|e| e.into_inner()));
        for h in handles {
            let _ = h.join();
        }
    }
}

/// The next runnable item for worker `index`, or `None` on shutdown.
fn next(shared: &Shared, index: usize) -> Option<Item> {
    let mut inner = shared.lock();
    loop {
        if inner.shutdown {
            return None;
        }
        if index < inner.cap {
            while let Some(Reverse(item)) = inner.queue.pop() {
                let live = inner
                    .files
                    .get(&item.file)
                    .is_some_and(|e| e.generation == item.generation);
                if live {
                    if item.stage == Stage::Finish
                        && let Some(e) = inner.files.get_mut(&item.file)
                    {
                        e.finishing = true;
                    }
                    return Some(item);
                }
            }
        }
        inner = shared
            .changed
            .wait(inner)
            .unwrap_or_else(|e| e.into_inner());
    }
}

fn worker(shared: Arc<Shared>, index: usize) {
    let mut engines = Engines::with_paddle(
        shared.tessdata.clone(),
        shared.models.clone(),
        shared.paddle.clone(),
    );
    while let Some(item) = next(&shared, index) {
        match item.stage {
            Stage::Prepare => prepare(&shared, item, &mut engines),
            Stage::Page(i) => page(&shared, item, i, &mut engines),
            Stage::Finish => finish(&shared, item),
        }
        shared.changed.notify_all();
    }
}

/// The entry's path and plan if `item` is still current.
fn current(shared: &Shared, item: Item) -> Option<(PathBuf, Option<Arc<Plan>>, Option<String>)> {
    let inner = shared.lock();
    let e = inner.files.get(&item.file)?;
    (e.generation == item.generation).then(|| (e.path.clone(), e.plan.clone(), e.hash.clone()))
}

fn prepare(shared: &Shared, item: Item, engines: &mut Engines) {
    let Some((path, _, _)) = current(shared, item) else {
        return;
    };
    let check = job::check(&path, &shared.state());
    let hash = match check {
        Ok(Check::Go(hash)) => hash,
        Ok(Check::Skip(skip)) => return finished(shared, item.file, &path, Outcome::Skipped(skip)),
        Ok(Check::SwapIn { hash, aside }) => {
            let outcome =
                job::swap_and_record(&path, &hash, &aside, &shared.state(), &shared.opts().dirs)
                    .unwrap_or_else(|e| Outcome::Failed {
                        error: format!("state database: {e:#}"),
                        attempts: MAX_ATTEMPTS,
                    });
            return finished(shared, item.file, &path, outcome);
        }
        Err(e) => {
            // The state DB or the file can't be read: report, don't retry.
            let outcome = Outcome::Failed {
                error: format!("{e:#}"),
                attempts: MAX_ATTEMPTS,
            };
            return finished(shared, item.file, &path, outcome);
        }
    };
    let started = Instant::now();
    // A Word file: no pages to queue, its text files now (ADR-0153).
    if pipeline::docx::is_docx(&path) {
        let opts = shared.opts();
        let recorded = job::record(
            &path,
            &hash,
            job::docx(&path, &opts),
            &shared.state(),
            times(shared, item.file),
            (opts.log, &opts.dirs),
        );
        let outcome = match recorded {
            Ok(Outcome::Failed { attempts, error }) if attempts < MAX_ATTEMPTS => {
                return retry(shared, item.file, error);
            }
            Ok(outcome) => outcome,
            Err(e) => Outcome::Failed {
                error: format!("state database: {e:#}"),
                attempts: MAX_ATTEMPTS,
            },
        };
        return finished(shared, item.file, &path, outcome);
    }
    let plan = pipeline::plan(&shared.render, &path, engines, shared.opts().language);
    let plan = match plan {
        Ok(mut p) => {
            p.mermaid = shared.opts().mermaid;
            p.deskew = shared.opts().deskew;
            p.preset = shared.opts().preset;
            p.reorder_pdf = shared.opts().reorder_pdf;
            p.turn_sheets = shared.opts().turn_sheets;
            p.npl_figure_charts = shared.opts().npl_figure_charts;
            p.smiles = shared.opts().smiles;
            p.critic_markup = shared.opts().critic_markup;
            Arc::new(p)
        }
        Err(e) => return failed(shared, item, &path, &hash, e),
    };
    let latin = plan.language.lang.is_latin();
    let classes: Vec<Class> = plan
        .info
        .kinds
        .iter()
        .map(|&kind| match (kind, latin) {
            (PageKind::Digital, _) => Class::Digital,
            (_, true) => Class::LatinOcr,
            (_, false) => Class::CjkOcr,
        })
        .collect();
    let total = classes.len();
    let ocr_pages = classes.iter().filter(|c| **c != Class::Digital).count();
    let mut inner = shared.lock();
    let Some(e) = inner.files.get_mut(&item.file) else {
        return;
    };
    if e.generation != item.generation {
        return;
    }
    e.hash = Some(hash);
    e.plan = Some(plan);
    e.started.get_or_insert(started);
    e.pages = (0..total).map(|_| None).collect();
    e.done = 0;
    e.classes = classes;
    let (rank, arrival) = (e.rank, e.arrival);
    for i in 0..total {
        inner.queue.push(Reverse(Item {
            rank,
            arrival,
            stage: Stage::Page(i),
            file: item.file,
            generation: item.generation,
        }));
    }
    inner.prepared_pages.0 += 1;
    inner.prepared_pages.1 += total;
    // Preparation (language detection) costs about one page.
    inner.eta.record(
        if latin {
            Class::LatinOcr
        } else {
            Class::CjkOcr
        },
        started.elapsed().as_secs_f64().min(60.0),
    );
    drop(inner);
    shared.send(Event::Prepared {
        id: item.file,
        pages: total,
        ocr_pages,
    });
}

fn page(shared: &Shared, item: Item, index: usize, engines: &mut Engines) {
    let Some((path, Some(plan), hash)) = current(shared, item) else {
        return;
    };
    let started = Instant::now();
    let result = pipeline::page(&shared.render, &plan, index, engines);
    let seconds = started.elapsed().as_secs_f64();
    let page = match result {
        Ok(p) => p,
        Err(e) => {
            let e = e.context(format!("page {}", index + 1));
            return failed(shared, item, &path, &hash.unwrap_or_default(), e);
        }
    };
    let class = match &page {
        Page::Ocr(_, lang, ..) if lang.is_latin() => Class::LatinOcr,
        Page::Ocr(..) => Class::CjkOcr,
        _ => Class::Digital,
    };
    let mut inner = shared.lock();
    inner.eta.record(class, seconds);
    let Some(e) = inner.files.get_mut(&item.file) else {
        return;
    };
    if e.generation != item.generation {
        return;
    }
    e.pages[index] = Some(page);
    e.done += 1;
    // The page's class may differ from the plan's guess (a page in another language).
    let pos = e.classes.iter().position(|c| *c == class).unwrap_or(0);
    if pos < e.classes.len() {
        e.classes.remove(pos);
    }
    let (done, total) = (e.done, e.pages.len());
    if done == total {
        let (rank, arrival) = (e.rank, e.arrival);
        inner.queue.push(Reverse(Item {
            rank,
            arrival,
            stage: Stage::Finish,
            file: item.file,
            generation: item.generation,
        }));
    }
    drop(inner);
    shared.send(Event::PageDone {
        id: item.file,
        done,
        total,
    });
}

fn finish(shared: &Shared, item: Item) {
    let (path, plan, hash, pages) = {
        let mut inner = shared.lock();
        let Some(e) = inner.files.get_mut(&item.file) else {
            return;
        };
        let pages: Option<Vec<Page>> = std::mem::take(&mut e.pages).into_iter().collect();
        (e.path.clone(), e.plan.clone(), e.hash.clone(), pages)
    };
    let (Some(plan), Some(hash), Some(pages)) = (plan, hash, pages) else {
        return;
    };
    // The mermaid switch as it is now, not when the file was started (owner: `g` turned on
    // while a file was in work gave no claim-tree chart); the pages' charts stay as read.
    let opts = shared.opts();
    let plan = if plan.mermaid == opts.mermaid {
        plan
    } else {
        let mut p = (*plan).clone();
        p.mermaid = opts.mermaid;
        Arc::new(p)
    };
    let result = job::finish(&plan, pages, &hash, &opts);
    shared.render.close(&path);
    let recorded = job::record(
        &path,
        &hash,
        result,
        &shared.state(),
        times(shared, item.file),
        (shared.opts().log, &shared.opts().dirs),
    );
    match recorded {
        Ok(Outcome::Failed { attempts, error }) if attempts < MAX_ATTEMPTS => {
            retry(shared, item.file, error)
        }
        Ok(outcome) => finished(shared, item.file, &path, outcome),
        Err(e) => finished(
            shared,
            item.file,
            &path,
            Outcome::Failed {
                error: format!("state database: {e:#}"),
                attempts: MAX_ATTEMPTS,
            },
        ),
    }
}

/// A prepare or page step failed: record it, then retry the file or give up.
fn failed(shared: &Shared, item: Item, path: &Path, hash: &str, error: anyhow::Error) {
    {
        // Drop the file's other pages now (stale generation).
        let mut inner = shared.lock();
        match inner.files.get_mut(&item.file) {
            Some(e) if e.generation == item.generation => e.generation += 1,
            _ => return,
        }
    }
    shared.render.close(path);
    let recorded = job::record(
        path,
        hash,
        Err(error),
        &shared.state(),
        times(shared, item.file),
        (shared.opts().log, &shared.opts().dirs),
    );
    match recorded {
        Ok(Outcome::Failed { attempts, error }) if attempts < MAX_ATTEMPTS => {
            retry(shared, item.file, error)
        }
        Ok(outcome) => finished(shared, item.file, path, outcome),
        Err(e) => finished(
            shared,
            item.file,
            path,
            Outcome::Failed {
                error: format!("state database: {e:#}"),
                attempts: MAX_ATTEMPTS,
            },
        ),
    }
}

/// Queues the file's preparation again, under a new generation.
fn retry(shared: &Shared, file: FileId, error: String) {
    let mut inner = shared.lock();
    let Some(e) = inner.files.get_mut(&file) else {
        return;
    };
    e.generation += 1;
    e.plan = None;
    e.pages.clear();
    e.done = 0;
    e.classes.clear();
    e.finishing = false;
    let item = Item {
        rank: e.rank,
        arrival: e.arrival,
        stage: Stage::Prepare,
        file,
        generation: e.generation,
    };
    inner.queue.push(Reverse(item));
    drop(inner);
    shared.send(Event::Retrying { id: file, error });
}

fn finished(shared: &Shared, file: FileId, path: &Path, outcome: Outcome) {
    let times = times(shared, file);
    shared.lock().files.remove(&file);
    shared.send(Event::Finished {
        id: file,
        path: path.to_path_buf(),
        outcome: Box::new(outcome),
        times,
    });
}

/// How long file `file` has taken so far (`None` if it never started).
fn times(shared: &Shared, file: FileId) -> Option<job::Times> {
    let inner = shared.lock();
    let e = inner.files.get(&file)?;
    let now = chrono::Local::now();
    let ago = |d: Duration| now - chrono::Duration::from_std(d).unwrap_or_default();
    let (work, total) = (e.started?.elapsed(), e.queued.elapsed());
    Some(job::Times {
        work,
        total,
        detected: ago(total),
        started: ago(work),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_follow_directory_then_arrival_then_stage() {
        let item = |rank, arrival, stage| {
            Reverse(Item {
                rank,
                arrival,
                stage,
                file: arrival,
                generation: 0,
            })
        };
        let mut q = BinaryHeap::from(vec![
            item(1, 1, Stage::Prepare),
            item(0, 3, Stage::Page(0)),
            item(0, 2, Stage::Page(5)),
            item(0, 2, Stage::Page(1)),
            item(0, 2, Stage::Finish),
            item(0, 3, Stage::Prepare),
        ]);
        let order: Vec<(usize, u64, Stage)> = std::iter::from_fn(|| q.pop())
            .map(|Reverse(i)| (i.rank, i.arrival, i.stage))
            .collect();
        assert_eq!(
            order,
            [
                (0, 2, Stage::Finish),
                (0, 2, Stage::Page(1)),
                (0, 2, Stage::Page(5)),
                (0, 3, Stage::Prepare),
                (0, 3, Stage::Page(0)),
                (1, 1, Stage::Prepare),
            ]
        );
    }

    #[test]
    fn eta_from_classes_and_workers() {
        let mut eta = Eta::default();
        for _ in 0..50 {
            eta.record(Class::LatinOcr, 2.0);
        }
        assert!((eta.seconds_per_page(Class::LatinOcr) - 2.0).abs() < 0.01);
        let remaining = HashMap::from([(Class::LatinOcr, 10), (Class::CjkOcr, 2)]);
        // (10 × 2 + 2 × 5) / 2 workers = 15 s; plus 1 unprepared file of 4 pages × 2 s / 2.
        let d = eta.estimate(&remaining, 1, Some(4.0), 2);
        assert!((d.as_secs_f64() - 19.0).abs() < 0.1, "{d:?}");
    }
}
