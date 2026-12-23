//! Puts the chemistry model add-on where okra reads it (PLAN 51, ADR-0200). When chemistry is
//! wanted and the add-on with okra's number (`smiles::VERSION`) is missing, okra looks for a
//! downloaded copy (an unzipped `molscribe` folder or an `okra-chem-models-*.zip`) in its own
//! folder, the folder above it and the Downloads folder, one folder down included, and offers
//! to install it; with none, it offers to download the add-on with its number from that
//! number's release. Nothing happens without the user's yes (`tui`, `main`).
//!
//! An unzipped or copied add-on goes to a temporary folder in `models` first and takes its
//! place only once its files and number are checked; an add-on already there with another
//! number is set aside (`molscribe.old`), not deleted.

use crate::pipeline::content::smiles::{self, DIR, EDGES, FILES, VERSION};
use anyhow::{Context, Result, bail};
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};

/// A copy of the add-on found on the computer.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    /// An unzipped `molscribe` folder.
    Folder(PathBuf),
    /// The downloaded archive.
    Zip(PathBuf),
}

/// What okra offers: to install a copy found, or (None) to download it.
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub source: Option<Source>,
}

/// The archive's size as published, for the question.
const SIZE: &str = "73 MB";

impl Offer {
    /// The question put to the user.
    pub fn question(&self, models: &Path) -> String {
        match &self.source {
            Some(Source::Folder(d)) => format!(
                "the chemistry add-on {VERSION} is in {}: move it to {}?",
                d.display(),
                models.join(DIR).display()
            ),
            Some(Source::Zip(z)) => format!(
                "{} holds the chemistry add-on {VERSION}: unzip it into {}?",
                z.display(),
                models.display()
            ),
            None => format!(
                "download the chemistry add-on {VERSION} ({SIZE}) from {} into {}?",
                smiles::url(),
                models.display()
            ),
        }
    }
}

/// What to offer for `models`: a copy found, else the download.
pub fn offer(models: &Path) -> Offer {
    Offer {
        source: find(models, &places(models)),
    }
}

/// The folders looked in: okra's folder (the one holding `models`), the folder above it and
/// the Downloads folder.
fn places(models: &Path) -> Vec<PathBuf> {
    let okra = models.parent().map(Path::to_path_buf);
    let above = okra
        .as_deref()
        .and_then(Path::parent)
        .map(Path::to_path_buf);
    let downloads = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(|h| PathBuf::from(h).join("Downloads"));
    let mut out: Vec<PathBuf> = Vec::new();
    for p in [okra, above, downloads].into_iter().flatten() {
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// A copy with okra's number in `places` or one folder down; an unzipped folder before an
/// archive (nothing to unzip). The add-on's own place in `models` is not a copy.
fn find(models: &Path, places: &[PathBuf]) -> Option<Source> {
    let own = models.join(DIR);
    let mut dirs: Vec<PathBuf> = Vec::new();
    for p in places {
        dirs.push(p.clone());
        if let Ok(entries) = std::fs::read_dir(p) {
            let mut subs: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect();
            subs.sort();
            dirs.extend(subs);
        }
    }
    let folder = dirs
        .iter()
        .map(|d| d.join(DIR))
        .find(|d| *d != own && smiles::number(d) == Some(VERSION));
    if let Some(d) = folder {
        return Some(Source::Folder(d));
    }
    let mut zips: Vec<PathBuf> = dirs
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flat_map(|e| e.flatten().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("okra-chem-models") && n.ends_with(".zip"))
        })
        .filter(|p| zip_number(p) == Some(VERSION))
        .collect();
    // The archive named for okra's number first.
    zips.sort_by_key(|p| p.file_name() != Some(smiles::archive().as_ref()));
    zips.into_iter().next().map(Source::Zip)
}

/// The number of the add-on in an archive, as `smiles::number` for a folder.
fn zip_number(path: &Path) -> Option<u32> {
    let file = std::fs::File::open(path).ok()?;
    let mut zip = zip::ZipArchive::new(file).ok()?;
    let has = |zip: &zip::ZipArchive<std::fs::File>, f: &str| {
        let want = format!("{DIR}/{f}");
        zip.file_names().any(|n| n.is_ok_and(|n| n == want))
    };
    if !FILES.iter().all(|f| has(&zip, f)) {
        return None;
    }
    if let Ok(mut v) = zip.by_name(&format!("{DIR}/VERSION")) {
        let mut s = String::new();
        v.read_to_string(&mut s).ok()?;
        return s.trim().parse().ok();
    }
    Some(if has(&zip, EDGES) { 2 } else { 1 })
}

/// Installs `source` into `models` (or downloads it, for None): what the user is told.
pub fn install(models: &Path, source: Option<&Source>) -> Result<String> {
    std::fs::create_dir_all(models)
        .with_context(|| format!("cannot create {}", models.display()))?;
    let dest = models.join(DIR);
    let msg = match source {
        Some(Source::Folder(src)) => {
            let aside = set_aside(&dest)?;
            let how = if std::fs::rename(src, &dest).is_ok() {
                format!("chemistry add-on {VERSION} moved from {}", src.display())
            } else {
                let part = models.join(format!("{DIR}.part"));
                fresh(&part)?;
                copy_dir(src, &part).with_context(|| format!("cannot copy {}", src.display()))?;
                take(&part, &dest)?;
                format!(
                    "chemistry add-on {VERSION} copied from {} (it could not be moved there): \
                     the original can be removed",
                    src.display()
                )
            };
            how + &aside
        }
        Some(Source::Zip(zip)) => {
            let aside = set_aside(&dest)?;
            unzip(zip, models, &dest)?;
            format!(
                "chemistry add-on {VERSION} unzipped from {}: the download can be removed{aside}",
                zip.display()
            )
        }
        None => {
            let zip = download(models)?;
            let aside = set_aside(&dest)?;
            let done = unzip(&zip, models, &dest);
            let _ = std::fs::remove_file(&zip);
            done?;
            format!(
                "chemistry add-on {VERSION} downloaded from {}{aside}",
                smiles::url()
            )
        }
    };
    Ok(format!("{msg}; chemical structures are now read as SMILES"))
}

/// Installs in the background: the message, or the error, when done (the terminal UI).
pub fn start(models: PathBuf, offer: Offer) -> Receiver<Result<String, String>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let r = install(&models, offer.source.as_ref()).map_err(|e| format!("{e:#}"));
        let _ = tx.send(r);
    });
    rx
}

/// Moves an add-on with another number (or an incomplete one) out of the way: the note for
/// the message ("" when there was none).
fn set_aside(dest: &Path) -> Result<String> {
    if !dest.exists() {
        return Ok(String::new());
    }
    let old = dest.with_file_name(format!("{DIR}.old"));
    if old.exists() {
        std::fs::remove_dir_all(&old)
            .with_context(|| format!("cannot remove {}", old.display()))?;
    }
    std::fs::rename(dest, &old).with_context(|| format!("cannot move {} aside", dest.display()))?;
    Ok(format!(
        " (the add-on it replaces is in {}, which can be removed)",
        old.display()
    ))
}

/// An empty temporary folder of okra's own (an earlier one left by an interruption goes).
fn fresh(part: &Path) -> Result<()> {
    if part.exists() {
        std::fs::remove_dir_all(part)?;
    }
    std::fs::create_dir_all(part)?;
    Ok(())
}

/// The checked temporary folder takes the add-on's place.
fn take(part: &Path, dest: &Path) -> Result<()> {
    match smiles::number(part) {
        Some(n) if n == VERSION => {}
        Some(n) => bail!("that copy is add-on {n}, not {VERSION}"),
        None => bail!("that copy lacks some of the add-on's files"),
    }
    std::fs::rename(part, dest).with_context(|| format!("cannot move into {}", dest.display()))
}

/// Unzips the archive's `molscribe/` into `dest`, through a temporary folder.
fn unzip(zip: &Path, models: &Path, dest: &Path) -> Result<()> {
    let part = models.join(format!("{DIR}.part"));
    fresh(&part)?;
    let file =
        std::fs::File::open(zip).with_context(|| format!("cannot open {}", zip.display()))?;
    let mut archive = zip::ZipArchive::new(file)
        .with_context(|| format!("{} is no zip archive", zip.display()))?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        // Names that would leave the folder are skipped.
        let Some(name) = entry.enclosed_name() else {
            continue;
        };
        let Ok(rel) = name.strip_prefix(DIR) else {
            continue;
        };
        let out = part.join(rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&out)?;
        } else {
            if let Some(p) = out.parent() {
                std::fs::create_dir_all(p)?;
            }
            let mut f = std::fs::File::create(&out)?;
            std::io::copy(&mut entry, &mut f)
                .with_context(|| format!("cannot unzip {}", zip.display()))?;
        }
    }
    take(&part, dest)
}

fn copy_dir(src: &Path, dest: &Path) -> Result<()> {
    std::fs::create_dir_all(dest)?;
    for e in std::fs::read_dir(src)? {
        let e = e?;
        let to = dest.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_dir(&e.path(), &to)?;
        } else {
            std::fs::copy(e.path(), &to)?;
        }
    }
    Ok(())
}

/// Downloads the archive with okra's number into `models` (by `curl`, as the update check):
/// its path.
fn download(models: &Path) -> Result<PathBuf> {
    let zip = models.join(smiles::archive());
    let part = models.join(format!("{}.part", smiles::archive()));
    let mut cmd = std::process::Command::new("curl");
    cmd.args(["-fsSL", "--max-time", "1800", "-o"])
        .arg(&part)
        .arg(smiles::download_url())
        .stdin(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window flashing up from the terminal UI.
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd
        .output()
        .context("cannot run curl to download the add-on")?;
    if !out.status.success() {
        let _ = std::fs::remove_file(&part);
        bail!(
            "the download from {} failed: {}",
            smiles::download_url(),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    std::fs::rename(&part, &zip)?;
    Ok(zip)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    fn addon(dir: &Path, number: Option<u32>) {
        std::fs::create_dir_all(dir).unwrap();
        for f in FILES {
            std::fs::write(dir.join(f), f).unwrap();
        }
        if let Some(n) = number {
            std::fs::write(dir.join("VERSION"), format!("{n}\n")).unwrap();
        }
    }

    fn archive(path: &Path, number: u32) {
        let mut z = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        for f in FILES {
            z.start_file(format!("{DIR}/{f}"), o).unwrap();
            z.write_all(f.as_bytes()).unwrap();
        }
        z.start_file(format!("{DIR}/VERSION"), o).unwrap();
        z.write_all(format!("{number}\n").as_bytes()).unwrap();
        z.finish().unwrap();
    }

    fn root(tag: &str) -> PathBuf {
        let r = std::env::temp_dir().join(format!("okra-addon-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&r);
        std::fs::create_dir_all(r.join("okra").join("models")).unwrap();
        r
    }

    #[test]
    fn a_folder_beside_okra_is_moved_into_models() {
        let r = root("folder");
        let models = r.join("okra").join("models");
        let places = vec![r.join("okra"), r.clone()];
        assert_eq!(find(&models, &places), None);
        // Another number: not offered.
        addon(&r.join("old").join(DIR), Some(1));
        assert_eq!(find(&models, &places), None);
        let src = r.join("okra-chem-models-2").join(DIR);
        addon(&src, Some(VERSION));
        assert_eq!(find(&models, &places), Some(Source::Folder(src.clone())));
        let msg = install(&models, Some(&Source::Folder(src.clone()))).unwrap();
        assert!(msg.contains("moved"), "{msg}");
        assert!(smiles::available(&models) && !src.exists());
        assert_eq!(find(&models, &places), None, "its own place is no copy");
        let _ = std::fs::remove_dir_all(&r);
    }

    #[test]
    fn an_archive_is_unzipped_and_another_number_set_aside() {
        let r = root("zip");
        let models = r.join("okra").join("models");
        addon(&models.join(DIR), Some(1));
        let places = vec![r.clone()];
        archive(&r.join("okra-chem-models-1.zip"), 1);
        assert_eq!(find(&models, &places), None);
        let zip = r.join(smiles::archive());
        archive(&zip, VERSION);
        assert_eq!(find(&models, &places), Some(Source::Zip(zip.clone())));
        let msg = install(&models, Some(&Source::Zip(zip.clone()))).unwrap();
        assert!(msg.contains("download can be removed"), "{msg}");
        assert!(msg.contains("molscribe.old"), "{msg}");
        assert!(smiles::available(&models) && zip.exists());
        assert_eq!(smiles::number(&models.join("molscribe.old")), Some(1));
        assert!(!models.join("molscribe.part").exists());
        let _ = std::fs::remove_dir_all(&r);
    }

    #[test]
    fn a_broken_archive_leaves_the_add_on_missing() {
        let r = root("broken");
        let models = r.join("okra").join("models");
        let zip = r.join(smiles::archive());
        std::fs::write(&zip, "no zip").unwrap();
        assert!(install(&models, Some(&Source::Zip(zip))).is_err());
        assert!(!smiles::available(&models));
        let _ = std::fs::remove_dir_all(&r);
    }
}
