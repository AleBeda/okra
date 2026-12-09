//! The system's folder chooser (ADR-0045): AppleScript's `choose folder` on macOS (via
//! `osascript`), the modern Explorer folder picker on Windows (`rfd`: IFileOpenDialog;
//! PowerShell's FolderBrowserDialog was the old tree dialog), `zenity` elsewhere. Blocks
//! until the user picks or cancels. `pick_folders` lets the user pick several at once
//! (owner); the dialogs still open a folder by double-click before choosing.

use anyhow::Result;
use std::path::{Path, PathBuf};

/// Lets the user pick a folder, starting at `start` if it is one. `Ok(None)` if cancelled.
#[cfg(windows)]
pub fn pick_folder(start: Option<&Path>) -> Result<Option<PathBuf>> {
    // The terminal window okra runs in, focused again when the dialog closes: after a
    // cancel (Esc) Windows otherwise activates another window (owner).
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetForegroundWindow() -> *mut std::ffi::c_void;
        fn SetForegroundWindow(hwnd: *mut std::ffi::c_void) -> i32;
    }
    // SAFETY: plain Win32 calls without pointers to our memory; a null handle is skipped.
    let terminal = unsafe { GetForegroundWindow() };
    let mut dialog = rfd::FileDialog::new().set_title("okra: folder to monitor");
    if let Some(p) = start.filter(|p| p.is_dir()) {
        dialog = dialog.set_directory(p);
    }
    let picked = dialog.pick_folder();
    if !terminal.is_null() {
        // SAFETY: as above; the handle came from GetForegroundWindow.
        unsafe { SetForegroundWindow(terminal) };
    }
    Ok(picked)
}

/// Lets the user pick a folder, starting at `start` if it is one. `Ok(None)` if cancelled.
#[cfg(not(windows))]
pub fn pick_folder(start: Option<&Path>) -> Result<Option<PathBuf>> {
    use anyhow::Context;
    use std::process::Command;
    let start = start.filter(|p| p.is_dir());
    let output = if cfg!(target_os = "macos") {
        let at = start
            .map(|p| {
                format!(
                    " default location (POSIX file \"{}\")",
                    p.display()
                        .to_string()
                        .replace('\\', "\\\\")
                        .replace('"', "\\\"")
                )
            })
            .unwrap_or_default();
        let script =
            format!("POSIX path of (choose folder with prompt \"okra: folder to monitor\"{at})");
        // osascript runs in the background, so its dialog opened behind the terminal
        // (owner); `activate` brings it to the front (no automation permission needed:
        // it activates osascript itself, not another app).
        Command::new("osascript")
            .args(["-e", "activate", "-e", &script])
            .output()
    } else {
        let mut cmd = Command::new("zenity");
        cmd.args([
            "--file-selection",
            "--directory",
            "--title=okra: folder to monitor",
        ]);
        if let Some(p) = start {
            cmd.arg(format!("--filename={}/", p.display()));
        }
        cmd.output()
    }
    .context(if cfg!(target_os = "macos") {
        "cannot open the folder chooser"
    } else {
        "no folder chooser (install zenity)"
    })?;
    // Cancel: AppleScript and zenity exit with an error.
    let chosen = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if !output.status.success() || chosen.is_empty() {
        return Ok(None);
    }
    Ok(Some(PathBuf::from(chosen)))
}

/// Lets the user pick one or more folders (Cmd/Ctrl-click, Shift-click), starting at `start`
/// if it is one. Empty if cancelled.
#[cfg(windows)]
pub fn pick_folders(start: Option<&Path>) -> Result<Vec<PathBuf>> {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetForegroundWindow() -> *mut std::ffi::c_void;
        fn SetForegroundWindow(hwnd: *mut std::ffi::c_void) -> i32;
    }
    // SAFETY: as in `pick_folder`.
    let terminal = unsafe { GetForegroundWindow() };
    let mut dialog = rfd::FileDialog::new().set_title("okra: folders to monitor");
    if let Some(p) = start.filter(|p| p.is_dir()) {
        dialog = dialog.set_directory(p);
    }
    let picked = dialog.pick_folders().unwrap_or_default();
    if !terminal.is_null() {
        // SAFETY: as above.
        unsafe { SetForegroundWindow(terminal) };
    }
    Ok(picked)
}

/// Lets the user pick one or more folders (Cmd/Ctrl-click, Shift-click), starting at `start`
/// if it is one. Empty if cancelled.
#[cfg(not(windows))]
pub fn pick_folders(start: Option<&Path>) -> Result<Vec<PathBuf>> {
    use anyhow::Context;
    use std::process::Command;
    let start = start.filter(|p| p.is_dir());
    let output = if cfg!(target_os = "macos") {
        let at = start
            .map(|p| {
                format!(
                    " default location (POSIX file \"{}\")",
                    p.display()
                        .to_string()
                        .replace('\\', "\\\\")
                        .replace('"', "\\\"")
                )
            })
            .unwrap_or_default();
        let choose = format!(
            "set fs to (choose folder with prompt \"okra: folders to monitor\"{at} with multiple selections allowed)"
        );
        Command::new("osascript")
            .args([
                "-e",
                "activate",
                "-e",
                &choose,
                "-e",
                "set out to \"\"",
                "-e",
                "repeat with f in fs",
                "-e",
                "set out to out & POSIX path of f & linefeed",
                "-e",
                "end repeat",
                "-e",
                "return out",
            ])
            .output()
    } else {
        let mut cmd = Command::new("zenity");
        cmd.args([
            "--file-selection",
            "--directory",
            "--multiple",
            "--separator=\n",
            "--title=okra: folders to monitor",
        ]);
        if let Some(p) = start {
            cmd.arg(format!("--filename={}/", p.display()));
        }
        cmd.output()
    }
    .context(if cfg!(target_os = "macos") {
        "cannot open the folder chooser"
    } else {
        "no folder chooser (install zenity)"
    })?;
    if !output.status.success() {
        return Ok(Vec::new());
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(PathBuf::from)
        .collect())
}
