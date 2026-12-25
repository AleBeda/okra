//! Pages read before a quit, kept so the file resumes where it stopped (PLAN 44).
//!
//! Each page's result is saved as it is done: `<dir>/<file hash>/<key>/pNNNN.json`, and the
//! straightened page image beside it as `pNNNN.bits` (`Normalized`). The key is a hash of
//! okra's build and all that shapes a page (`Plan`), so another build or other settings read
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
        // What decides a page's result besides the file itself: the build and what the plan
        // holds. Named one by one, so that a new field of the plan is decided on here.
        let Plan {
            path,
            info,
            language,
            forced,
            kind,
            kind_evidence: _,
            sheet,
            marked_up,
            options,
        } = plan;
        // The name too: of a file wrapper's drawings document every page is a sheet.
        let name = path.file_name();
        let page = (
            name,
            &info.kinds,
            language.lang,
            forced,
            kind,
            sheet,
            marked_up,
        );
        let key = blake3::hash(
            format!("{}\n{page:?} {options:?}", crate::version::LONG_VERSION).as_bytes(),
        )
        .to_hex();
        Entry {
            dir: root.join(hash).join(&key[..16]),
        }
    }

    fn json(&self, index: usize) -> PathBuf {
        self.dir.join(format!("p{:04}.json", index + 1))
    }

    fn image(&self, index: usize) -> PathBuf {
        self.dir.join(format!("p{:04}.bits", index + 1))
    }

    /// Saves page `index`. Written to a temporary name and renamed, so a quit (`_exit`)
    /// mid-write leaves no half page. A page that can't be saved is only read again.
    pub fn save(&self, index: usize, page: &Page) {
        let _ = (|| -> anyhow::Result<()> {
            std::fs::create_dir_all(&self.dir)?;
            if let Page::Ocr(.., Some(n)) = page {
                let tmp = self.image(index).with_extension("bits.tmp");
                std::fs::write(&tmp, &n.image.data)?;
                std::fs::rename(&tmp, self.image(index))?;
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
            n.image.data = std::fs::read(self.image(index)).ok()?;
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
    use crate::pipeline::imaging::raster::PageKind;
    use crate::pipeline::imaging::{deskew, pdfwrite::Bilevel, render};
    use crate::pipeline::kind::Kind;
    use crate::pipeline::lang::{Decision, Lang};
    use crate::pipeline::layout::{Evidence, PageLayout};

    /// Pages read before a quit are not used under other conditions: `forced`, `kind`, `sheet`
    /// and `marked_up` were missing from the key.
    #[test]
    fn a_page_is_read_again_when_what_decides_it_changed() {
        let plan = Plan {
            path: "a/US123.pdf".into(),
            info: render::Info {
                kinds: vec![PageKind::Scan],
                annotated: vec![false],
            },
            language: Decision {
                lang: Lang::Eng,
                evidence: Vec::new(),
            },
            forced: false,
            kind: Kind::Patent,
            kind_evidence: String::new(),
            sheet: deskew::A4,
            marked_up: false,
            options: Default::default(),
        };
        let key = |change: &dyn Fn(&mut Plan)| {
            let mut p = plan.clone();
            change(&mut p);
            Entry::new(Path::new("pages"), "hash", &p).dir
        };
        let as_it_was = key(&|_| ());
        // Moved to another folder, or decided on other evidence: the same pages.
        assert_eq!(key(&|p| p.path = "b/US123.pdf".into()), as_it_was);
        assert_eq!(key(&|p| p.kind_evidence = "name".into()), as_it_was);
        let changes: [&dyn Fn(&mut Plan); 9] = [
            &|p| p.path = "a/drawings.pdf".into(),
            &|p| p.info.kinds = vec![PageKind::Digital],
            &|p| p.language.lang = Lang::Deu,
            &|p| p.forced = true,
            &|p| p.kind = Kind::Office,
            &|p| p.sheet = deskew::LETTER,
            &|p| p.marked_up = true,
            &|p| p.options.mermaid = true,
            &|p| p.options.critic_markup = true,
        ];
        for (i, change) in changes.iter().enumerate() {
            assert_ne!(key(change), as_it_was, "change {i}");
        }
    }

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
        let grey = image::GrayImage::from_fn(20, 10, |x, y| image::Luma([(x * 10 + y) as u8]));
        let image = Bilevel::new(&grey);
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
        std::fs::remove_file(entry.image(2)).unwrap();
        assert!(entry.load(2).is_none());
        remove(&root, "hash");
        assert!(!root.join("hash").exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
