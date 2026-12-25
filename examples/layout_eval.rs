//! Layout eval harness (Phase 3): runs the layout analysis on cached OCR pages (see
//! `ocr_dump`), renders the `.txt` and compares its body text with a reference.
//!
//! Usage: cargo run --release --example layout_eval -- CACHE_DIR REFERENCE [FIRST-LAST] [--raw] [--dump] [--cjk] [--fold-case]
//!   REFERENCE  one text file (document-level) or a directory of page-aligned pNNN.txt
//!   FIRST-LAST page range (default: all cached pages)
//!   --raw      skip the layout analysis (Phase 2 behaviour), for comparison
//!   --dump     print the evidence per page and write the .txt to CACHE_DIR/../<name>.layout.txt
//!   --cjk      score characters (F1, 6-grams) instead of words (CJK; printed as wordF1/4gramF1)
//!   --fold-case  compare lower-cased (for a reference with case errors)
//!
//! Prints: word F1, word 4-gram F1 (order), paragraph-number recall, paragraph numbers at a
//! paragraph start / inside a paragraph (hypothesis vs reference count), leaked line numbers.

use okra::eval;
use okra::pipeline::layout::{self, Block, Evidence, PageLayout};
use okra::pipeline::ocr::tesseract::parse_tsv;
use okra::pipeline::txt::{self, PageContent};
use std::path::Path;

fn load(path: &Path) -> PageLayout {
    let tsv = std::fs::read_to_string(path).unwrap();
    let (size, rest) = tsv.split_once('\n').unwrap();
    let dims: Vec<u32> = size
        .trim_start_matches("#size ")
        .split(' ')
        .map(|n| n.parse().unwrap())
        .collect();
    let mut page = parse_tsv(rest, dims[0], dims[1]);
    // OCR repairs as in the pipeline (no-ops on born-digital caches in practice).
    okra::pipeline::repair::fixups::ocr(&mut page);
    if std::env::args().any(|a| a == "--raw") {
        // Phase 2: every OCR paragraph as is.
        PageLayout {
            width: page.width,
            height: page.height,
            body: page
                .paragraphs
                .into_iter()
                .map(|p| Block {
                    lines: p.lines,
                    continues: false,
                    column_label: None,
                    listing: false,
                })
                .collect(),
            removed: vec![],
            header: vec![],
            footer: vec![],
            page_label: None,
            evidence: Evidence::default(),
            drawing: None,
            flowcharts: Vec::new(),
            tables: Vec::new(),
            structures: Vec::new(),
            formulas: Vec::new(),
            pictures: Vec::new(),
        }
    } else {
        layout::analyze(&page)
    }
}

/// Body text only: the declaration line and the page and column markers removed.
fn body(text: &str) -> String {
    text.lines()
        .filter(|l| !l.starts_with("<!--") && !l.starts_with("[[claim tree]]"))
        .map(strip_markers)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Removes inline okra markers (`[[page N]]`, `[[col. N]]`, `[[claim N]]` …).
fn strip_markers(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(i) = [
        "[[page ",
        "[[cover page ",
        "[[col. ",
        "[[claim ",
        "[[drawing sheet",
        "[[formula",
        "[[section",
        "[[abstract]]",
        "[[keywords]]",
        "[[references]]",
        "[[contents]]",
        "[[epo stamp]]",
        "[[footnote]]",
        "[[code]]",
        "[[end code]]",
        "[[table]]",
        "[[end table]]",
    ]
    .iter()
    .filter_map(|m| rest.find(m))
    .min()
    {
        out += &rest[..i];
        rest = rest[i..]
            .split_once("]]")
            .map_or("", |(_, r)| r.trim_start());
    }
    out + rest
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let pos: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    let (cache, reference) = (Path::new(pos[0]), Path::new(pos[1]));
    let range = pos.get(2).map(|r| {
        let (a, b) = r.split_once('-').unwrap();
        (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap())
    });
    let dump = args.iter().any(|a| a == "--dump");

    let mut pages: Vec<usize> = std::fs::read_dir(cache)
        .unwrap()
        .filter_map(|e| {
            let name = e.unwrap().file_name().into_string().unwrap();
            name.strip_prefix('p')?.strip_suffix(".tsv")?.parse().ok()
        })
        .filter(|&n| range.is_none_or(|(a, b)| (a..=b).contains(&n)))
        .collect();
    pages.sort();

    // Physical page n is at index n - 1, so that page numbering sees the real indices.
    let last = pages.last().copied().unwrap_or(0);
    let mut all: Vec<Option<PageLayout>> = (1..=last)
        .map(|n| {
            let path = cache.join(format!("p{n:03}.tsv"));
            path.exists().then(|| load(&path))
        })
        .collect();
    let mut refs: Vec<Option<&mut PageLayout>> = all.iter_mut().map(Option::as_mut).collect();
    let reconciled = layout::reconcile(&mut refs);
    let mut layouts: Vec<PageLayout> = pages.iter().map(|&n| all[n - 1].take().unwrap()).collect();
    // As `pipeline::assemble`: misread series members (`al` among `a2`, `a3`).
    let mut words: Vec<&mut String> = layouts
        .iter_mut()
        .flat_map(|l| l.body.iter_mut().flat_map(|b| b.lines.iter_mut()))
        .flat_map(|l| l.words.iter_mut().map(|w| &mut w.text))
        .collect();
    let fixes = okra::pipeline::content::series::repair(&mut words);
    if std::env::var_os("SERIES").is_some() {
        for (was, now) in &fixes {
            eprintln!("series: {was} -> {now}");
        }
    }
    if dump {
        println!("reconciled: {reconciled:?}");
    }
    if dump {
        for (n, l) in pages.iter().zip(&layouts) {
            let e = &l.evidence;
            let bands: Vec<String> = e
                .line_numbers
                .iter()
                .map(|b| {
                    format!(
                        "x{:.0}-{:.0} n={} pitch={:.1}",
                        b.x0,
                        b.x1,
                        b.values.len(),
                        b.pitch
                    )
                })
                .collect();
            println!(
                "p{n:03} text={} label={:?} bands=[{}] header={:?} footer={:?} hanging={} splits={} cont={} cols={:?}",
                e.text_page,
                l.page_label,
                bands.join("; "),
                e.header,
                e.footer,
                e.hanging_numbers,
                e.number_splits,
                e.continuations,
                l.body
                    .iter()
                    .filter_map(|b| b.column_label)
                    .collect::<Vec<_>>(),
            );
        }
    }
    let contents: Vec<PageContent> = layouts.iter().map(PageContent::Layout).collect();
    let out = txt::render(
        &contents,
        "eval.pdf",
        &txt::Options {
            mermaid: false,
            kind: okra::pipeline::kind::Kind::Patent,
            ..Default::default()
        },
    );
    if dump {
        let name = cache.file_name().unwrap().to_string_lossy();
        std::fs::write(cache.with_file_name(format!("{name}.layout.txt")), &out).unwrap();
    }

    let ref_text = if reference.is_dir() {
        pages
            .iter()
            .filter_map(|n| std::fs::read_to_string(reference.join(format!("p{n:03}.txt"))).ok())
            // No blank line between pages, so words hyphenated across a page break are
            // rejoined, as in okra's output (ADR-0032).
            .map(|t| t.trim().to_string())
            .collect::<Vec<_>>()
            .join("\n")
    } else {
        std::fs::read_to_string(reference).unwrap()
    };
    // The reference's line-end hyphens are resolved with the same document evidence as
    // okra's (ADR-0033), else a `pdftotext` reference would turn a real compound split at a
    // line end into one word.
    let counts = okra::pipeline::repair::fixups::word_counts(ref_text.lines());
    let prep = |t: &str| {
        let t = eval::dehyphenate_keeping(t, |a, b| {
            okra::pipeline::repair::fixups::keep_hyphen(&counts, a, b, false)
        });
        eval::fold_width(&eval::fold_quotes(&t))
    };
    let (mut r, mut h) = (prep(&ref_text), prep(&body(&out)));
    // A reference with case errors (the USPTO's own OCR layer reads initial "s" as "S").
    if args.iter().any(|a| a == "--fold-case") {
        (r, h) = (r.to_lowercase(), h.to_lowercase());
    }
    // CJK: characters instead of words (spacing in OCR output is arbitrary), 6-grams of
    // characters for order.
    let cjk = args.iter().any(|a| a == "--cjk");
    let chars = |t: &str| -> String {
        let v: Vec<String> = eval::strip_whitespace(t)
            .chars()
            .map(String::from)
            .collect();
        v.join(" ")
    };
    let (words, grams) = if cjk {
        (
            eval::char_prf(&r, &h),
            eval::ngram_prf(&chars(&r), &chars(&h), 6),
        )
    } else {
        (eval::word_prf(&r, &h), eval::ngram_prf(&r, &h, 4))
    };
    let para = eval::paragraph_number_prf(&r, &h);
    let (start, mid) = eval::paragraph_number_placement(&h);
    let leaked = eval::line_number_tokens(&h).saturating_sub(eval::line_number_tokens(&r));
    println!(
        "pages={} wordF1={:.4} 4gramF1={:.4} paraR={:.4} paraStart={start}/{} paraMid={mid} lineNumLeak={leaked}",
        pages.len(),
        words.f1,
        grams.f1,
        para.recall,
        eval::paragraph_numbers(&r).len(),
    );
}
