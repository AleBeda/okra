//! Processing one file in place (ADR-0003, ADR-0007, ADR-0008, ADR-0029).
//!
//! Order, chosen so that a failure at any step leaves `X.pdf` as it was:
//! 1. skip backups, files the state DB knows (done, dismissed, failed twice) and okra's own
//!    output (PDF marker);
//! 2. process into temporary files next to `X.pdf`;
//! 3. no page OCR'd (born-digital): write the text files only, the PDF stays untouched;
//! 4. else write the text files, clone the backup `X.ORIG.pdf` (an existing backup with the
//!    same content is reused), replace `X.pdf` atomically, record both hashes.
//!
//! A failed attempt removes its temporary files and is recorded; the file is tried once
//! more, then left alone until its content changes.

use crate::fsops::{self, Retry};
use crate::pipeline::engines::Engines;
use crate::pipeline::lang::Lang;
use crate::pipeline::md::MdName;
use crate::pipeline::render::Render;
use crate::pipeline::{self, Page, Plan, Summary, pdfwrite};
use crate::state::{self, State, Status};
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

/// Attempts per file content (ADR-0008: retry once).
pub const MAX_ATTEMPTS: u32 = 2;

#[derive(Debug, Clone)]
pub struct Options {
    /// `None`: detect (ADR-0021).
    pub language: Option<Lang>,
    /// Write `X.txt`.
    pub txt: bool,
    /// Write the Markdown file under this name (ADR-0024).
    pub md: Option<MdName>,
    pub retry: Retry,
    /// Flowcharts on drawing sheets as mermaid in the text files (ADR-0042).
    pub mermaid: bool,
    /// Scanned pages straightened and laid out on a standard sheet (ADR-0059).
    pub deskew: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    /// `X.ORIG.pdf` and the like.
    Backup,
    /// Processed before (state DB), possibly under another name.
    Done,
    /// okra's own output (state DB or PDF marker).
    Output,
    /// Cleared from the queue by the user; taken again only if its content changes.
    Dismissed,
    /// Failed `MAX_ATTEMPTS` times; taken again only if its content changes.
    Failed,
    /// Its OCR'd version waits as `X.OKRA.pdf` while another program has it open (ADR-0063).
    Aside,
}

impl Skip {
    /// Why a file was skipped, and how to have it processed after all (for the user).
    pub fn explain(self) -> &'static str {
        match self {
            Skip::Backup => "a backup okra made (X.ORIG.pdf); backups are never processed",
            Skip::Done => {
                "processed before (same content, maybe under another name); \
                 `okra forget FILE` to process it again (for other text outputs, say)"
            }
            Skip::Output => {
                "already has okra's text layer; to OCR it again, copy its backup X.ORIG.pdf \
                 to a new name and process that"
            }
            Skip::Dismissed => {
                "dismissed from the queue before; `okra forget FILE` to take it again"
            }
            Skip::Failed => "failed twice before; `okra forget FILE` to try again",
            Skip::Aside => {
                "still open in another program; its OCR'd version is X.OKRA.pdf, which \
                 replaces it once it is closed (watched folders: by itself; else process it again)"
            }
        }
    }
}

#[derive(Debug)]
pub enum Outcome {
    /// Text layer added: `X.pdf` replaced, original in `backup`.
    Replaced {
        summary: Summary,
        backup: PathBuf,
        /// The text files written (`X.txt`, `X.md`).
        texts: Vec<PathBuf>,
    },
    /// `X.pdf` was open in another program and couldn't be replaced: the result is in
    /// `aside` (`X.OKRA.pdf`), `X.pdf` is untouched and has no backup (ADR-0063).
    SavedAside {
        summary: Summary,
        aside: PathBuf,
        texts: Vec<PathBuf>,
    },
    /// An earlier `X.OKRA.pdf` replaced `X.pdf` once that was closed; no OCR this time.
    SwappedIn {
        backup: PathBuf,
        from: PathBuf,
    },
    /// Nothing to OCR (born-digital): only the text files were written.
    TextOnly {
        summary: Summary,
        texts: Vec<PathBuf>,
    },
    Skipped(Skip),
    /// Gave up after the last attempt; `X.pdf` is untouched.
    Failed {
        error: String,
        attempts: u32,
    },
}

/// Result of the dedup check.
#[derive(Debug, Clone, PartialEq)]
pub enum Check {
    Skip(Skip),
    /// To be processed; its content hash.
    Go(String),
    /// Processed before while open in another program: its result `aside` (`X.OKRA.pdf`)
    /// is to replace it (ADR-0063).
    SwapIn {
        hash: String,
        aside: PathBuf,
    },
}

/// The dedup check (ADR-0007, ADR-0029): backups, files the state DB knows (done, dismissed,
/// failed `MAX_ATTEMPTS` times), okra's own output (state DB or marker; a marked file not yet
/// in the DB is recorded).
pub fn check(path: &Path, state: &State) -> Result<Check> {
    if fsops::is_backup(path) {
        return Ok(Check::Skip(Skip::Backup));
    }
    let shown = path.display().to_string();
    let hash = state::hash_file(path).with_context(|| format!("cannot read {shown}"))?;
    if let Some(r) = state.find_by_hash(&hash)? {
        let skip = match r.status {
            Status::Done if r.input_hash != hash => Some(Skip::Output),
            Status::Done => {
                let aside = fsops::aside_path(path);
                if aside.is_file()
                    && r.output_hash.as_deref() == Some(state::hash_file(&aside)?.as_str())
                {
                    return Ok(Check::SwapIn { hash, aside });
                }
                Some(Skip::Done)
            }
            Status::Dismissed => Some(Skip::Dismissed),
            Status::Failed if r.attempts >= MAX_ATTEMPTS => Some(Skip::Failed),
            // One failed attempt so far: try again (the count continues in the DB).
            Status::Failed => None,
        };
        if let Some(skip) = skip {
            return Ok(Check::Skip(skip));
        }
    }
    if pdfwrite::has_marker(path)? {
        // Our output, not yet in this DB (another machine, a reset DB): remember it.
        state.record_done(&shown, &hash, Some(&hash))?;
        state.log(Some(&shown), "skip", "okra output (marker)")?;
        return Ok(Check::Skip(Skip::Output));
    }
    Ok(Check::Go(hash))
}

/// Records an attempt's result in the state DB and the log. A failure returns
/// `Outcome::Failed` with the attempts so far; the caller tries again while
/// `attempts < MAX_ATTEMPTS`.
/// How long a file took (ADR-0040): from its first step to the end (`work`), and from
/// being queued to the end (`total`, including the wait).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Times {
    pub work: std::time::Duration,
    pub total: std::time::Duration,
    /// When the file was detected (queued) and when its processing began (wall clock).
    pub detected: chrono::DateTime<chrono::Local>,
    pub started: chrono::DateTime<chrono::Local>,
}

impl Times {
    /// `12 s (since queued 1 min 05 s)`.
    pub fn describe(&self) -> String {
        format!(
            "{} (since queued {})",
            seconds(self.work),
            seconds(self.total)
        )
    }
}

/// Whole seconds, with minutes from one minute on: `12 s`, `2 min 05 s`.
pub fn seconds(d: std::time::Duration) -> String {
    let s = d.as_secs_f64().round() as u64;
    if s < 60 {
        format!("{s} s")
    } else {
        format!("{} min {:02} s", s / 60, s % 60)
    }
}

/// A file's block in the log file (`okra.log`): where it was found, when it was detected,
/// started and finished, what was done to it and what was written. `outcome` for a
/// success, `failure` (attempt, error) otherwise.
pub fn report(
    path: &Path,
    outcome: Option<&Outcome>,
    failure: Option<(u32, &str)>,
    times: Option<Times>,
) -> String {
    let stamp = |t: chrono::DateTime<chrono::Local>| t.format("%Y-%m-%d %H:%M:%S %z").to_string();
    let now = chrono::Local::now();
    let name = |p: &Path| {
        std::path::absolute(p)
            .unwrap_or(p.to_path_buf())
            .display()
            .to_string()
    };
    let event = if failure.is_some() { "FAILED" } else { "done" };
    let mut out = format!("{}  {event}  {}\n", stamp(now), name(path));
    let mut line = |k: &str, v: String| out += &format!("  {k:<16}{v}\n");
    if let Some(dir) = path.parent() {
        line("found in", name(dir));
    }
    if let Some(t) = times {
        line("detected", stamp(t.detected));
        line("started", stamp(t.started));
        line(
            "finished",
            format!(
                "{} (processing {}, since detected {})",
                stamp(now),
                seconds(t.work),
                seconds(t.total)
            ),
        );
    }
    if let Some((attempt, error)) = failure {
        line(
            "error",
            format!("attempt {attempt} of {MAX_ATTEMPTS}: {error}"),
        );
    }
    if let Some(Outcome::SwappedIn { backup, from }) = outcome {
        line(
            "PDF",
            format!(
                "OCR'd version {} put in place (the file had been open in another program); \
                 original kept as {}",
                name(from),
                name(backup)
            ),
        );
    }
    let summary = match outcome {
        Some(
            Outcome::Replaced { summary, .. }
            | Outcome::TextOnly { summary, .. }
            | Outcome::SavedAside { summary, .. },
        ) => summary,
        _ => return out,
    };
    let s = summary;
    line(
        "pages",
        format!(
            "{} ({} OCR'd, {} born-digital{}{})",
            s.pages,
            s.ocr_pages,
            s.born_digital_pages,
            match s.overlay_pages {
                0 => String::new(),
                n => format!(", {n} scans with a text overlay (edrex)"),
            },
            match s.drawing_sheets {
                0 => String::new(),
                n => format!(", {n} drawing sheets"),
            },
        ),
    );
    line("kind", format!("{} ({})", s.kind, s.kind_evidence));
    line(
        "OCR",
        if s.ocr_pages == 0 {
            "not needed: born-digital, the PDF has its own text".into()
        } else {
            format!("{} pages", s.ocr_pages)
        },
    );
    if s.ocr_pages > 0 {
        line(
            "dithering",
            match s.dithered_pages {
                0 => "none detected".into(),
                n => format!("{n} dithered pages, thickened before OCR"),
            },
        );
    }
    line(
        "language",
        format!("{} ({})", s.language.lang, s.language.evidence.join("; ")),
    );
    if !s.other_languages.is_empty() {
        let pages: Vec<String> = s
            .other_languages
            .iter()
            .map(|(p, l)| format!("page {p}: {l}"))
            .collect();
        line("other languages", pages.join(", "));
    }
    if s.flowcharts > 0 {
        line("flowcharts", format!("{} written as mermaid", s.flowcharts));
    }
    match outcome {
        Some(Outcome::Replaced { backup, texts, .. }) => {
            line(
                "PDF",
                format!("text layer added; original kept as {}", name(backup)),
            );
            line("text files", list(texts));
        }
        Some(Outcome::TextOnly { texts, .. }) => {
            line("PDF", "unchanged".into());
            line("text files", list(texts));
        }
        Some(Outcome::SavedAside { aside, texts, .. }) => {
            line(
                "PDF",
                format!(
                    "open in another program, left unchanged; OCR'd version saved as {} \
                     (it replaces the file once that is closed)",
                    name(aside)
                ),
            );
            line("text files", list(texts));
        }
        _ => {}
    }
    line("okra", crate::version::LONG_VERSION.to_string());
    out
}

fn list(paths: &[PathBuf]) -> String {
    if paths.is_empty() {
        return "none (turned off)".into();
    }
    paths
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

/// `edrex: N pages with a text overlay` when the file has such pages (ADR-0037).
fn edrex(summary: &crate::pipeline::Summary) -> String {
    match summary.overlay_pages {
        0 => String::new(),
        n => format!("; edrex: {n} pages with a text overlay"),
    }
}

pub fn record(
    path: &Path,
    hash: &str,
    result: Result<Outcome>,
    state: &State,
    times: Option<Times>,
) -> Result<Outcome> {
    let shown = path.display().to_string();
    match result {
        Ok(outcome) => {
            let out_hash = match &outcome {
                Outcome::Replaced { .. } | Outcome::SwappedIn { .. } => {
                    Some(state::hash_file(path)?)
                }
                Outcome::SavedAside { aside, .. } => Some(state::hash_file(aside)?),
                _ => None,
            };
            state.record_done(&shown, hash, out_hash.as_deref())?;
            let mut detail = match &outcome {
                Outcome::Replaced {
                    summary, backup, ..
                } => format!(
                    "{} pages, {} OCR'd, language {}{}; backup {}",
                    summary.pages,
                    summary.ocr_pages,
                    summary.language.lang,
                    edrex(summary),
                    backup.display()
                ),
                Outcome::TextOnly { summary, .. } => {
                    format!("{} pages, born-digital: text files only", summary.pages)
                }
                Outcome::SavedAside { summary, aside, .. } => format!(
                    "{} pages, {} OCR'd, language {}{}; open in another program: saved as {}",
                    summary.pages,
                    summary.ocr_pages,
                    summary.language.lang,
                    edrex(summary),
                    aside.display()
                ),
                Outcome::SwappedIn { backup, from } => format!(
                    "{} swapped in (no OCR); backup {}",
                    from.display(),
                    backup.display()
                ),
                _ => String::new(),
            };
            if let Some(t) = times {
                detail += &format!("; {}", t.describe());
            }
            state.log(Some(&shown), "done", &detail)?;
            state.note(&report(path, Some(&outcome), None, times));
            Ok(outcome)
        }
        Err(e) => {
            let error = format!("{e:#}");
            let attempts = state.record_failure(&shown, hash, &error)?;
            state.log(
                Some(&shown),
                "failed",
                &format!("attempt {attempts}: {error}"),
            )?;
            state.note(&report(path, None, Some((attempts, &error)), times));
            Ok(Outcome::Failed { error, attempts })
        }
    }
}

/// Processes `path` in place, one page after the other (the scheduler runs the same steps
/// in parallel). Errors are only returned for the state DB itself; processing failures
/// become `Outcome::Failed` (recorded and logged).
pub fn run(
    render: &Render,
    path: &Path,
    opts: &Options,
    state: &State,
    engines: &mut Engines,
    mut progress: impl FnMut(usize, usize),
) -> Result<Outcome> {
    let hash = match check(path, state)? {
        Check::Skip(skip) => return Ok(Outcome::Skipped(skip)),
        Check::SwapIn { hash, aside } => return swap_and_record(path, &hash, &aside, state),
        Check::Go(hash) => hash,
    };
    loop {
        let result = (|| {
            let mut plan = pipeline::plan(render, path, engines, opts.language)?;
            plan.deskew = opts.deskew;
            let total = plan.info.pages();
            let mut pages = Vec::with_capacity(total);
            for i in 0..total {
                pages.push(pipeline::page(render, &plan, i, engines)?);
                progress(i + 1, total);
            }
            finish(&plan, pages, &hash, opts)
        })();
        render.close(path);
        match record(path, &hash, result, state, None)? {
            Outcome::Failed { attempts, .. } if attempts < MAX_ATTEMPTS => continue,
            outcome => return Ok(outcome),
        }
    }
}

/// The text outputs for `path`: `X.txt` and the Markdown file, if wanted.
fn text_paths(path: &Path, opts: &Options) -> (Option<PathBuf>, Option<PathBuf>) {
    (
        opts.txt.then(|| path.with_extension("txt")),
        opts.md.map(|m| m.path(path)),
    )
}

/// Temporary files of one attempt, removed when dropped unless persisted.
struct Temps(Vec<PathBuf>);

impl Drop for Temps {
    fn drop(&mut self) {
        for p in &self.0 {
            let _ = std::fs::remove_file(p);
        }
    }
}

/// Writes the outputs of a processed file in place: assembles into temporary files, then
/// the text files, the backup and the replacement of `X.pdf` (born-digital: text files only).
pub fn finish(plan: &Plan, pages: Vec<Page>, hash: &str, opts: &Options) -> Result<Outcome> {
    let path = plan.path.as_path();
    let (txt, md) = text_paths(path, opts);
    let temp_pdf = fsops::temp_path(path, "pdf");
    let temp_txt = txt.as_ref().map(|_| fsops::temp_path(path, "txt"));
    let temp_md = md.as_ref().map(|_| fsops::temp_path(path, "md"));
    let _temps = Temps(
        [Some(temp_pdf.clone()), temp_txt.clone(), temp_md.clone()]
            .into_iter()
            .flatten()
            .collect(),
    );
    let summary = pipeline::assemble(
        plan,
        pages,
        &temp_pdf,
        temp_txt.as_deref(),
        temp_md.as_deref(),
    )?;

    // Text files first: if the PDF step fails, they're still right, and the retry rewrites them.
    let mut texts = Vec::new();
    for (temp, dest) in [(temp_txt, txt), (temp_md, md)] {
        if let (Some(temp), Some(dest)) = (temp, dest) {
            fsops::persist(&temp, &dest, opts.retry)
                .with_context(|| format!("cannot write {}", dest.display()))?;
            texts.push(dest);
        }
    }
    if summary.ocr_pages == 0 {
        return Ok(Outcome::TextOnly { summary, texts });
    }

    Ok(
        match place_pdf(path, &temp_pdf, hash, opts.retry, fsops::replace)? {
            Placed::Replaced(backup) => Outcome::Replaced {
                summary,
                backup,
                texts,
            },
            Placed::Aside(aside) => Outcome::SavedAside {
                summary,
                aside,
                texts,
            },
        },
    )
}

/// Where the OCR'd PDF went.
#[derive(Debug, PartialEq)]
enum Placed {
    /// In place of `X.pdf`; the original is this backup.
    Replaced(PathBuf),
    /// Beside it (`X.OKRA.pdf`): `X.pdf` was open in another program.
    Aside(PathBuf),
}

/// Backs up `path` (content `hash`) and replaces it with `temp` (`replace`: `fsops::replace`;
/// a parameter for the tests). Open in another program (Windows) even after the retries:
/// keeps `path` as it is, drops the backup made for it and saves the result beside it,
/// rather than fail and OCR it all again (ADR-0063).
fn place_pdf(
    path: &Path,
    temp: &Path,
    hash: &str,
    retry: fsops::Retry,
    replace: impl FnOnce(&Path, &Path, fsops::Retry) -> std::io::Result<()>,
) -> Result<Placed> {
    let aside = |made: Option<&Path>| -> Result<Placed> {
        if let Some(b) = made {
            let _ = std::fs::remove_file(b);
        }
        let aside = fsops::aside_path(path);
        fsops::persist(temp, &aside, retry)
            .with_context(|| format!("cannot write {}", aside.display()))?;
        Ok(Placed::Aside(aside))
    };
    // A program that denies even reading (not Acrobat, which denies writing) stops the
    // backup already.
    let (backup, made) = match backup(path, hash) {
        Ok(b) => b,
        Err(e) if in_use(&e) => return aside(None),
        Err(e) => return Err(e),
    };
    match replace(path, temp, retry) {
        Ok(()) => Ok(Placed::Replaced(backup)),
        Err(e) if fsops::is_in_use_error(&e) => aside(made.then_some(backup.as_path())),
        Err(e) => Err(e).with_context(|| format!("cannot replace {}", path.display())),
    }
}

/// True when `e` comes from a file another program has open.
fn in_use(e: &anyhow::Error) -> bool {
    e.chain()
        .filter_map(|c| c.downcast_ref::<std::io::Error>())
        .any(fsops::is_in_use_error)
}

/// The backup of `path` (content `hash`): one left by an interrupted earlier run, or a new
/// one (then `true`).
fn backup(path: &Path, hash: &str) -> Result<(PathBuf, bool)> {
    if let Some(b) = existing_backup(path, hash)? {
        return Ok((b, false));
    }
    let b = fsops::backup_path(path);
    fsops::clone_backup(path, &b)
        .with_context(|| format!("cannot create backup {}", b.display()))?;
    Ok((b, true))
}

/// Puts an earlier result `aside` (`X.OKRA.pdf`) in place of `path`, which has content
/// `hash`: backup first, as for a normal run. Still open in another program: nothing
/// changes (`Skipped(Aside)`); no waiting, the next check tries again.
pub fn swap_in(path: &Path, hash: &str, aside: &Path) -> Result<Outcome> {
    let (backup, made) = match backup(path, hash) {
        Ok(b) => b,
        Err(e) if in_use(&e) => return Ok(Outcome::Skipped(Skip::Aside)),
        Err(e) => return Err(e),
    };
    let once = fsops::Retry {
        attempts: 1,
        ..Default::default()
    };
    match fsops::replace(path, aside, once) {
        Ok(()) => Ok(Outcome::SwappedIn {
            backup,
            from: aside.to_path_buf(),
        }),
        Err(e) => {
            if made {
                let _ = std::fs::remove_file(&backup);
            }
            if fsops::is_in_use_error(&e) {
                Ok(Outcome::Skipped(Skip::Aside))
            } else {
                Err(e).with_context(|| format!("cannot replace {}", path.display()))
            }
        }
    }
}

/// `swap_in`, recorded: a swap as done (the output hash stays), a failure only logged, so
/// the file keeps its done record and `X.OKRA.pdf` stays for another try.
pub fn swap_and_record(path: &Path, hash: &str, aside: &Path, state: &State) -> Result<Outcome> {
    match swap_in(path, hash, aside) {
        Ok(o @ Outcome::SwappedIn { .. }) => record(path, hash, Ok(o), state, None),
        Ok(o) => Ok(o),
        Err(e) => {
            let error = format!("{e:#}");
            state.log(Some(&path.display().to_string()), "failed", &error)?;
            Ok(Outcome::Failed {
                error,
                attempts: MAX_ATTEMPTS,
            })
        }
    }
}

/// A backup of exactly this content from an interrupted earlier run (`X.ORIG.pdf`,
/// `X.ORIG.2.pdf`, …), so a retry doesn't pile up copies.
fn existing_backup(path: &Path, hash: &str) -> Result<Option<PathBuf>> {
    for n in 1.. {
        let candidate = fsops::backup_candidate(path, n);
        if !candidate.exists() {
            return Ok(None);
        }
        if state::hash_file(&candidate)? == hash {
            return Ok(Some(candidate));
        }
    }
    unreachable!()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("okra-job-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn busy_file_gets_the_result_beside_it_without_backup() {
        let d = temp_dir("aside");
        let (x, temp) = (d.join("X.pdf"), d.join("new.tmp"));
        std::fs::write(&x, b"original").unwrap();
        std::fs::write(&temp, b"ocrd").unwrap();
        let hash = state::hash_file(&x).unwrap();
        let busy = |_: &Path, _: &Path, _| Err(std::io::ErrorKind::ResourceBusy.into());
        let placed = place_pdf(&x, &temp, &hash, fsops::Retry::default(), busy).unwrap();
        assert_eq!(placed, Placed::Aside(d.join("X.OKRA.pdf")));
        assert_eq!(std::fs::read(&x).unwrap(), b"original");
        assert_eq!(std::fs::read(d.join("X.OKRA.pdf")).unwrap(), b"ocrd");
        assert!(!d.join("X.ORIG.pdf").exists() && !temp.exists());
        // Another error is still an error, and the backup stays (as before).
        std::fs::write(&temp, b"ocrd").unwrap();
        let denied = |_: &Path, _: &Path, _| Err(std::io::ErrorKind::PermissionDenied.into());
        assert!(place_pdf(&x, &temp, &hash, fsops::Retry::default(), denied).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn result_saved_aside_is_swapped_in_later_without_ocr() {
        let d = temp_dir("swap");
        let (x, aside) = (d.join("X.pdf"), d.join("X.OKRA.pdf"));
        std::fs::write(&x, b"original").unwrap();
        std::fs::write(&aside, b"ocrd").unwrap();
        let (h_in, h_out) = (
            state::hash_file(&x).unwrap(),
            state::hash_file(&aside).unwrap(),
        );
        let state = State::open_in_memory().unwrap();
        state
            .record_done(&x.display().to_string(), &h_in, Some(&h_out))
            .unwrap();
        // X.OKRA.pdf is okra's output: skipped.
        assert_eq!(check(&aside, &state).unwrap(), Check::Skip(Skip::Output));
        let Check::SwapIn { hash, aside: a } = check(&x, &state).unwrap() else {
            panic!("expected a swap");
        };
        let o = swap_and_record(&x, &hash, &a, &state).unwrap();
        assert!(matches!(o, Outcome::SwappedIn { .. }), "{o:?}");
        assert_eq!(std::fs::read(&x).unwrap(), b"ocrd");
        assert_eq!(std::fs::read(d.join("X.ORIG.pdf")).unwrap(), b"original");
        assert!(!aside.exists());
        assert_eq!(check(&x, &state).unwrap(), Check::Skip(Skip::Output));
        // A stale X.OKRA.pdf (other content) is no reason to swap.
        std::fs::write(d.join("Y.pdf"), b"y").unwrap();
        std::fs::write(d.join("Y.OKRA.pdf"), b"something else").unwrap();
        let hy = state::hash_file(&d.join("Y.pdf")).unwrap();
        state.record_done("Y.pdf", &hy, Some("feed")).unwrap();
        assert_eq!(
            check(&d.join("Y.pdf"), &state).unwrap(),
            Check::Skip(Skip::Done)
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The real thing on Windows: a file held open without sharing can't be replaced.
    #[cfg(windows)]
    #[test]
    fn file_open_elsewhere_on_windows_is_saved_aside_then_swapped_in() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = temp_dir("winlock");
        let (x, temp) = (d.join("X.pdf"), d.join("new.tmp"));
        std::fs::write(&x, b"original").unwrap();
        std::fs::write(&temp, b"ocrd").unwrap();
        let hash = state::hash_file(&x).unwrap();
        // Like Acrobat: others may read, not write or delete. The backup works, the
        // replace doesn't.
        const FILE_SHARE_READ: u32 = 1;
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&x)
            .unwrap();
        assert!(fsops::in_use(&x));
        let quick = fsops::Retry {
            attempts: 2,
            delay: std::time::Duration::from_millis(50),
        };
        let placed = place_pdf(&x, &temp, &hash, quick, fsops::replace).unwrap();
        assert_eq!(placed, Placed::Aside(d.join("X.OKRA.pdf")));
        let o = swap_in(&x, &hash, &d.join("X.OKRA.pdf")).unwrap();
        assert!(matches!(o, Outcome::Skipped(Skip::Aside)), "{o:?}");
        assert!(!d.join("X.ORIG.pdf").exists());
        drop(held);
        assert!(!fsops::in_use(&x));
        let o = swap_in(&x, &hash, &d.join("X.OKRA.pdf")).unwrap();
        assert!(matches!(o, Outcome::SwappedIn { .. }), "{o:?}");
        assert_eq!(std::fs::read(&x).unwrap(), b"ocrd");
        assert_eq!(std::fs::read(d.join("X.ORIG.pdf")).unwrap(), b"original");

        // A program that denies even reading: no backup possible, still saved aside.
        let y = d.join("Y.pdf");
        std::fs::write(&y, b"original").unwrap();
        std::fs::write(&temp, b"ocrd").unwrap();
        let hash = state::hash_file(&y).unwrap();
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&y)
            .unwrap();
        let placed = place_pdf(&y, &temp, &hash, quick, fsops::replace).unwrap();
        assert_eq!(placed, Placed::Aside(d.join("Y.OKRA.pdf")));
        let o = swap_in(&y, &hash, &d.join("Y.OKRA.pdf")).unwrap();
        assert!(matches!(o, Outcome::Skipped(Skip::Aside)), "{o:?}");
        assert!(!d.join("Y.ORIG.pdf").exists());
        drop(held);
        let o = swap_in(&y, &hash, &d.join("Y.OKRA.pdf")).unwrap();
        assert!(matches!(o, Outcome::SwappedIn { .. }), "{o:?}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn durations_in_whole_seconds() {
        use std::time::Duration;
        assert_eq!(seconds(Duration::from_millis(400)), "0 s");
        assert_eq!(seconds(Duration::from_millis(12_600)), "13 s");
        assert_eq!(seconds(Duration::from_secs(125)), "2 min 05 s");
        let now = chrono::Local::now();
        let t = Times {
            work: Duration::from_secs(12),
            total: Duration::from_secs(65),
            detected: now,
            started: now,
        };
        assert_eq!(t.describe(), "12 s (since queued 1 min 05 s)");
    }
}
