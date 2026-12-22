//! Directory watcher: finds candidate PDFs in the monitored directories and hands them out
//! once they are stable (ADR-0030). Only the top level of each directory is looked at (ADR-0005).
//! A file is stable when its size and modification time stay unchanged for `settle` (ADR-0008).
//! Change notifications from `notify` only speed things up; periodic rescans are the safety net.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant, SystemTime};

use notify::{RecommendedWatcher, RecursiveMode, Watcher as _};

use crate::fsops;

/// Default time a file's size and modification time must stay unchanged before it is handed out.
pub const SETTLE: Duration = Duration::from_secs(3);
/// Full rescan interval, besides change notifications.
pub const RESCAN: Duration = Duration::from_secs(30);

/// True for files to process: `*.pdf` and Word's `*.docx` (ADR-0153; extension
/// case-insensitive), not hidden, not a backup, not a temporary file (nor Word's lock file
/// `~$name.docx`, there while the document is open).
pub fn is_candidate(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let is_input = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf") || e.eq_ignore_ascii_case("docx"));
    is_input
        && !name.starts_with('.')
        && !name.starts_with("~$")
        && !name.ends_with(fsops::TEMP_SUFFIX)
        && !fsops::is_backup(path)
        && !fsops::is_aside(path)
}

struct Track {
    dir: PathBuf,
    len: u64,
    modified: Option<SystemTime>,
    since: Instant,
    handed: bool,
    /// Modification time of `X.OKRA.pdf` when this file was last handed again for the
    /// swap (ADR-0063), so a swap that can't happen isn't retried every rescan.
    aside_seen: Option<SystemTime>,
}

type EventResult = notify::Result<notify::Event>;

/// Watches directories and reports candidate files once they are stable.
pub struct Watcher {
    dirs: Vec<PathBuf>,
    /// Priority of each directory (0 highest): a pattern's directories share one.
    ranks: Vec<usize>,
    settle: Duration,
    tx: Sender<EventResult>,
    rx: Receiver<EventResult>,
    notifier: Option<RecommendedWatcher>,
    watched: HashSet<PathBuf>,
    dirty: HashSet<PathBuf>,
    last_full: Option<Instant>,
    tracks: HashMap<PathBuf, Track>,
    /// Full rescan interval: `RESCAN`, longer while the TUI dozes (PLAN 23).
    rescan: Duration,
}

impl Watcher {
    /// Watches `dirs` with their ranks (0 highest), top level only. A directory that can't
    /// be watched is kept and scanned once it becomes readable.
    pub fn new(dirs: Vec<(PathBuf, usize)>, settle: Duration) -> Self {
        let (tx, rx) = channel();
        let notifier = notify::recommended_watcher(tx.clone()).ok();
        let (dirs, ranks) = dirs.into_iter().unzip();
        let mut w = Watcher {
            dirs,
            ranks,
            settle,
            tx,
            rx,
            notifier,
            watched: HashSet::new(),
            dirty: HashSet::new(),
            last_full: None,
            tracks: HashMap::new(),
            rescan: RESCAN,
        };
        w.watch_missing();
        w
    }

    /// Replaces the directories and their ranks. Files of removed directories are
    /// forgotten; new directories are scanned at the next poll.
    pub fn set_dirs(&mut self, ranked: Vec<(PathBuf, usize)>) {
        let (dirs, ranks): (Vec<PathBuf>, Vec<usize>) = ranked.into_iter().unzip();
        let keep: HashSet<&PathBuf> = dirs.iter().collect();
        if let Some(n) = self.notifier.as_mut() {
            for d in self.watched.iter().filter(|d| !keep.contains(d)) {
                let _ = n.unwatch(d);
            }
        }
        self.watched.retain(|d| keep.contains(d));
        self.dirty.retain(|d| keep.contains(d));
        self.tracks.retain(|_, t| keep.contains(&t.dir));
        for d in dirs.iter().filter(|d| !self.dirs.contains(d)) {
            self.dirty.insert(d.clone());
        }
        self.dirs = dirs;
        self.ranks = ranks;
        self.watch_missing();
    }

    /// The monitored directories, in rank order.
    /// Hands every stable file again at the next `poll` (after the state DB was cleared).
    pub fn rehand(&mut self) {
        for t in self.tracks.values_mut() {
            t.handed = false;
        }
    }

    /// Hands file `path` again at the next `poll` (it was forgotten). Paths are compared
    /// as the file system resolves them. Whether it was being watched.
    pub fn rehand_path(&mut self, path: &Path) -> bool {
        let want = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let mut found = false;
        for (p, t) in self.tracks.iter_mut() {
            if *p == want || fs::canonicalize(p).is_ok_and(|c| c == want) {
                t.handed = false;
                found = true;
            }
        }
        found
    }

    /// Hands again the files of `forget` log entries (`Scheduler::try_forgotten`): a path's
    /// file, or every file for an entry without one (`okra forget --all`).
    pub fn rehand_forgotten(&mut self, forgotten: &[Option<String>]) {
        for f in forgotten {
            match f {
                Some(p) => {
                    self.rehand_path(Path::new(p));
                }
                None => self.rehand(),
            }
        }
    }

    pub fn dirs(&self) -> &[PathBuf] {
        &self.dirs
    }

    /// Sets the full rescan interval (`RESCAN` awake, longer dozing: PLAN 23).
    pub fn set_rescan(&mut self, every: Duration) {
        self.rescan = every;
    }

    /// Candidates that became stable since the last call, as (rank, path), sorted by rank then
    /// path. Never blocks.
    pub fn poll(&mut self, now: Instant) -> Vec<(usize, PathBuf)> {
        self.drain_events();
        let full = self
            .last_full
            .is_none_or(|t| now.saturating_duration_since(t) >= self.rescan);
        if full {
            self.last_full = Some(now);
            self.watch_missing();
        }
        let to_scan: Vec<PathBuf> = self
            .dirs
            .iter()
            .filter(|d| full || self.dirty.contains(*d))
            .cloned()
            .collect();
        self.dirty.clear();

        let mut scanned_paths = HashSet::new();
        for dir in &to_scan {
            let Ok(entries) = fs::read_dir(dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if !is_candidate(&path) {
                    continue;
                }
                let Ok(meta) = entry.metadata() else { continue };
                if !meta.is_file() {
                    continue;
                }
                self.observe(dir, &path, meta.len(), meta.modified().ok(), now);
                scanned_paths.insert(path);
            }
        }
        let scanned_dirs: HashSet<&PathBuf> = to_scan.iter().collect();
        self.tracks
            .retain(|p, t| !scanned_dirs.contains(&t.dir) || scanned_paths.contains(p));

        // Re-check pending files not covered by this scan.
        let pending: Vec<(PathBuf, PathBuf)> = self
            .tracks
            .iter()
            .filter(|(p, t)| !t.handed && !scanned_paths.contains(*p))
            .map(|(p, t)| (p.clone(), t.dir.clone()))
            .collect();
        for (path, dir) in pending {
            match fs::metadata(&path) {
                Ok(m) if m.is_file() => self.observe(&dir, &path, m.len(), m.modified().ok(), now),
                _ => {
                    self.tracks.remove(&path);
                }
            }
        }

        // A file whose OCR'd version waits as X.OKRA.pdf (it was open in another program):
        // hand it again once nobody has it open, so the scheduler swaps it in (ADR-0063).
        if full {
            for (path, t) in self.tracks.iter_mut().filter(|(_, t)| t.handed) {
                let aside = fs::metadata(fsops::aside_path(path)).and_then(|m| m.modified());
                if let Ok(m) = aside
                    && t.aside_seen != Some(m)
                    && !fsops::in_use(path)
                {
                    t.aside_seen = Some(m);
                    t.handed = false;
                }
            }
        }

        let mut out = Vec::new();
        for (path, t) in self.tracks.iter_mut() {
            if !t.handed
                && now.saturating_duration_since(t.since) >= self.settle
                && let Some(rank) = self
                    .dirs
                    .iter()
                    .position(|d| *d == t.dir)
                    .map(|i| self.ranks[i])
            {
                t.handed = true;
                out.push((rank, path.clone()));
            }
        }
        out.sort();
        out
    }

    fn observe(
        &mut self,
        dir: &Path,
        path: &Path,
        len: u64,
        modified: Option<SystemTime>,
        now: Instant,
    ) {
        match self.tracks.get_mut(path) {
            Some(t) if t.len == len && t.modified == modified => {}
            Some(t) => {
                t.len = len;
                t.modified = modified;
                t.since = now;
                t.handed = false;
            }
            None => {
                self.tracks.insert(
                    path.to_path_buf(),
                    Track {
                        dir: dir.to_path_buf(),
                        len,
                        modified,
                        since: now,
                        handed: false,
                        aside_seen: None,
                    },
                );
            }
        }
    }

    fn drain_events(&mut self) {
        while let Ok(ev) = self.rx.try_recv() {
            let Ok(ev) = ev else { continue };
            for p in &ev.paths {
                for d in &self.dirs {
                    if p.parent() == Some(d.as_path()) || p == d {
                        self.dirty.insert(d.clone());
                    }
                }
            }
        }
    }

    /// Tries to start watching directories not yet watched (failures are retried later).
    fn watch_missing(&mut self) {
        if self.notifier.is_none() {
            self.notifier = notify::recommended_watcher(self.tx.clone()).ok();
        }
        let Some(n) = self.notifier.as_mut() else {
            return;
        };
        for d in &self.dirs {
            if !self.watched.contains(d) && n.watch(d, RecursiveMode::NonRecursive).is_ok() {
                self.watched.insert(d.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Directories ranked by position.
    fn ranked(dirs: Vec<PathBuf>) -> Vec<(PathBuf, usize)> {
        dirs.into_iter().enumerate().map(|(i, d)| (d, i)).collect()
    }
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct TempDir(PathBuf);
    impl TempDir {
        fn new() -> Self {
            static N: AtomicUsize = AtomicUsize::new(0);
            let p = std::env::temp_dir().join(format!(
                "okra-watch-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::SeqCst)
            ));
            let _ = fs::remove_dir_all(&p);
            fs::create_dir_all(&p).unwrap();
            TempDir(p)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn after(t: Instant, d: Duration) -> Instant {
        t + d + Duration::from_millis(1)
    }

    #[test]
    fn hands_out_after_settle_once() {
        let tmp = TempDir::new();
        let f = tmp.0.join("a.pdf");
        fs::write(&f, b"one").unwrap();
        let mut w = Watcher::new(ranked(vec![tmp.0.clone()]), SETTLE);
        let t0 = Instant::now();
        assert!(w.poll(t0).is_empty());
        assert!(w.poll(t0 + Duration::from_secs(1)).is_empty());
        assert_eq!(w.poll(after(t0, SETTLE)), vec![(0, f.clone())]);
        assert!(w.poll(after(t0, SETTLE * 2)).is_empty());
        assert!(w.poll(after(t0, RESCAN * 2)).is_empty());
    }

    #[test]
    fn rehand_hands_stable_files_again() {
        let tmp = TempDir::new();
        let f = tmp.0.join("a.pdf");
        fs::write(&f, b"one").unwrap();
        let mut w = Watcher::new(ranked(vec![tmp.0.clone()]), SETTLE);
        let t0 = Instant::now();
        w.poll(t0);
        assert_eq!(w.poll(after(t0, SETTLE)).len(), 1);
        w.rehand();
        assert_eq!(w.poll(after(t0, SETTLE * 2)), vec![(0, f)]);
    }

    #[test]
    fn a_forgotten_path_alone_is_handed_again() {
        let tmp = TempDir::new();
        let (a, b) = (tmp.0.join("a.pdf"), tmp.0.join("b.pdf"));
        fs::write(&a, b"one").unwrap();
        fs::write(&b, b"two").unwrap();
        let mut w = Watcher::new(ranked(vec![tmp.0.clone()]), SETTLE);
        let t0 = Instant::now();
        w.poll(t0);
        assert_eq!(w.poll(after(t0, SETTLE)).len(), 2);
        w.rehand_forgotten(&[Some(b.display().to_string())]);
        assert_eq!(w.poll(after(t0, SETTLE * 2)), vec![(0, b)]);
        assert!(!w.rehand_path(&tmp.0.join("c.pdf")));
        w.rehand_forgotten(&[None]);
        assert_eq!(w.poll(after(t0, SETTLE * 3)).len(), 2);
    }

    #[test]
    fn file_with_a_result_aside_is_handed_again_once() {
        let tmp = TempDir::new();
        let f = tmp.0.join("a.pdf");
        fs::write(&f, b"one").unwrap();
        let mut w = Watcher::new(ranked(vec![tmp.0.clone()]), SETTLE);
        let t0 = Instant::now();
        w.poll(t0);
        assert_eq!(w.poll(after(t0, SETTLE)).len(), 1);
        // Saved as a.OKRA.pdf because a.pdf was open: at the next full scan a.pdf comes
        // back (not in use here), and only once for this a.OKRA.pdf.
        fs::write(tmp.0.join("a.OKRA.pdf"), b"ocrd").unwrap();
        assert_eq!(w.poll(after(t0, RESCAN)), vec![(0, f.clone())]);
        assert!(w.poll(after(t0, RESCAN * 2)).is_empty());
        assert!(w.poll(after(t0, RESCAN * 3)).is_empty());
    }

    #[test]
    fn changed_file_handed_out_again() {
        let tmp = TempDir::new();
        let f = tmp.0.join("a.pdf");
        fs::write(&f, b"one").unwrap();
        let mut w = Watcher::new(ranked(vec![tmp.0.clone()]), SETTLE);
        let t0 = Instant::now();
        w.poll(t0);
        assert_eq!(w.poll(after(t0, SETTLE)).len(), 1);
        fs::write(&f, b"longer content").unwrap();
        let t1 = after(t0, RESCAN);
        assert!(w.poll(t1).is_empty());
        assert_eq!(w.poll(after(t1, SETTLE)), vec![(0, f)]);
    }

    #[test]
    fn non_candidates_ignored() {
        for n in [
            "a.txt",
            ".hidden.pdf",
            "X.ORIG.pdf",
            "X.ORIG.2.pdf",
            "X.OKRA.pdf",
            "x.pdf.okra-tmp",
            "~$amended claims.docx",
            "a.doc",
        ] {
            assert!(!is_candidate(Path::new(n)), "{n}");
        }
        assert!(is_candidate(Path::new("amended claims.DOCX")));
        let tmp = TempDir::new();
        for n in [
            "a.txt",
            ".hidden.pdf",
            "X.ORIG.pdf",
            "X.ORIG.2.pdf",
            "x.pdf.okra-tmp",
            "UPPER.PDF",
        ] {
            fs::write(tmp.0.join(n), b"x").unwrap();
        }
        fs::create_dir(tmp.0.join("sub.pdf")).unwrap();
        let mut w = Watcher::new(ranked(vec![tmp.0.clone()]), SETTLE);
        let t0 = Instant::now();
        w.poll(t0);
        assert_eq!(
            w.poll(after(t0, SETTLE)),
            vec![(0, tmp.0.join("UPPER.PDF"))]
        );
    }

    #[test]
    fn ranks_follow_dir_order() {
        let a = TempDir::new();
        let b = TempDir::new();
        let fa = a.0.join("a.pdf");
        let fb = b.0.join("b.pdf");
        fs::write(&fa, b"x").unwrap();
        fs::write(&fb, b"x").unwrap();
        let mut w = Watcher::new(ranked(vec![a.0.clone(), b.0.clone()]), SETTLE);
        let t0 = Instant::now();
        w.poll(t0);
        assert_eq!(
            w.poll(after(t0, SETTLE)),
            vec![(0, fa.clone()), (1, fb.clone())]
        );

        w.set_dirs(ranked(vec![b.0.clone(), a.0.clone()]));
        assert_eq!(w.dirs(), &[b.0.clone(), a.0.clone()]);
        fs::write(&fa, b"changed").unwrap();
        fs::write(&fb, b"changed").unwrap();
        let t1 = after(t0, RESCAN);
        w.poll(t1);
        assert_eq!(w.poll(after(t1, SETTLE)), vec![(0, fb), (1, fa)]);
    }

    #[test]
    fn removed_dir_never_handed_out() {
        let a = TempDir::new();
        let b = TempDir::new();
        fs::write(a.0.join("a.pdf"), b"x").unwrap();
        let fb = b.0.join("b.pdf");
        fs::write(&fb, b"x").unwrap();
        let mut w = Watcher::new(ranked(vec![a.0.clone(), b.0.clone()]), SETTLE);
        let t0 = Instant::now();
        w.poll(t0);
        w.set_dirs(ranked(vec![b.0.clone()]));
        assert_eq!(w.poll(after(t0, SETTLE)), vec![(0, fb)]);
        assert!(w.poll(after(t0, RESCAN * 2)).is_empty());
    }

    #[test]
    fn missing_dir_found_once_created() {
        let tmp = TempDir::new();
        let d = tmp.0.join("later");
        let mut w = Watcher::new(ranked(vec![d.clone()]), SETTLE);
        let t0 = Instant::now();
        assert!(w.poll(t0).is_empty());
        fs::create_dir(&d).unwrap();
        let f = d.join("a.pdf");
        fs::write(&f, b"x").unwrap();
        let t1 = after(t0, RESCAN);
        w.poll(t1);
        assert_eq!(w.poll(after(t1, SETTLE)), vec![(0, f)]);
    }
}
