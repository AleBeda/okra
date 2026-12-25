//! The render service (ADR-0030): one thread owns pdfium and keeps recently used documents
//! open, because pdfium documents can't move between threads. Workers send requests and
//! wait for the reply; the handle is cheap to clone and can be shared by all workers.

use crate::pipeline::layout::digital::Glyph;
use crate::pipeline::{DPI, imaging::raster, imaging::raster::PageKind};
use anyhow::{Context, Result, anyhow};
use image::GrayImage;
use pdfium_render::prelude::{PdfDocument, Pdfium};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::mpsc::{self, Receiver, Sender};

/// Documents kept open (a few files in flight per worker).
const OPEN_DOCUMENTS: usize = 16;

/// Page count and kinds of a document.
#[derive(Debug, Clone, PartialEq)]
pub struct Info {
    /// Per page: born-digital, scan, or scan with a text overlay (ADR-0015, ADR-0037).
    pub kinds: Vec<PageKind>,
    /// Per page: it carries annotations (highlights, stamps, comments). Such a page keeps
    /// its box and orientation: the annotations were placed on it as it is (PLAN 30).
    pub annotated: Vec<bool>,
}

impl Info {
    pub fn pages(&self) -> usize {
        self.kinds.len()
    }
}

type Reply<T> = Sender<Result<T, String>>;

enum Request {
    Info(PathBuf, Reply<Info>),
    Image(PathBuf, usize, Reply<GrayImage>),
    ScanImage(PathBuf, usize, u32, Reply<GrayImage>),
    Marks(PathBuf, usize, Reply<Vec<[f32; 4]>>),
    Rules(PathBuf, usize, Reply<Vec<[f32; 4]>>),
    Pictures(PathBuf, usize, Reply<Vec<[f32; 4]>>),
    Paths(
        PathBuf,
        usize,
        Reply<Vec<crate::pipeline::content::vflow::VPath>>,
    ),
    TextMasks(PathBuf, usize, Reply<Vec<raster::TextMask>>),
    NumberMasks(PathBuf, usize, Vec<[f32; 4]>, Reply<Vec<raster::TextMask>>),
    Glyphs(PathBuf, usize, Reply<(Vec<Glyph>, u32, u32)>),
    Text(PathBuf, usize, Reply<String>),
    Close(PathBuf),
}

#[derive(Clone)]
pub struct Render {
    tx: Sender<Request>,
}

impl Render {
    /// The process's render service, started on first use (binds pdfium, which can be bound
    /// only once per process; fails if the library isn't found). Later calls share it.
    pub fn start() -> Result<Render> {
        static SERVICE: OnceLock<Result<Render, String>> = OnceLock::new();
        SERVICE
            .get_or_init(|| Render::spawn().map_err(|e| format!("{e:#}")))
            .clone()
            .map_err(|e| anyhow!(e))
    }

    fn spawn() -> Result<Render> {
        let (tx, rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("render".into())
            .spawn(move || serve(rx, ready_tx))?;
        ready_rx
            .recv()
            .context("render thread ended")?
            .map_err(|e| anyhow!(e))?;
        Ok(Render { tx })
    }

    fn ask<T>(&self, make: impl FnOnce(Reply<T>) -> Request) -> Result<T> {
        let (tx, rx) = mpsc::channel();
        self.tx
            .send(make(tx))
            .map_err(|_| anyhow!("render thread ended"))?;
        rx.recv()
            .map_err(|_| anyhow!("render thread ended"))?
            .map_err(|e| anyhow!(e))
    }

    pub fn info(&self, path: &Path) -> Result<Info> {
        self.ask(|r| Request::Info(path.into(), r))
    }

    /// Page `index` (0-based) as 8-bit grayscale at `DPI`.
    pub fn image(&self, path: &Path, index: usize) -> Result<GrayImage> {
        self.ask(|r| Request::Image(path.into(), index, r))
    }

    /// Page `index` without its text and editing marks (an overlay page's scan), as `image`.
    pub fn scan_image(&self, path: &Path, index: usize) -> Result<GrayImage> {
        self.scan_image_at(path, index, DPI)
    }

    /// `scan_image` at `dpi` (drawings shrunk to a quarter page are read at twice the
    /// resolution).
    pub fn scan_image_at(&self, path: &Path, index: usize, dpi: u32) -> Result<GrayImage> {
        self.ask(|r| Request::ScanImage(path.into(), index, dpi, r))
    }

    /// Page `index`'s visible text as stencils (`raster::text_masks`).
    pub fn text_masks(&self, path: &Path, index: usize) -> Result<Vec<raster::TextMask>> {
        self.ask(|r| Request::TextMasks(path.into(), index, r))
    }

    /// Stencils of the printed line numbers at `boxes` (ADR-0107, `raster::number_masks`).
    pub fn number_masks(
        &self,
        path: &Path,
        index: usize,
        boxes: Vec<[f32; 4]>,
    ) -> Result<Vec<raster::TextMask>> {
        self.ask(|r| Request::NumberMasks(path.into(), index, boxes, r))
    }

    /// Boxes of page `index`'s edit marks drawn as text (`raster::mark_boxes`).
    pub fn marks(&self, path: &Path, index: usize) -> Result<Vec<[f32; 4]>> {
        self.ask(|r| Request::Marks(path.into(), index, r))
    }

    /// Table rules of page `index` as pixel boxes (`raster::rules`).
    pub fn rules(&self, path: &Path, index: usize) -> Result<Vec<[f32; 4]>> {
        self.ask(|r| Request::Rules(path.into(), index, r))
    }

    /// Pictures of page `index` as pixel boxes (`raster::pictures`).
    pub fn pictures(&self, path: &Path, index: usize) -> Result<Vec<[f32; 4]>> {
        self.ask(|r| Request::Pictures(path.into(), index, r))
    }

    /// The vector drawing of page `index` as subpaths in pixels (`raster::paths`).
    pub fn paths(
        &self,
        path: &Path,
        index: usize,
    ) -> Result<Vec<crate::pipeline::content::vflow::VPath>> {
        self.ask(|r| Request::Paths(path.into(), index, r))
    }

    /// The visible characters of page `index` with pixel boxes, and the image size.
    pub fn glyphs(&self, path: &Path, index: usize) -> Result<(Vec<Glyph>, u32, u32)> {
        self.ask(|r| Request::Glyphs(path.into(), index, r))
    }

    /// pdfium's text of page `index`.
    pub fn text(&self, path: &Path, index: usize) -> Result<String> {
        self.ask(|r| Request::Text(path.into(), index, r))
    }

    /// Closes the document (it is reopened on the next request).
    pub fn close(&self, path: &Path) {
        let _ = self.tx.send(Request::Close(path.into()));
    }
}

fn serve(rx: Receiver<Request>, ready: Sender<Result<(), String>>) {
    let pdfium = match raster::bind_pdfium() {
        Ok(p) => {
            let _ = ready.send(Ok(()));
            p
        }
        Err(e) => {
            let _ = ready.send(Err(format!("{e:#}")));
            return;
        }
    };
    // Most recently used last.
    let mut open: Vec<(PathBuf, PdfDocument)> = Vec::new();
    let err = |e: anyhow::Error| format!("{e:#}");
    while let Ok(req) = rx.recv() {
        match req {
            Request::Info(path, reply) => {
                let r = cached(&pdfium, &path, &mut open).map(|i| {
                    let pages = open[i].1.pages();
                    Info {
                        kinds: pages.iter().map(|p| raster::page_kind(&p)).collect(),
                        annotated: pages.iter().map(|p| !p.annotations().is_empty()).collect(),
                    }
                });
                let _ = reply.send(r.map_err(err));
            }
            Request::Image(path, index, reply) => {
                let r = cached(&pdfium, &path, &mut open).and_then(|i| {
                    let page = open[i].1.pages().get(index as i32)?;
                    raster::render_gray(&page, DPI)
                });
                let _ = reply.send(r.map_err(err));
            }
            Request::ScanImage(path, index, dpi, reply) => {
                let r = raster::render_scan_only(&pdfium, &path, index, dpi);
                let _ = reply.send(r.map_err(err));
            }
            Request::TextMasks(path, index, reply) => {
                let r = raster::text_masks(&pdfium, &path, index);
                let _ = reply.send(r.map_err(err));
            }
            Request::NumberMasks(path, index, boxes, reply) => {
                let r = raster::number_masks(&pdfium, &path, index, &boxes);
                let _ = reply.send(r.map_err(err));
            }
            Request::Marks(path, index, reply) => {
                let r = cached(&pdfium, &path, &mut open).and_then(|i| {
                    let page = open[i].1.pages().get(index as i32)?;
                    Ok(raster::mark_boxes(&page))
                });
                let _ = reply.send(r.map_err(err));
            }
            Request::Rules(path, index, reply) => {
                let r = cached(&pdfium, &path, &mut open).and_then(|i| {
                    let page = open[i].1.pages().get(index as i32)?;
                    raster::rules(&page, DPI)
                });
                let _ = reply.send(r.map_err(err));
            }
            Request::Pictures(path, index, reply) => {
                let r = cached(&pdfium, &path, &mut open).and_then(|i| {
                    let page = open[i].1.pages().get(index as i32)?;
                    raster::pictures(&page, DPI)
                });
                let _ = reply.send(r.map_err(err));
            }
            Request::Paths(path, index, reply) => {
                let r = cached(&pdfium, &path, &mut open).and_then(|i| {
                    let page = open[i].1.pages().get(index as i32)?;
                    raster::paths(&page, DPI)
                });
                let _ = reply.send(r.map_err(err));
            }
            Request::Glyphs(path, index, reply) => {
                let r = cached(&pdfium, &path, &mut open).and_then(|i| {
                    let page = open[i].1.pages().get(index as i32)?;
                    raster::glyphs(&page, DPI)
                });
                let _ = reply.send(r.map_err(err));
            }
            Request::Text(path, index, reply) => {
                let r = cached(&pdfium, &path, &mut open).and_then(|i| {
                    let page = open[i].1.pages().get(index as i32)?;
                    raster::extract_text(&page)
                });
                let _ = reply.send(r.map_err(err));
            }
            Request::Close(path) => open.retain(|(p, _)| p != &path),
        }
    }
}

/// Index in `open` of the document at `path`, opening it if needed (least recently used
/// documents are closed beyond `OPEN_DOCUMENTS`).
fn cached<'a>(
    pdfium: &'a Pdfium,
    path: &Path,
    open: &mut Vec<(PathBuf, PdfDocument<'a>)>,
) -> Result<usize> {
    if let Some(i) = open.iter().position(|(p, _)| p == path) {
        let entry = open.remove(i);
        open.push(entry);
    } else {
        if open.len() >= OPEN_DOCUMENTS {
            open.remove(0);
        }
        open.push((path.to_path_buf(), raster::open(pdfium, path)?));
    }
    Ok(open.len() - 1)
}
