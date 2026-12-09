//! The system's folder chooser (ADR-0045): the open panel on macOS, in-process (`rfd`;
//! AppleScript's `choose folder` via `osascript` until ADR-0138), the modern Explorer
//! folder picker on Windows (`rfd`: IFileOpenDialog;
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
/// macOS: the system's open panel, in-process (`rfd`, ADR-0138).
#[cfg(target_os = "macos")]
pub fn pick_folder(start: Option<&Path>) -> Result<Option<PathBuf>> {
    let mut dialog = rfd::FileDialog::new().set_title("okra: folder");
    if let Some(p) = start.filter(|p| p.is_dir()) {
        dialog = dialog.set_directory(p);
    }
    let app = activate();
    let picked = dialog.pick_folder();
    restore(app);
    Ok(picked)
}

/// okra, started from a terminal, is no active app: the panel opened without the focus
/// (owner). It is made an accessory app (no Dock icon) and activated before the panel.
#[cfg(target_os = "macos")]
fn activate() -> Option<objc2::rc::Retained<objc2_app_kit::NSApplication>> {
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
    let mtm = objc2::MainThreadMarker::new()?;
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    #[allow(deprecated)]
    app.activateIgnoringOtherApps(true);
    Some(app)
}

/// After the panel: okra hidden again, so the terminal gets the focus back. Closing the
/// panel and hiding take a few turns of the event loop, which okra (a terminal program)
/// doesn't run: without them the panel stayed on screen with the beach ball after Esc
/// (owner). Pending events are handled for up to 0.3 s.
#[cfg(target_os = "macos")]
fn restore(app: Option<objc2::rc::Retained<objc2_app_kit::NSApplication>>) {
    use objc2_app_kit::NSEventMask;
    use objc2_foundation::{NSDate, NSDefaultRunLoopMode};
    let Some(app) = app else {
        return;
    };
    app.hide(None);
    let until = NSDate::dateWithTimeIntervalSinceNow(0.3);
    // SAFETY: a Foundation constant, read on the main thread.
    let mode = unsafe { NSDefaultRunLoopMode };
    while let Some(event) = app.nextEventMatchingMask_untilDate_inMode_dequeue(
        NSEventMask::Any,
        Some(&until),
        mode,
        true,
    ) {
        app.sendEvent(&event);
    }
}

/// Lets the user pick a folder, starting at `start` if it is one. `Ok(None)` if cancelled.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn pick_folder(start: Option<&Path>) -> Result<Option<PathBuf>> {
    use anyhow::Context;
    use std::process::Command;
    let mut cmd = Command::new("zenity");
    cmd.args(["--file-selection", "--directory", "--title=okra: folder"]);
    if let Some(p) = start.filter(|p| p.is_dir()) {
        cmd.arg(format!("--filename={}/", p.display()));
    }
    let output = cmd.output().context("no folder chooser (install zenity)")?;
    // Cancel: zenity exits with an error.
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
/// if it is one. Empty if cancelled. macOS: the system's open panel, in-process (`rfd`):
/// `osascript` needed `activate` to bring its dialog in front, which took two seconds and
/// still left the dialog without focus (owner).
#[cfg(target_os = "macos")]
pub fn pick_folders(start: Option<&Path>) -> Result<Vec<PathBuf>> {
    let mut dialog = rfd::FileDialog::new().set_title("okra: folders to monitor");
    if let Some(p) = start.filter(|p| p.is_dir()) {
        dialog = dialog.set_directory(p);
    }
    let app = activate();
    let picked = dialog.pick_folders().unwrap_or_default();
    restore(app);
    Ok(picked)
}

/// Lets the user pick one or more folders (Ctrl-click, Shift-click), starting at `start` if
/// it is one. Empty if cancelled.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn pick_folders(start: Option<&Path>) -> Result<Vec<PathBuf>> {
    use anyhow::Context;
    use std::process::Command;
    let start = start.filter(|p| p.is_dir());
    let output = {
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
    .context("no folder chooser (install zenity)")?;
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
