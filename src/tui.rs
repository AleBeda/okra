//! The terminal UI (Phase 7, ratatui): monitored directories in priority order, the queue
//! with a progress bar per file, a global progress bar with the ETA, the log, and the
//! settings. Every change made here is saved; command-line overrides are not (ADR-0009).

use crate::config::{self, Settings};
use crate::dirspec;
use crate::fsops;
use crate::help;
use crate::job;
use crate::lineedit::{LineEdit, Move, unescape_path};
use crate::pipeline::content::{latex, smiles};
use crate::pipeline::lang::Lang;
use crate::pipeline::md::MdName;
use crate::pipeline::options::PageOptions;
use crate::sched::{Event, Scheduler, Status};
use crate::state::LogEntry;
use crate::version::LONG_VERSION;
use crate::watch::{self, Watcher};
use anyhow::Result;
use crossterm::event::{
    self, Event as Term, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseEventKind,
};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Margin, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Borders, Clear, Gauge, List, ListItem, ListState, Padding, Paragraph, Scrollbar,
    ScrollbarOrientation, ScrollbarState,
};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

/// Languages offered by the settings, in cycling order.
const LANGUAGES: [&str; 8] = [
    "auto", "eng", "deu", "fra", "jpn", "kor", "chi_sim", "chi_tra",
];
/// Temporary files older than this are leftovers of an interrupted run.
const STALE_TEMP: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Dirs,
    Queue,
    Log,
}

/// What the screen shows; separate from the terminal so drawing can be tested.
pub struct View {
    /// Idle for `DOZE`: folders polled and rescanned less often, `standby` in the header
    /// (PLAN 23).
    pub dozing: bool,
    pub settings: Settings,
    /// The setting just changed (its key in the settings rows) and when: its value flashes
    /// twice, as feedback for settings with no other visible effect.
    pub flash: Option<(&'static str, Instant)>,
    pub status: Status,
    pub log: Vec<LogEntry>,
    pub paused: bool,
    pub focus: Focus,
    pub selected: usize,
    /// Pages done this session (global progress).
    pub pages_done: usize,
    /// Text being typed (adding a directory) or a question awaiting Y (any other key: no).
    pub prompt: Option<Prompt>,
    pub message: String,
    /// The state DB was cleared: the watcher hands its files again.
    pub recheck: bool,
    /// Terminal height in rows, for the limits of the log pane and the page size.
    pub rows: u16,
    /// Terminal width in columns: resize mode moves the vertical divider by one column.
    pub cols: u16,
    /// First queue file and first log entry shown (scrolling).
    pub queue_top: usize,
    /// The selected queue row, and its file (the selection stays on the file while the
    /// files before it finish).
    pub queue_sel: usize,
    pub queue_sel_id: Option<crate::sched::FileId>,
    pub log_top: usize,
    /// Columns the focused pane is panned to the right (Shift+wheel, ←/→); 0 again when the
    /// focus moves (Tab).
    pub pan: usize,
    /// Add-directory prompt: subdirectories matching what was typed (after Tab).
    pub completions: Vec<String>,
    /// Directories each entry stands for (ADR-0039), by entry.
    pub dir_counts: Vec<usize>,
    /// Folders reached through links in watched directories, watched as entries of their
    /// own (PLAN 45): shown below the entries, not saved.
    pub linked: Vec<dirspec::Linked>,
    /// The chemistry model add-on is installed: the settings say so beside `smiles`.
    pub smiles_addon: bool,
    /// The formula model add-on is installed: the settings say so beside `latex`.
    pub latex_addon: bool,
    /// A newer release, when the check is on and found one (PLAN 46).
    pub update: Option<String>,
    /// Installing a model add-on (PLAN 51): each asked once a session, done in the background.
    pub addon: AddonState,
}

/// The model add-ons' installation (PLAN 51).
#[derive(Default)]
pub struct AddonState {
    /// The add-ons offered this session (whatever the answer): not offered again.
    pub asked: Vec<&'static str>,
    /// The installation running, of which add-on, its message or error when done.
    pub job: Option<(
        &'static crate::addon::Addon,
        std::sync::mpsc::Receiver<Result<String, String>>,
    )>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Prompt {
    /// Typing a directory or pattern (ADR-0045): a new entry, or replacing entry `replace`.
    Dir {
        edit: LineEdit,
        replace: Option<usize>,
    },
    Confirm(Action),
    /// Resize mode: the arrow keys move the pane dividers (ADR-0031 addendum).
    Resize,
    /// The help overlay, scrolled to this line (ADR-0036).
    Help(usize),
    /// Typing an output directory (ADR-0069); `back`: the settings overlay's row to return to.
    Dest {
        which: Dest,
        edit: LineEdit,
        back: Option<usize>,
    },
    /// The settings overlay (owner: settings behind `s`), with its selected row.
    Settings(usize),
    /// Installing or downloading a model add-on (PLAN 51), with the question asked.
    Addon {
        offer: crate::addon::Offer,
        question: String,
    },
}

/// The output directories (ADR-0069), set with P, O, T, M.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Dest {
    Pdf,
    Originals,
    Txt,
    Md,
    /// The per-file logs.
    Log,
}

impl Dest {
    fn label(self) -> &'static str {
        match self {
            Dest::Pdf => "PDF directory",
            Dest::Originals => "originals directory",
            Dest::Txt => "txt directory",
            Dest::Md => "md directory",
            Dest::Log => "logs directory",
        }
    }

    fn get(self, s: &Settings) -> &str {
        match self {
            Dest::Pdf => &s.pdf_dir,
            Dest::Originals => &s.orig_dir,
            Dest::Txt => &s.txt_dir,
            Dest::Md => &s.md_dir,
            Dest::Log => &s.log_dir,
        }
    }

    fn field(self, s: &mut Settings) -> &mut String {
        match self {
            Dest::Pdf => &mut s.pdf_dir,
            Dest::Originals => &mut s.orig_dir,
            Dest::Txt => &mut s.txt_dir,
            Dest::Md => &mut s.md_dir,
            Dest::Log => &mut s.log_dir,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    ClearQueue,
    ClearLog,
    ClearDirs,
    /// Forget processed, failed and dismissed files (state DB, ADR-0034).
    ForgetFiles,
}

/// Runs the UI until the user quits. `session` is the effective settings (with command-line
/// overrides), `saved` what's in the settings file; UI changes go to both.
pub fn run(
    sched: &Scheduler,
    events: &Receiver<Event>,
    mut session: Settings,
    mut saved: Settings,
    settings_path: Option<&Path>,
    progress: crate::startup::Progress,
) -> Result<()> {
    // Entries made absolute as when added in the UI: `--dir .` or a `.` in the settings file
    // stood beside its absolute form once `.` was added again (owner).
    // The settings file keeps its entries as written.
    for d in session.dirs.iter_mut() {
        *d = PathBuf::from(absolute(&d.to_string_lossy()));
    }
    let mut seen = Vec::new();
    session.dirs.retain(|d| {
        let new = !seen.contains(d);
        seen.push(d.clone());
        new
    });
    let (mut resolved, linked) = dirspec::resolve_linked(&session.dirs, session.follow_links);
    for (d, _) in &resolved {
        fsops::clean_temps(d, STALE_TEMP);
    }
    let mut watcher = Watcher::new(resolved.clone(), watch::SETTLE);
    let mut stitching = crate::recipes::AutoStitch::default();
    // The check for a newer release (PLAN 46): when turned on (at start or in the
    // settings), then once a day.
    let mut update: Option<std::sync::mpsc::Receiver<String>> = None;
    let mut asked = false;
    let mut last_check = Instant::now();
    let mut last_addons = Instant::now();
    // `forget` log entries from now on hand their files again (`okra forget` elsewhere).
    let mut forgotten = sched.last_log_id();
    let dir_counts = counts(&resolved, session.dirs.len());
    if session.smiles {
        addon_warning(sched, &smiles::ADDON);
    }
    if session.latex {
        addon_warning(sched, &latex::ADDON);
    }
    let log = sched.log(LOG_ENTRIES);
    let mut view = View {
        smiles_addon: smiles::available(sched.models()),
        latex_addon: latex::available(sched.models()),
        addon: Default::default(),
        dozing: false,
        flash: None,
        settings: session,
        status: sched.status(),
        log,
        paused: false,
        focus: Focus::Dirs,
        selected: 0,
        pages_done: 0,
        update: None,
        prompt: None,
        message: String::new(),
        recheck: false,
        rows: 0,
        cols: 0,
        queue_top: 0,
        queue_sel: 0,
        queue_sel_id: None,
        log_top: 0,
        pan: 0,
        completions: Vec::new(),
        dir_counts,
        linked,
    };
    request_window_size(&saved);
    progress.finish();
    crate::priority::interactive();
    let mut terminal = ratatui::init();
    // Mouse capture: Shift+wheel (or a sideways wheel) pans a pane, which terminals don't
    // turn into keys as they do the plain wheel; selecting text then needs Shift (Windows
    // Terminal) or ⌥ (macOS). Released on a panic too, or the terminal would be left
    // sending mouse codes.
    let _ = crossterm::execute!(
        std::io::stdout(),
        event::EnableBracketedPaste,
        event::EnableMouseCapture,
        event::EnableFocusChange
    );
    // A worker's panic fails its file and the UI goes on (`sched`): its report is written, the
    // log pane says so, and the terminal stays as it is.
    let ui = std::thread::current().id();
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if std::thread::current().id() != ui {
            crate::crash::write_report(info);
            return;
        }
        let _ = crossterm::execute!(std::io::stdout(), event::DisableMouseCapture);
        previous(info);
    }));
    let mut last_resolve = Instant::now();
    let mut last_poll = Instant::now() - Duration::from_secs(1);
    // Doze (PLAN 23): after `DOZE` with no file to process, no file found, no key and no
    // focus, folders are polled and rescanned less often; a frame is drawn only when the
    // view changed (any terminal event, the status, the log, a flashing value).
    let mut last_activity = Instant::now();
    let mut redraw = true;
    let result = (|| -> Result<()> {
        loop {
            let dozing = last_activity.elapsed() >= DOZE;
            if dozing != view.dozing {
                view.dozing = dozing;
                watcher.set_rescan(if dozing { DOZE_RESCAN } else { watch::RESCAN });
                redraw = true;
            }
            let (poll_every, resolve_every) = if dozing {
                (DOZE_POLL, DOZE_RESCAN)
            } else {
                (Duration::from_millis(500), watch::RESCAN)
            };
            // Patterns pick up directories created since (ADR-0039).
            if last_resolve.elapsed() >= resolve_every {
                last_resolve = Instant::now();
                let (now, linked) =
                    dirspec::resolve_linked(&view.settings.dirs, view.settings.follow_links);
                view.linked = linked;
                if now != resolved {
                    view.dir_counts = counts(&now, view.settings.dirs.len());
                    watcher.set_dirs(now.clone());
                    resolved = now;
                    redraw = true;
                }
            }
            if last_poll.elapsed() >= poll_every {
                watcher.rehand_forgotten(&sched.try_forgotten(&mut forgotten));
                for (rank, path) in watcher.poll(Instant::now()) {
                    sched.enqueue(rank, &path);
                    last_activity = Instant::now();
                }
                // A queued file deleted or moved away leaves the queue (owner: a deleted
                // file stayed there).
                sched.drop_missing();
                last_poll = Instant::now();
                // Not while a worker uses the state DB: the UI never waits (owner).
                if let Some(log) = sched.try_log(LOG_ENTRIES)
                    && log != view.log
                {
                    view.log_top = anchor(&view.log, &log, view.log_top);
                    view.log = log;
                    redraw = true;
                }
            }
            while let Ok(e) = events.try_recv() {
                match &e {
                    Event::PageDone { .. } => {
                        view.pages_done += 1;
                        redraw = true;
                    }
                    Event::Finished { path, outcome, .. } if view.settings.auto_stitch => {
                        stitching.note(path, outcome.texts());
                    }
                    _ => {}
                }
            }
            if let Some(rx) = &update
                && let Ok(v) = rx.try_recv()
            {
                sched.note(None, "update", &crate::update::notice(&v));
                view.update = Some(v);
                update = None;
                redraw = true;
            }
            // The add-ons as they are on disk now: one unzipped or copied into `models` while
            // okra runs shows in the settings and is no longer offered (a few file checks).
            if last_addons.elapsed() >= ADDON_CHECK {
                last_addons = Instant::now();
                let now = (
                    smiles::available(sched.models()),
                    latex::available(sched.models()),
                );
                if now != (view.smiles_addon, view.latex_addon) {
                    (view.smiles_addon, view.latex_addon) = now;
                    redraw = true;
                }
            }
            // A model add-on (PLAN 51): offered once its option is on and it is missing.
            for (addon, wanted, have) in [
                (&smiles::ADDON, view.settings.smiles, view.smiles_addon),
                (&latex::ADDON, view.settings.latex, view.latex_addon),
            ] {
                if wanted
                    && !have
                    && !view.addon.asked.contains(&addon.name)
                    && view.prompt.is_none()
                    && view.addon.job.is_none()
                    && !addon.available(sched.models())
                {
                    view.addon.asked.push(addon.name);
                    let offer = crate::addon::offer(addon, sched.models());
                    let question = offer.question(sched.models());
                    view.prompt = Some(Prompt::Addon { offer, question });
                    redraw = true;
                }
            }
            if let Some((addon, rx)) = &view.addon.job
                && let Ok(r) = rx.try_recv()
            {
                match r {
                    Ok(msg) => sched.note(None, "add-on", &msg),
                    Err(e) => {
                        sched.warn(&format!("the {} add-on was not installed: {e}", addon.name))
                    }
                }
                view.addon.job = None;
                view.smiles_addon = smiles::available(sched.models());
                view.latex_addon = latex::available(sched.models());
                redraw = true;
            }
            if view.settings.check_updates
                && (!asked || last_check.elapsed() >= crate::update::EVERY)
            {
                asked = true;
                last_check = Instant::now();
                update = Some(crate::update::check());
            }
            for p in crate::crash::take() {
                sched.warn(&format!(
                    "internal error: a report is in {} (`okra crash-report` to send it)",
                    p.display()
                ));
            }
            let status = sched.status();
            if view.settings.auto_stitch {
                let busy: Vec<&Path> = status.files.iter().map(|f| f.path.as_path()).collect();
                for dir in stitching.due(&busy) {
                    stitch_folder(sched, &dir, view.settings.set_aside_stitched);
                }
            }
            if !status.files.is_empty() {
                last_activity = Instant::now();
            }
            if status != view.status {
                view.status = status;
                follow_selection(&mut view);
                redraw = true;
            }
            let size = terminal.size()?;
            if (size.height, size.width) != (view.rows, view.cols) {
                (view.rows, view.cols) = (size.height, size.width);
                redraw = true;
            }
            // While a value flashes, a frame every 50 ms, and one more once it has stopped.
            let flash = flashing(&view);
            if redraw || flash {
                terminal.draw(|f| draw(f, &view))?;
            }
            redraw = flash;
            let wait = if flash {
                50
            } else if dozing {
                1000
            } else {
                200
            };
            if !event::poll(Duration::from_millis(wait))? {
                continue;
            }
            // Any terminal event (a key, the mouse, focus, a resize) wakes okra and redraws.
            last_activity = Instant::now();
            redraw = true;
            let key = match event::read()? {
                Term::Key(key) if key.kind == KeyEventKind::Press => key,
                // Bracketed paste (⌘V, right-click, a folder dropped on the window).
                Term::Paste(text) => {
                    if let Some(Prompt::Dir { edit, .. }) = view.prompt.as_mut() {
                        edit.insert(&unescape_path(&text));
                    }
                    continue;
                }
                Term::Mouse(m) => {
                    match wheel(m.kind, m.modifiers.contains(KeyModifiers::SHIFT)) {
                        // The plain wheel scrolls as ↑/↓ do (the focused pane, the help).
                        Some(Wheel::Lines(code)) => {
                            for _ in 0..WHEEL_LINES {
                                handle(KeyEvent::from(code), &mut view, sched);
                            }
                        }
                        Some(Wheel::Pan(by)) if view.prompt.is_none() => pan(&mut view, by),
                        _ => {}
                    }
                    continue;
                }
                _ => continue,
            };
            {
                let before = view.settings.clone();
                if !handle(key, &mut view, sched) {
                    return Ok(());
                }
                if std::mem::take(&mut view.recheck) {
                    watcher.rehand();
                }
                if let Some(key) = changed_setting(&before, &view.settings) {
                    view.flash = Some((key, Instant::now()));
                }
                if view.settings != before {
                    if let Some((now, linked)) = apply(&before, &view.settings, sched, &mut watcher)
                    {
                        view.dir_counts = counts(&now, view.settings.dirs.len());
                        view.linked = linked;
                        resolved = now;
                    }
                    // UI changes are saved: carry them over to the saved settings.
                    saved = carry(&before, &view.settings, saved);
                    if let Some(p) = settings_path
                        && let Err(e) = saved.save(p)
                    {
                        view.message = format!("{e:#}");
                    }
                }
            }
        }
    })();
    // Remember the window size for the next start (ADR-0044), in the settings file as it
    // is now (the loop saved the UI's changes to it).
    let size = terminal.size().ok();
    let _ = crossterm::execute!(
        std::io::stdout(),
        event::DisableBracketedPaste,
        event::DisableMouseCapture,
        event::DisableFocusChange
    );
    ratatui::restore();
    if let (Some(size), Some(p)) = (size, settings_path)
        && let Ok(mut on_disk) = Settings::load(p)
        && (size.width, size.height) != (on_disk.window_cols, on_disk.window_rows)
    {
        on_disk.window_cols = size.width;
        on_disk.window_rows = size.height;
        let _ = on_disk.save(p);
    }
    result
}

/// Columns before each directory for the in-work arrow (`▶ `).
const DIR_MARK: u16 = 2;

/// Idle this long, okra dozes (PLAN 23): the folders polled every `DOZE_POLL` instead of
/// twice a second, rescanned and their patterns resolved every `DOZE_RESCAN`.
const DOZE: Duration = Duration::from_secs(180);
const DOZE_POLL: Duration = Duration::from_secs(5);
const DOZE_RESCAN: Duration = Duration::from_secs(300);

/// The smallest window in which the panes, the settings and the two help lines read well.
const MIN_WINDOW: (u16, u16) = (110, 34);

/// The window size to ask the terminal for at start: the one saved at the last quit, else
/// the readable minimum if the window is smaller (never shrinking it); `None` to leave it.
fn wanted_window(saved: &Settings, now: (u16, u16)) -> Option<(u16, u16)> {
    let want = if saved.window_cols > 0 && saved.window_rows > 0 {
        (saved.window_cols, saved.window_rows)
    } else {
        (now.0.max(MIN_WINDOW.0), now.1.max(MIN_WINDOW.1))
    };
    (want != now).then_some(want)
}

/// Asks the terminal to resize its window (xterm `CSI 8 ; rows ; cols t`: Terminal.app,
/// iTerm2, xterm; Windows Terminal ignores it), then waits briefly for it to take effect.
fn request_window_size(saved: &Settings) {
    use std::io::Write;
    let Ok(now) = crossterm::terminal::size() else {
        return;
    };
    if let Some((cols, rows)) = wanted_window(saved, now) {
        let mut out = std::io::stdout();
        let _ = write!(out, "\x1b[8;{rows};{cols}t");
        let _ = out.flush();
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The saved settings with the fields the user just changed (`before` → `after`).
fn carry(before: &Settings, after: &Settings, mut saved: Settings) -> Settings {
    if before.dirs != after.dirs {
        saved.dirs = after.dirs.clone();
    }
    if (
        &before.pdf_dir,
        &before.orig_dir,
        &before.txt_dir,
        &before.md_dir,
    ) != (
        &after.pdf_dir,
        &after.orig_dir,
        &after.txt_dir,
        &after.md_dir,
    ) {
        saved.pdf_dir = after.pdf_dir.clone();
        saved.orig_dir = after.orig_dir.clone();
        saved.txt_dir = after.txt_dir.clone();
        saved.md_dir = after.md_dir.clone();
    }
    if before.cores != after.cores {
        saved.cores = after.cores;
    }
    if before.language != after.language {
        saved.language = after.language.clone();
    }
    if before.txt != after.txt {
        saved.txt = after.txt;
    }
    if before.md != after.md {
        saved.md = after.md;
    }
    if before.md_name != after.md_name {
        saved.md_name = after.md_name;
    }
    if before.split != after.split {
        saved.split = after.split;
    }
    if before.log_height != after.log_height {
        saved.log_height = after.log_height;
    }
    if before.deskew != after.deskew {
        saved.deskew = after.deskew;
    }
    if before.mermaid != after.mermaid {
        saved.mermaid = after.mermaid;
    }
    if before.preset != after.preset {
        saved.preset = after.preset;
    }
    if before.reorder_pdf != after.reorder_pdf {
        saved.reorder_pdf = after.reorder_pdf;
    }
    if before.turn_sheets != after.turn_sheets {
        saved.turn_sheets = after.turn_sheets;
    }
    if before.smiles != after.smiles {
        saved.smiles = after.smiles;
    }
    if before.latex != after.latex {
        saved.latex = after.latex;
    }
    if before.npl_figure_charts != after.npl_figure_charts {
        saved.npl_figure_charts = after.npl_figure_charts;
    }
    if before.critic_markup != after.critic_markup {
        saved.critic_markup = after.critic_markup;
    }
    if before.follow_links != after.follow_links {
        saved.follow_links = after.follow_links;
    }
    if before.auto_stitch != after.auto_stitch {
        saved.auto_stitch = after.auto_stitch;
    }
    if before.set_aside_stitched != after.set_aside_stitched {
        saved.set_aside_stitched = after.set_aside_stitched;
    }
    if before.check_updates != after.check_updates {
        saved.check_updates = after.check_updates;
    }
    if before.log != after.log {
        saved.log = after.log;
    }
    if before.log_dir != after.log_dir {
        saved.log_dir = after.log_dir.clone();
    }
    saved
}

/// Job options from the settings.
pub fn options(s: &Settings) -> job::Options {
    job::Options {
        language: Lang::from_code(&s.language),
        txt: s.txt,
        md: s.md.then_some(s.md_name),
        retry: fsops::Retry::default(),
        page: PageOptions {
            mermaid: s.mermaid,
            deskew: s.deskew,
            preset: s.preset,
            reorder_pdf: s.reorder_pdf,
            turn_sheets: s.turn_sheets,
            npl_figure_charts: s.npl_figure_charts,
            smiles: s.smiles,
            latex: s.latex,
            critic_markup: s.critic_markup,
        },
        log: s.log,
        dirs: job::Dirs {
            pdf: s.pdf_dir.clone(),
            orig: s.orig_dir.clone(),
            txt: s.txt_dir.clone(),
            md: s.md_dir.clone(),
            log: s.log_dir.clone(),
        },
    }
}

/// How many directories each of `entries` entries stands for.
fn counts(resolved: &[(PathBuf, usize)], entries: usize) -> Vec<usize> {
    let mut c = vec![0; entries];
    for (_, rank) in resolved {
        c[*rank] += 1;
    }
    c
}

/// Passes a settings change on to the scheduler and the watcher; returns the directories
/// the entries now stand for, and the folders reached through links, if they changed.
fn apply(
    before: &Settings,
    after: &Settings,
    sched: &Scheduler,
    watcher: &mut Watcher,
) -> Option<dirspec::Watched> {
    let mut resolved = None;
    if before.dirs != after.dirs || before.follow_links != after.follow_links {
        let (old, _) = dirspec::resolve_linked(&before.dirs, before.follow_links);
        let (new, linked) = dirspec::resolve_linked(&after.dirs, after.follow_links);
        let removed: Vec<PathBuf> = old
            .iter()
            .map(|(d, _)| d.clone())
            .filter(|d| !new.iter().any(|(n, _)| n == d))
            .collect();
        sched.drop_where(|p, _| p.parent().is_some_and(|d| removed.iter().any(|r| r == d)));
        sched.rerank(|p| {
            new.iter()
                .find(|(d, _)| Some(d.as_path()) == p.parent())
                .map(|(_, rank)| *rank)
        });
        for (d, _) in &new {
            fsops::clean_temps(d, STALE_TEMP);
        }
        watcher.set_dirs(new.clone());
        resolved = Some((new, linked));
    }
    if before.cores != after.cores {
        sched.set_cap(after.effective_cores());
    }
    if after.smiles && !before.smiles {
        addon_warning(sched, &smiles::ADDON);
    }
    if after.latex && !before.latex {
        addon_warning(sched, &latex::ADDON);
    }
    sched.set_options(options(after));
    resolved
}

/// How often the terminal UI looks for the model add-ons in `models` again.
const ADDON_CHECK: Duration = Duration::from_secs(2);

/// `smiles` or `latex` on without its model add-on in place: a warning in the log saying
/// where it belongs (`Addon::problem`); okra goes on, structures marked alone, formulas with
/// their OCR text.
fn addon_warning(sched: &Scheduler, addon: &crate::addon::Addon) {
    if let Some(p) = addon.problem(sched.models()) {
        let then = if addon.dir == smiles::DIR {
            "Structures are marked alone."
        } else {
            "Formulas keep their OCR text."
        };
        sched.warn(&format!("{} {then}", p.join(" ")));
    }
}

/// A key in the directory prompt (ADR-0045); false when it ends the prompt. `adds`: the
/// add-directory prompt, where Ctrl+O adds the folders chosen and ends the prompt; in the
/// output-folder prompt it fills the field with one folder.
fn dir_key(
    key: KeyEvent,
    edit: &mut LineEdit,
    replace: Option<usize>,
    adds: bool,
    v: &mut View,
) -> bool {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);
    let word = ctrl || key.modifiers.contains(KeyModifiers::ALT);
    if !matches!(key.code, KeyCode::Tab) {
        v.completions.clear();
    }
    match key.code {
        KeyCode::Enter => {
            let others: Vec<PathBuf> = v
                .settings
                .dirs
                .iter()
                .enumerate()
                .filter(|(i, _)| Some(*i) != replace)
                .map(|(_, d)| d.clone())
                .collect();
            match add_dir(&unescape_path(&edit.text()), &others) {
                Ok(entry) => {
                    remember_browse(&entry, v);
                    match replace {
                        Some(i) => v.settings.dirs[i] = entry,
                        None => v.settings.dirs.push(entry),
                    }
                }
                Err(e) => v.message = e,
            }
            return false;
        }
        KeyCode::Esc => return false,
        KeyCode::Tab => {
            let c = dirspec::complete(&edit.text());
            edit.set(&c.text);
            v.completions = c.matches;
        }
        KeyCode::Char('o') if ctrl && adds => {
            let start = dirspec::resolve(&edit.text())
                .into_iter()
                .next()
                .filter(|p| p.is_dir())
                .or_else(|| browse_start(v));
            match crate::browse::pick_folders(start.as_deref()) {
                // Back to the normal mode with the folders added (owner); Esc in the chooser:
                // no folder after all.
                Ok(dirs) => {
                    add_picked(dirs, replace, v);
                    return false;
                }
                Err(e) => v.message = format!("{e:#}"),
            }
        }
        KeyCode::Char('o') if ctrl => {
            let start = dirspec::resolve(&edit.text()).into_iter().next();
            match crate::browse::pick_folder(start.as_deref()) {
                Ok(Some(p)) => edit.set(&p.display().to_string()),
                // Esc in the chooser means "no folder after all" (owner): close the prompt too.
                Ok(None) => return false,
                Err(e) => v.message = format!("{e:#}"),
            }
        }
        KeyCode::Char('a') if ctrl => edit.select_all(),
        // Copy and cut the selection, or the whole text without one.
        KeyCode::Char('c') if ctrl => {
            let t = edit.selected_text().unwrap_or_else(|| edit.text());
            clipboard_set(&t, v);
        }
        KeyCode::Char('x') if ctrl => {
            if edit.selection().is_none() {
                edit.select_all();
            }
            if let Some(t) = edit.cut() {
                clipboard_set(&t, v);
            }
        }
        KeyCode::Char('v') if ctrl => {
            match arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
                Ok(t) => edit.insert(&unescape_path(&t)),
                Err(e) => v.message = format!("clipboard: {e}"),
            }
        }
        KeyCode::Left => edit.go(if word { Move::WordLeft } else { Move::Left }, shift),
        KeyCode::Right => edit.go(if word { Move::WordRight } else { Move::Right }, shift),
        KeyCode::Home => edit.go(Move::Home, shift),
        KeyCode::End => edit.go(Move::End, shift),
        KeyCode::Backspace => edit.backspace(),
        KeyCode::Delete => edit.delete(),
        KeyCode::Char(c) if !ctrl => edit.insert(&c.to_string()),
        _ => {}
    }
    true
}

/// Where the folder chooser opens: the parent folder of the directory added last, where
/// the last choice was made (owner: the monitored directories often share a parent), saved
/// in the settings so it holds after that directory is removed again and across restarts;
/// without one, the parent of the last monitored directory, else the home folder.
fn browse_start(v: &View) -> Option<PathBuf> {
    let saved = PathBuf::from(&v.settings.browse_dir);
    if !v.settings.browse_dir.is_empty() && saved.is_dir() {
        return Some(saved);
    }
    v.settings
        .dirs
        .iter()
        .rev()
        .filter_map(|d| {
            dirspec::resolve(&d.display().to_string())
                .into_iter()
                .next()
        })
        .filter_map(|d| d.parent().map(Path::to_path_buf))
        .find(|p| p.is_dir())
        .or_else(dirspec::home)
}

/// The parent folder of a directory just added, saved as where the chooser opens next.
fn remember_browse(entry: &Path, v: &mut View) {
    if let Some(parent) = dirspec::resolve(&entry.display().to_string())
        .into_iter()
        .next()
        .and_then(|d| d.parent().map(Path::to_path_buf))
        .filter(|p| p.is_dir())
    {
        v.settings.browse_dir = parent.display().to_string();
    }
}

/// Folders chosen in the system's chooser, added as monitored directories (the first one
/// replacing the entry being edited, if any); what can't be added (already monitored) is
/// reported.
fn add_picked(dirs: Vec<PathBuf>, replace: Option<usize>, v: &mut View) {
    let mut added = 0;
    let mut errors = Vec::new();
    for (k, dir) in dirs.iter().enumerate() {
        let target = if k == 0 { replace } else { None };
        let others: Vec<PathBuf> = v
            .settings
            .dirs
            .iter()
            .enumerate()
            .filter(|(i, _)| Some(*i) != target)
            .map(|(_, d)| d.clone())
            .collect();
        match add_dir(&dir.display().to_string(), &others) {
            Ok(entry) => {
                remember_browse(&entry, v);
                match target {
                    Some(i) => v.settings.dirs[i] = entry,
                    None => v.settings.dirs.push(entry),
                }
                added += 1;
            }
            Err(e) => errors.push(e),
        }
    }
    v.message = match (added, errors.is_empty()) {
        (_, false) => errors.join("; "),
        (0, true) => String::new(),
        (1, true) => "1 directory added".into(),
        (n, true) => format!("{n} directories added"),
    };
}

fn clipboard_set(text: &str, v: &mut View) {
    if let Err(e) = arboard::Clipboard::new().and_then(|mut c| c.set_text(text.to_string())) {
        v.message = format!("clipboard: {e}");
    }
}

/// The entry for a directory or pattern typed in the add-directory prompt (ADR-0039),
/// kept as typed (`~`, wildcards); an error message if it isn't a new entry, or names no
/// existing directory and has no wildcard. A trailing separator is dropped from a plain
/// directory but kept in a pattern, where it counts: `dir/**/` is `dir` and every
/// directory inside it, `dir/**` only those inside. A relative entry (`.`, `dir`, `../dir`)
/// is made absolute from the folder okra was started in.
fn add_dir(text: &str, entries: &[PathBuf]) -> Result<PathBuf, String> {
    let spec = absolute(text.trim());
    let spec = spec.as_str();
    let spec = if dirspec::has_wildcard(spec) {
        spec
    } else {
        spec.trim_end_matches(['/', '\\'])
    };
    let entry = PathBuf::from(spec);
    // Patterns compared as written (`Path` equality ignores a trailing separator, which
    // matters in a pattern); directories as paths (`dir` and `dir/` are the same).
    // Entries compared made absolute too (one written `.` is the current directory).
    let same = |e: &PathBuf| {
        let e = PathBuf::from(absolute(&e.to_string_lossy()));
        if dirspec::has_wildcard(spec) {
            e.as_os_str() == entry.as_os_str()
        } else {
            e == entry
        }
    };
    if spec.is_empty() || entries.iter().any(same) {
        return Err(format!("not a new directory: {spec}"));
    }
    if !dirspec::has_wildcard(spec) && !dirspec::resolve(spec).iter().all(|d| d.is_dir()) {
        return Err(format!("no such directory: {spec}"));
    }
    Ok(entry)
}

/// `spec` made absolute from the current directory if it is relative (not `~…`), `.` and `..`
/// resolved in the text (a pattern's wildcards and its trailing separator kept).
fn absolute(spec: &str) -> String {
    use std::path::Component;
    if spec.is_empty() || spec.starts_with('~') || Path::new(spec).is_absolute() {
        return spec.to_string();
    }
    let Ok(cwd) = std::env::current_dir() else {
        return spec.to_string();
    };
    let mut out = PathBuf::new();
    for c in cwd.join(spec).components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !matches!(
                    out.components().next_back(),
                    Some(Component::RootDir) | None
                ) {
                    out.pop();
                }
            }
            c => out.push(c),
        }
    }
    let mut out = out.display().to_string();
    if spec.ends_with(['/', '\\']) && !out.ends_with(std::path::MAIN_SEPARATOR) {
        out.push(std::path::MAIN_SEPARATOR);
    }
    out
}

/// A key in resize mode: ←/→ move the vertical divider by one column, ↑/↓ the horizontal
/// one (the top of the log pane) by one row, within limits (`rows`, `cols`: terminal size).
/// True when the key ends the mode (Esc, Enter, `r`).
fn resize(key: KeyCode, s: &mut Settings, rows: u16, cols: u16) -> bool {
    let step = |by: i32| {
        let now = dirs_width(s.split, cols) as i32;
        let w = f32::from(cols.max(1));
        // One decimal keeps settings.toml readable (`41.7`) and still lands on the column.
        let percent = ((now + by) as f32 * 100.0 / w * 10.0).round() / 10.0;
        percent.clamp(SPLIT_MIN, SPLIT_MAX)
    };
    match key {
        KeyCode::Esc | KeyCode::Enter | KeyCode::Char('R') => return true,
        KeyCode::Left => s.split = step(-1),
        KeyCode::Right => s.split = step(1),
        KeyCode::Up => s.log_height = (s.log_height + 1).min(max_log(rows)),
        KeyCode::Down => s.log_height = s.log_height.saturating_sub(1).max(LOG_MIN),
        _ => {}
    }
    false
}

/// Handles a key; false to quit.
pub fn handle(key: KeyEvent, v: &mut View, sched: &Scheduler) -> bool {
    v.message.clear();
    match v.prompt.take() {
        Some(Prompt::Dir { mut edit, replace }) => {
            if dir_key(key, &mut edit, replace, true, v) {
                v.prompt = Some(Prompt::Dir { edit, replace });
            }
            return true;
        }
        Some(Prompt::Dest {
            which,
            mut edit,
            back,
        }) => {
            match key.code {
                // As typed: empty is the input file's folder, a relative path is relative
                // to it (checked when a file is written).
                KeyCode::Enter => {
                    *which.field(&mut v.settings) = unescape_path(&edit.text()).trim().to_string();
                    v.prompt = back.map(Prompt::Settings);
                }
                KeyCode::Esc => v.prompt = back.map(Prompt::Settings),
                // The line editing, completion, browser and clipboard of the directory prompt.
                _ => {
                    if dir_key(key, &mut edit, None, false, v) {
                        v.prompt = Some(Prompt::Dest { which, edit, back });
                    }
                }
            }
            return true;
        }
        Some(Prompt::Settings(sel)) => {
            v.prompt = settings_key(key, sel, v);
            return true;
        }
        Some(Prompt::Help(top)) => {
            let page = help_rows(v.rows);
            let max = help_text().len().saturating_sub(page);
            match key.code {
                KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q' | '?') | KeyCode::F(1) => {}
                code => {
                    let top = scroll(code, top, page, max).unwrap_or(top);
                    v.prompt = Some(Prompt::Help(top));
                }
            }
            return true;
        }
        Some(Prompt::Resize) => {
            if !resize(key.code, &mut v.settings, v.rows, v.cols) {
                v.prompt = Some(Prompt::Resize);
            }
            return true;
        }
        Some(Prompt::Addon { offer, .. }) => {
            if matches!(key.code, KeyCode::Char('y' | 'Y')) {
                let what = if offer.source.is_none() {
                    "downloading"
                } else {
                    "installing"
                };
                let addon = offer.addon;
                sched.note(
                    None,
                    "add-on",
                    &format!("{what} the {} add-on …", addon.name),
                );
                v.addon.job = Some((
                    addon,
                    crate::addon::start(sched.models().to_path_buf(), offer),
                ));
            }
            return true;
        }
        Some(Prompt::Confirm(action)) => {
            // Destructive: only an upper-case Y confirms (owner), any other key cancels.
            if key.code == KeyCode::Char('Y') {
                match action {
                    Action::ClearQueue => {
                        let n = sched.clear().len();
                        v.message = format!("{n} file(s) dismissed");
                    }
                    Action::ClearLog => sched.clear_log(),
                    Action::ClearDirs => v.settings.dirs.clear(),
                    Action::ForgetFiles => {
                        let n = sched.forget_all();
                        v.recheck = true;
                        v.message = format!(
                            "{n} file record(s) forgotten; watched directories are checked again"
                        );
                    }
                }
            }
            return true;
        }
        None => {}
    }
    let n = v.settings.dirs.len();
    // Ctrl+C quits, as in other terminal programs.
    if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
        return false;
    }
    // Ctrl with a letter is no setting key (Ctrl+C would toggle charts): only Ctrl+O counts.
    if key.modifiers.contains(KeyModifiers::CONTROL)
        && matches!(key.code, KeyCode::Char(c) if c != 'o')
    {
        return true;
    }
    match key.code {
        KeyCode::Char('q') => return false,
        KeyCode::Tab => next_pane(v),
        KeyCode::Left => pan(v, -PAN_KEY),
        KeyCode::Right => pan(v, PAN_KEY),
        KeyCode::Char(' ') => {
            v.paused = !v.paused;
            sched.set_cap(if v.paused {
                0
            } else {
                v.settings.effective_cores()
            });
        }
        KeyCode::Char('Q') => v.prompt = Some(Prompt::Confirm(Action::ClearQueue)),
        KeyCode::Char('L') => v.prompt = Some(Prompt::Confirm(Action::ClearLog)),
        KeyCode::Char('D') => v.prompt = Some(Prompt::Confirm(Action::ClearDirs)),
        // The samples (PLAN 48), offered while no directory is watched.
        KeyCode::Char('T') if v.settings.dirs.is_empty() => {
            match crate::demo::folder()
                .ok_or_else(|| "no home folder".to_string())
                .and_then(|d| crate::demo::prepare(&d).map(|_| d))
            {
                Ok(d) => {
                    add_picked(vec![d.clone()], None, v);
                    v.message = format!(
                        "two sample patents in {}: watch them being converted, then look at the folder",
                        d.display()
                    );
                }
                Err(e) => v.message = e,
            }
        }
        KeyCode::Char('F') => v.prompt = Some(Prompt::Confirm(Action::ForgetFiles)),
        KeyCode::Char('R') => v.prompt = Some(Prompt::Resize),
        KeyCode::Char('a') => {
            v.prompt = Some(Prompt::Dir {
                edit: LineEdit::default(),
                replace: None,
            })
        }
        // The system's folder chooser (Ctrl+O, owner; as in the add prompt): the folders
        // chosen, one or more, are added and okra stays in the normal mode (owner).
        KeyCode::Char('o') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            match crate::browse::pick_folders(browse_start(v).as_deref()) {
                Ok(dirs) => add_picked(dirs, None, v),
                // No chooser (Linux without zenity): the folder is typed instead.
                Err(e) => {
                    v.message = format!("{e:#}; type the folder's path");
                    v.prompt = Some(Prompt::Dir {
                        edit: LineEdit::default(),
                        replace: None,
                    });
                }
            }
        }
        KeyCode::Char('e') if v.focus == Focus::Dirs && v.selected < n => {
            let text = v.settings.dirs[v.selected].display().to_string();
            v.prompt = Some(Prompt::Dir {
                edit: LineEdit::new(&text),
                replace: Some(v.selected),
            });
        }
        KeyCode::Char('?') | KeyCode::F(1) => v.prompt = Some(Prompt::Help(0)),
        code if scroll(code, 0, 1, 0).is_some() => {
            let (middle, log) = pane_rows(v.rows, &v.settings);
            match v.focus {
                // The selection moves; the list follows it.
                Focus::Dirs => {
                    let max = n.saturating_sub(1);
                    v.selected = scroll(code, v.selected, middle, max).unwrap_or(v.selected);
                }
                // The selection moves; the list follows it.
                Focus::Queue => {
                    let max = v.status.files.len().saturating_sub(1);
                    v.queue_sel = scroll(code, v.queue_sel, middle, max).unwrap_or(0);
                    v.queue_sel_id = v.status.files.get(v.queue_sel).map(|f| f.id);
                    if v.queue_sel < v.queue_top {
                        v.queue_top = v.queue_sel;
                    } else if v.queue_sel >= v.queue_top + middle {
                        v.queue_top = v.queue_sel + 1 - middle;
                    }
                }
                Focus::Log => {
                    let max = v.log.len().saturating_sub(log);
                    v.log_top = scroll(code, v.log_top, log, max).unwrap_or(0);
                }
            }
        }
        KeyCode::Char('K') if v.focus == Focus::Dirs && v.selected > 0 && v.selected < n => {
            v.settings.dirs.swap(v.selected, v.selected - 1);
            v.selected -= 1;
        }
        KeyCode::Char('J') if v.focus == Focus::Dirs && v.selected + 1 < n => {
            v.settings.dirs.swap(v.selected, v.selected + 1);
            v.selected += 1;
        }
        // The selected queue file (owner: a long document must not block the others):
        // removed (dismissed), held until released, or moved behind its directory's others.
        KeyCode::Char('x') | KeyCode::Delete if v.focus == Focus::Queue => {
            if let Some(f) = v.status.files.get(v.queue_sel)
                && let Some(p) = sched.remove(f.id)
            {
                v.message = format!(
                    "{} removed from the queue; taken again only if it changes (or after F)",
                    name(&p)
                );
            }
        }
        KeyCode::Char('h') if v.focus == Focus::Queue => {
            if let Some(f) = v.status.files.get(v.queue_sel) {
                v.message = match sched.hold(f.id) {
                    Some(true) => format!("{} held; h releases it", name(&f.path)),
                    Some(false) => format!("{} released", name(&f.path)),
                    None => format!("{} is being written: too late to hold", name(&f.path)),
                };
            }
        }
        KeyCode::Char('l') if v.focus == Focus::Queue => {
            if let Some(f) = v.status.files.get(v.queue_sel) {
                v.message = if sched.later(f.id) {
                    format!("{} moved behind its directory's other files", name(&f.path))
                } else {
                    format!("{} is being written: too late to move", name(&f.path))
                };
            }
        }
        KeyCode::Char('x') | KeyCode::Delete if v.focus == Focus::Dirs && v.selected < n => {
            v.settings.dirs.remove(v.selected);
            v.selected = v.selected.min(v.settings.dirs.len().saturating_sub(1));
        }
        // The settings (owner: behind `s`, so a stray key never changes one).
        KeyCode::Char('s') => v.prompt = Some(Prompt::Settings(0)),
        _ => {}
    }
    true
}

fn name(p: &Path) -> String {
    p.file_name().map_or_else(
        || p.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

fn clock(d: Duration) -> String {
    let s = d.as_secs();
    format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

/// Global progress: pages done this session against those plus the remaining ones
/// (unprepared files count with the average page count of prepared ones, else 30).
fn global(v: &View) -> f64 {
    let prepared: Vec<usize> = v.status.files.iter().filter_map(|f| f.pages).collect();
    let avg = if prepared.is_empty() {
        30
    } else {
        prepared.iter().sum::<usize>() / prepared.len()
    };
    let remaining: usize = v
        .status
        .files
        .iter()
        .map(|f| f.pages.unwrap_or(avg).saturating_sub(f.done))
        .sum();
    let total = v.pages_done + remaining;
    if total == 0 {
        1.0
    } else {
        v.pages_done as f64 / total as f64
    }
}

/// Lines for the help text in the footer.
const HELP_LINES: usize = 2;

/// `text` in at most `max` lines of `width` characters, broken between its ` · ` items
/// (an item too long for a line is broken between words, a word too long for a line is
/// cut). If it needs more lines, the last one ends with `· …` (or `…` if that doesn't fit).
fn fit(text: &str, width: usize, max: usize) -> Vec<String> {
    let width = width.max(2);
    let len = |s: &str| s.chars().count();
    // Pieces that fit a line; `true` if the piece starts a new item.
    let mut pieces: Vec<(String, bool)> = Vec::new();
    for item in text.split(" · ") {
        if len(item) <= width {
            pieces.push((item.to_string(), true));
            continue;
        }
        let mut cur = String::new();
        let mut first = true;
        for word in item.split(' ') {
            let word: String = word.chars().take(width).collect();
            if !cur.is_empty() && len(&cur) + 1 + len(&word) > width {
                pieces.push((std::mem::take(&mut cur), first));
                first = false;
            }
            if !cur.is_empty() {
                cur.push(' ');
            }
            cur += &word;
        }
        pieces.push((cur, first));
    }
    let mut lines: Vec<String> = Vec::new();
    for (piece, new_item) in pieces {
        let sep = if new_item { " · " } else { " " };
        match lines.last_mut() {
            Some(l) if len(l) + len(sep) + len(&piece) <= width => {
                l.push_str(sep);
                l.push_str(&piece);
            }
            _ => lines.push(piece),
        }
    }
    if lines.len() > max {
        lines.truncate(max);
        let last = lines.last_mut().expect("max >= 1");
        // After a whole item: "… · …" says more items follow.
        if len(last) + 4 <= width {
            last.push_str(" · …");
            return lines;
        }
        // Else make room for the ellipsis, preferably at an item boundary.
        while len(last) + 1 > width {
            match last.rfind(" · ") {
                Some(i) => last.truncate(i),
                None => {
                    last.pop();
                }
            }
        }
        last.push('…');
    }
    lines
}

/// Log entries loaded from the state DB (newest first).
const LOG_ENTRIES: usize = 200;

/// A scroll key applied to position `pos` (first line shown, or the selection): ↑/↓ and
/// `k`/`j` one line, PgUp/PgDn one `page`, Home/End to 0 / `max`; clamped to `max`. None
/// for other keys.
fn scroll(key: KeyCode, pos: usize, page: usize, max: usize) -> Option<usize> {
    let page = page.max(1);
    let to = match key {
        KeyCode::Up | KeyCode::Char('k') => pos.saturating_sub(1),
        KeyCode::Down | KeyCode::Char('j') => pos + 1,
        KeyCode::PageUp => pos.saturating_sub(page),
        KeyCode::PageDown => pos + page,
        KeyCode::Home => 0,
        KeyCode::End => max,
        _ => return None,
    };
    Some(to.min(max))
}

/// The log's first shown entry after a refresh (`old` → `new`, newest first): at the top it
/// stays at the top (newest entries come into view); scrolled down, it moves by the
/// number of new entries, so the same entries stay in view. A cleared log starts over.
fn anchor(old: &[LogEntry], new: &[LogEntry], top: usize) -> usize {
    if top == 0 {
        return 0;
    }
    let same = |a: &LogEntry, b: &LogEntry| {
        (a.at, &a.path, &a.event, &a.detail) == (b.at, &b.path, &b.event, &b.detail)
    };
    match old
        .first()
        .and_then(|o| new.iter().position(|n| same(n, o)))
    {
        Some(added) => (top + added).min(new.len().saturating_sub(1)),
        None => 0,
    }
}

/// Inner heights (rows inside the borders) of the middle panes (directories, queue) and
/// of the log pane, for a terminal of `rows` rows.
fn pane_rows(rows: u16, s: &Settings) -> (usize, usize) {
    let log = s.log_height.clamp(LOG_MIN, max_log(rows));
    let middle = rows.saturating_sub(FIXED_ROWS - 6 + log).max(6);
    (
        middle.saturating_sub(2) as usize,
        log.saturating_sub(2) as usize,
    )
}

/// A pane title, with the visible range when the content doesn't fit (`Log (21–40 of 200)`).
fn title(name: &str, top: usize, shown: usize, len: usize) -> String {
    if len > shown {
        format!(" {name} ({}–{} of {len}) ", top + 1, (top + shown).min(len))
    } else {
        format!(" {name} ({len}) ")
    }
}

/// A scrollbar on the right border of `area` when `len` lines don't fit in `shown`.
fn scrollbar(f: &mut Frame, area: Rect, top: usize, shown: usize, len: usize) {
    if len > shown {
        let mut state = ScrollbarState::new(len.saturating_sub(shown))
            .position(top)
            .viewport_content_length(shown);
        f.render_stateful_widget(
            Scrollbar::new(ScrollbarOrientation::VerticalRight),
            area.inner(Margin {
                vertical: 1,
                horizontal: 0,
            }),
            &mut state,
        );
    }
}

/// Resize mode limits: directories pane width in percent, log height in rows.
const SPLIT_MIN: f32 = 15.0;
const SPLIT_MAX: f32 = 85.0;

/// Width in columns of the directories pane (`split` percent of `cols`).
fn dirs_width(split: f32, cols: u16) -> u16 {
    (split.clamp(SPLIT_MIN, SPLIT_MAX) / 100.0 * f32::from(cols)).round() as u16
}
const LOG_MIN: u16 = 3;
/// Rows of the fixed parts (header 1, overall bar 3, status bar 1, two help lines) and the
/// queue's minimum 6.
const FIXED_ROWS: u16 = 13;

/// The tallest log pane that leaves the other panes their minimum (`rows` = terminal height).
fn max_log(rows: u16) -> u16 {
    rows.saturating_sub(FIXED_ROWS).max(LOG_MIN)
}

pub fn draw(f: &mut Frame, v: &View) {
    let log_height = v
        .settings
        .log_height
        .clamp(LOG_MIN, max_log(f.area().height));
    let [header, middle, overall, log, status_area, help_area] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(6),
        Constraint::Length(3),
        Constraint::Length(log_height),
        Constraint::Length(1),
        Constraint::Length(HELP_LINES as u16),
    ])
    .areas(f.area());
    let resizing = matches!(v.prompt, Some(Prompt::Resize));
    let divider = |style: Style| {
        if resizing {
            Style::new().fg(Color::Yellow)
        } else {
            style
        }
    };
    let state = if v.paused {
        "paused"
    } else if v.dozing {
        "standby"
    } else {
        "running"
    };
    // Not running: the state stands out, dark text on yellow-orange, readable on light and
    // dark terminals alike.
    let state_style = if v.paused || v.dozing {
        Style::new().fg(Color::Black).bg(Color::Rgb(255, 165, 0))
    } else {
        Style::new()
    };
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::raw(format!(" okra {LONG_VERSION} ·")),
            Span::styled(format!(" {state} "), state_style),
            Span::raw(format!(
                "· cores {} · ETA {}",
                v.status.cap,
                clock(v.status.eta)
            )),
            Span::styled(
                v.update
                    .as_ref()
                    .map(|u| format!(" · {u} available"))
                    .unwrap_or_default(),
                Style::new().fg(Color::Green),
            ),
        ]))
        .style(Style::new().add_modifier(Modifier::BOLD)),
        header,
    );

    let [dirs_area, queue_area] = Layout::horizontal([
        Constraint::Length(dirs_width(v.settings.split, middle.width)),
        Constraint::Fill(1),
    ])
    .areas(middle);
    // Only the focused pane is panned.
    let pan_of = |f: Focus| if v.focus == f { v.pan } else { 0 };
    let focused = |f: Focus| {
        if v.focus == f {
            Style::new().fg(Color::Cyan)
        } else {
            Style::new()
        }
    };
    let dirs: Vec<ListItem> = v
        .settings
        .dirs
        .iter()
        .enumerate()
        .map(|(i, _)| {
            // The directories whose files are in work: a green arrow (owner).
            let working = v.status.files.iter().any(|f| f.rank == i && f.working);
            let text = panned(&dir_item(v, i), pan_of(Focus::Dirs));
            if working {
                ListItem::new(Line::from(vec![
                    Span::styled("▶ ", Style::new().fg(Color::Green)),
                    // DIR_MARK columns, as the blank before an idle directory.
                    Span::styled(text, Style::new().fg(Color::Green)),
                ]))
            } else {
                ListItem::new(format!("  {text}"))
            }
        })
        .chain(v.linked.iter().map(|l| {
            let text = panned(&linked_item(l), pan_of(Focus::Dirs));
            ListItem::new(Span::styled(
                format!("  {text}"),
                Style::new().fg(Color::DarkGray),
            ))
        }))
        .collect();
    let dirs = if v.settings.dirs.is_empty() && dirs.is_empty() {
        vec![
            ListItem::new("  No directory watched yet."),
            ListItem::new("  a: add one (^O: choose it in a window)."),
            ListItem::new("  T: try okra on two sample patents."),
        ]
    } else {
        dirs
    };
    let mut list_state =
        ListState::default().with_selected((!v.settings.dirs.is_empty()).then_some(v.selected));
    f.render_stateful_widget(
        List::new(dirs)
            .block(
                Block::new()
                    .borders(Borders::ALL)
                    .title(" Directories (priority) ")
                    .border_style(divider(focused(Focus::Dirs))),
            )
            .highlight_style(Style::new().add_modifier(Modifier::REVERSED)),
        dirs_area,
        &mut list_state,
    );
    let n = v.settings.dirs.len();
    scrollbar(
        f,
        dirs_area,
        v.selected,
        dirs_area.height.saturating_sub(2) as usize,
        n.max(1),
    );
    draw_queue(f, v, queue_area, divider(focused(Focus::Queue)));

    f.render_widget(
        Gauge::default()
            .block(Block::new().borders(Borders::ALL).title(" All work "))
            .ratio(global(v).clamp(0.0, 1.0)),
        overall,
    );

    let shown = log.height.saturating_sub(2) as usize;
    let log_top = v.log_top.min(v.log.len().saturating_sub(shown));
    let lines: Vec<Line> = v
        .log
        .iter()
        .skip(log_top)
        .take(shown)
        .map(|e| {
            let (event, rest) = log_text(e);
            let (plain, warning) = rest.split_at(warning_at(e, &rest));
            let warn = Style::new().fg(Color::Red).add_modifier(Modifier::BOLD);
            let event_style = if e.event == "failed" {
                warn
            } else {
                Style::new().fg(Color::Yellow)
            };
            // Panned sideways across the three parts, as one line.
            let mut by = pan_of(Focus::Log);
            let parts: Vec<Span> = [
                (event.as_str(), event_style),
                (plain, Style::new()),
                (warning, warn),
            ]
            .into_iter()
            .map(|(text, style)| {
                let skip = by.min(text.chars().count());
                by -= skip;
                Span::styled(panned(text, skip), style)
            })
            .collect();
            Line::from(parts)
        })
        .collect();
    f.render_widget(
        Paragraph::new(lines).block(
            Block::new()
                .borders(Borders::ALL)
                .title(title("Log", log_top, shown, v.log.len()))
                .border_style(divider(focused(Focus::Log))),
        ),
        log,
    );
    scrollbar(f, log, log_top, shown, v.log.len());

    // The status bar: the active settings (owner), set off from the key lines below.
    f.render_widget(
        Paragraph::new(status_line(v)).style(status_style()),
        status_area,
    );
    let (help, keyed) = match &v.prompt {
        Some(Prompt::Dir { .. }) => {
            let mut hints = format!("Enter ok · Esc cancel · Tab complete · ^O browse · {SHIFT}←→ select · ^A all · ^C copy · ^X cut · ^V paste");
            if !v.completions.is_empty() {
                hints = format!("Tab {}", v.completions.join("  "));
            }
            (hints, true)
        }
        Some(Prompt::Resize) => ("resize: ←/→ vertical divider · ↑/↓ horizontal divider · Esc done".into(), false),
        Some(Prompt::Confirm(a)) => (format!("{} · Y confirms, any other key cancels", confirm_text(*a)), false),
        Some(Prompt::Addon { offer, question }) => (format!("{}: {question} · y yes, any other key no", offer.addon.option), false),
        Some(Prompt::Help(_)) => ("Esc close · ↑↓/PgUp/PgDn/Home/End scroll".into(), true),
        Some(Prompt::Settings(_)) => ("↑↓ select · Space/Enter/→ change · ← back · letter jumps and changes · Esc close".into(), true),
        Some(Prompt::Dest { .. }) => ("Enter ok (empty: the input file's folder; a relative path is relative to it) · Esc cancel · Tab complete · ^O browse".into(), true),
        None if !v.message.is_empty() => (v.message.clone(), false),
        None => (match v.focus {
            Focus::Dirs => "? help · s settings · a add · ^O browse · e edit · x remove · K/J move · ←→ pan · D clear dirs · Q clear queue · L clear log · F forget · Space pause · R resize · Tab pane · q quit",
            Focus::Queue => "? help · s settings · ↑↓/PgUp/PgDn/Home/End select · x remove · h hold/release · l later · ←→ pan · Q clear queue · L clear log · F forget · a add dir · Space pause · R resize · Tab pane · q quit",
            Focus::Log => "? help · s settings · ↑↓/PgUp/PgDn/Home/End scroll · ←→/shift-wheel pan · Q clear queue · L clear log · F forget · a add dir · Space pause · R resize · Tab pane · q quit",
        }.into(), true),
    };
    // The directory prompt takes the first line; its hints the second.
    let (field, help_lines) = match &v.prompt {
        Some(Prompt::Dir { edit, replace }) => {
            let label = if replace.is_some() {
                "edit directory: "
            } else {
                "add directory: "
            };
            (
                Some(field_line(label, edit, help_area.width as usize)),
                HELP_LINES - 1,
            )
        }
        Some(Prompt::Dest { which, edit, .. }) => {
            let label = format!("{}: ", which.label());
            (
                Some(field_line(&label, edit, help_area.width as usize)),
                HELP_LINES - 1,
            )
        }
        _ => (None, HELP_LINES),
    };
    let lines: Vec<Line> = field
        .into_iter()
        .chain(
            fit(&help, help_area.width as usize, help_lines)
                .iter()
                .map(|l| {
                    if keyed {
                        keyed_line(l)
                    } else {
                        Line::from(l.clone())
                    }
                }),
        )
        .collect();
    f.render_widget(Paragraph::new(lines), help_area);
    if let Some(Prompt::Help(top)) = v.prompt {
        draw_help(f, top);
    }
    if let Some(Prompt::Settings(sel)) = v.prompt {
        draw_settings(f, v, sel);
    }
}

/// The directory prompt's field: label, text with the selection reversed and the cursor
/// as a reversed cell; a long text scrolls to keep the cursor in view (`…` marks a cut).
fn field_line(label: &str, edit: &LineEdit, width: usize) -> Line<'static> {
    let text: Vec<char> = edit.text().chars().collect();
    let avail = width.saturating_sub(label.chars().count() + 2).max(8);
    let start = (edit.cursor() + 1).saturating_sub(avail);
    let end = (start + avail).min(text.len());
    let sel = edit.selection().unwrap_or((0, 0));
    let mut spans = vec![Span::styled(label.to_string(), key_style())];
    if start > 0 {
        spans.push(Span::raw("…"));
    }
    let reversed = Style::new().add_modifier(Modifier::REVERSED);
    for (i, &c) in text.iter().enumerate().take(end).skip(start) {
        let style = if i == edit.cursor() || (i >= sel.0 && i < sel.1) {
            reversed
        } else {
            Style::new()
        };
        spans.push(Span::styled(c.to_string(), style));
    }
    if edit.cursor() >= text.len() {
        spans.push(Span::styled(" ", reversed));
    }
    if end < text.len() {
        spans.push(Span::raw("…"));
    }
    // Set off like the status bar, so the line being typed stands out (owner).
    Line::from(spans).style(status_style())
}

/// Style of a key in the help line, the settings pane and the help overlay.
fn key_style() -> Style {
    Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD)
}

/// A help line of ` · `-separated items `KEY what`, with each item's key highlighted.
fn keyed_line(line: &str) -> Line<'static> {
    let mut spans = Vec::new();
    for (i, item) in line.split(" · ").enumerate() {
        if i > 0 {
            spans.push(Span::raw(" · "));
        }
        match item.split_once(' ') {
            Some((key, what)) if item != "…" => {
                spans.push(Span::styled(key.to_string(), key_style()));
                spans.push(Span::raw(format!(" {what}")));
            }
            _ => spans.push(Span::raw(item.to_string())),
        }
    }
    Line::from(spans)
}

/// A row of the settings overlay (owner's order: Processing, with cores and preset first
/// and the language; Text outputs; Per-file log; Where the files go; Advanced, the options
/// rarely needed, ADR-0171).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Row {
    Cores,
    Preset,
    Deskew,
    Reorder,
    Turn,
    Language,
    Txt,
    Md,
    MdName,
    Charts,
    Log,
    Dest(Dest),
    Smiles,
    Latex,
    FigureCharts,
    Critic,
    Links,
    Stitch,
    SetAside,
    Updates,
}

const ROWS: [Row; 24] = [
    Row::Cores,
    Row::Preset,
    Row::Deskew,
    Row::Reorder,
    Row::Turn,
    Row::Language,
    Row::Txt,
    Row::Md,
    Row::MdName,
    Row::Charts,
    Row::Log,
    Row::Dest(Dest::Pdf),
    Row::Dest(Dest::Originals),
    Row::Dest(Dest::Txt),
    Row::Dest(Dest::Md),
    Row::Dest(Dest::Log),
    Row::Smiles,
    Row::Latex,
    Row::FigureCharts,
    Row::Critic,
    Row::Links,
    Row::Stitch,
    Row::SetAside,
    Row::Updates,
];

impl Row {
    /// The group heading shown above this row, if it starts a group.
    fn heading(self) -> Option<&'static str> {
        match self {
            Row::Cores => Some("Processing"),
            Row::Txt => Some("Text outputs"),
            Row::Log => Some("Per-file log"),
            Row::Dest(Dest::Pdf) => Some("Where the files go"),
            Row::Smiles => Some("Advanced (rarely needed)"),
            _ => None,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Row::Cores => "+/-",
            Row::Preset => "p",
            Row::Deskew => "d",
            Row::Reorder => "r",
            Row::Turn => "u",
            Row::Language => "l",
            Row::Txt => "t",
            Row::Md => "m",
            Row::MdName => "n",
            Row::Charts => "c",
            Row::Log => "g",
            Row::Dest(Dest::Pdf) => "P",
            Row::Dest(Dest::Originals) => "O",
            Row::Dest(Dest::Txt) => "T",
            Row::Dest(Dest::Md) => "M",
            Row::Dest(Dest::Log) => "G",
            Row::Smiles => "S",
            Row::Latex => "X",
            Row::FigureCharts => "f",
            Row::Critic => "K",
            Row::Links => "L",
            Row::Stitch => "A",
            Row::SetAside => "E",
            Row::Updates => "U",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Row::Cores => "cores",
            Row::Preset => "preset",
            Row::Deskew => "deskew",
            Row::Reorder => "reorder PDF",
            Row::Turn => "turn sheets",
            Row::Language => "language",
            Row::Txt => "txt",
            Row::Md => "md",
            Row::MdName => "md name",
            Row::Charts => "charts",
            Row::Log => "log",
            Row::Dest(Dest::Pdf) => "PDF to",
            Row::Dest(Dest::Originals) => "originals to",
            Row::Dest(Dest::Txt) => "txt to",
            Row::Dest(Dest::Md) => "md to",
            Row::Dest(Dest::Log) => "logs to",
            Row::Smiles => "smiles",
            Row::Latex => "latex",
            Row::FigureCharts => "figure charts",
            Row::Critic => "critic markup",
            Row::Links => "follow links",
            Row::Stitch => "stitch by recipes",
            Row::SetAside => "set aside stitched",
            Row::Updates => "check for updates",
        }
    }

    fn value(self, v: &View) -> String {
        let s = &v.settings;
        let on = |b: bool| if b { "on" } else { "off" }.to_string();
        let dir = |d: &str| {
            if d.trim().is_empty() {
                "(input folder)".to_string()
            } else {
                d.to_string()
            }
        };
        match self {
            Row::Cores => s.effective_cores().to_string(),
            Row::Preset => s.preset.name().to_string(),
            Row::Deskew => on(s.deskew),
            Row::Reorder => on(s.reorder_pdf),
            Row::Turn => on(s.turn_sheets),
            Row::Language => s.language.clone(),
            Row::Txt => on(s.txt),
            Row::Md => on(s.md),
            Row::MdName => md_name(s.md_name).to_string(),
            Row::Charts => on(s.mermaid),
            Row::Log => s.log.name().to_string(),
            Row::Dest(d) => dir(d.get(s)),
            Row::Smiles if !v.smiles_addon => format!("{} (add-on not installed)", on(s.smiles)),
            Row::Smiles => on(s.smiles),
            Row::Latex if !v.latex_addon => format!("{} (add-on not installed)", on(s.latex)),
            Row::Latex => on(s.latex),
            Row::FigureCharts => on(s.npl_figure_charts),
            Row::Critic => on(s.critic_markup),
            Row::Links => on(s.follow_links),
            Row::Stitch => on(s.auto_stitch),
            Row::SetAside => on(s.set_aside_stitched),
            Row::Updates => on(s.check_updates),
        }
    }

    /// Changes the setting one step (`forward`; back for cores and the cycles), or for an
    /// output folder opens its field (returning to row `sel`).
    fn change(self, v: &mut View, forward: bool, sel: usize) -> Option<Prompt> {
        let s = &mut v.settings;
        match self {
            Row::Cores => {
                let n = s.effective_cores();
                s.cores = if forward {
                    (n + 1).min(config::available_cores())
                } else {
                    n.saturating_sub(1).max(1)
                };
            }
            Row::Preset => {
                s.preset = match s.preset {
                    crate::pipeline::Preset::Fast => crate::pipeline::Preset::Accurate,
                    crate::pipeline::Preset::Accurate => crate::pipeline::Preset::Fast,
                }
            }
            Row::Deskew => s.deskew = !s.deskew,
            Row::Reorder => s.reorder_pdf = !s.reorder_pdf,
            Row::Turn => s.turn_sheets = !s.turn_sheets,
            Row::Language => {
                let i = LANGUAGES.iter().position(|l| *l == s.language).unwrap_or(0);
                let n = LANGUAGES.len();
                let j = if forward {
                    (i + 1) % n
                } else {
                    (i + n - 1) % n
                };
                s.language = LANGUAGES[j].into();
            }
            Row::Txt => s.txt = !s.txt,
            Row::Md => s.md = !s.md,
            Row::MdName => {
                s.md_name = match (s.md_name, forward) {
                    (MdName::Md, true) | (MdName::UnderscoreMdTxt, false) => MdName::MdTxt,
                    (MdName::MdTxt, true) | (MdName::Md, false) => MdName::UnderscoreMdTxt,
                    (MdName::UnderscoreMdTxt, true) | (MdName::MdTxt, false) => MdName::Md,
                }
            }
            Row::Charts => s.mermaid = !s.mermaid,
            Row::Smiles => s.smiles = !s.smiles,
            Row::Latex => s.latex = !s.latex,
            Row::FigureCharts => s.npl_figure_charts = !s.npl_figure_charts,
            Row::Critic => s.critic_markup = !s.critic_markup,
            Row::Links => s.follow_links = !s.follow_links,
            Row::Stitch => s.auto_stitch = !s.auto_stitch,
            Row::SetAside => s.set_aside_stitched = !s.set_aside_stitched,
            Row::Updates => s.check_updates = !s.check_updates,
            Row::Log => {
                use crate::job::LogLevel::{Detail, Off, Summary};
                s.log = match (s.log, forward) {
                    (Off, true) | (Detail, false) => Summary,
                    (Summary, true) | (Off, false) => Detail,
                    (Detail, true) | (Summary, false) => Off,
                }
            }
            Row::Dest(which) => {
                let mut edit = LineEdit::default();
                edit.set(which.field(s));
                return Some(Prompt::Dest {
                    which,
                    edit,
                    back: Some(sel),
                });
            }
        }
        Some(Prompt::Settings(sel))
    }
}

fn md_name(m: MdName) -> &'static str {
    match m {
        MdName::Md => "X.md",
        MdName::MdTxt => "X.md.txt",
        MdName::UnderscoreMdTxt => "X_md.txt",
    }
}

/// A key in the settings overlay; the prompt that follows (`None`: closed).
fn settings_key(key: KeyEvent, sel: usize, v: &mut View) -> Option<Prompt> {
    let last = ROWS.len() - 1;
    match key.code {
        KeyCode::Esc | KeyCode::Char('s' | 'q') => None,
        KeyCode::Up | KeyCode::Char('k') => Some(Prompt::Settings(sel.saturating_sub(1))),
        KeyCode::Down | KeyCode::Char('j') => Some(Prompt::Settings((sel + 1).min(last))),
        KeyCode::Home => Some(Prompt::Settings(0)),
        KeyCode::End => Some(Prompt::Settings(last)),
        KeyCode::Char(' ') | KeyCode::Enter | KeyCode::Right => ROWS[sel].change(v, true, sel),
        KeyCode::Left => ROWS[sel].change(v, false, sel),
        KeyCode::Char('+') => Row::Cores.change(v, true, 0),
        KeyCode::Char('-') => Row::Cores.change(v, false, 0),
        KeyCode::Char(c) => match ROWS.iter().position(|r| r.key() == c.to_string()) {
            Some(i) => ROWS[i].change(v, true, i),
            None => Some(Prompt::Settings(sel)),
        },
        _ => Some(Prompt::Settings(sel)),
    }
}

/// The settings overlay, centred: groups with their rows (key, label, value), the selected
/// row marked, a changed value flashing; scrolled to the selected row when they don't all fit.
fn draw_settings(f: &mut Frame, v: &View, sel: usize) {
    let flash = flash_on(v);
    let mut lines: Vec<Line> = Vec::new();
    let mut sel_line = 0;
    // The values line up after the longest label.
    let width = ROWS
        .iter()
        .map(|r| r.label().chars().count())
        .max()
        .unwrap_or(0)
        + 1;
    for (i, row) in ROWS.iter().enumerate() {
        if let Some(h) = row.heading() {
            if !lines.is_empty() {
                lines.push(Line::default());
            }
            lines.push(Line::styled(
                h.to_string(),
                Style::new().add_modifier(Modifier::BOLD),
            ));
        }
        let mark = if i == sel { "▶ " } else { "  " };
        let value_style = Style::new().add_modifier(Modifier::BOLD);
        let value_style = if flash == Some(row.key()) {
            value_style.add_modifier(Modifier::REVERSED)
        } else {
            value_style
        };
        let mut line = Line::from(vec![
            Span::raw(mark),
            Span::styled(format!("{:<4}", row.key()), key_style()),
            Span::raw(format!("{:<width$}", row.label())),
            Span::styled(row.value(v), value_style),
        ]);
        if i == sel {
            line = line.style(Style::new().add_modifier(Modifier::UNDERLINED));
            sel_line = lines.len();
        }
        lines.push(line);
    }
    let area = f.area();
    let w = area.width.saturating_sub(4).min(60);
    let len = lines.len();
    let h = (len as u16 + 2).min(area.height.saturating_sub(2));
    let shown = h.saturating_sub(2) as usize;
    let top = (sel_line + 1).saturating_sub(shown);
    let popup = Rect {
        x: area.x + (area.width - w) / 2,
        y: area.y + (area.height.saturating_sub(h)) / 2,
        width: w,
        height: h,
    };
    f.render_widget(Clear, popup);
    f.render_widget(
        Paragraph::new(lines).scroll((top as u16, 0)).block(
            Block::new()
                .borders(Borders::ALL)
                .border_style(Style::new().fg(Color::Cyan))
                .padding(Padding::horizontal(1))
                .title(" Settings · Esc close "),
        ),
        popup,
    );
    scrollbar(f, popup, top, shown, len);
}

/// The status bar's style: light text on dark grey (owner: set off from the key lines).
fn status_style() -> Style {
    Style::new().fg(Color::White).bg(Color::DarkGray)
}

/// The active settings, briefly (owner): on/off settings only when on, valued ones always,
/// output folders only when not the default; cores are in the header.
fn status_line(v: &View) -> Line<'static> {
    let s = &v.settings;
    let mut items: Vec<String> = vec![s.language.clone()];
    if s.txt {
        items.push("txt".into());
    }
    if s.md {
        items.push(format!("md ({})", md_name(s.md_name)));
    }
    if s.mermaid {
        items.push("charts".into());
    }
    if s.deskew {
        items.push("deskew".into());
    }
    items.push(s.preset.name().into());
    if s.reorder_pdf {
        items.push("reorder PDF".into());
    }
    if s.turn_sheets {
        items.push("turn sheets".into());
    }
    if s.smiles {
        items.push("smiles".into());
    }
    if s.latex {
        items.push("latex".into());
    }
    if s.npl_figure_charts {
        items.push("figure charts".into());
    }
    if s.critic_markup {
        items.push("critic markup".into());
    }
    if !s.follow_links {
        items.push("links not followed".into());
    }
    if s.log != crate::job::LogLevel::Off {
        items.push(format!("log {}", s.log.name()));
    }
    for (what, dir, default) in [
        ("PDF", &s.pdf_dir, ""),
        ("originals", &s.orig_dir, crate::job::ORIGINALS),
        ("txt", &s.txt_dir, ""),
        ("md", &s.md_dir, ""),
        ("logs", &s.log_dir, crate::job::LOGS),
    ] {
        if dir.trim() != default {
            let shown = if dir.trim().is_empty() {
                "(input folder)"
            } else {
                dir.as_str()
            };
            items.push(format!("{what} → {shown}"));
        }
    }
    Line::from(format!(" {}", items.join(" · ")))
}

/// How long a changed setting's value flashes, and each on or off phase: on, off, on, off.
const FLASH: Duration = Duration::from_millis(600);
const FLASH_PHASE: u128 = 150;

/// True while a changed setting's value flashes.
fn flashing(v: &View) -> bool {
    v.flash.is_some_and(|(_, at)| at.elapsed() < FLASH)
}

/// The setting key whose value is shown highlighted now (the on phases of a flash).
fn flash_on(v: &View) -> Option<&'static str> {
    let (key, at) = v.flash?;
    let t = at.elapsed();
    (t < FLASH && (t.as_millis() / FLASH_PHASE).is_multiple_of(2)).then_some(key)
}

/// The settings-row key of the setting that differs between `before` and `after`, if one does.
fn changed_setting(before: &Settings, after: &Settings) -> Option<&'static str> {
    [
        (before.language != after.language, "l"),
        (before.txt != after.txt, "t"),
        (before.md != after.md, "m"),
        (before.md_name != after.md_name, "n"),
        (before.mermaid != after.mermaid, "c"),
        (before.deskew != after.deskew, "d"),
        (before.preset != after.preset, "p"),
        (before.reorder_pdf != after.reorder_pdf, "r"),
        (before.turn_sheets != after.turn_sheets, "u"),
        (before.cores != after.cores, "+/-"),
        (before.log != after.log, "g"),
        (before.pdf_dir != after.pdf_dir, "P"),
        (before.orig_dir != after.orig_dir, "O"),
        (before.txt_dir != after.txt_dir, "T"),
        (before.md_dir != after.md_dir, "M"),
        (before.log_dir != after.log_dir, "G"),
        (before.smiles != after.smiles, "S"),
        (before.latex != after.latex, "X"),
        (before.npl_figure_charts != after.npl_figure_charts, "f"),
        (before.critic_markup != after.critic_markup, "K"),
        (before.follow_links != after.follow_links, "L"),
        (before.auto_stitch != after.auto_stitch, "A"),
        (before.set_aside_stitched != after.set_aside_stitched, "E"),
        (before.check_updates != after.check_updates, "U"),
    ]
    .into_iter()
    .find_map(|(changed, key)| changed.then_some(key))
}

/// The help overlay's text (ADR-0036): overview, keys, commands, notes (`crate::help`).
fn help_text() -> Vec<Line<'static>> {
    let heading = |t: &str| Line::styled(t.to_string(), Style::new().add_modifier(Modifier::BOLD));
    let plain = |t: &'static str| t.lines().map(Line::from).collect::<Vec<_>>();
    let mut out = plain(help::OVERVIEW);
    out.push(Line::default());
    out.push(heading("Keys"));
    for (key, what) in help::KEYS {
        match key {
            None => out.push(Line::styled(
                format!(" {what}"),
                Style::new().add_modifier(Modifier::ITALIC),
            )),
            Some(k) => out.push(Line::from(vec![
                Span::raw("   "),
                Span::styled(format!("{k:<24}"), key_style()),
                Span::raw(what.to_string()),
            ])),
        }
    }
    out.push(Line::default());
    out.extend(plain(help::COMMANDS));
    out.push(Line::default());
    out.extend(plain(help::NOTES));
    out
}

/// Text rows inside the help overlay on a terminal of `rows` rows.
fn help_rows(rows: u16) -> usize {
    (rows.saturating_sub(4)).saturating_sub(2).max(1) as usize
}

/// The help overlay, centred, scrolled to line `top`.
fn draw_help(f: &mut Frame, top: usize) {
    let area = f.area();
    let w = area.width.saturating_sub(4).min(88);
    let h = area.height.saturating_sub(4);
    let popup = Rect {
        x: area.x + (area.width - w) / 2,
        y: area.y + (area.height - h) / 2,
        width: w,
        height: h,
    };
    let text = help_text();
    let shown = h.saturating_sub(2) as usize;
    let top = top.min(text.len().saturating_sub(shown));
    let len = text.len();
    f.render_widget(Clear, popup);
    f.render_widget(
        Paragraph::new(text).scroll((top as u16, 0)).block(
            Block::new()
                .borders(Borders::ALL)
                .border_style(Style::new().fg(Color::Cyan))
                .padding(Padding::horizontal(1))
                .title(format!(" okra {LONG_VERSION} · help · Esc close ")),
        ),
        popup,
    );
    scrollbar(f, popup, top, shown, len);
}

/// The question asked before a destructive action.
fn confirm_text(a: Action) -> &'static str {
    match a {
        Action::ClearQueue => "clear the queue? Queued files are dismissed",
        Action::ClearLog => "clear the log?",
        Action::ClearDirs => "remove all monitored directories?",
        Action::ForgetFiles => {
            "forget all done, failed and dismissed files? They are checked again; converted files stay skipped"
        }
    }
}

/// The Shift key as each platform's users know it.
const SHIFT: &str = if cfg!(windows) { "Shift+" } else { "⇧" };

/// Lines one wheel notch scrolls.
const WHEEL_LINES: usize = 3;
/// Columns one wheel notch pans, and one ←/→ press.
const PAN_WHEEL: isize = 4;
const PAN_KEY: isize = 8;

enum Wheel {
    /// Scroll as this key does (↑ or ↓).
    Lines(KeyCode),
    /// Pan by this many columns (negative: back to the left).
    Pan(isize),
}

/// What a mouse event does: the wheel scrolls, Shift+wheel or a sideways wheel (trackpad)
/// pans. Terminals send Shift+wheel either way, so both are taken.
fn wheel(kind: MouseEventKind, shift: bool) -> Option<Wheel> {
    match kind {
        MouseEventKind::ScrollUp if shift => Some(Wheel::Pan(-PAN_WHEEL)),
        MouseEventKind::ScrollDown if shift => Some(Wheel::Pan(PAN_WHEEL)),
        MouseEventKind::ScrollUp => Some(Wheel::Lines(KeyCode::Up)),
        MouseEventKind::ScrollDown => Some(Wheel::Lines(KeyCode::Down)),
        MouseEventKind::ScrollLeft => Some(Wheel::Pan(-PAN_WHEEL)),
        MouseEventKind::ScrollRight => Some(Wheel::Pan(PAN_WHEEL)),
        _ => None,
    }
}

/// Tab: the next pane gets the focus, and the pane leaving it shows its left edge again.
fn next_pane(v: &mut View) {
    v.focus = match v.focus {
        Focus::Dirs => Focus::Queue,
        Focus::Queue => Focus::Log,
        Focus::Log => Focus::Dirs,
    };
    v.pan = 0;
}

/// Pans the focused pane by `by` columns, no further than its widest line needs.
fn pan(v: &mut View, by: isize) {
    let dirs = dirs_width(v.settings.split, v.cols);
    let (texts, width): (Vec<String>, u16) = match v.focus {
        Focus::Dirs => (
            (0..v.settings.dirs.len())
                .map(|i| dir_item(v, i))
                .chain(v.linked.iter().map(linked_item))
                .collect(),
            // Less the column of the in-work arrow.
            dirs.saturating_sub(DIR_MARK),
        ),
        Focus::Queue => (
            v.status.files.iter().map(queue_label).collect(),
            v.cols.saturating_sub(dirs),
        ),
        Focus::Log => (
            v.log
                .iter()
                .map(|e| {
                    let (a, b) = log_text(e);
                    a + &b
                })
                .collect(),
            v.cols,
        ),
    };
    let widest = texts.iter().map(|t| t.chars().count()).max().unwrap_or(0);
    let max = widest.saturating_sub(width.saturating_sub(2) as usize);
    v.pan = v.pan.saturating_add_signed(by).min(max);
}

/// `text` without its first `by` characters (a panned pane).
fn panned(text: &str, by: usize) -> String {
    text.chars().skip(by).collect()
}

/// A Directories line: number, entry, and how many directories a pattern matches.
fn dir_item(v: &View, i: usize) -> String {
    let d = &v.settings.dirs[i];
    let n = v.dir_counts.get(i).copied().unwrap_or(0);
    let matches = if dirspec::has_wildcard(&d.to_string_lossy()) {
        format!("  → {n} dir{}", if n == 1 { "" } else { "s" })
    } else {
        String::new()
    };
    format!("{} {}{matches}", i + 1, d.display())
}

/// A folder reached through a link (PLAN 45): `+`, the entry it stands for, and the link
/// (its folder and name).
fn linked_item(l: &dirspec::Linked) -> String {
    let name = |p: &Path| {
        p.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    };
    let via = match l.via.parent() {
        Some(d) => format!("{}/{}", name(d), name(&l.via)),
        None => name(&l.via),
    };
    format!("+ {}  ← {via}", l.spec.display())
}

/// A queue row's label.
fn queue_label(file: &crate::sched::FileStatus) -> String {
    let held = if file.held { " (held)" } else { "" };
    match file.pages {
        Some(p) if p > 0 => format!("{} {}/{p}{held}", name(&file.path), file.done),
        _ if file.held => format!("{}{held}", name(&file.path)),
        _ => format!("{} (waiting)", name(&file.path)),
    }
}

/// Keeps the queue selection on its file as the list changes (files before it finish);
/// a file gone leaves the selection on the row where it was.
fn follow_selection(v: &mut View) {
    let files = &v.status.files;
    if let Some(i) = v
        .queue_sel_id
        .and_then(|id| files.iter().position(|f| f.id == id))
    {
        v.queue_sel = i;
    } else {
        v.queue_sel = v.queue_sel.min(files.len().saturating_sub(1));
        v.queue_sel_id = files.get(v.queue_sel).map(|f| f.id);
    }
}

/// Stitches a folder by its recipes once its documents are converted (`auto_stitch`), into
/// the log: each collection written, warnings in red.
fn stitch_folder(sched: &Scheduler, dir: &Path, set_aside: bool) {
    let prefs = config::config_file(crate::recipes::FILE);
    match crate::recipes::stitch_folder(dir, prefs.as_deref(), None, set_aside) {
        Err(e) => sched.warn(&format!("stitching {}: {e}", dir.display())),
        Ok(r) => {
            for (p, n) in &r.written {
                sched.note(
                    Some(&p.display().to_string()),
                    "stitched",
                    &format!("{n} document(s)"),
                );
            }
            for w in &r.warnings {
                sched.warn(&format!("stitching {}: {w}", dir.display()));
            }
            if r.moved > 0 {
                sched.note(
                    Some(&dir.join(crate::recipes::SET_ASIDE).display().to_string()),
                    "stitched",
                    &format!("{} text(s) set aside here", r.moved),
                );
            }
        }
    }
}

/// A log line: the event (padded, shown coloured) and the rest.
fn log_text(e: &LogEntry) -> (String, String) {
    let file = e
        .path
        .as_deref()
        .map(|p| name(Path::new(p)))
        .unwrap_or_default();
    // A file skipped again keeps one entry (PLAN 22): how often, and when last.
    let repeats = if e.repeats > 1 {
        let last = chrono::DateTime::from_timestamp(e.at, 0)
            .map(|t| {
                t.with_timezone(&chrono::Local)
                    .format("%d %b %H:%M")
                    .to_string()
            })
            .unwrap_or_default();
        format!("  (×{}, last {last})", e.repeats)
    } else {
        String::new()
    };
    (
        format!("{:<9}", e.event),
        format!("{file}  {}{repeats}", e.detail),
    )
}

/// Where a log line's warning begins in its text after the event (PLAN 21), shown in a
/// colour that stands out against the yellow events: a failure's or a warning's whole text
/// (`--smiles` without its add-on), or a finished
/// file's `check the text: …` (numbers missing, twice or out of order); the text's end if
/// there is none.
fn warning_at(e: &LogEntry, rest: &str) -> usize {
    if e.event == "failed" || e.event == "warning" {
        return 0;
    }
    rest.find("check the text:").unwrap_or(rest.len())
}

fn draw_queue(f: &mut Frame, v: &View, area: Rect, border: Style) {
    let len = v.status.files.len();
    let shown = area.height.saturating_sub(2) as usize;
    let top = v.queue_top.min(len.saturating_sub(shown));
    let block = Block::new()
        .borders(Borders::ALL)
        .title(title("Queue", top, shown, len))
        .border_style(border);
    let inner = block.inner(area);
    f.render_widget(block, area);
    scrollbar(f, area, top, shown, len);
    for (i, file) in v
        .status
        .files
        .iter()
        .skip(top)
        .take(inner.height as usize)
        .enumerate()
    {
        let row = Rect {
            y: inner.y + i as u16,
            height: 1,
            ..inner
        };
        let ratio = match file.pages {
            Some(p) if p > 0 => file.done as f64 / p as f64,
            _ => 0.0,
        };
        let by = if v.focus == Focus::Queue { v.pan } else { 0 };
        let label = panned(&queue_label(file), by);
        let mut line = progress_line(&label, ratio, row.width as usize);
        if file.held {
            line = line.patch_style(Style::new().fg(Color::Yellow));
        }
        if v.focus == Focus::Queue && top + i == v.queue_sel {
            line = line.patch_style(Style::new().add_modifier(Modifier::REVERSED));
        }
        f.render_widget(Paragraph::new(line), row);
    }
}

/// A queue row: `label` left-aligned over a progress bar, the done part a green background
/// behind the text (ratatui's `Gauge` centres its label).
fn progress_line(label: &str, ratio: f64, width: usize) -> Line<'static> {
    let mut text: String = label.chars().take(width).collect();
    let pad = width.saturating_sub(text.chars().count());
    text.extend(std::iter::repeat_n(' ', pad));
    let done = ((ratio.clamp(0.0, 1.0) * width as f64).round() as usize).min(width);
    let split = text.char_indices().nth(done).map_or(text.len(), |(i, _)| i);
    Line::from(vec![
        Span::styled(
            text[..split].to_string(),
            Style::new().bg(Color::Green).fg(Color::Black),
        ),
        Span::raw(text[split..].to_string()),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sched::FileStatus;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    #[test]
    fn the_chooser_opens_where_the_last_choice_was_made() {
        let base = std::env::temp_dir().join(format!("okra-browse-{}", std::process::id()));
        let (a, b) = (base.join("one/inbox"), base.join("two/inbox"));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        let mut v = view();
        v.settings.dirs = vec![a.clone(), b.clone()];
        assert_eq!(browse_start(&v), Some(base.join("two")));
        // The last one gone: the one before it.
        v.settings.dirs = vec![a.clone(), base.join("gone/inbox")];
        assert_eq!(browse_start(&v), Some(base.join("one")));
        v.settings.dirs.clear();
        assert_eq!(browse_start(&v), dirspec::home());
        // Saved where the last one was added: kept after it is removed again (owner).
        add_picked(vec![b.clone()], None, &mut v);
        v.settings.dirs.clear();
        assert_eq!(browse_start(&v), Some(base.join("two")));
    }

    fn view() -> View {
        View {
            dozing: false,
            flash: None,
            settings: Settings {
                dirs: vec!["/data/inbox".into(), "/data/later".into()],
                ..Settings::default()
            },
            status: Status {
                files: vec![FileStatus {
                    id: 1,
                    path: "/data/inbox/US123.pdf".into(),
                    rank: 0,
                    pages: Some(10),
                    done: 4,
                    working: true,
                    held: false,
                }],
                eta: Duration::from_secs(75),
                cap: 4,
            },
            log: vec![LogEntry {
                at: 0,
                path: Some("/data/inbox/EP1.pdf".into()),
                event: "done".into(),
                detail: "21 pages".into(),
                repeats: 1,
            }],
            paused: false,
            focus: Focus::Dirs,
            selected: 0,
            pages_done: 6,
            update: None,
            prompt: None,
            message: String::new(),
            recheck: false,
            rows: 30,
            cols: 120,
            queue_top: 0,
            queue_sel: 0,
            queue_sel_id: None,
            log_top: 0,
            pan: 0,
            completions: Vec::new(),
            dir_counts: vec![1, 1],
            linked: Vec::new(),
            smiles_addon: false,
            latex_addon: false,
            addon: Default::default(),
        }
    }

    fn screen_text(v: &View) -> String {
        let mut t = Terminal::new(TestBackend::new(v.cols, v.rows)).unwrap();
        t.draw(|f| draw(f, v)).unwrap();
        t.backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect()
    }

    #[test]
    fn wheel_scrolls_and_shift_wheel_pans() {
        let lines = |w: Option<Wheel>| match w {
            Some(Wheel::Lines(k)) => Some(k),
            _ => None,
        };
        let by = |w: Option<Wheel>| match w {
            Some(Wheel::Pan(n)) => Some(n),
            _ => None,
        };
        assert_eq!(
            lines(wheel(MouseEventKind::ScrollDown, false)),
            Some(KeyCode::Down)
        );
        assert_eq!(
            lines(wheel(MouseEventKind::ScrollUp, false)),
            Some(KeyCode::Up)
        );
        // Shift+wheel arrives as a wheel event with Shift, or as a sideways one.
        assert_eq!(by(wheel(MouseEventKind::ScrollDown, true)), Some(PAN_WHEEL));
        assert_eq!(by(wheel(MouseEventKind::ScrollUp, true)), Some(-PAN_WHEEL));
        assert_eq!(
            by(wheel(MouseEventKind::ScrollRight, false)),
            Some(PAN_WHEEL)
        );
        assert_eq!(
            by(wheel(MouseEventKind::ScrollLeft, false)),
            Some(-PAN_WHEEL)
        );
        assert!(wheel(MouseEventKind::Moved, false).is_none());
    }

    #[test]
    fn panning_shifts_the_focused_pane_only_and_tab_resets_it() {
        let mut v = view();
        let long = format!("/data/{}/end", "x".repeat(120));
        v.settings.dirs.push(long.clone().into());
        v.dir_counts.push(1);
        // Never past the widest line, never below 0.
        for _ in 0..100 {
            pan(&mut v, PAN_KEY);
        }
        let width = dirs_width(v.settings.split, v.cols) as usize - 2 - DIR_MARK as usize;
        assert_eq!(v.pan, dir_item(&v, 2).chars().count() - width);
        assert!(screen_text(&v).contains("xxx/end"));
        assert!(
            !screen_text(&v).contains("/data/inbox"),
            "the Directories pane is panned"
        );
        assert!(
            screen_text(&v).contains("US123.pdf 4/10"),
            "the queue is not"
        );
        for _ in 0..100 {
            pan(&mut v, -PAN_KEY);
        }
        assert_eq!(v.pan, 0);
        pan(&mut v, PAN_KEY);
        assert!(v.pan > 0);
        next_pane(&mut v);
        assert_eq!((v.focus, v.pan), (Focus::Queue, 0));
        // A pane whose lines all fit doesn't pan.
        pan(&mut v, PAN_KEY);
        assert_eq!(v.pan, 0);
    }

    #[test]
    fn screen_shows_version_dirs_queue_and_log() {
        let mut t = Terminal::new(TestBackend::new(120, 30)).unwrap();
        t.draw(|f| draw(f, &view())).unwrap();
        let screen: String = t
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        for s in [
            LONG_VERSION,
            "1 /data/inbox",
            "2 /data/later",
            "US123.pdf 4/10",
            "EP1.pdf",
            "ETA 0:01:15",
        ] {
            assert!(screen.contains(s), "missing {s:?}");
        }
        // 6 done, 6 remaining.
        assert!((global(&view()) - 0.5).abs() < 1e-9);
    }

    #[test]
    fn resize_mode_moves_dividers_within_limits() {
        let mut s = Settings::default();
        // One column per key, whatever the width (40% of 120 = 48 columns).
        for cols in [80, 120, 237, 400] {
            let mut t = Settings::default();
            let before = dirs_width(t.split, cols);
            resize(KeyCode::Right, &mut t, 30, cols);
            assert_eq!(dirs_width(t.split, cols), before + 1, "{cols}");
            resize(KeyCode::Left, &mut t, 30, cols);
            resize(KeyCode::Left, &mut t, 30, cols);
            assert_eq!(dirs_width(t.split, cols), before - 1, "{cols}");
        }
        assert!(!resize(KeyCode::Up, &mut s, 30, 120));
        assert_eq!(s.log_height, 9);
        for _ in 0..200 {
            resize(KeyCode::Right, &mut s, 30, 120);
            resize(KeyCode::Up, &mut s, 30, 120);
        }
        assert_eq!((s.split, s.log_height), (SPLIT_MAX, 30 - FIXED_ROWS));
        for _ in 0..200 {
            resize(KeyCode::Left, &mut s, 30, 120);
            resize(KeyCode::Down, &mut s, 30, 120);
        }
        assert_eq!((s.split, s.log_height), (SPLIT_MIN, LOG_MIN));
        assert!(resize(KeyCode::Esc, &mut s, 30, 120));
        // The saved settings get the new positions.
        let saved = carry(&Settings::default(), &s, Settings::default());
        assert_eq!((saved.split, saved.log_height), (SPLIT_MIN, LOG_MIN));
    }

    #[test]
    fn layout_follows_the_dividers() {
        let mut v = view();
        v.settings.split = 25.0;
        v.settings.log_height = 12;
        v.prompt = Some(Prompt::Resize);
        let mut t = Terminal::new(TestBackend::new(100, 30)).unwrap();
        t.draw(|f| draw(f, &v)).unwrap();
        let buf = t.backend().buffer();
        // The queue pane starts at 25% of the width; the log pane is 12 rows above the
        // status bar (1 row) and the help lines (2).
        assert_eq!(buf[(25, 1)].symbol(), "┌");
        assert_eq!(buf[(0, 30 - 3 - 12)].symbol(), "┌");
        let row: String = (0..100).map(|x| buf[(x, 28)].symbol()).collect();
        assert!(row.contains("resize:"), "{row}");
    }

    #[test]
    fn a_changed_setting_flashes_twice() {
        let before = Settings::default();
        let mut after = before.clone();
        after.reorder_pdf = true;
        assert_eq!(changed_setting(&before, &after), Some("r"));
        assert_eq!(changed_setting(&before, &before), None);
        let mut v = view();
        let now = Instant::now();
        let at = |ms: u64| Some(("r", now - Duration::from_millis(ms)));
        let phases: Vec<bool> = [10, 160, 310, 460, 700]
            .iter()
            .map(|&ms| {
                v.flash = at(ms);
                flash_on(&v).is_some()
            })
            .collect();
        assert_eq!(phases, [true, false, true, false, false]);
        v.flash = at(10);
        assert!(flashing(&v));
        // In the overlay, the changed value is shown reversed.
        v.prompt = Some(Prompt::Settings(0));
        let mut t = Terminal::new(TestBackend::new(100, 40)).unwrap();
        t.draw(|f| draw(f, &v)).unwrap();
        let buf = t.backend().buffer();
        let reversed: String = (0..40)
            // The overlay: 60 columns centred (the selected directory row is reversed too).
            .flat_map(|y| (20..80).map(move |x| (x, y)))
            .filter(|&(x, y)| buf[(x, y)].modifier.contains(Modifier::REVERSED))
            .map(|(x, y)| buf[(x, y)].symbol().to_string())
            .collect();
        assert_eq!(reversed.trim(), "off");
    }

    #[test]
    fn the_per_file_log_settings_are_saved() {
        let before = Settings::default();
        let mut after = before.clone();
        after.log = crate::job::LogLevel::Detail;
        after.log_dir = "~/Logs".into();
        let saved = carry(&before, &after, Settings::default());
        assert_eq!(saved.log, crate::job::LogLevel::Detail);
        assert_eq!(saved.log_dir, "~/Logs");
    }

    #[test]
    fn status_bar_and_settings_overlay() {
        let mut v = view();
        v.settings.md = true;
        v.settings.cores = 1; // every machine has one (cores are capped)
        // The status bar: active settings only, no cores (they are in the header).
        let rows = screen(&v, 120, 30);
        let all = rows.join("\n");
        assert!(
            all.contains(" auto · txt · md (X.md) · deskew · fast "),
            "{all}"
        );
        assert!(
            !all.contains("reorder PDF") && !all.contains("cores 1 ·"),
            "{all}"
        );
        // The overlay: groups in the owner's order, keys and values.
        v.prompt = Some(Prompt::Settings(0));
        let rows = screen(&v, 120, 40);
        let all = rows.join("\n");
        let at = |t: &str| all.find(t).unwrap_or_else(|| panic!("{t}: {all}"));
        assert!(at("Processing") < at("+/- cores") && at("+/- cores") < at("p   preset"));
        assert!(at("l   language") < at("Text outputs") && at("Text outputs") < at("Per-file log"));
        assert!(at("g   log") < at("Where the files go") && at("G   logs to") > at("M   md to"));
        // Keys: Down selects, a letter jumps and changes, Esc closes.
        let key = |c: KeyCode| KeyEvent::new(c, KeyModifiers::NONE);
        assert_eq!(
            settings_key(key(KeyCode::Down), 0, &mut v),
            Some(Prompt::Settings(1))
        );
        assert_eq!(
            settings_key(key(KeyCode::Char('r')), 0, &mut v),
            Some(Prompt::Settings(3))
        );
        assert!(v.settings.reorder_pdf);
        assert_eq!(
            settings_key(key(KeyCode::Char('u')), 0, &mut v),
            Some(Prompt::Settings(4))
        );
        assert!(v.settings.turn_sheets);
        assert_eq!(
            settings_key(key(KeyCode::Char('g')), 0, &mut v),
            Some(Prompt::Settings(10))
        );
        assert_eq!(v.settings.log, crate::job::LogLevel::Summary);
        assert!(matches!(
            settings_key(key(KeyCode::Char('G')), 0, &mut v),
            Some(Prompt::Dest {
                which: Dest::Log,
                back: Some(15),
                ..
            })
        ));
        assert_eq!(settings_key(key(KeyCode::Esc), 3, &mut v), None);
        // Advanced: SMILES, LaTeX, figure charts, CriticMarkup (ADR-0171), saved like the
        // others.
        let before = v.settings.clone();
        for (c, row) in [('S', 16), ('X', 17), ('f', 18), ('K', 19)] {
            assert_eq!(
                settings_key(key(KeyCode::Char(c)), 0, &mut v),
                Some(Prompt::Settings(row))
            );
        }
        let s = &v.settings;
        assert!(s.smiles && s.latex && s.npl_figure_charts && s.critic_markup);
        let saved = carry(&before, s, before.clone());
        assert!(saved.smiles && saved.latex && saved.npl_figure_charts && saved.critic_markup);
        v.prompt = Some(Prompt::Settings(16));
        let all = screen(&v, 110, 34).join("\n");
        assert!(all.contains("Advanced (rarely needed)"), "{all}");
        assert!(all.contains("on (add-on not installed)"), "{all}");
        assert!(all.contains("critic markup"), "{all}");
        v.prompt = None;
        // Keys highlighted in the help line.
        let line = keyed_line("? help · a add · …");
        let styled: Vec<(&str, bool)> = line
            .spans
            .iter()
            .map(|s| (s.content.as_ref(), s.style == key_style()))
            .collect();
        assert_eq!(
            styled,
            [
                ("?", true),
                (" help", false),
                (" · ", false),
                ("a", true),
                (" add", false),
                (" · ", false),
                ("…", false)
            ]
        );
    }

    #[test]
    fn help_overlay_shows_the_guide_and_scrolls() {
        let mut v = view();
        v.prompt = Some(Prompt::Help(0));
        let all = screen(&v, 100, 30).join("\n");
        assert!(all.contains("help · Esc close"), "{all}");
        assert!(all.contains("okra OCRs PDF files"), "{all}");
        v.prompt = Some(Prompt::Help(10_000));
        let all = screen(&v, 100, 30).join("\n");
        // Clamped to the last page: the end of the notes is visible.
        assert!(all.contains("okra.log"), "{all}");
        // Every key of the guide is in the overlay text.
        let text: String = help_text().iter().map(|l| l.to_string() + "\n").collect();
        for (key, _) in help::KEYS.iter().filter_map(|(k, w)| k.map(|k| (k, w))) {
            assert!(text.contains(key), "{key}");
        }
    }

    #[test]
    fn log_warnings_stand_out_and_repeated_skips_show_their_count() {
        let mut v = view();
        v.log = vec![
            LogEntry {
                at: 1_700_000_000,
                path: Some("/data/inbox/EP2.pdf".into()),
                event: "skip".into(),
                detail: "same document saved again".into(),
                repeats: 3,
            },
            LogEntry {
                at: 0,
                path: Some("/data/inbox/EP1.pdf".into()),
                event: "done".into(),
                detail: "21 pages; check the text: claims: 2–3 missing".into(),
                repeats: 1,
            },
            LogEntry {
                at: 0,
                path: Some("/data/inbox/EP3.pdf".into()),
                event: "failed".into(),
                detail: "attempt 1: no pages".into(),
                repeats: 1,
            },
        ];
        let mut t = Terminal::new(TestBackend::new(120, 30)).unwrap();
        t.draw(|f| draw(f, &v)).unwrap();
        let buf = t.backend().buffer().clone();
        let row = |text: &str| {
            (0..30)
                .find(|&y| {
                    let line: String = (0..120).map(|x| buf[(x, y)].symbol()).collect();
                    line.contains(text)
                })
                .unwrap()
        };
        let col = |y: u16, text: &str| {
            let line: Vec<&str> = (0..120).map(|x| buf[(x, y)].symbol()).collect();
            let line = line.concat();
            line[..line.find(text).unwrap()].chars().count() as u16
        };
        let skip = row("EP2.pdf");
        let line: String = (0..120).map(|x| buf[(x, skip)].symbol()).collect();
        assert!(line.contains("(×3, last "), "{line}");
        let done = row("EP1.pdf");
        assert_eq!(buf[(col(done, "check the text"), done)].fg, Color::Red);
        assert_eq!(buf[(col(done, "21 pages"), done)].fg, Color::Reset);
        assert_eq!(buf[(col(done, "done"), done)].fg, Color::Yellow);
        let failed = row("EP3.pdf");
        assert_eq!(buf[(col(failed, "failed"), failed)].fg, Color::Red);
        assert_eq!(buf[(col(failed, "attempt"), failed)].fg, Color::Red);
    }

    fn entry(i: usize) -> LogEntry {
        LogEntry {
            at: i as i64,
            path: None,
            event: "done".into(),
            detail: format!("entry {i}"),
            repeats: 1,
        }
    }

    fn screen(v: &View, w: u16, h: u16) -> Vec<String> {
        let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
        t.draw(|f| draw(f, v)).unwrap();
        let buf = t.backend().buffer();
        (0..h)
            .map(|y| (0..w).map(|x| buf[(x, y)].symbol()).collect())
            .collect()
    }

    #[test]
    fn every_setting_can_be_seen_in_a_small_window() {
        let mut v = view();
        for (w, h) in [MIN_WINDOW, (80, 24)] {
            for (i, row) in ROWS.iter().enumerate() {
                v.prompt = Some(Prompt::Settings(i));
                let all = screen(&v, w, h).join("\n");
                let selected = format!("▶ {:<4}{}", row.key(), row.label());
                assert!(all.contains(&selected), "{w} × {h}, {row:?}:\n{all}");
            }
        }
    }

    #[test]
    fn help_fits_two_lines_or_ends_with_an_ellipsis() {
        let help = "a add · x remove · K/J move · p pause · q quit";
        assert_eq!(fit(help, 80, 2), vec![help]);
        assert_eq!(
            fit(help, 30, 2),
            vec!["a add · x remove · K/J move", "p pause · q quit"]
        );
        assert_eq!(fit(help, 16, 2), vec!["a add · x remove", "K/J move · …"]);
        // Each line within the width; long prompts break between words.
        let prompt = "forget all done, failed and dismissed files? They are checked again · y/n";
        assert_eq!(
            fit(prompt, 40, 2),
            vec![
                "forget all done, failed and dismissed",
                "files? They are checked again · y/n"
            ]
        );
        let lines = fit(prompt, 30, 2);
        assert_eq!(lines.len(), 2);
        assert!(lines.iter().all(|l| l.chars().count() <= 30), "{lines:?}");
        assert!(lines[1].ends_with('…'), "{lines:?}");
        for (text, w) in [(help, 7), (prompt, 3)] {
            assert!(fit(text, w, 2).iter().all(|l| l.chars().count() <= w));
        }
    }

    #[test]
    fn relative_directories_made_absolute() {
        let cwd = std::env::current_dir().unwrap();
        let sep = std::path::MAIN_SEPARATOR;
        assert_eq!(absolute("."), cwd.display().to_string());
        assert_eq!(absolute("./src"), cwd.join("src").display().to_string());
        assert_eq!(
            absolute("src/../docs"),
            cwd.join("docs").display().to_string()
        );
        let parent = cwd.parent().unwrap();
        assert_eq!(absolute("../x"), parent.join("x").display().to_string());
        assert_eq!(
            absolute("in/**/"),
            format!("{}{sep}", cwd.join("in").join("**").display())
        );
        // Absolute and `~` entries as typed.
        assert_eq!(absolute("~/in"), "~/in");
        let abs = cwd.join("x").display().to_string();
        assert_eq!(absolute(&abs), abs);
        assert_eq!(add_dir("src", &[]), Ok(cwd.join("src")));
        assert!(add_dir(&cwd.display().to_string(), &[PathBuf::from(".")]).is_err());
    }

    #[test]
    fn added_directories_are_checked_but_kept_as_typed() {
        let dir = std::env::temp_dir();
        let typed = format!("{}/", dir.display());
        assert_eq!(add_dir(&typed, &[]), Ok(dir.clone()));
        assert!(add_dir(&dir.display().to_string(), std::slice::from_ref(&dir)).is_err()); // already there
        assert!(add_dir("/no/such/okra/dir", &[]).is_err());
        // An entry written `.` (`--dir .`, an old settings file) is the current directory.
        assert!(add_dir(".", &[PathBuf::from(".")]).is_err());
        // Patterns are kept even if nothing matches yet; ~ is kept unexpanded.
        assert_eq!(add_dir("~/inbox*", &[]), Ok(PathBuf::from("~/inbox*")));
        assert_eq!(add_dir("~", &[]), Ok(PathBuf::from("~")));
        // A trailing separator: dropped from a directory, kept in a pattern.
        assert_eq!(add_dir(&format!("{typed}/"), &[]), Ok(dir.clone()));
        let star = PathBuf::from("~/in/**");
        assert_eq!(add_dir("~/in/**/", &[]), Ok(PathBuf::from("~/in/**/")));
        assert_eq!(
            add_dir("~/in/**/", std::slice::from_ref(&star)),
            Ok(PathBuf::from("~/in/**/"))
        );
        assert_eq!(
            add_dir("~/in/**/", &[PathBuf::from("~/in/**/")]),
            Err("not a new directory: ~/in/**/".into())
        );
    }

    #[test]
    fn window_size_requests() {
        let s = Settings::default();
        // Nothing saved: grow to the readable minimum, never shrink.
        assert_eq!(wanted_window(&s, (80, 24)), Some((110, 34)));
        assert_eq!(wanted_window(&s, (200, 24)), Some((200, 34)));
        assert_eq!(wanted_window(&s, (200, 60)), None);
        // Saved at the last quit: exactly that.
        let s = Settings {
            window_cols: 150,
            window_rows: 45,
            ..Settings::default()
        };
        assert_eq!(wanted_window(&s, (80, 24)), Some((150, 45)));
        assert_eq!(wanted_window(&s, (150, 45)), None);
    }

    #[test]
    fn directory_field_edits_and_replaces_in_place() {
        let key = |c: KeyCode, m: KeyModifiers| KeyEvent::new(c, m);
        let mut v = view();
        let dir = std::env::temp_dir();
        // Edit entry 0: select all, type the temp dir, Enter: replaced in place.
        let mut edit = LineEdit::new("/data/inbox");
        assert!(dir_key(
            key(KeyCode::Char('a'), KeyModifiers::CONTROL),
            &mut edit,
            Some(0),
            true,
            &mut v
        ));
        edit.insert(&dir.display().to_string());
        assert!(!dir_key(
            key(KeyCode::Enter, KeyModifiers::NONE),
            &mut edit,
            Some(0),
            true,
            &mut v
        ));
        assert_eq!(v.settings.dirs[0], dir);
        assert_eq!(v.settings.dirs.len(), 2);
        // A pasted, shell-escaped path is made plain.
        let mut edit = LineEdit::default();
        edit.insert(&unescape_path("'/no such/okra dir'"));
        assert_eq!(edit.text(), "/no such/okra dir");
    }

    #[test]
    fn directory_field_shows_cursor_and_scrolls() {
        let mut edit = LineEdit::new("/a/very/long/path/that/does/not/fit");
        edit.go(Move::Home, false);
        let line = field_line("add directory: ", &edit, 30);
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        assert!(text.starts_with("add directory: /a/very"), "{text}");
        assert!(text.ends_with('…'), "{text}");
        edit.go(Move::End, false);
        let text: String = field_line("add directory: ", &edit, 30)
            .spans
            .iter()
            .map(|s| s.content.as_ref())
            .collect();
        assert!(text.contains("…") && text.contains("fit"), "{text}");
    }

    #[test]
    fn queue_rows_are_left_aligned_over_the_bar() {
        let line = progress_line("US123.pdf 4/10", 0.4, 20);
        let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        assert_eq!(text, "US123.pdf 4/10      ");
        assert_eq!(line.spans[0].content, "US123.pd"); // 40% of 20 cells
        assert_eq!(line.spans[0].style.bg, Some(Color::Green));
        let text: String = progress_line("a-very-long-file-name.pdf 1/2", 1.0, 10)
            .spans
            .iter()
            .map(|s| s.content.as_ref())
            .collect();
        assert_eq!(text, "a-very-lon");
    }

    #[test]
    fn scroll_keys() {
        use KeyCode::*;
        assert_eq!(scroll(Down, 0, 10, 50), Some(1));
        assert_eq!(scroll(Char('k'), 0, 10, 50), Some(0));
        assert_eq!(scroll(PageDown, 45, 10, 50), Some(50));
        assert_eq!(scroll(PageUp, 15, 10, 50), Some(5));
        assert_eq!(scroll(End, 3, 10, 50), Some(50));
        assert_eq!(scroll(Home, 30, 10, 50), Some(0));
        assert_eq!(scroll(Char('x'), 3, 10, 50), None);
    }

    #[test]
    fn scrolled_log_keeps_its_entries_in_view() {
        // Newest first: entries 9..0, then two new ones arrive.
        let old: Vec<LogEntry> = (0..10).rev().map(entry).collect();
        let new: Vec<LogEntry> = (0..12).rev().map(entry).collect();
        assert_eq!(anchor(&old, &new, 0), 0);
        assert_eq!(anchor(&old, &new, 3), 5);
        assert_eq!(new[5].detail, old[3].detail);
        assert_eq!(anchor(&old, &[], 3), 0);
    }

    #[test]
    fn scrolled_panes_show_range_and_content() {
        let mut v = view();
        v.log = (0..50).rev().map(entry).collect();
        v.log_top = 10;
        v.focus = Focus::Log;
        let rows = screen(&v, 100, 30);
        let all = rows.join("\n");
        // Log pane: 8 rows, 6 inside; entries 39..34 shown.
        assert!(all.contains("Log (11–16 of 50)"), "{all}");
        assert!(
            all.contains("entry 39") && all.contains("entry 34"),
            "{all}"
        );
        assert!(
            !all.contains("entry 40") && !all.contains("entry 33"),
            "{all}"
        );
        assert!(all.contains("PgUp/PgDn"), "{all}");
        // Scrolling past the end stops at the last page.
        let (_, log) = pane_rows(30, &v.settings);
        assert_eq!(log, 6);
        let max = v.log.len() - log;
        assert_eq!(scroll(KeyCode::End, v.log_top, log, max), Some(44));
    }

    #[test]
    fn ui_changes_are_carried_to_the_saved_settings_only_where_changed() {
        let saved = Settings {
            cores: 2,
            ..Settings::default()
        };
        let before = Settings {
            cores: 8,
            ..Settings::default()
        }; // --cores 8 on the command line
        let after = Settings {
            language: "deu".into(),
            ..before.clone()
        };
        let s = carry(&before, &after, saved);
        assert_eq!((s.cores, s.language.as_str()), (2, "deu"));
    }

    #[test]
    fn working_directories_and_held_files_are_marked() {
        let mut v = view();
        (v.rows, v.cols) = (34, 120);
        v.status.files.push(FileStatus {
            id: 2,
            path: "/data/later/JP5622609.pdf".into(),
            rank: 1,
            pages: Some(184),
            done: 40,
            working: false,
            held: true,
        });
        let text = screen_text(&v);
        assert_eq!(text.matches('▶').count(), 1, "only the inbox is in work");
        assert!(text.contains("▶ 1 /data/inbox"));
        assert!(text.contains("JP5622609.pdf 40/184 (held)"));
    }

    #[test]
    fn the_queue_selection_stays_on_its_file() {
        let mut v = view();
        let file = |id| FileStatus {
            id,
            path: format!("/data/inbox/{id}.pdf").into(),
            rank: 0,
            pages: None,
            done: 0,
            working: false,
            held: false,
        };
        v.status.files = vec![file(1), file(2), file(3)];
        (v.queue_sel, v.queue_sel_id) = (2, Some(3));
        // The first file finished: the selection moves up with its file.
        v.status.files.remove(0);
        follow_selection(&mut v);
        assert_eq!((v.queue_sel, v.queue_sel_id), (1, Some(3)));
        // Its file finished: the row where it was, now the last one.
        v.status.files.pop();
        follow_selection(&mut v);
        assert_eq!((v.queue_sel, v.queue_sel_id), (0, Some(2)));
    }
}
