//! The model add-ons (ADR-0170, ADR-0199, ADR-0200): models too large for the bundle, each
//! unzipped into a folder of its own in the models directory, with a number of its own, and
//! published on a release of its own. Two: chemistry (`--smiles`, `content::smiles`) and
//! formulas (`--latex`, `content::latex`), each described by an [`Addon`].
//!
//! When an add-on is wanted and the one with okra's number is missing, okra looks for a
//! downloaded copy (an unzipped folder or the archive) in its own folder, the folder above it
//! and the Downloads folder, one folder down included, and offers to install it; with none,
//! it offers to download the add-on with its number from that number's release (PLAN 51).
//! Nothing happens without the user's yes (`tui`, `main`).
//!
//! An unzipped or copied add-on goes to a temporary folder in `models` first and takes its
//! place only once its files and number are checked; an add-on already there with another
//! number is set aside (`<dir>.old`), not deleted.

use anyhow::{Context, Result, bail};
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};

/// How an add-on without a `VERSION` file is numbered: from which files it `has`.
pub type Legacy = fn(has: &dyn Fn(&str) -> bool) -> Option<u32>;

/// A model add-on.
#[derive(Debug)]
pub struct Addon {
    /// What it is for, in messages: `chemistry`, `formula`.
    pub name: &'static str,
    /// The option that wants it: `--smiles`.
    pub option: &'static str,
    /// Its folder inside the models directory.
    pub dir: &'static str,
    /// The files it must hold there (besides `VERSION`).
    pub files: &'static [&'static str],
    /// The add-on this okra reads with (its `VERSION` file).
    pub version: u32,
    /// The archive is `okra-<stem>-<version>.zip`, on the release tagged `<stem>-<version>`.
    pub stem: &'static str,
    /// The archive's size as published, for the question.
    pub size: &'static str,
    /// What the add-on does once installed, ending the message.
    pub done: &'static str,
    /// The number of an add-on without a `VERSION` file (from before the numbers), told by
    /// which files it has (`has`); None: such an add-on is not counted.
    pub legacy: Legacy,
}

/// Add-ons are told apart by their folder.
impl PartialEq for Addon {
    fn eq(&self, other: &Addon) -> bool {
        self.dir == other.dir
    }
}

impl Addon {
    /// The add-on's archive.
    pub fn archive(&self) -> String {
        format!("okra-{}-{}.zip", self.stem, self.version)
    }

    /// The release page it is downloaded from.
    pub fn url(&self) -> String {
        format!(
            "https://github.com/AleBeda/okra/releases/tag/{}-{}",
            self.stem, self.version
        )
    }

    /// The archive's download address on its release (PLAN 51).
    pub fn download_url(&self) -> String {
        format!(
            "https://github.com/AleBeda/okra/releases/download/{}-{}/{}",
            self.stem,
            self.version,
            self.archive()
        )
    }

    /// The number of the add-on in `dir` (its folder), None when files are missing.
    pub fn number(&self, dir: &Path) -> Option<u32> {
        if !self.files.iter().all(|f| dir.join(f).is_file()) {
            return None;
        }
        match std::fs::read_to_string(dir.join("VERSION")) {
            Ok(s) => s.trim().parse().ok(),
            Err(_) => (self.legacy)(&|f: &str| dir.join(f).is_file()),
        }
    }

    /// Whether the add-on is in `models`: all its files, and the number this okra reads with.
    pub fn available(&self, models: &Path) -> bool {
        self.number(&models.join(self.dir)) == Some(self.version)
    }

    /// Why the option cannot use the add-on with `models`, told so the user can fix it, one
    /// line each: what to download and where to unzip it, the folder that must hold its
    /// files, which are missing there, and a copy found where a download or an unzip often
    /// leaves it (the okra folder, a folder inside `models`, the downloads folder; the
    /// archive itself not unzipped). None when the add-on is in place.
    pub fn problem(&self, models: &Path) -> Option<Vec<String>> {
        if self.available(models) {
            return None;
        }
        let (dir, version, option, name) = (self.dir, self.version, self.option, self.name);
        let want = models.join(dir);
        let first = match self.number(&want) {
            Some(n) => format!(
                "{option} needs {name} model add-on {version}; the one in {} is add-on {n}.",
                want.display()
            ),
            None => format!("{option} needs the {name} model add-on, which is not installed."),
        };
        let mut lines = vec![
            first,
            format!(
                "Download {} from {} and unzip it into okra's models folder, {}",
                self.archive(),
                self.url(),
                models.display()
            ),
            format!(
                "so that {} holds {}.",
                want.display(),
                self.files.join(", ")
            ),
        ];
        let missing: Vec<&str> = self
            .files
            .iter()
            .filter(|f| !want.join(f).is_file())
            .copied()
            .collect();
        if want.is_dir() && !missing.is_empty() {
            lines.push(format!(
                "That folder lacks {}: unzip the archive into {} again.",
                missing.join(", "),
                models.display()
            ));
        }
        let okra_dir = models.parent().map(Path::to_path_buf);
        let downloads = downloads();
        // Folders that may hold the add-on's folder.
        let mut places: Vec<PathBuf> = Vec::new();
        for d in [
            Some(models.to_path_buf()),
            okra_dir.clone(),
            downloads.clone(),
        ]
        .into_iter()
        .flatten()
        {
            places.push(d.join(dir));
            if let Ok(entries) = std::fs::read_dir(&d) {
                places.extend(entries.flatten().map(|e| e.path().join(dir)));
            }
        }
        let prefix = format!("okra-{}", self.stem);
        if let Some(found) = places
            .iter()
            .find(|d| **d != want && self.number(d) == Some(version))
        {
            lines.push(format!(
                "A copy is in {}: move that `{dir}` folder into {}.",
                found.display(),
                models.display()
            ));
        } else if let Some(zip) = downloads
            .iter()
            .chain(okra_dir.iter())
            .filter_map(|d| std::fs::read_dir(d).ok())
            .flat_map(|e| e.flatten().map(|e| e.path()))
            .find(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with(&prefix) && n.ends_with(".zip"))
            })
        {
            lines.push(format!(
                "{} is downloaded but not unzipped: unzip it into {}.",
                zip.display(),
                models.display()
            ));
        }
        Some(lines)
    }
}

/// The user's Downloads folder.
fn downloads() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(|h| PathBuf::from(h).join("Downloads"))
}

/// A copy of the add-on found on the computer.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    /// An unzipped add-on folder.
    Folder(PathBuf),
    /// The downloaded archive.
    Zip(PathBuf),
}

/// What okra offers: to install a copy found of `addon`, or (None) to download it.
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub addon: &'static Addon,
    pub source: Option<Source>,
}

impl Offer {
    /// The question put to the user.
    pub fn question(&self, models: &Path) -> String {
        let a = self.addon;
        match &self.source {
            Some(Source::Folder(d)) => format!(
                "the {} add-on {} is in {}: move it to {}?",
                a.name,
                a.version,
                d.display(),
                models.join(a.dir).display()
            ),
            Some(Source::Zip(z)) => format!(
                "{} holds the {} add-on {}: unzip it into {}?",
                z.display(),
                a.name,
                a.version,
                models.display()
            ),
            None => format!(
                "download the {} add-on {} ({}) from {} into {}?",
                a.name,
                a.version,
                a.size,
                a.url(),
                models.display()
            ),
        }
    }
}

/// What to offer for `addon` in `models`: a copy found, else the download.
pub fn offer(addon: &'static Addon, models: &Path) -> Offer {
    Offer {
        addon,
        source: find(addon, models, &places(models)),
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
    let mut out: Vec<PathBuf> = Vec::new();
    for p in [okra, above, downloads()].into_iter().flatten() {
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// A copy with okra's number in `places` or one folder down; an unzipped folder before an
/// archive (nothing to unzip). The add-on's own place in `models` is not a copy.
fn find(addon: &Addon, models: &Path, places: &[PathBuf]) -> Option<Source> {
    let own = models.join(addon.dir);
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
        .map(|d| d.join(addon.dir))
        .find(|d| *d != own && addon.number(d) == Some(addon.version));
    if let Some(d) = folder {
        return Some(Source::Folder(d));
    }
    let prefix = format!("okra-{}", addon.stem);
    let mut zips: Vec<PathBuf> = dirs
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flat_map(|e| e.flatten().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(&prefix) && n.ends_with(".zip"))
        })
        .filter(|p| zip_number(addon, p) == Some(addon.version))
        .collect();
    // The archive named for okra's number first.
    zips.sort_by_key(|p| p.file_name() != Some(addon.archive().as_ref()));
    zips.into_iter().next().map(Source::Zip)
}

/// The number of the add-on in an archive, as `Addon::number` for a folder.
fn zip_number(addon: &Addon, path: &Path) -> Option<u32> {
    let file = std::fs::File::open(path).ok()?;
    let mut zip = zip::ZipArchive::new(file).ok()?;
    let names: Vec<String> = zip
        .file_names()
        .filter_map(|n| n.ok().map(|n| n.to_string()))
        .collect();
    let has = |f: &str| {
        let want = format!("{}/{f}", addon.dir);
        names.contains(&want)
    };
    if !addon.files.iter().all(|f| has(f)) {
        return None;
    }
    if let Ok(mut v) = zip.by_name(&format!("{}/VERSION", addon.dir)) {
        let mut s = String::new();
        v.read_to_string(&mut s).ok()?;
        return s.trim().parse().ok();
    }
    (addon.legacy)(&has)
}

/// Installs `source` of `addon` into `models` (or downloads it, for None): what the user is
/// told.
pub fn install(addon: &Addon, models: &Path, source: Option<&Source>) -> Result<String> {
    std::fs::create_dir_all(models)
        .with_context(|| format!("cannot create {}", models.display()))?;
    let dest = models.join(addon.dir);
    let (name, version) = (addon.name, addon.version);
    let msg = match source {
        Some(Source::Folder(src)) => {
            let aside = set_aside(addon, &dest)?;
            let how = if std::fs::rename(src, &dest).is_ok() {
                format!("{name} add-on {version} moved from {}", src.display())
            } else {
                let part = models.join(format!("{}.part", addon.dir));
                fresh(&part)?;
                copy_dir(src, &part).with_context(|| format!("cannot copy {}", src.display()))?;
                take(addon, &part, &dest)?;
                format!(
                    "{name} add-on {version} copied from {} (it could not be moved there): \
                     the original can be removed",
                    src.display()
                )
            };
            how + &aside
        }
        Some(Source::Zip(zip)) => {
            let aside = set_aside(addon, &dest)?;
            unzip(addon, zip, models, &dest)?;
            format!(
                "{name} add-on {version} unzipped from {}: the download can be removed{aside}",
                zip.display()
            )
        }
        None => {
            let zip = download(addon, models)?;
            let aside = set_aside(addon, &dest)?;
            let done = unzip(addon, &zip, models, &dest);
            let _ = std::fs::remove_file(&zip);
            done?;
            format!(
                "{name} add-on {version} downloaded from {}{aside}",
                addon.url()
            )
        }
    };
    Ok(format!("{msg}; {}", addon.done))
}

/// Installs in the background: the message, or the error, when done (the terminal UI).
pub fn start(models: PathBuf, offer: Offer) -> Receiver<Result<String, String>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let r = install(offer.addon, &models, offer.source.as_ref()).map_err(|e| format!("{e:#}"));
        let _ = tx.send(r);
    });
    rx
}

/// Moves an add-on with another number (or an incomplete one) out of the way: the note for
/// the message ("" when there was none).
fn set_aside(addon: &Addon, dest: &Path) -> Result<String> {
    if !dest.exists() {
        return Ok(String::new());
    }
    let old = dest.with_file_name(format!("{}.old", addon.dir));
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
fn take(addon: &Addon, part: &Path, dest: &Path) -> Result<()> {
    match addon.number(part) {
        Some(n) if n == addon.version => {}
        Some(n) => bail!("that copy is add-on {n}, not {}", addon.version),
        None => bail!("that copy lacks some of the add-on's files"),
    }
    std::fs::rename(part, dest).with_context(|| format!("cannot move into {}", dest.display()))
}

/// Unzips the archive's add-on folder into `dest`, through a temporary folder.
fn unzip(addon: &Addon, zip: &Path, models: &Path, dest: &Path) -> Result<()> {
    let part = models.join(format!("{}.part", addon.dir));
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
        let Ok(rel) = name.strip_prefix(addon.dir) else {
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
    take(addon, &part, dest)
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
fn download(addon: &Addon, models: &Path) -> Result<PathBuf> {
    let zip = models.join(addon.archive());
    let part = models.join(format!("{}.part", addon.archive()));
    let mut cmd = std::process::Command::new("curl");
    cmd.args(["-fsSL", "--max-time", "1800", "-o"])
        .arg(&part)
        .arg(addon.download_url())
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
            addon.download_url(),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    std::fs::rename(&part, &zip)?;
    Ok(zip)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::content::{latex, smiles};
    use std::io::Write as _;

    const CHEM: &Addon = &smiles::ADDON;

    fn addon(a: &Addon, dir: &Path, number: Option<u32>) {
        std::fs::create_dir_all(dir).unwrap();
        for f in a.files {
            std::fs::write(dir.join(f), f).unwrap();
        }
        if let Some(n) = number {
            std::fs::write(dir.join("VERSION"), format!("{n}\n")).unwrap();
        }
    }

    fn archive(a: &Addon, path: &Path, number: u32) {
        let mut z = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        for f in a.files {
            z.start_file(format!("{}/{f}", a.dir), o).unwrap();
            z.write_all(f.as_bytes()).unwrap();
        }
        z.start_file(format!("{}/VERSION", a.dir), o).unwrap();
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
        assert_eq!(find(CHEM, &models, &places), None);
        // Another number: not offered.
        addon(CHEM, &r.join("old").join(CHEM.dir), Some(1));
        assert_eq!(find(CHEM, &models, &places), None);
        let src = r.join("okra-chem-models-2").join(CHEM.dir);
        addon(CHEM, &src, Some(CHEM.version));
        assert_eq!(
            find(CHEM, &models, &places),
            Some(Source::Folder(src.clone()))
        );
        let msg = install(CHEM, &models, Some(&Source::Folder(src.clone()))).unwrap();
        assert!(msg.contains("moved"), "{msg}");
        assert!(CHEM.available(&models) && !src.exists());
        assert_eq!(
            find(CHEM, &models, &places),
            None,
            "its own place is no copy"
        );
        let _ = std::fs::remove_dir_all(&r);
    }

    #[test]
    fn an_archive_is_unzipped_and_another_number_set_aside() {
        let r = root("zip");
        let models = r.join("okra").join("models");
        addon(CHEM, &models.join(CHEM.dir), Some(1));
        let places = vec![r.clone()];
        archive(CHEM, &r.join("okra-chem-models-1.zip"), 1);
        assert_eq!(find(CHEM, &models, &places), None);
        let zip = r.join(CHEM.archive());
        archive(CHEM, &zip, CHEM.version);
        assert_eq!(find(CHEM, &models, &places), Some(Source::Zip(zip.clone())));
        let msg = install(CHEM, &models, Some(&Source::Zip(zip.clone()))).unwrap();
        assert!(msg.contains("download can be removed"), "{msg}");
        assert!(msg.contains("molscribe.old"), "{msg}");
        assert!(CHEM.available(&models) && zip.exists());
        assert_eq!(CHEM.number(&models.join("molscribe.old")), Some(1));
        assert!(!models.join("molscribe.part").exists());
        let _ = std::fs::remove_dir_all(&r);
    }

    #[test]
    fn a_broken_archive_leaves_the_add_on_missing() {
        let r = root("broken");
        let models = r.join("okra").join("models");
        let zip = r.join(CHEM.archive());
        std::fs::write(&zip, "no zip").unwrap();
        assert!(install(CHEM, &models, Some(&Source::Zip(zip))).is_err());
        assert!(!CHEM.available(&models));
        let _ = std::fs::remove_dir_all(&r);
    }

    #[test]
    fn the_two_add_ons_are_told_apart() {
        let r = root("two");
        let models = r.join("okra").join("models");
        let formulas = &latex::ADDON;
        let places = vec![r.clone()];
        // The chemistry archive is no formula add-on, and the other way round.
        archive(CHEM, &r.join(CHEM.archive()), CHEM.version);
        assert_eq!(find(formulas, &models, &places), None);
        let zip = r.join(formulas.archive());
        archive(formulas, &zip, formulas.version);
        assert_eq!(
            find(formulas, &models, &places),
            Some(Source::Zip(zip.clone()))
        );
        install(formulas, &models, Some(&Source::Zip(zip))).unwrap();
        assert!(formulas.available(&models) && !CHEM.available(&models));
        // Without a VERSION file a formula add-on is not counted (none came before numbers).
        let bare = r.join("bare");
        addon(formulas, &bare, None);
        assert_eq!(formulas.number(&bare), None);
        let p = formulas.problem(&r.join("elsewhere")).unwrap();
        assert!(
            p[0].starts_with("--latex needs the formula model add-on"),
            "{p:?}"
        );
        let _ = std::fs::remove_dir_all(&r);
    }
}
