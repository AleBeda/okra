//! The check for a newer release (PLAN 46, ADR-0194): off by default; when the user turns it
//! on, at most once a day okra asks GitHub's releases API for the latest release, by `curl`
//! (macOS, Windows 10 and later, and most Linux systems have it), so okra itself carries no
//! network code. A failure is silent: no network, no `curl`, a firewall.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

/// What okra asks, when the check is on.
pub const API: &str = "https://api.github.com/repos/AleBeda/okra/releases/latest";
/// Where a newer release is downloaded.
pub const PAGE: &str = "https://github.com/AleBeda/okra/releases/latest";
/// How often at most.
pub const EVERY: Duration = Duration::from_secs(24 * 3600);

/// The last check, kept in okra's preferences folder: `<unix seconds> <latest version>`.
fn cache() -> Option<PathBuf> {
    crate::config::config_file("update-check.txt")
}

/// A version as numbers (`v0.19.0` → [0, 19, 0]); `None` if it isn't one.
fn numbers(v: &str) -> Option<Vec<u64>> {
    let v = v.trim().trim_start_matches('v');
    let core = v.split(['-', '+']).next()?;
    core.split('.').map(|n| n.parse().ok()).collect()
}

/// Whether `latest` is a newer release than `current`.
pub fn newer(current: &str, latest: &str) -> bool {
    match (numbers(current), numbers(latest)) {
        (Some(c), Some(l)) => l > c,
        _ => false,
    }
}

/// The latest release's version from the API's answer (its `tag_name`).
pub fn tag(json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let t = v.get("tag_name")?.as_str()?;
    numbers(t)?;
    Some(t.trim_start_matches('v').to_string())
}

fn ask() -> Option<String> {
    let mut cmd = std::process::Command::new("curl");
    cmd.args([
        "-fsSL",
        "--max-time",
        "15",
        "-H",
        "Accept: application/vnd.github+json",
    ])
    .arg(API)
    .stdin(std::process::Stdio::null())
    .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window flashing up from the terminal UI.
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().ok()?;
    out.status
        .success()
        .then(|| tag(&String::from_utf8_lossy(&out.stdout)))?
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The latest release's version: from the last check if it is less than a day old, else
/// asked (and remembered). `None` when it can't be known.
pub fn latest() -> Option<String> {
    let path = cache();
    if let Some(p) = &path
        && let Ok(text) = std::fs::read_to_string(p)
        && let Some((at, v)) = text.trim().split_once(' ')
        && let Ok(at) = at.parse::<u64>()
        && now().saturating_sub(at) < EVERY.as_secs()
    {
        return Some(v.to_string());
    }
    let v = ask()?;
    if let Some(p) = &path {
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(p, format!("{} {v}\n", now()));
    }
    Some(v)
}

/// The check in the background: the newer version, if there is one, arrives on the
/// channel; nothing arrives otherwise. Never waits.
pub fn check() -> Receiver<String> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        if let Some(v) = latest()
            && newer(crate::version::VERSION, &v)
        {
            let _ = tx.send(v);
        }
    });
    rx
}

/// What the user is told.
pub fn notice(v: &str) -> String {
    format!("okra {v} is available: {PAGE}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_number() {
        assert!(newer("0.18.0", "0.19.0"));
        assert!(newer("0.9.9", "0.10.0"));
        assert!(newer("0.18.0", "v1.0.0"));
        assert!(!newer("0.19.0", "0.19.0"));
        assert!(!newer("0.19.1", "0.19.0"));
        assert!(!newer("0.19.0", "nightly"));
        assert_eq!(
            tag(r#"{"tag_name": "v0.19.0", "name": "okra 0.19.0"}"#).as_deref(),
            Some("0.19.0")
        );
        assert_eq!(tag(r#"{"message": "Not Found"}"#), None);
        assert_eq!(tag("<html>"), None);
    }
}
