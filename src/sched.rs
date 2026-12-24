//! The scheduler (ADR-0010, ADR-0030): one global priority queue of work items keyed by
//! (directory rank, file arrival, stage), a pool of worker threads capped at N cores (the cap
//! can change while running), progress events and the ETA.
//!
//! Per file: `Prepare` (dedup check, page kinds, language) makes its `Page` items runnable;
//! the last page done queues `Finish` (assemble, backup, replace, state DB). A failed page
//! fails the file; its other pages are dropped (stale generation). A failed file is prepared
//! once more (ADR-0008), then left alone. A panic in a step counts as a failure.

use crate::job::{self, Check, MAX_ATTEMPTS, Outcome};
use crate::pipeline::engines::{Engines, PaddlePool};
use crate::pipeline::imaging::raster::PageKind;
use crate::pipeline::imaging::render::Render;
use crate::pipeline::{self, Page, Plan};
use crate::resume;
use crate::state::State;
use anyhow::{Result, anyhow};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::panic::{AssertUnwindSafe, catch_unwind};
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
        /// Pages read before a quit and taken as saved (PLAN 44).
        resumed: usize,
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
    /// A worker has taken it up.
    pub working: bool,
    /// Held by the user (`hold`): no worker takes it.
    pub held: bool,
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
    /// A worker has taken one of its items.
    taken: bool,
    /// Held by the user: its items wait in `Inner::parked`.
    held: bool,
    /// When it was queued, and when its first step began (ADR-0040).
    queued: Instant,
    started: Option<Instant>,
}

struct Inner {
    queue: BinaryHeap<Reverse<Item>>,
    /// Items of held files, back in the queue when the file is released.
    parked: Vec<Item>,
    files: HashMap<FileId, Entry>,
    next_id: FileId,
    cap: usize,
    workers: usize,
    shutdown: bool,
    eta: Eta,
    prepared_pages: (usize, usize),
}

/// Neither lock is taken while the other is held: a worker holding `state` that waited for
/// `inner` and `hold` doing the reverse stopped okra for good.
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
    /// Pages read before a quit (`resume`).
    pages: Option<PathBuf>,
    read_page: ReadPage,
    events: Sender<Event>,
}

impl Shared {
    /// Drops the queued files whose id matches (not those writing their outputs).
    fn drop_files(&self, pred: impl Fn(FileId) -> bool) -> Vec<PathBuf> {
        let mut inner = self.lock();
        let ids: Vec<FileId> = inner
            .files
            .iter()
            .filter(|(id, e)| !e.finishing && pred(**id))
            .map(|(id, _)| *id)
            .collect();
        inner.parked.retain(|i| !ids.contains(&i.file));
        let mut dropped = Vec::new();
        for id in ids {
            if let Some(e) = inner.files.remove(&id) {
                self.render.close(&e.path);
                self.send(Event::Removed {
                    id,
                    path: e.path.clone(),
                });
                dropped.push(e.path);
            }
        }
        drop(inner);
        self.changed.notify_all();
        dropped
    }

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
    /// The last `drop_missing`.
    missing: Mutex<Option<JoinHandle<()>>>,
}

/// Where to find the OCR models and how to process.
pub struct Config {
    pub cap: usize,
    pub opts: job::Options,
    pub tessdata: PathBuf,
    pub models: PathBuf,
    /// Where pages read before a quit are kept (`resume`, PLAN 44); `None`: not kept.
    pub pages: Option<PathBuf>,
    /// `pipeline::page`; the scheduler's tests put a step of their own in its place.
    pub read_page: ReadPage,
}

/// Reads one page of a document.
pub type ReadPage = fn(&Render, &Plan, usize, &mut Engines) -> Result<Page>;

impl Scheduler {
    /// Starts `config.cap` workers. Events arrive on the returned receiver.
    pub fn start(config: Config, state: State, render: Render) -> (Scheduler, Receiver<Event>) {
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(Shared {
            inner: Mutex::new(Inner {
                queue: BinaryHeap::new(),
                parked: Vec::new(),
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
            pages: config.pages,
            read_page: config.read_page,
            events: tx,
        });
        if let Some(root) = &shared.pages {
            resume::prune(root);
        }
        let s = Scheduler {
            shared,
            handles: Mutex::new(Vec::new()),
            missing: Mutex::new(None),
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
                taken: false,
                held: false,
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
        let ids: Vec<FileId> = {
            let inner = self.shared.lock();
            inner
                .files
                .iter()
                .filter(|(_, e)| pred(&e.path, e.rank))
                .map(|(id, _)| *id)
                .collect()
        };
        self.shared.drop_files(|i| ids.contains(&i))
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
                self.forget_pages(&hash);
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

    /// The models directory (the add-ons' place, `Addon::problem`).
    pub fn models(&self) -> &std::path::Path {
        &self.shared.models
    }

    /// An entry of okra's own in the log (`stitched`, PLAN 39).
    pub fn note(&self, path: Option<&str>, event: &str, detail: &str) {
        let _ = self.shared.state().log(path, event, detail);
    }

    /// A warning in the log, shown red in the terminal UI.
    pub fn warn(&self, detail: &str) {
        let _ = self.shared.state().log(None, "warning", detail);
    }

    /// The newest `limit` log entries, or `None` while a worker uses the state DB (the UI
    /// doesn't wait for it).
    pub fn try_log(&self, limit: usize) -> Option<Vec<crate::state::LogEntry>> {
        let state = self.shared.state.try_lock().ok()?;
        state.recent_log(limit).ok()
    }

    /// The newest log entry's id (`State::last_log_id`).
    pub fn last_log_id(&self) -> i64 {
        self.shared.state().last_log_id().unwrap_or(0)
    }

    /// The `forget` entries after log entry `*after` (`State::forgotten_since`), moving
    /// `*after` past them; empty while a worker uses the state DB (the UI never waits).
    pub fn try_forgotten(&self, after: &mut i64) -> Vec<Option<String>> {
        let Ok(state) = self.shared.state.try_lock() else {
            return Vec::new();
        };
        // The log was cleared: its ids start again.
        if state.last_log_id().is_ok_and(|last| last < *after) {
            *after = 0;
        }
        let found = state.forgotten_since(*after).unwrap_or_default();
        if let Some((id, _)) = found.last() {
            *after = *id;
        }
        found.into_iter().map(|(_, p)| p).collect()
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

    /// Holds queued file `id`, or releases it if held; returns whether it is now held.
    /// A held file keeps its place and the pages already read; pages in work finish. The
    /// hold is kept in the state DB, so the file waits again after a restart.
    pub fn hold(&self, id: FileId) -> Option<bool> {
        let (path, hash, held) = {
            let inner = self.shared.lock();
            let e = inner.files.get(&id).filter(|e| !e.finishing)?;
            (e.path.clone(), e.hash.clone(), !e.held)
        };
        let hash = match hash {
            Some(h) => h,
            None => crate::state::hash_file(&path).ok()?,
        };
        // Released: in the state DB first, where the worker taking the file looks.
        if !held {
            self.note_hold(&path, &hash, held);
        }
        {
            let mut inner = self.shared.lock();
            let inner = &mut *inner;
            let e = inner.files.get_mut(&id).filter(|e| !e.finishing)?;
            e.held = held;
            if held {
                let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut inner.queue)
                    .into_iter()
                    .partition(|Reverse(i)| i.file == id);
                inner.queue = BinaryHeap::from(rest);
                inner.parked.extend(mine.into_iter().map(|Reverse(i)| i));
            } else {
                let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut inner.parked)
                    .into_iter()
                    .partition(|i| i.file == id);
                inner.parked = rest;
                inner.queue.extend(mine.into_iter().map(Reverse));
            }
        }
        if held {
            self.note_hold(&path, &hash, held);
        }
        self.shared.changed.notify_all();
        Some(held)
    }

    /// A hold or release kept in the state DB and the log.
    fn note_hold(&self, path: &Path, hash: &str, held: bool) {
        let shown = path.display().to_string();
        let state = self.shared.state();
        let _ = if held {
            state.hold(&shown, hash)
        } else {
            state.release(hash)
        };
        let _ = state.log(
            Some(&shown),
            if held { "held" } else { "released" },
            if held {
                "held in the queue (h releases it)"
            } else {
                "released: processed in its turn"
            },
        );
    }

    /// Moves queued file `id` behind the other files of its directory (pages already read
    /// are kept).
    pub fn later(&self, id: FileId) -> bool {
        let mut inner = self.shared.lock();
        let inner = &mut *inner;
        let arrival = inner.next_id;
        let Some(e) = inner.files.get_mut(&id).filter(|e| !e.finishing) else {
            return false;
        };
        inner.next_id += 1;
        e.arrival = arrival;
        let items: Vec<Reverse<Item>> = std::mem::take(&mut inner.queue)
            .into_iter()
            .map(|Reverse(mut i)| {
                if i.file == id {
                    i.arrival = arrival;
                }
                Reverse(i)
            })
            .collect();
        inner.queue = BinaryHeap::from(items);
        for i in inner.parked.iter_mut().filter(|i| i.file == id) {
            i.arrival = arrival;
        }
        true
    }

    /// Removes queued file `id` and marks it dismissed, as `clear` does for all.
    pub fn remove(&self, id: FileId) -> Option<PathBuf> {
        let path = self.shared.drop_files(|i| i == id).pop()?;
        let hash = crate::state::hash_file(&path);
        let state = self.shared.state();
        if let Ok(hash) = hash {
            let shown = path.display().to_string();
            let _ = state.dismiss(&shown, &hash);
            let _ = state.log(Some(&shown), "dismissed", "removed from the queue");
            self.forget_pages(&hash);
        }
        Some(path)
    }

    /// A dismissed file's saved pages go (PLAN 44).
    fn forget_pages(&self, hash: &str) {
        if let Some(root) = &self.shared.pages {
            resume::remove(root, hash);
        }
    }

    /// Drops queued files that are no longer there (deleted or moved away), on a thread of its
    /// own: asking a network folder about each file takes time, which the UI doesn't have.
    /// Nothing if the last check is still at it.
    pub fn drop_missing(&self) {
        let mut check = self.missing.lock().unwrap_or_else(|e| e.into_inner());
        if check.as_ref().is_none_or(|c| c.is_finished()) {
            let shared = self.shared.clone();
            *check = Some(std::thread::spawn(move || drop_missing(&shared)));
        }
    }

    /// Stops at once for a quit: no new work; pages being read are abandoned, files writing
    /// their outputs finish first (seconds). The process can then exit without waiting for
    /// the workers.
    pub fn quit(&self) {
        let mut inner = self.shared.lock();
        inner.shutdown = true;
        self.shared.changed.notify_all();
        while inner.files.values().any(|e| e.finishing) {
            inner = self
                .shared
                .changed
                .wait(inner)
                .unwrap_or_else(|e| e.into_inner());
        }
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
                working: e.taken && !e.held,
                held: e.held,
            })
            .collect();
        files.sort_by_key(|f| (f.rank, f.id));
        let mut remaining: HashMap<Class, usize> = HashMap::new();
        for e in inner.files.values().filter(|e| !e.held) {
            for c in &e.classes {
                *remaining.entry(*c).or_default() += 1;
            }
        }
        let unprepared = inner
            .files
            .values()
            .filter(|e| e.plan.is_none() && !e.held)
            .count();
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
                let Some(e) = inner.files.get_mut(&item.file) else {
                    continue;
                };
                if e.generation != item.generation {
                    continue;
                }
                if e.held {
                    inner.parked.push(item);
                    continue;
                }
                e.taken = true;
                if item.stage == Stage::Finish {
                    e.finishing = true;
                }
                return Some(item);
            }
        }
        inner = shared
            .changed
            .wait(inner)
            .unwrap_or_else(|e| e.into_inner());
    }
}

/// `Scheduler::drop_missing`.
fn drop_missing(shared: &Shared) {
    let mut queued: Vec<(FileId, PathBuf)> = {
        let inner = shared.lock();
        let files = inner.files.iter().filter(|(_, e)| !e.finishing);
        files.map(|(id, e)| (*id, e.path.clone())).collect()
    };
    queued.retain(|(_, p)| !p.exists());
    if queued.is_empty() {
        return;
    }
    for p in shared.drop_files(|id| queued.iter().any(|(gone, _)| *gone == id)) {
        let _ = shared.state().log(
            Some(&p.display().to_string()),
            "gone",
            "no longer there: dropped from the queue",
        );
    }
}

fn worker(shared: Arc<Shared>, index: usize) {
    crate::priority::worker();
    let new_engines = || {
        Engines::with_paddle(
            shared.tessdata.clone(),
            shared.models.clone(),
            shared.paddle.clone(),
        )
    };
    let mut engines = new_engines();
    while let Some(item) = next(&shared, index) {
        let step = catch_unwind(AssertUnwindSafe(|| match item.stage {
            Stage::Prepare => prepare(&shared, item, &mut engines),
            Stage::Page(i) => page(&shared, item, i, &mut engines),
            Stage::Finish => finish(&shared, item),
        }));
        if let Err(panic) = step {
            // The engines may have stopped half-way through a page.
            engines = new_engines();
            crashed(&shared, item, crate::crash::message(&*panic));
        }
        shared.changed.notify_all();
    }
}

/// An internal error (a panic) in a step of the file: an attempt that failed, like any other.
/// The crash hook has written its report (`crash`).
fn crashed(shared: &Shared, item: Item, what: &str) {
    let (path, hash) = {
        let mut inner = shared.lock();
        let Some(e) = inner.files.get_mut(&item.file) else {
            return;
        };
        if e.generation != item.generation {
            return;
        }
        // Or `quit` would wait for it.
        e.finishing = false;
        (e.path.clone(), e.hash.clone())
    };
    let error = format!("internal error: {what}");
    // A file is recorded under its content hash, not known yet while it is prepared.
    match hash.map_or_else(|| crate::state::hash_file(&path), Ok) {
        Ok(hash) => failed(shared, item, &path, &hash, anyhow!(error)),
        Err(_) => {
            let attempts = MAX_ATTEMPTS;
            finished(
                shared,
                item.file,
                &path,
                Outcome::Failed { error, attempts },
            )
        }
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
    let check = job::check(&path, || shared.state());
    let hash = match check {
        Ok(Check::Go(hash)) => hash,
        // Held before okra was restarted: it waits again, its preparation parked.
        Ok(Check::Held(hash)) => {
            let mut inner = shared.lock();
            if let Some(e) = inner.files.get_mut(&item.file) {
                e.hash = Some(hash);
                e.held = true;
                e.taken = false;
                inner.parked.push(item);
            }
            return;
        }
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
        let result = job::docx(&path, &shared.opts());
        return conclude(shared, item.file, &path, &hash, result);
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
            p.latex = shared.opts().latex;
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
    // Pages read before a quit (PLAN 44): taken as they are, the others queued.
    let saved = shared
        .pages
        .as_ref()
        .map(|root| resume::Entry::new(root, &hash, &plan));
    let pages: Vec<Option<Page>> = (0..total)
        .map(|i| saved.as_ref().and_then(|s| s.load(i)))
        .collect();
    let resumed = pages.iter().filter(|p| p.is_some()).count();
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
    e.classes = classes
        .into_iter()
        .zip(&pages)
        .filter(|(_, p)| p.is_none())
        .map(|(c, _)| c)
        .collect();
    let missing: Vec<usize> = (0..total).filter(|&i| pages[i].is_none()).collect();
    e.pages = pages;
    e.done = resumed;
    let (rank, arrival) = (e.rank, e.arrival);
    for &i in &missing {
        inner.queue.push(Reverse(Item {
            rank,
            arrival,
            stage: Stage::Page(i),
            file: item.file,
            generation: item.generation,
        }));
    }
    if missing.is_empty() {
        inner.queue.push(Reverse(Item {
            rank,
            arrival,
            stage: Stage::Finish,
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
    if resumed > 0 {
        let _ = shared.state().log(
            Some(&path.display().to_string()),
            "resumed",
            &format!("{resumed} of {total} pages read before the last quit, kept"),
        );
    }
    shared.send(Event::Prepared {
        id: item.file,
        pages: total,
        ocr_pages,
        resumed,
    });
}

fn page(shared: &Shared, item: Item, index: usize, engines: &mut Engines) {
    let Some((path, Some(plan), hash)) = current(shared, item) else {
        return;
    };
    let started = Instant::now();
    let result = (shared.read_page)(&shared.render, &plan, index, engines);
    let seconds = started.elapsed().as_secs_f64();
    let page = match result {
        Ok(p) => p,
        Err(e) => {
            let e = e.context(format!("page {}", index + 1));
            return failed(shared, item, &path, &hash.unwrap_or_default(), e);
        }
    };
    if let (Some(root), Some(hash)) = (&shared.pages, &hash) {
        resume::Entry::new(root, hash, &plan).save(index, &page);
    }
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
    conclude(shared, item.file, &path, &hash, result);
}

/// Records an attempt's result, then retries the file or takes it off the schedule.
fn conclude(shared: &Shared, file: FileId, path: &Path, hash: &str, result: Result<Outcome>) {
    // Before the state is locked: `times` locks the schedule (see `Shared`).
    let times = times(shared, file);
    let opts = shared.opts();
    let recorded = job::record(
        path,
        hash,
        result,
        &shared.state(),
        times,
        (opts.log, &opts.dirs),
    );
    match recorded {
        Ok(Outcome::Failed { attempts, error }) if attempts < MAX_ATTEMPTS => {
            retry(shared, file, error)
        }
        Ok(outcome) => finished(shared, file, path, outcome),
        Err(e) => finished(
            shared,
            file,
            path,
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
        // Quitting: pages abandoned as the process ends fail for that reason only; not an
        // attempt (owner: two quits would have marked the file failed for good).
        if inner.shutdown {
            return;
        }
        match inner.files.get_mut(&item.file) {
            Some(e) if e.generation == item.generation => e.generation += 1,
            _ => return,
        }
    }
    shared.render.close(path);
    conclude(shared, item.file, path, hash, Err(error));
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
    let entry = shared.lock().files.remove(&file);
    // Written, skipped or given up: its saved pages go (PLAN 44).
    if let (Some(root), Some(hash)) = (&shared.pages, entry.and_then(|e| e.hash)) {
        resume::remove(root, &hash);
    }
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
