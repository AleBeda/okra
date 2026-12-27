//! Settings (Phase 7): monitored directories in priority order, core cap, language, text
//! outputs. Saved as TOML in the user's config directory; command-line arguments override
//! them for the session only (ADR-0009).

use crate::pipeline::md::MdName;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Monitored directories, highest priority first.
    pub dirs: Vec<PathBuf>,
    /// Worker threads; 0 = all cores.
    pub cores: usize,
    /// `auto` or a language code (`eng`, `deu`, …).
    pub language: String,
    pub txt: bool,
    pub md: bool,
    pub md_name: MdName,
    /// Terminal UI: width of the directories pane, percent of the window (the vertical
    /// divider); fractional, so resize mode can move it by one column.
    pub split: f32,
    /// Terminal UI: height of the log pane, rows (the horizontal divider).
    pub log_height: u16,
    /// Mermaid charts in the text files: claim trees, flowcharts (ADR-0042, ADR-0068).
    pub mermaid: bool,
    /// Scanned pages straightened, cleaned and laid out on a standard sheet (ADR-0059).
    pub deskew: bool,
    /// Speed or accuracy (ADR-0106): `fast` or `accurate`.
    pub preset: crate::pipeline::Preset,
    /// Line numbers (margin, gutter) no longer text in the PDF, so a passage is selected and
    /// copied without them; born-digital PDFs are rewritten too (ADR-0107).
    pub reorder_pdf: bool,
    /// Landscape drawing sheets of born-digital PDFs and of pages with their own text over a
    /// scan turned upright with `/Rotate` (PLAN 20, ADR-0160); off by default: the PDF is
    /// rewritten (original kept). Scans turn their sheets whatever this says (ADR-0020).
    pub turn_sheets: bool,
    /// In non-patent literature, born-digital pages with a figure caption also rendered and
    /// read by OCR to find charts drawn as images (ADR-0147): slow, few charts, off by default.
    /// Advanced, rarely needed (ADR-0171): key `f` in the settings.
    pub npl_figure_charts: bool,
    /// Chemical structures drawn on scanned pages of patents read as SMILES (ADR-0170), with
    /// the chemistry model add-on in the models directory: about 0.2 s a structure, the model
    /// in memory while needed. Advanced, rarely needed (ADR-0171): key `S` in the settings.
    pub smiles: bool,
    /// Lone display formulas on scanned pages read as LaTeX (PLAN 41, ADR-0203), with the
    /// formula model add-on in the models directory: about 3 s a formula, the model in
    /// memory while needed. Advanced, rarely needed (ADR-0171): key `X` in the settings.
    pub latex: bool,
    /// Struck and inserted text of marked-up documents as CriticMarkup (`{--…--}`,
    /// `{++…++}`) instead of `~~…~~` and `<ins>…</ins>` (ADR-0139). Advanced, rarely needed
    /// (ADR-0171): key `K` in the settings.
    pub critic_markup: bool,
    /// Folders reached through links in a watched directory (Finder aliases, Windows
    /// shortcuts, symbolic links, junctions) watched too, as entries of their own, not saved
    /// (PLAN 45). On by default; advanced (ADR-0171): key `L` in the settings.
    pub follow_links: bool,
    /// A folder's collections stitched by its recipes once its documents are converted
    /// (PLAN 39). Off by default; advanced (ADR-0171): key `A` in the settings.
    pub auto_stitch: bool,
    /// With `auto_stitch`: the texts that went into a collection moved to `STITCHED`, to
    /// keep crowded folders tidy. Off by default; advanced: key `E` in the settings.
    pub set_aside_stitched: bool,
    /// Once a day, ask GitHub for the latest release and say when a newer one is out
    /// (PLAN 46). Off by default: no network activity unless the user turns it on;
    /// advanced: key `U` in the settings.
    pub check_updates: bool,
    /// The per-file log (owner): `off`, `summary` or `detail`; written to `log_dir`.
    pub log: crate::job::LogLevel,
    /// Where the per-file logs go (`LOGS` inside the input file's folder by default).
    pub log_dir: String,
    /// Terminal UI: the window size (columns, rows) at the last quit, asked for at the next
    /// start; 0 = none saved yet (ADR-0044).
    pub window_cols: u16,
    pub window_rows: u16,
    /// Where the outputs go (ADR-0069): `""` is the input file's folder, a relative path is
    /// relative to it.
    pub pdf_dir: String,
    pub orig_dir: String,
    pub txt_dir: String,
    pub md_dir: String,
    /// Where the folder chooser opens (owner): the parent folder of the last directory
    /// added, kept when that directory is removed again; `""` = none yet.
    pub browse_dir: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            dirs: Vec::new(),
            cores: 0,
            language: "auto".into(),
            txt: true,
            md: true,
            md_name: MdName::Md,
            split: 40.0,
            log_height: 8,
            mermaid: false,
            deskew: true,
            preset: crate::pipeline::Preset::Fast,
            reorder_pdf: false,
            turn_sheets: false,
            npl_figure_charts: false,
            smiles: false,
            latex: false,
            critic_markup: false,
            follow_links: true,
            auto_stitch: false,
            set_aside_stitched: false,
            check_updates: false,
            log: crate::job::LogLevel::Off,
            log_dir: crate::job::LOGS.into(),
            window_cols: 0,
            window_rows: 0,
            pdf_dir: String::new(),
            orig_dir: crate::job::ORIGINALS.into(),
            txt_dir: String::new(),
            md_dir: String::new(),
            browse_dir: String::new(),
        }
    }
}

impl Settings {
    /// Reads `path`; missing file → defaults.
    pub fn load(path: &Path) -> Result<Settings> {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                toml::from_str(&text).with_context(|| format!("bad settings in {}", path.display()))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
            Err(e) => Err(e).with_context(|| format!("cannot read {}", path.display())),
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, toml::to_string_pretty(self)?)
            .with_context(|| format!("cannot write {}", path.display()))
    }

    /// The core cap to use (0 → all cores).
    /// The cores to use: all for 0, never more than the machine has.
    pub fn effective_cores(&self) -> usize {
        match self.cores {
            0 => available_cores(),
            n => n.min(available_cores()),
        }
    }
}

/// The machine's cores (logical processors).
pub fn available_cores() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get())
}

/// `okra/<file>` in the user's config directory (macOS `~/Library/Application Support`,
/// Windows `%APPDATA%`, else `$XDG_CONFIG_HOME` or `~/.config`).
pub fn config_file(file: &str) -> Option<PathBuf> {
    let env = |v: &str| std::env::var_os(v).map(PathBuf::from);
    let base = if cfg!(windows) {
        env("APPDATA")
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        env("XDG_CONFIG_HOME").or_else(|| env("HOME").map(|h| h.join(".config")))
    };
    Some(base?.join("okra").join(file))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cores_never_exceed_the_machine() {
        let all = available_cores();
        let s = |cores| Settings {
            cores,
            ..Settings::default()
        };
        assert_eq!(s(0).effective_cores(), all);
        assert_eq!(s(1).effective_cores(), 1);
        assert_eq!(s(all + 50).effective_cores(), all);
    }

    #[test]
    fn round_trip_and_defaults() {
        let p = std::env::temp_dir().join(format!("okra-settings-{}.toml", std::process::id()));
        let _ = std::fs::remove_file(&p);
        assert_eq!(Settings::load(&p).unwrap(), Settings::default());
        let s = Settings {
            dirs: vec!["/a".into(), "/b".into()],
            cores: 4,
            language: "deu".into(),
            txt: false,
            md: true,
            md_name: MdName::UnderscoreMdTxt,
            split: 30.0,
            log_height: 12,
            mermaid: true,
            deskew: true,
            preset: crate::pipeline::Preset::Accurate,
            reorder_pdf: true,
            turn_sheets: true,
            npl_figure_charts: true,
            smiles: true,
            latex: true,
            critic_markup: true,
            follow_links: false,
            auto_stitch: true,
            set_aside_stitched: true,
            check_updates: true,
            log: crate::job::LogLevel::Detail,
            log_dir: "logs".into(),
            window_cols: 120,
            window_rows: 40,
            pdf_dir: "/out".into(),
            orig_dir: "ORIGINALS".into(),
            txt_dir: "text".into(),
            md_dir: String::new(),
            browse_dir: "/a".into(),
        };
        s.save(&p).unwrap();
        assert_eq!(Settings::load(&p).unwrap(), s);
        // Partial files keep defaults for the rest.
        std::fs::write(&p, "cores = 2\n").unwrap();
        assert_eq!(Settings::load(&p).unwrap().language, "auto");
        assert_eq!(Settings::load(&p).unwrap().split, 40.0);
        let _ = std::fs::remove_file(&p);
    }
}
