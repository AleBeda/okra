//! Pages read before a quit, kept so the file resumes where it stopped (PLAN 44).
//!
//! Each page's result is saved as it is done: `<dir>/<file hash>/<key>/pNNNN.json`, and the
//! straightened page image beside it as `pNNNN.png` (`Normalized`). The key is a hash of
//! okra's build and the options that shape a page, so another build or other settings read
//! the page again. The file's entry goes when the file is written, given up or dismissed;
//! entries untouched for `KEEP` are removed at start (a file deleted half-done).

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::pipeline::{Page, Plan};

/// Saved pages of a file not seen again for this long are removed.
pub const KEEP: Duration = Duration::from_secs(30 * 24 * 3600);

/// The folder of saved pages, beside the state database.
pub fn dir(state: &Path) -> PathBuf {
    state
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("pages")
}

/// Where one file's pages are saved, for one build and one set of options.
#[derive(Debug, Clone)]
pub struct Entry {
    dir: PathBuf,
}

impl Entry {
    pub fn new(root: &Path, hash: &str, plan: &Plan) -> Entry {
        // What decides a page's result besides the file itself: the build and the plan's
        // switches and language (`Plan`'s `Debug` holds them all, the page kinds too).
        let key = blake3::hash(
            format!(
                "{}\n{:?} {:?} {} {:?} {} {} {} {} {} {} {}",
                crate::version::LONG_VERSION,
                plan.language.lang,
                plan.info.kinds,
                plan.mermaid,
                plan.preset,
                plan.deskew,
                plan.reorder_pdf,
                plan.turn_sheets,
                plan.npl_figure_charts,
                plan.smiles,
                plan.latex,
                plan.critic_markup,
            )
            .as_bytes(),
        )
        .to_hex();
        Entry {
            dir: root.join(hash).join(&key[..16]),
        }
    }

    fn json(&self, index: usize) -> PathBuf {
        self.dir.join(format!("p{:04}.json", index + 1))
    }

    fn png(&self, index: usize) -> PathBuf {
        self.dir.join(format!("p{:04}.png", index + 1))
    }

    /// Saves page `index`. Written to a temporary name and renamed, so a quit (`_exit`)
    /// mid-write leaves no half page. A page that can't be saved is only read again.
    pub fn save(&self, index: usize, page: &Page) {
        let _ = (|| -> anyhow::Result<()> {
            std::fs::create_dir_all(&self.dir)?;
            if let Page::Ocr(.., Some(n)) = page {
                let tmp = self.png(index).with_extension("png.tmp");
                n.image.save_with_format(&tmp, image::ImageFormat::Png)?;
                std::fs::rename(&tmp, self.png(index))?;
            }
            let tmp = self.json(index).with_extension("json.tmp");
            std::fs::write(&tmp, serde_json::to_vec(page)?)?;
            std::fs::rename(&tmp, self.json(index))?;
            Ok(())
        })();
    }

    /// Page `index` as saved, if it was.
    pub fn load(&self, index: usize) -> Option<Page> {
        let bytes = std::fs::read(self.json(index)).ok()?;
        let mut page: Page = serde_json::from_slice(&bytes).ok()?;
        if let Page::Ocr(.., Some(n)) = &mut page {
            n.image = image::open(self.png(index)).ok()?.into_luma8();
        }
        Some(page)
    }
}

/// Removes the saved pages of the file with this hash (every build's and option set's).
pub fn remove(root: &Path, hash: &str) {
    let _ = std::fs::remove_dir_all(root.join(hash));
}

/// Removes the saved pages of files last touched more than `KEEP` ago.
pub fn prune(root: &Path) {
    let Ok(dirs) = std::fs::read_dir(root) else {
        return;
    };
    for d in dirs.flatten() {
        let newest = std::fs::read_dir(d.path())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|k| k.metadata().and_then(|m| m.modified()).ok())
            .chain(d.metadata().and_then(|m| m.modified()).ok())
            .max();
        if newest.is_some_and(|t| t.elapsed().is_ok_and(|e| e > KEEP)) {
            let _ = std::fs::remove_dir_all(d.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::Normalized;
    use crate::pipeline::lang::Lang;
    use crate::pipeline::layout::{Evidence, PageLayout};

    #[test]
    fn a_page_comes_back_with_its_straightened_image() {
        let root = std::env::temp_dir().join(format!("okra-resume-{}", std::process::id()));
        let entry = Entry {
            dir: root.join("hash").join("key"),
        };
        let layout = PageLayout {
            width: 20,
            height: 10,
            body: Vec::new(),
            removed: Vec::new(),
            header: Vec::new(),
            footer: Vec::new(),
            page_label: None,
            evidence: Evidence {
                text_page: true,
                ..Default::default()
            },
            drawing: None,
            flowcharts: vec!["flowchart TD".into()],
            tables: Vec::new(),
            structures: Vec::new(),
            formulas: Vec::new(),
            pictures: Vec::new(),
        };
        let image = image::GrayImage::from_fn(20, 10, |x, y| image::Luma([(x * 10 + y) as u8]));
        let page = Page::Ocr(
            layout.clone(),
            Lang::Jpn,
            None,
            Some(Box::new(Normalized {
                image: image.clone(),
                size: (595.0, 842.0),
            })),
        );
        assert!(entry.load(2).is_none());
        entry.save(2, &page);
        let Some(Page::Ocr(l, lang, None, Some(n))) = entry.load(2) else {
            panic!("not saved as it was");
        };
        assert_eq!((l, lang, n.size), (layout, Lang::Jpn, (595.0, 842.0)));
        assert_eq!(n.image, image);
        // Without its image the page is read again, not written without it.
        std::fs::remove_file(entry.png(2)).unwrap();
        assert!(entry.load(2).is_none());
        remove(&root, "hash");
        assert!(!root.join("hash").exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
