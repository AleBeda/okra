//! Screenshots for the user manual (PLAN item 13): draws the terminal UI in given states
//! with okra's own `tui::draw` into ratatui's test backend and writes each screen as an
//! SVG image (`docs/manual/*.svg`), so the manual's pictures are the real UI and can be
//! made again when it changes. The files and folders shown are made up.
//!
//! Usage: cargo run --example manual_screens [-- OUT_DIR]

use okra::config::Settings;
use okra::lineedit::LineEdit;
use okra::sched::{FileStatus, Status};
use okra::state::LogEntry;
use okra::tui::{self, Action, Focus, Prompt, View};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier};
use std::time::Duration;

const COLS: u16 = 120;
const ROWS: u16 = 34;
/// Cell size in the SVG, pixels.
const CW: f32 = 8.4;
const CH: f32 = 18.0;
const BG: &str = "#1e2127";
const FG: &str = "#d7dae0";

fn colour(c: Color, default: &str) -> String {
    match c {
        Color::Reset => default.to_string(),
        Color::Black => "#282c34".into(),
        Color::Red | Color::LightRed => "#e06c75".into(),
        Color::Green | Color::LightGreen => "#98c379".into(),
        Color::Yellow | Color::LightYellow => "#e5c07b".into(),
        Color::Blue | Color::LightBlue => "#61afef".into(),
        Color::Magenta | Color::LightMagenta => "#c678dd".into(),
        Color::Cyan | Color::LightCyan => "#56b6c2".into(),
        Color::Gray | Color::White => "#dcdfe4".into(),
        Color::DarkGray => "#7f848e".into(),
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        _ => default.to_string(),
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The buffer as SVG: background runs as rectangles, text runs stretched to their cells.
fn svg(buf: &Buffer) -> String {
    let (w, h) = (buf.area.width, buf.area.height);
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\" \
         font-family=\"SF Mono, Menlo, Consolas, 'DejaVu Sans Mono', monospace\" font-size=\"14\">\n\
         <rect width=\"100%\" height=\"100%\" rx=\"6\" fill=\"{BG}\"/>\n",
        w as f32 * CW + 16.0,
        h as f32 * CH + 16.0,
        w as f32 * CW + 16.0,
        h as f32 * CH + 16.0
    );
    for y in 0..h {
        // Runs of cells with the same look.
        let mut x = 0;
        while x < w {
            let cell = &buf[(x, y)];
            let rev = cell.modifier.contains(Modifier::REVERSED);
            let (fg, bg) = (colour(cell.fg, FG), colour(cell.bg, BG));
            let (fg, bg) = if rev { (bg, fg) } else { (fg, bg) };
            let bold = cell.modifier.contains(Modifier::BOLD);
            let italic = cell.modifier.contains(Modifier::ITALIC);
            let mut text = String::new();
            let start = x;
            while x < w {
                let c = &buf[(x, y)];
                let r = c.modifier.contains(Modifier::REVERSED);
                let (f, b) = (colour(c.fg, FG), colour(c.bg, BG));
                let (f, b) = if r { (b, f) } else { (f, b) };
                if f != fg
                    || b != bg
                    || c.modifier.contains(Modifier::BOLD) != bold
                    || c.modifier.contains(Modifier::ITALIC) != italic
                {
                    break;
                }
                text.push_str(c.symbol());
                x += 1;
            }
            let (px, py) = (8.0 + start as f32 * CW, 8.0 + y as f32 * CH);
            let n = x - start;
            if bg != BG {
                out.push_str(&format!(
                    "<rect x=\"{px:.1}\" y=\"{py:.1}\" width=\"{:.1}\" height=\"{CH}\" fill=\"{bg}\"/>\n",
                    n as f32 * CW
                ));
            }
            if !text.trim().is_empty() {
                out.push_str(&format!(
                    "<text x=\"{px:.1}\" y=\"{:.1}\" fill=\"{fg}\"{}{} textLength=\"{:.1}\" \
                     lengthAdjust=\"spacingAndGlyphs\" xml:space=\"preserve\">{}</text>\n",
                    py + CH * 0.75,
                    if bold { " font-weight=\"bold\"" } else { "" },
                    if italic { " font-style=\"italic\"" } else { "" },
                    n as f32 * CW,
                    escape(&text)
                ));
            }
        }
    }
    out.push_str("</svg>\n");
    out
}

fn file(id: u64, path: &str, rank: usize, pages: Option<usize>, done: usize) -> FileStatus {
    FileStatus {
        id,
        path: path.into(),
        rank,
        pages,
        done,
        working: done > 0,
        held: false,
    }
}

fn log(at: i64, path: &str, event: &str, detail: &str) -> LogEntry {
    LogEntry {
        at,
        path: (!path.is_empty()).then(|| path.into()),
        event: event.into(),
        detail: detail.into(),
        repeats: 1,
    }
}

/// A working session: two watched folders, files in progress, a log.
fn busy() -> View {
    let home = "/Users/you/Patents";
    View {
        dozing: false,
        flash: None,
        settings: Settings {
            dirs: vec![
                format!("{home}/Inbox").into(),
                format!("{home}/Archive/**").into(),
            ],
            md: true,
            cores: 12,
            ..Settings::default()
        },
        status: Status {
            files: vec![
                file(
                    1,
                    &format!("{home}/Inbox/US20240313554A1.pdf"),
                    0,
                    Some(81),
                    57,
                ),
                file(2, &format!("{home}/Inbox/EP4290319B1.pdf"), 0, Some(23), 9),
                file(
                    3,
                    &format!("{home}/Inbox/KR20250078468A.pdf"),
                    0,
                    Some(32),
                    0,
                ),
                file(
                    4,
                    &format!("{home}/Archive/2023/DE102023107060A1.pdf"),
                    1,
                    None,
                    0,
                ),
            ],
            eta: Duration::from_secs(4 * 60 + 20),
            cap: 12,
        },
        log: vec![
            log(
                1764684000,
                &format!("{home}/Inbox/US8867847.pdf"),
                "done",
                &format!(
                    "62 pages, 62 OCR'd, language eng; backup {home}/Inbox/ORIGINALS/US8867847.ORIG.pdf; 1 min 04 s (since queued 1 min 10 s)"
                ),
            ),
            log(
                1764684065,
                &format!("{home}/Inbox/WO2024238178A1.pdf"),
                "done",
                &format!(
                    "34 pages, 34 OCR'd, language eng, dithered; backup {home}/Inbox/ORIGINALS/WO2024238178A1.ORIG.pdf; 41 s (since queued 1 min 52 s)"
                ),
            ),
            log(
                1764684110,
                &format!("{home}/Inbox/JP7698797B2.pdf"),
                "done",
                &format!(
                    "17 pages, 17 OCR'd, language jpn; backup {home}/Inbox/ORIGINALS/JP7698797B2.ORIG.pdf; 52 s (since queued 2 min 44 s)"
                ),
            ),
            log(
                1764684130,
                &format!("{home}/Inbox/XP_55854535.pdf"),
                "done",
                "215 pages, born-digital: text files only; 11 s (since queued 2 min 55 s)",
            ),
            log(
                1764684150,
                &format!("{home}/Inbox/US5913228.pdf"),
                "skip",
                "okra output (marker)",
            ),
        ],
        paused: false,
        focus: Focus::Dirs,
        selected: 0,
        pages_done: 170,
        update: None,
        prompt: None,
        message: String::new(),
        recheck: false,
        rows: ROWS,
        cols: COLS,
        queue_top: 0,
        queue_sel: 0,
        queue_sel_id: None,
        log_top: 0,
        pan: 0,
        completions: Vec::new(),
        dir_counts: vec![1, 14],
        linked: Vec::new(),
        smiles_addon: true,
        latex_addon: true,
        addon: Default::default(),
    }
}

/// The first start: nothing watched yet.
fn first() -> View {
    View {
        dozing: false,
        flash: None,
        settings: Settings {
            cores: 12,
            ..Settings::default()
        },
        status: Status {
            files: Vec::new(),
            eta: Duration::ZERO,
            cap: 12,
        },
        log: Vec::new(),
        pages_done: 0,
        update: None,
        dir_counts: Vec::new(),
        linked: Vec::new(),
        smiles_addon: true,
        latex_addon: true,
        addon: Default::default(),
        ..busy()
    }
}

fn main() -> anyhow::Result<()> {
    let out = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "docs/manual".into());
    std::fs::create_dir_all(&out)?;
    let mut adding = first();
    adding.prompt = Some(Prompt::Dir {
        edit: LineEdit::new("~/Patents/Inbox"),
        replace: None,
    });
    let mut confirm = busy();
    confirm.prompt = Some(Prompt::Confirm(Action::ClearQueue));
    let mut help = busy();
    help.prompt = Some(Prompt::Help(0));
    let mut paused = busy();
    paused.paused = true;
    let mut log_focus = busy();
    log_focus.focus = Focus::Log;
    let mut settings = busy();
    settings.prompt = Some(Prompt::Settings(2));
    let screens: Vec<(&str, View)> = vec![
        ("first-start", first()),
        ("add-directory", adding),
        ("working", busy()),
        ("paused", paused),
        ("log-focus", log_focus),
        ("confirm-clear-queue", confirm),
        ("help", help),
        ("settings", settings),
    ];
    for (name, mut view) in screens {
        // The settings list is longer than the other screens are tall: its screen is
        // taller, so every row shows.
        let rows = if name == "settings" { ROWS + 4 } else { ROWS };
        view.rows = rows;
        let mut t = Terminal::new(TestBackend::new(COLS, rows))?;
        t.draw(|f| tui::draw(f, &view))?;
        let path = format!("{out}/{name}.svg");
        std::fs::write(&path, svg(t.backend().buffer()))?;
        println!("{path}");
    }
    Ok(())
}
