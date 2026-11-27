//! The system's folder chooser (ADR-0045), without a GUI toolkit: AppleScript's
//! `choose folder` on macOS (via `osascript`), the Windows Forms folder dialog via
//! PowerShell on Windows, `zenity` elsewhere. Blocks until the user picks or cancels.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Lets the user pick a folder, starting at `start` if it is one. `Ok(None)` if cancelled.
pub fn pick_folder(start: Option<&Path>) -> Result<Option<PathBuf>> {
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
        Command::new("osascript").args(["-e", &script]).output()
    } else if cfg!(windows) {
        let at = start
            .map(|p| {
                format!(
                    "$d.SelectedPath = '{}';",
                    p.display().to_string().replace('\'', "''")
                )
            })
            .unwrap_or_default();
        // A topmost owner form brings the dialog in front of the terminal.
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms; \
             $d = New-Object System.Windows.Forms.FolderBrowserDialog; \
             $d.Description = 'okra: folder to monitor'; $d.ShowNewFolderButton = $true; {at} \
             $o = New-Object System.Windows.Forms.Form -Property @{{TopMost = $true}}; \
             if ($d.ShowDialog($o) -eq 'OK') {{ [Console]::Out.Write($d.SelectedPath) }}"
        );
        Command::new("powershell")
            .args(["-NoProfile", "-STA", "-Command", &script])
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
    .context("cannot open the folder chooser")?;
    // Cancel: AppleScript and zenity exit with an error; the Windows dialog prints nothing.
    let chosen = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if !output.status.success() || chosen.is_empty() {
        return Ok(None);
    }
    Ok(Some(PathBuf::from(chosen)))
}
