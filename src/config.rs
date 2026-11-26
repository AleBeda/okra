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
    /// Terminal UI: width of the directories pane, percent (the vertical divider).
    pub split: u16,
    /// Terminal UI: height of the log pane, rows (the horizontal divider).
    pub log_height: u16,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            dirs: Vec::new(),
            cores: 0,
            language: "auto".into(),
            txt: true,
            md: false,
            md_name: MdName::Md,
            split: 40,
            log_height: 8,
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
    pub fn effective_cores(&self) -> usize {
        match self.cores {
            0 => std::thread::available_parallelism().map_or(1, |n| n.get()),
            n => n,
        }
    }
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
            split: 30,
            log_height: 12,
        };
        s.save(&p).unwrap();
        assert_eq!(Settings::load(&p).unwrap(), s);
        // Partial files keep defaults for the rest.
        std::fs::write(&p, "cores = 2\n").unwrap();
        assert_eq!(Settings::load(&p).unwrap().language, "auto");
        assert_eq!(Settings::load(&p).unwrap().split, 40);
        let _ = std::fs::remove_file(&p);
    }
}
