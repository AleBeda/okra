//! Crash reports (PLAN 47, ADR-0195): when okra hits an internal error (a panic, in any
//! thread), a report is written in `crash-reports/` beside the state database: the error
//! and where, the backtrace, okra's version and build, the OS, and the last log entries
//! with their file names left out. No document text. `okra crash-report` shows the newest
//! and a link to a new GitHub issue holding it, which the user reads before sending; okra
//! sends nothing itself.

use std::any::Any;
use std::panic::PanicHookInfo;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// The folder of the reports, beside the state database.
pub const DIR: &str = "crash-reports";
/// Where issues are opened.
pub const ISSUES: &str = "https://github.com/AleBeda/okra/issues/new";
/// Log entries in a report.
const LOG_LINES: usize = 20;
/// The longest body put in the issue link (browsers and GitHub refuse very long links).
const MAX_BODY: usize = 6000;

/// Reports written since the last `take`, for the terminal UI to mention in its log.
static NEW: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// The state database given to `install`.
static STATE: OnceLock<PathBuf> = OnceLock::new();

/// The folder of the reports for the state database `state`.
pub fn dir(state: &Path) -> PathBuf {
    state
        .parent()
        .map_or_else(|| PathBuf::from(DIR), |d| d.join(DIR))
}

/// Installs the hook: every panic writes a report, then the hook installed before runs
/// (the message on stderr, as before).
pub fn install(state: PathBuf) {
    let _ = STATE.set(state);
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(p) = write_report(info) {
            eprintln!(
                "okra: internal error; a report is in {} (`okra crash-report` to send it)",
                p.display()
            );
        }
        previous(info);
    }));
}

/// Writes the report of a panic, nothing on the terminal: its path, also kept for `take`.
/// `None` before `install`.
pub fn write_report(info: &PanicHookInfo) -> Option<PathBuf> {
    let state = STATE.get()?;
    let at = info
        .location()
        .map(|l| format!("{}:{}", l.file(), l.line()))
        .unwrap_or_default();
    let backtrace = std::backtrace::Backtrace::force_capture().to_string();
    let log = crate::state::State::open(state)
        .ok()
        .and_then(|s| s.recent_log(LOG_LINES).ok())
        .unwrap_or_default();
    let text = report(
        std::thread::current().name().unwrap_or("unnamed"),
        message(info.payload()),
        &at,
        &backtrace,
        &log,
    );
    let p = write(&dir(state), &text)?;
    if let Ok(mut n) = NEW.lock() {
        n.push(p.clone());
    }
    Some(p)
}

/// A panic's message.
pub fn message(payload: &(dyn Any + Send)) -> &str {
    payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("(no message)")
}

/// The reports written since the last call.
pub fn take() -> Vec<PathBuf> {
    NEW.lock()
        .map(|mut n| std::mem::take(&mut *n))
        .unwrap_or_default()
}

fn write(dir: &Path, text: &str) -> Option<PathBuf> {
    std::fs::create_dir_all(dir).ok()?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let mut p = dir.join(format!("crash-{stamp}.txt"));
    let mut k = 2;
    while p.exists() {
        p = dir.join(format!("crash-{stamp}-{k}.txt"));
        k += 1;
    }
    std::fs::write(&p, text).ok()?;
    Some(p)
}

/// A report's text. The log's file names are left out: each entry's path, and the path or
/// its file name wherever an entry's detail repeats it, become `<file>`.
pub fn report(
    thread: &str,
    what: &str,
    at: &str,
    backtrace: &str,
    log: &[crate::state::LogEntry],
) -> String {
    let mut out = String::new();
    out.push_str(&format!("okra {}\n", crate::version::LONG_VERSION));
    out.push_str(&format!(
        "OS: {} {}\n",
        std::env::consts::OS,
        std::env::consts::ARCH
    ));
    out.push_str(&format!(
        "When: {}\n\n",
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S")
    ));
    out.push_str(&format!("Error (thread {thread}): {what}\nAt: {at}\n\n"));
    out.push_str("Last log entries, newest first (file names left out):\n");
    for e in log {
        let mut detail = e.detail.clone();
        if let Some(p) = &e.path {
            detail = detail.replace(p.as_str(), "<file>");
            if let Some(name) = Path::new(p).file_name().and_then(|n| n.to_str()) {
                detail = detail.replace(name, "<file>");
            }
        }
        let when = chrono::DateTime::from_timestamp(e.at, 0)
            .map(|t| {
                t.with_timezone(&chrono::Local)
                    .format("%H:%M:%S")
                    .to_string()
            })
            .unwrap_or_default();
        let file = if e.path.is_some() { " <file>" } else { "" };
        out.push_str(&format!("  {when} {}{file}: {detail}\n", e.event));
    }
    out.push_str("\nBacktrace:\n");
    out.push_str(backtrace);
    out
}

/// The newest report in `dir`, if any.
pub fn newest(dir: &Path) -> Option<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("crash-") && n.ends_with(".txt"))
        })
        .collect();
    v.sort();
    v.pop()
}

/// A link to a new GitHub issue with the report as its body (cut to fit a link).
pub fn issue_link(report: &str) -> String {
    let first = report
        .lines()
        .find(|l| l.starts_with("Error"))
        .unwrap_or("Error");
    let title = format!("Crash: {}", first.chars().take(80).collect::<String>());
    let mut body = String::from("```\n");
    let room = MAX_BODY.saturating_sub(100);
    if report.len() > room {
        let mut cut = room;
        while !report.is_char_boundary(cut) {
            cut -= 1;
        }
        body.push_str(&report[..cut]);
        body.push_str("\n… (cut; the whole report is in the file)\n");
    } else {
        body.push_str(report);
    }
    body.push_str("```\n");
    format!("{ISSUES}?title={}&body={}", encode(&title), encode(&body))
}

/// Percent-encoding for a link's query.
fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_leaves_out_file_names_and_fits_a_link() {
        let log = [crate::state::LogEntry {
            at: 0,
            path: Some("/Users/x/cases/EP1/secret.pdf".into()),
            event: "failed".into(),
            detail: "cannot read /Users/x/cases/EP1/secret.pdf (secret.pdf)".into(),
            repeats: 1,
        }];
        let r = report(
            "worker-1",
            "index out of bounds",
            "src/a.rs:3",
            "0: main",
            &log,
        );
        assert!(!r.contains("secret"), "{r}");
        assert!(r.contains("failed <file>: cannot read <file> (<file>)"));
        assert!(r.contains("Error (thread worker-1): index out of bounds"));
        let link = issue_link(&r);
        assert!(link.starts_with(ISSUES));
        assert!(link.contains("title=Crash%3A%20Error"));
        let long = "x".repeat(20_000);
        assert!(issue_link(&long).len() < 3 * MAX_BODY + 200);
        assert_eq!(encode("a b&c/é"), "a%20b%26c%2F%C3%A9");
    }
}
