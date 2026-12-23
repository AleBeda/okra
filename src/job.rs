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
use crate::pipeline::imaging::render::Render;
use crate::pipeline::lang::Lang;
use crate::pipeline::md::MdName;
use crate::pipeline::{self, Page, Plan, Summary, imaging::pdfwrite};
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
    /// Mermaid charts in the text files: claim trees, flowcharts (ADR-0042, ADR-0068).
    pub mermaid: bool,
    /// Scanned pages straightened and laid out on a standard sheet (ADR-0059).
    pub deskew: bool,
    /// Speed or accuracy (ADR-0106).
    pub preset: crate::pipeline::Preset,
    /// The per-file log (owner): off, summary or detail.
    pub log: LogLevel,
    /// Line numbers no longer text in the PDF; born-digital PDFs rewritten (ADR-0107).
    pub reorder_pdf: bool,
    /// Landscape drawing sheets of born-digital and text-over-scan pages turned (PLAN 20).
    pub turn_sheets: bool,
    /// Born-digital NPL figures read by OCR to find charts (ADR-0147).
    pub npl_figure_charts: bool,
    /// Chemical structures read as SMILES (ADR-0170).
    pub smiles: bool,
    /// Lone formulas read as LaTeX (ADR-0203).
    pub latex: bool,
    /// Struck and inserted text as CriticMarkup (ADR-0139).
    pub critic_markup: bool,
    /// Where the outputs go (ADR-0069).
    pub dirs: Dirs,
}

/// The default originals directory, next to the files (ADR-0069).
pub const ORIGINALS: &str = "ORIGINALS";

/// The per-file logs' default folder, inside the input file's (owner: not to crowd it).
pub const LOGS: &str = "LOGS";

/// The per-file log (`X.okra.log`, owner): off, or at one of two levels of detail.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    clap::ValueEnum,
)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    #[default]
    Off,
    /// What `okra.log` gets for the file: pages, language, counts, checks, outputs, times.
    Summary,
    /// Also each page: its kind, a drawing sheet's figures and reference signs, each chart
    /// with its boxes and arrows as okra judged them, tables.
    Detail,
}

impl LogLevel {
    pub fn name(self) -> &'static str {
        match self {
            LogLevel::Off => "off",
            LogLevel::Summary => "summary",
            LogLevel::Detail => "detail",
        }
    }
}

/// Where the outputs go (owner, ADR-0069): the OCR'd PDF, the original (`X.ORIG.pdf`), the
/// text file and the Markdown file. Each `""` (the input file's folder), relative (to it)
/// or absolute; `~` is the home folder.
#[derive(Debug, Clone, PartialEq)]
pub struct Dirs {
    pub pdf: String,
    pub orig: String,
    pub txt: String,
    pub md: String,
    /// The per-file logs (`LOGS`).
    pub log: String,
}

impl Default for Dirs {
    fn default() -> Self {
        Dirs {
            pdf: String::new(),
            orig: ORIGINALS.into(),
            txt: String::new(),
            md: String::new(),
            log: LOGS.into(),
        }
    }
}

impl Dirs {
    /// The directory `spec` names for the input file `input`.
    pub fn resolve(spec: &str, input: &Path) -> PathBuf {
        let folder = input
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let spec = spec.trim();
        if spec.is_empty() {
            return folder.to_path_buf();
        }
        let p = PathBuf::from(crate::dirspec::expand_home(spec));
        if p.is_absolute() { p } else { folder.join(p) }
    }
}

/// Whether two directories are the same (as they exist on disk, else as written).
fn same_dir(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skip {
    /// `X.ORIG.pdf` and the like.
    Backup,
    /// Processed before (state DB), possibly under another name.
    Done,
    /// A born-digital file processed before, saved again with annotations (`resaved`).
    Resaved,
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
            Skip::Resaved => {
                "processed before, saved again since (comments or other annotations; the \
                 page text is unchanged); `okra forget FILE` to process it again"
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
    /// Text layer added: the OCR'd PDF is `output` (`X.pdf` replaced, or in the PDF
    /// directory, ADR-0069), the original is `backup`.
    Replaced {
        summary: Summary,
        backup: PathBuf,
        output: PathBuf,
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

impl Outcome {
    /// The text files written (none when skipped or failed).
    pub fn texts(&self) -> &[PathBuf] {
        match self {
            Outcome::Replaced { texts, .. }
            | Outcome::SavedAside { texts, .. }
            | Outcome::TextOnly { texts, .. } => texts,
            _ => &[],
        }
    }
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
    /// Held in the queue by the user; its content hash.
    Held(String),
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
            Status::Held => return Ok(Check::Held(hash)),
            Status::Failed if r.attempts >= MAX_ATTEMPTS => Some(Skip::Failed),
            // One failed attempt so far: try again (the count continues in the DB).
            Status::Failed => None,
        };
        if let Some(skip) = skip {
            return Ok(Check::Skip(skip));
        }
    }
    if resaved(path, &shown, &hash, state)? {
        return Ok(Check::Skip(Skip::Resaved));
    }
    if pdfwrite::has_marker(path)? {
        // Our output, not yet in this DB (another machine, a reset DB): remember it.
        state.record_done(&shown, &hash, Some(&hash))?;
        state.log(Some(&shown), "skip", "okra output (marker)")?;
        return Ok(Check::Skip(Skip::Output));
    }
    Ok(Check::Go(hash))
}

/// A born-digital file okra processed before, saved again with annotations (owner: Acrobat
/// re-saves sent such files through okra once more; okra leaves them untouched, so they
/// carry no marker). Recognised read-only (`crate::identity`): the processed file is the
/// beginning of this one (an incremental save), or this one has the same page text as a
/// processed file at the same path or with the same XMP document ID. Then it is remembered
/// under its new hash too, so the next save is known at once.
fn resaved(path: &Path, shown: &str, hash: &str, state: &State) -> Result<bool> {
    let bytes = std::fs::read(path)?;
    let doc_id = crate::identity::document_id(&bytes);
    let known = state.identities(shown, doc_id.as_deref())?;
    if known.is_empty() {
        return Ok(false);
    }
    let size = bytes.len() as u64;
    let appended = known.iter().find(|k| {
        k.path == shown
            && k.size < size
            && crate::identity::prefix_hash(path, k.size)
                .ok()
                .flatten()
                .as_deref()
                == Some(&k.hash)
    });
    let fingerprint = if appended.is_some() {
        None
    } else {
        crate::identity::fingerprint(path)
    };
    let same_text = fingerprint
        .as_deref()
        .and_then(|f| known.iter().find(|k| k.fingerprint.as_deref() == Some(f)));
    let Some(k) = appended.or(same_text) else {
        return Ok(false);
    };
    state.record_done(shown, hash, None)?;
    let fp = fingerprint.as_deref().or(k.fingerprint.as_deref());
    state.record_identity(
        shown,
        hash,
        size,
        doc_id.as_deref().or(k.doc_id.as_deref()),
        fp,
    )?;
    let how = if appended.is_some() {
        "incremental save"
    } else {
        "same page text"
    };
    state.log(
        Some(shown),
        "skip",
        &format!("same document saved again ({how}; annotations): not processed again"),
    )?;
    Ok(true)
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
    // A Word file has no pages (ADR-0153).
    if s.pages == 0 {
        line("pages", "none: a Word file, read directly".to_string());
    } else {
        line(
            "pages",
            format!(
                "{} ({} OCR'd, {} born-digital{}{})",
                s.pages,
                s.ocr_pages,
                s.born_digital_pages,
                match s.overlay_pages {
                    0 => String::new(),
                    n => format!(", {n} with text drawn over an image"),
                },
                match s.drawing_sheets {
                    0 => String::new(),
                    n => format!(", {n} drawing sheets"),
                },
            ),
        );
    }
    line("kind", format!("{} ({})", s.kind, s.kind_evidence));
    line(
        "OCR",
        if s.ocr_pages == 0 {
            "not needed: born-digital, the PDF has its own text".into()
        } else {
            format!("{} pages", s.ocr_pages)
        },
    );
    if s.reread_pages > 0 {
        line(
            "second reading",
            format!(
                "{} pages read with low confidence, read again with PaddleOCR (--preset \
                 accurate); its reading kept on {}",
                s.reread_pages, s.reread_kept
            ),
        );
    } else if s.low_confidence_pages > 0 {
        line(
            "confidence",
            format!(
                "{} pages read with low confidence (a damaged or low-resolution scan?); \
                 --preset accurate reads such pages again with PaddleOCR",
                s.low_confidence_pages
            ),
        );
    }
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
    let f = &s.figures;
    let mut text = Vec::new();
    if f.paragraphs > 0 {
        text.push(format!("{} numbered paragraphs", f.paragraphs));
    }
    if !f.claim_sets.is_empty() {
        let sets: Vec<String> = f.claim_sets.iter().map(usize::to_string).collect();
        text.push(match sets.len() {
            1 => format!("{} claims", sets[0]),
            _ => format!("claims in {} sets ({})", sets.len(), sets.join(" + ")),
        });
    }
    for (n, what) in [
        (f.embodiments, "numbered embodiments"),
        (f.tables, "tables"),
        (f.formulas, "formulas"),
    ] {
        if n > 0 {
            text.push(format!("{n} {what}"));
        }
    }
    if !text.is_empty() {
        line("text", text.join(", "));
    }
    if s.kind.patent() {
        line(
            "numbering",
            if s.numbering.is_empty() {
                "paragraph and claim numbers complete and in order".into()
            } else {
                format!("check the text: {}", s.numbering.join("; "))
            },
        );
    }
    if s.reordered_pages > 0 {
        line(
            "line numbers",
            format!(
                "no longer text on {} born-digital pages (--reorder-pdf)",
                s.reordered_pages
            ),
        );
    }
    match outcome {
        Some(Outcome::Replaced {
            backup,
            texts,
            output,
            ..
        }) => {
            let at = if output == path {
                String::new()
            } else {
                format!(", saved as {}", name(output))
            };
            line(
                "PDF",
                format!("text layer added{at}; original kept as {}", name(backup)),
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

/// Writes `text` to `target`, creating its folder.
pub fn write_log_at(target: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = target.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(target, text)
}

/// The per-file log for `path`: `X.okra.log` in the log folder (`LOGS` by default).
pub fn log_path(path: &Path, dirs: &Dirs) -> PathBuf {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    Dirs::resolve(&dirs.log, path).join(format!("{stem}.okra.log"))
}

/// The per-file log's text (owner): the file's block as in `okra.log`, and at the detail
/// level each page (`Summary::details`).
pub fn file_log(
    path: &Path,
    outcome: Option<&Outcome>,
    failure: Option<(u32, &str)>,
    times: Option<Times>,
    level: LogLevel,
) -> String {
    let mut out = report(path, outcome, failure, times);
    let summary = match outcome {
        Some(
            Outcome::Replaced { summary, .. }
            | Outcome::TextOnly { summary, .. }
            | Outcome::SavedAside { summary, .. },
        ) => Some(summary),
        _ => None,
    };
    if level == LogLevel::Detail
        && let Some(s) = summary
        && !s.details.is_empty()
    {
        out += "  pages
";
        for d in &s.details {
            out += &format!(
                "    {d}
"
            );
        }
    }
    out
}

/// The per-file log's JSON form beside it (`X.okra.json`), for statistics over a batch.
pub fn json_path(log: &Path) -> PathBuf {
    log.with_extension("json")
}

/// The per-file log as JSON (ADR-0123): the facts of `file_log`, as fields; at the detail
/// level each page too. `schema` counts changes to the fields.
pub fn file_json(
    path: &Path,
    outcome: Option<&Outcome>,
    failure: Option<(u32, &str)>,
    times: Option<Times>,
    level: LogLevel,
) -> String {
    use serde_json::{Value, json};
    let stamp = |t: chrono::DateTime<chrono::Local>| t.to_rfc3339();
    let name = |p: &Path| {
        std::path::absolute(p)
            .unwrap_or(p.to_path_buf())
            .display()
            .to_string()
    };
    let mut o = json!({
        "schema": 1,
        "okra": crate::version::LONG_VERSION,
        "file": name(path),
        "event": if failure.is_some() { "failed" } else { "done" },
        "finished": stamp(chrono::Local::now()),
    });
    if let Some(t) = times {
        o["detected"] = json!(stamp(t.detected));
        o["started"] = json!(stamp(t.started));
        o["processing_s"] = json!(t.work.as_secs_f64());
        o["since_detected_s"] = json!(t.total.as_secs_f64());
    }
    if let Some((attempt, error)) = failure {
        o["error"] = json!({"attempt": attempt, "of": MAX_ATTEMPTS, "message": error});
    }
    let texts = |t: &[PathBuf]| Value::from(t.iter().map(|p| name(p)).collect::<Vec<_>>());
    match outcome {
        Some(Outcome::Replaced {
            backup,
            output,
            texts: t,
            ..
        }) => {
            o["pdf"] = json!({"result": "text layer added", "output": name(output),
                              "original": name(backup)});
            o["text_files"] = texts(t);
        }
        Some(Outcome::TextOnly { texts: t, .. }) => {
            o["pdf"] = json!({"result": "unchanged"});
            o["text_files"] = texts(t);
        }
        Some(Outcome::SavedAside {
            aside, texts: t, ..
        }) => {
            o["pdf"] = json!({"result": "saved aside (file open elsewhere)",
                              "output": name(aside)});
            o["text_files"] = texts(t);
        }
        Some(Outcome::SwappedIn { backup, from }) => {
            o["pdf"] = json!({"result": "swapped in", "from": name(from),
                              "original": name(backup)});
        }
        _ => {}
    }
    let summary = match outcome {
        Some(
            Outcome::Replaced { summary, .. }
            | Outcome::TextOnly { summary, .. }
            | Outcome::SavedAside { summary, .. },
        ) => summary,
        _ => return format!("{}\n", serde_json::to_string_pretty(&o).unwrap_or_default()),
    };
    let s = summary;
    let f = &s.figures;
    o["pages"] = json!({
        "total": s.pages,
        "ocr": s.ocr_pages,
        "born_digital": s.born_digital_pages,
        "text_over_image": s.overlay_pages,
        "drawing_sheets": s.drawing_sheets,
        "dithered": s.dithered_pages,
        "line_numbers_not_text": s.reordered_pages,
        "low_confidence": s.low_confidence_pages,
        "read_again": s.reread_pages,
        "second_reading_kept": s.reread_kept,
    });
    o["kind"] = json!({"value": s.kind.to_string(), "evidence": s.kind_evidence});
    o["language"] = json!({"value": s.language.lang.to_string(),
                           "evidence": s.language.evidence});
    o["other_languages"] = Value::from(
        s.other_languages
            .iter()
            .map(|(p, l)| json!({"page": p, "language": l.to_string()}))
            .collect::<Vec<_>>(),
    );
    o["flowcharts"] = json!(s.flowcharts);
    o["text"] = json!({
        "numbered_paragraphs": f.paragraphs,
        "claim_sets": f.claim_sets,
        "numbered_embodiments": f.embodiments,
        "tables": f.tables,
        "formulas": f.formulas,
    });
    if s.kind.patent() {
        o["numbering"] = json!({"complete": s.numbering.is_empty(), "issues": s.numbering});
    }
    if level == LogLevel::Detail {
        o["page_details"] = json!(s.details);
    }
    format!("{}\n", serde_json::to_string_pretty(&o).unwrap_or_default())
}

/// Writes the per-file log and its JSON form, replacing earlier ones; best effort (a log never
/// stops the work), a failure noted in the log file.
fn write_file_log(state: &State, path: &Path, dirs: &Dirs, text: &str, json: &str) {
    let target = log_path(path, dirs);
    for (target, body) in [(json_path(&target), json), (target, text)] {
        if let Err(e) = write_log_at(&target, body) {
            state.note(&format!(
                "  per-file log not written ({}): {e}\n",
                target.display()
            ));
        }
    }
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

/// `N pages with text over an image` when the file has such pages (edrex edits, drawing
/// labels; ADR-0037), the born-digital pages whose line numbers were made stencils
/// (ADR-0107), and what is wrong with the numbering (`check the text: …`).
fn edrex(summary: &crate::pipeline::Summary) -> String {
    let overlay = match summary.overlay_pages {
        0 => String::new(),
        n => format!("; {n} pages with text over an image"),
    };
    let reordered = match summary.reordered_pages {
        0 => overlay,
        n => format!("{overlay}; line numbers no longer text on {n} born-digital pages"),
    };
    let reordered = match (summary.turned_pages, summary.signed_not_turned) {
        (0, 0) => reordered,
        (0, n) => format!("{reordered}; {n} drawing sheets not turned: signed PDF"),
        (n, _) => format!("{reordered}; {n} born-digital drawing sheets turned upright"),
    };
    match summary.numbering.is_empty() {
        true => reordered,
        false => format!(
            "{reordered}; check the text: {}",
            summary.numbering.join("; ")
        ),
    }
}

/// `log`: the per-file log's level and the output folders it goes by.
pub fn record(
    path: &Path,
    hash: &str,
    result: Result<Outcome>,
    state: &State,
    times: Option<Times>,
    log: (LogLevel, &Dirs),
) -> Result<Outcome> {
    let shown = path.display().to_string();
    match result {
        Ok(outcome) => {
            let out_hash = match &outcome {
                Outcome::Replaced { output, .. } => Some(state::hash_file(output)?),
                Outcome::SwappedIn { .. } => Some(state::hash_file(path)?),
                Outcome::SavedAside { aside, .. } => Some(state::hash_file(aside)?),
                _ => None,
            };
            state.record_done(&shown, hash, out_hash.as_deref())?;
            // A born-digital file stays as it was, without okra's marker: remember what
            // identifies it beyond its hash, for when it is saved again with annotations.
            if matches!(outcome, Outcome::TextOnly { .. })
                && let Ok(bytes) = std::fs::read(path)
            {
                let doc_id = crate::identity::document_id(&bytes);
                let fp = crate::identity::fingerprint(path);
                state.record_identity(
                    &shown,
                    hash,
                    bytes.len() as u64,
                    doc_id.as_deref(),
                    fp.as_deref(),
                )?;
            }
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
                Outcome::TextOnly { summary, .. } if summary.pages == 0 => {
                    "Word file: text files only".to_string()
                }
                Outcome::TextOnly { summary, .. } => {
                    format!(
                        "{} pages, born-digital: text files only{}",
                        summary.pages,
                        edrex(summary)
                    )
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
            if log.0 != LogLevel::Off {
                let text = file_log(path, Some(&outcome), None, times, log.0);
                let json = file_json(path, Some(&outcome), None, times, log.0);
                write_file_log(state, path, log.1, &text, &json);
            }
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
            if log.0 != LogLevel::Off {
                let failure = Some((attempts, error.as_str()));
                let text = file_log(path, None, failure, times, log.0);
                let json = file_json(path, None, failure, times, log.0);
                write_file_log(state, path, log.1, &text, &json);
            }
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
        Check::SwapIn { hash, aside } => {
            return swap_and_record(path, &hash, &aside, state, &opts.dirs);
        }
        // Named on the command line: processed, held in the terminal UI or not.
        Check::Go(hash) | Check::Held(hash) => hash,
    };
    // A Word file: its text files, read directly (ADR-0153).
    if pipeline::docx::is_docx(path) {
        return record(
            path,
            &hash,
            docx(path, opts),
            state,
            None,
            (opts.log, &opts.dirs),
        );
    }
    loop {
        let result = (|| {
            let mut plan = pipeline::plan(render, path, engines, opts.language)?;
            plan.deskew = opts.deskew;
            plan.preset = opts.preset;
            plan.reorder_pdf = opts.reorder_pdf;
            plan.turn_sheets = opts.turn_sheets;
            plan.npl_figure_charts = opts.npl_figure_charts;
            plan.smiles = opts.smiles;
            plan.latex = opts.latex;
            plan.critic_markup = opts.critic_markup;
            let total = plan.info.pages();
            let mut pages = Vec::with_capacity(total);
            for i in 0..total {
                pages.push(pipeline::page(render, &plan, i, engines)?);
                progress(i + 1, total);
            }
            finish(&plan, pages, &hash, opts)
        })();
        render.close(path);
        match record(path, &hash, result, state, None, (opts.log, &opts.dirs))? {
            Outcome::Failed { attempts, .. } if attempts < MAX_ATTEMPTS => continue,
            outcome => return Ok(outcome),
        }
    }
}

/// The text outputs for `path`: `X.txt` and the Markdown file, if wanted.
fn text_paths(path: &Path, opts: &Options) -> (Option<PathBuf>, Option<PathBuf>) {
    let name = path.file_name().unwrap_or_default();
    let txt = Dirs::resolve(&opts.dirs.txt, path).join(name);
    let md = Dirs::resolve(&opts.dirs.md, path).join(name);
    (
        opts.txt.then(|| txt.with_extension("txt")),
        opts.md.map(|m| m.path(&md)),
    )
}

/// A Word file (ADR-0153): its text files where a PDF's go; the file itself stays as it is.
pub fn docx(path: &Path, opts: &Options) -> Result<Outcome> {
    let (txt, md) = text_paths(path, opts);
    for p in [&txt, &md].into_iter().flatten() {
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("cannot create {}", dir.display()))?;
        }
    }
    let summary = pipeline::docx_text(path, txt.as_deref(), md.as_deref(), opts.critic_markup)?;
    let texts = [txt, md].into_iter().flatten().collect();
    Ok(Outcome::TextOnly { summary, texts })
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
            if let Some(dir) = dest.parent() {
                std::fs::create_dir_all(dir)
                    .with_context(|| format!("cannot create {}", dir.display()))?;
            }
            fsops::persist(&temp, &dest, opts.retry)
                .with_context(|| format!("cannot write {}", dest.display()))?;
            texts.push(dest);
        }
    }
    // Born-digital and nothing changed in the PDF (`--reorder-pdf` changes line numbers).
    if summary.ocr_pages == 0 && summary.reordered_pages == 0 && summary.turned_pages == 0 {
        return Ok(Outcome::TextOnly { summary, texts });
    }

    let orig = Dirs::resolve(&opts.dirs.orig, path);
    let pdf_dir = Dirs::resolve(&opts.dirs.pdf, path);
    let here = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    if !same_dir(&pdf_dir, here) {
        let (output, backup) = place_elsewhere(path, &temp_pdf, hash, opts.retry, &pdf_dir, &orig)?;
        return Ok(Outcome::Replaced {
            summary,
            backup,
            texts,
            output,
        });
    }
    Ok(
        match place_pdf(path, &temp_pdf, hash, opts.retry, &orig, fsops::replace)? {
            Placed::Replaced(backup) => Outcome::Replaced {
                summary,
                backup,
                texts,
                output: path.to_path_buf(),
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
    orig: &Path,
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
    let (backup, made) = match backup(path, hash, orig) {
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

/// The OCR'd PDF written to `pdf_dir` and the original moved to the originals directory
/// `orig` as `X.ORIG.pdf` (ADR-0069): (the output, the original's new path). Still open in
/// another program: the original is copied there and stays.
fn place_elsewhere(
    path: &Path,
    temp: &Path,
    hash: &str,
    retry: fsops::Retry,
    pdf_dir: &Path,
    orig: &Path,
) -> Result<(PathBuf, PathBuf)> {
    let name = path.file_name().unwrap_or_default();
    std::fs::create_dir_all(pdf_dir)
        .with_context(|| format!("cannot create {}", pdf_dir.display()))?;
    let output = pdf_dir.join(name);
    let _ = fsops::copy_times(path, temp);
    fsops::persist(temp, &output, retry)
        .with_context(|| format!("cannot write {}", output.display()))?;
    std::fs::create_dir_all(orig).with_context(|| format!("cannot create {}", orig.display()))?;
    let target = orig.join(name);
    if let Some(b) = existing_backup(&target, hash)? {
        // Backed up by an interrupted earlier run: the original can go.
        let _ = std::fs::remove_file(path);
        return Ok((output, b));
    }
    let b = fsops::backup_path(&target);
    match fsops::move_file(path, &b, retry) {
        Ok(()) => {}
        Err(e) if fsops::is_in_use_error(&e) => {
            fsops::clone_backup(path, &b)
                .with_context(|| format!("cannot create backup {}", b.display()))?;
        }
        Err(e) => {
            return Err(e)
                .with_context(|| format!("cannot move {} to {}", path.display(), b.display()));
        }
    }
    Ok((output, b))
}

/// The backup of `path` (content `hash`) in the originals directory `orig`: one left by an
/// interrupted earlier run, or a new one (then `true`).
fn backup(path: &Path, hash: &str, orig: &Path) -> Result<(PathBuf, bool)> {
    let target = orig.join(path.file_name().unwrap_or_default());
    if let Some(b) = existing_backup(&target, hash)? {
        return Ok((b, false));
    }
    std::fs::create_dir_all(orig).with_context(|| format!("cannot create {}", orig.display()))?;
    let b = fsops::backup_path(&target);
    fsops::clone_backup(path, &b)
        .with_context(|| format!("cannot create backup {}", b.display()))?;
    Ok((b, true))
}

/// Puts an earlier result `aside` (`X.OKRA.pdf`) in place of `path`, which has content
/// `hash`: backup first, as for a normal run. Still open in another program: nothing
/// changes (`Skipped(Aside)`); no waiting, the next check tries again.
pub fn swap_in(path: &Path, hash: &str, aside: &Path, orig: &Path) -> Result<Outcome> {
    let (backup, made) = match backup(path, hash, orig) {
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
pub fn swap_and_record(
    path: &Path,
    hash: &str,
    aside: &Path,
    state: &State,
    dirs: &Dirs,
) -> Result<Outcome> {
    match swap_in(path, hash, aside, &Dirs::resolve(&dirs.orig, path)) {
        // A swap writes no per-file log: the log of the processing that made `X.OKRA.pdf`
        // stands.
        Ok(o @ Outcome::SwappedIn { .. }) => {
            record(path, hash, Ok(o), state, None, (LogLevel::Off, dirs))
        }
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

    #[test]
    fn a_failed_file_has_a_json_log_too() {
        let text = file_json(
            Path::new("/tmp/X.pdf"),
            None,
            Some((2, "cannot read the PDF")),
            None,
            LogLevel::Summary,
        );
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["schema"], 1);
        assert_eq!(v["event"], "failed");
        assert_eq!(v["error"]["attempt"], 2);
        assert_eq!(v["error"]["message"], "cannot read the PDF");
        assert!(v.get("pages").is_none());
        assert_eq!(
            json_path(Path::new("LOGS/X.okra.log")),
            Path::new("LOGS/X.okra.json")
        );
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("okra-job-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn output_directories_resolve_against_each_file() {
        let input = Path::new("/data/inbox/X.pdf");
        assert_eq!(Dirs::resolve("", input), Path::new("/data/inbox"));
        assert_eq!(
            Dirs::resolve("ORIGINALS", input),
            Path::new("/data/inbox/ORIGINALS")
        );
        assert_eq!(Dirs::resolve("/archive", input), Path::new("/archive"));
        assert_eq!(Dirs::resolve("  ", Path::new("X.pdf")), Path::new("."));
    }

    #[test]
    fn busy_file_gets_the_result_beside_it_without_backup() {
        let d = temp_dir("aside");
        let (x, temp) = (d.join("X.pdf"), d.join("new.tmp"));
        std::fs::write(&x, b"original").unwrap();
        std::fs::write(&temp, b"ocrd").unwrap();
        let hash = state::hash_file(&x).unwrap();
        let busy = |_: &Path, _: &Path, _| Err(std::io::ErrorKind::ResourceBusy.into());
        let placed = place_pdf(&x, &temp, &hash, fsops::Retry::default(), &d, busy).unwrap();
        assert_eq!(placed, Placed::Aside(d.join("X.OKRA.pdf")));
        assert_eq!(std::fs::read(&x).unwrap(), b"original");
        assert_eq!(std::fs::read(d.join("X.OKRA.pdf")).unwrap(), b"ocrd");
        assert!(!d.join("X.ORIG.pdf").exists() && !temp.exists());
        // Another error is still an error, and the backup stays (as before).
        std::fs::write(&temp, b"ocrd").unwrap();
        let denied = |_: &Path, _: &Path, _| Err(std::io::ErrorKind::PermissionDenied.into());
        assert!(place_pdf(&x, &temp, &hash, fsops::Retry::default(), &d, denied).is_err());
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
        let o = swap_and_record(
            &x,
            &hash,
            &a,
            &state,
            &Dirs {
                orig: String::new(),
                ..Dirs::default()
            },
        )
        .unwrap();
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
        let placed = place_pdf(&x, &temp, &hash, quick, &d, fsops::replace).unwrap();
        assert_eq!(placed, Placed::Aside(d.join("X.OKRA.pdf")));
        let o = swap_in(&x, &hash, &d.join("X.OKRA.pdf"), &d).unwrap();
        assert!(matches!(o, Outcome::Skipped(Skip::Aside)), "{o:?}");
        assert!(!d.join("X.ORIG.pdf").exists());
        drop(held);
        assert!(!fsops::in_use(&x));
        let o = swap_in(&x, &hash, &d.join("X.OKRA.pdf"), &d).unwrap();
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
        let placed = place_pdf(&y, &temp, &hash, quick, &d, fsops::replace).unwrap();
        assert_eq!(placed, Placed::Aside(d.join("Y.OKRA.pdf")));
        let o = swap_in(&y, &hash, &d.join("Y.OKRA.pdf"), &d).unwrap();
        assert!(matches!(o, Outcome::Skipped(Skip::Aside)), "{o:?}");
        assert!(!d.join("Y.ORIG.pdf").exists());
        drop(held);
        let o = swap_in(&y, &hash, &d.join("Y.OKRA.pdf"), &d).unwrap();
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
