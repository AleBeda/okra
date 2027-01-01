//! Parts of a scanned page read again, each with the engine or the model that suits it:
//! paragraphs in another language, CJK quotes, symbols, subscripts, sequence listings.

use crate::pipeline::engines::Engines;
use crate::pipeline::lang::{self, Lang};
use crate::pipeline::ocr::{self, PageText};
use crate::pipeline::repair::fixups;
use crate::pipeline::{DPI, Preset, repair};
use anyhow::Result;

/// Runs of words that may be CJK read by Tesseract's Latin model (`repair::cjk_quotes`), each
/// read again from its strip of the page by PaddleOCR's PP-OCRv6 recogniser in one batch; a
/// reading that is mostly CJK and sure replaces the run. Returns the runs replaced; without
/// PaddleOCR's models the page stays as it is.
pub(super) fn cjk_quotes(
    engines: &mut Engines,
    image: &image::GrayImage,
    text: &mut PageText,
) -> usize {
    use repair::cjk_quotes;
    let mut at: Vec<(usize, usize, usize, usize)> = Vec::new();
    let mut crops: Vec<image::GrayImage> = Vec::new();
    for (pi, p) in text.paragraphs.iter().enumerate() {
        // The line before ended in a run: a quote may run on.
        let mut continued = false;
        for (li, line) in p.lines.iter().enumerate() {
            let words: Vec<(&str, Option<f32>)> = line
                .words
                .iter()
                .map(|w| (w.text.as_str(), w.style.conf))
                .collect();
            let found = cjk_quotes::runs(&words, continued);
            continued = found.last().is_some_and(|&(_, b)| b == words.len());
            for (a, b) in found {
                let (x0, y0, x1, y1) = line.words[a..b]
                    .iter()
                    .fold((f32::MAX, f32::MAX, 0f32, 0f32), |r, w| {
                        (r.0.min(w.x0), r.1.min(w.y0), r.2.max(w.x1), r.3.max(w.y1))
                    });
                let pad = ((y1 - y0) * 0.3).max(4.0);
                let x = (x0 - pad).max(0.0) as u32;
                let y = (y0 - pad).max(0.0) as u32;
                let w = ((x1 + pad) as u32).min(image.width()).saturating_sub(x);
                let h = ((y1 + pad) as u32).min(image.height()).saturating_sub(y);
                if w < 10 || h < 6 {
                    continue;
                }
                at.push((pi, li, a, b));
                crops.push(image::imageops::crop_imm(image, x, y, w, h).to_image());
            }
        }
    }
    if crops.is_empty() {
        return 0;
    }
    let Ok(read) = engines.read_lines_scored(&crops, true) else {
        return 0;
    };
    let debug = std::env::var_os("OKRA_DEBUG_CJK").is_some();
    let mut changed = 0;
    // From the end of each line, so that earlier runs keep their word indices.
    let mut runs: Vec<_> = at.into_iter().zip(read).collect();
    runs.sort_by_key(|((pi, li, a, _), _)| std::cmp::Reverse((*pi, *li, *a)));
    for ((pi, li, a, b), (reading, score)) in runs {
        let line = &mut text.paragraphs[pi].lines[li];
        let ok = cjk_quotes::accept(&reading, score);
        if debug {
            let old: Vec<&str> = line.words[a..b].iter().map(|w| w.text.as_str()).collect();
            eprintln!(
                "cjk {} {score:.2}: {} | {reading}",
                if ok { "yes" } else { "no " },
                old.join(" ")
            );
        }
        if !ok {
            continue;
        }
        let (x0, y0, x1, y1) = line.words[a..b]
            .iter()
            .fold((f32::MAX, f32::MAX, 0f32, 0f32), |r, w| {
                (r.0.min(w.x0), r.1.min(w.y0), r.2.max(w.x1), r.3.max(w.y1))
            });
        let style = ocr::Style {
            conf: None,
            ..line.words[a].style
        };
        let parts: Vec<&str> = reading.split_whitespace().collect();
        let total: usize = parts.iter().map(|t| t.chars().count() + 1).sum();
        let mut x = x0;
        let new: Vec<ocr::Word> = parts
            .iter()
            .map(|t| {
                let share = (x1 - x0) * (t.chars().count() + 1) as f32 / total as f32;
                let word = ocr::Word {
                    text: (*t).to_string(),
                    x0: x,
                    y0,
                    x1: x + share,
                    y1,
                    style,
                };
                x += share;
                word
            })
            .collect();
        line.words.splice(a..b, new);
        changed += 1;
    }
    changed
}

/// The words of a page Tesseract read with doubt (`repair::doubtful`), each read again with the
/// word before and after it by PaddleOCR's Latin line recogniser, and written by that reading
/// where the neighbours agree. Without PaddleOCR's models the page stays as it is.
pub(super) fn doubtful_words(engines: &mut Engines, image: &image::GrayImage, text: &mut PageText) {
    use repair::{doubtful, superscripts};
    let chemistry = superscripts::chemistry_page(text.words().map(|w| w.text.as_str()));
    let mut found = Vec::new();
    for (pi, p) in text.paragraphs.iter().enumerate() {
        for (li, line) in p.lines.iter().enumerate() {
            // Not a word struck through or underlined: the line is in the picture. Nor a
            // chemical formula (`R®`, `CH,`), whose small numbers `formula_subscripts` reads.
            let words: Vec<(&str, Option<f32>)> = line
                .words
                .iter()
                .map(|w| {
                    let other = w.style.mark != Default::default()
                        || subscript_word(&w.text, chemistry)
                        || chemistry && superscripts::candidate(&w.text);
                    (w.text.as_str(), w.style.conf.filter(|_| !other))
                })
                .collect();
            for run in doubtful::runs(&words) {
                let around = run.start.saturating_sub(1)..(run.end + 1).min(line.words.len());
                let [x0, y0, x1, y1] = ocr::bounds(&line.words[around]).unwrap_or_default();
                let pad = 0.15 * (y1 - y0);
                let (x, y) = ((x0 - pad).max(0.0) as u32, (y0 - pad).max(0.0) as u32);
                let w = ((x1 + pad) as u32).min(image.width()).saturating_sub(x);
                let h = ((y1 + pad) as u32).min(image.height()).saturating_sub(y);
                if w >= 6 && h >= 6 {
                    found.push((pi, li, run, [x, y, w, h]));
                }
            }
        }
    }
    // Pictures of about one shape together: a batch is as wide as its widest.
    found.sort_by_key(|(.., [_, _, w, h])| 100 * w / h);
    let mut read = Vec::new();
    for batch in found.chunks(16) {
        let crops: Vec<image::GrayImage> = batch
            .iter()
            .map(|&(.., [x, y, w, h])| image::imageops::crop_imm(image, x, y, w, h).to_image())
            .collect();
        let Ok(texts) = engines.read_lines_scored(&crops, false) else {
            return;
        };
        read.extend(texts);
    }
    // From the end of each line, so that earlier runs keep their word indices.
    let mut runs: Vec<_> = found.into_iter().zip(read).collect();
    runs.sort_by_key(|((pi, li, run, _), _)| std::cmp::Reverse((*pi, *li, run.start)));
    for ((pi, li, run, _), (reading, score)) in runs {
        let words = &mut text.paragraphs[pi].lines[li].words;
        let side = |i: Option<usize>| i.and_then(|i| words.get(i)).map(|w| w.text.as_str());
        let old: Vec<&str> = words[run.clone()].iter().map(|w| w.text.as_str()).collect();
        let (before, after) = (side(run.start.checked_sub(1)), side(Some(run.end)));
        let Some(new) = doubtful::settle(before, &old, after, &reading) else {
            continue;
        };
        if std::env::var_os("OKRA_DEBUG_DOUBT").is_some() {
            eprintln!("doubt: {} | {}", old.join(" "), new.join(" "));
        }
        let style = ocr::Style {
            conf: Some(100.0 * score),
            ..words[run.start].style
        };
        if new.len() == run.len() {
            for (w, t) in words[run].iter_mut().zip(new) {
                (w.text, w.style.conf) = (t, style.conf);
            }
            continue;
        }
        // Another number of words: the run's box shared out by their lengths.
        let [x0, y0, x1, y1] = ocr::bounds(&words[run.clone()]).unwrap_or_default();
        let total: usize = new.iter().map(|t| t.chars().count() + 1).sum();
        let mut x = x0;
        let new: Vec<ocr::Word> = new
            .into_iter()
            .map(|text| {
                let share = (x1 - x0) * (text.chars().count() + 1) as f32 / total as f32;
                x += share;
                ocr::Word {
                    text,
                    x0: x - share,
                    y0,
                    x1: x,
                    y1,
                    style,
                }
            })
            .collect();
        words.splice(run, new);
    }
}

/// A formula whose subscripts may be garbled: on a chemistry page an R-group label too.
fn subscript_word(word: &str, chemistry: bool) -> bool {
    use repair::subscripts;
    subscripts::candidate(word) || chemistry && subscripts::group_label(word)
}

/// The non-prose lines of a page (`repair::spots::spot_line`) read again by PaddleOCR and
/// merged with Tesseract's words (`repair::spots::merge`). Returns the lines changed; without
/// PaddleOCR's models the page stays as it is.
pub(super) fn paddle_spots(
    engines: &mut Engines,
    image: &image::GrayImage,
    text: &mut PageText,
    preset: Preset,
) -> usize {
    use repair::spots;
    // The spot lines and their crops, read in one batch.
    let mut at: Vec<(usize, usize)> = Vec::new();
    let mut crops: Vec<image::GrayImage> = Vec::new();
    for (pi, p) in text.paragraphs.iter().enumerate() {
        for (li, line) in p.lines.iter().enumerate() {
            if !spots::spot_line(line.words.iter().map(|w| w.text.as_str())) {
                continue;
            }
            let (x0, y0, x1, y1) = line
                .words
                .iter()
                .fold((f32::MAX, f32::MAX, 0f32, 0f32), |b, w| {
                    (b.0.min(w.x0), b.1.min(w.y0), b.2.max(w.x1), b.3.max(w.y1))
                });
            let pad = ((y1 - y0) * 0.3).max(4.0);
            let x = (x0 - 2.0 * pad).max(0.0) as u32;
            let y = (y0 - pad).max(0.0) as u32;
            let w = ((x1 + 2.0 * pad) as u32)
                .min(image.width())
                .saturating_sub(x);
            let h = ((y1 + pad) as u32).min(image.height()).saturating_sub(y);
            if w < 10 || h < 6 {
                continue;
            }
            at.push((pi, li));
            crops.push(image::imageops::crop_imm(image, x, y, w, h).to_image());
        }
    }
    let Ok(read) = engines.read_lines(&crops, preset == Preset::Accurate) else {
        return 0;
    };
    let mut changed = 0;
    for ((pi, li), paddle) in at.into_iter().zip(read) {
        let line = &mut text.paragraphs[pi].lines[li];
        let paddle: Vec<String> = paddle.split_whitespace().map(str::to_string).collect();
        let tess: Vec<String> = line.words.iter().map(|w| w.text.clone()).collect();
        let Some(merged) = spots::merge(&tess, &paddle) else {
            if std::env::var_os("OKRA_DEBUG_SPOTS").is_some() {
                let why: Vec<&String> = tess.iter().filter(|t| spots::symbol_token(t)).collect();
                eprintln!("spot unchanged: {why:?}");
            }
            continue;
        };
        if std::env::var_os("OKRA_DEBUG_SPOTS").is_some() {
            eprintln!("spot: {} | {}", tess.join(" "), merged.join(" "));
        }
        if merged.len() == line.words.len() {
            for (word, t) in line.words.iter_mut().zip(merged) {
                word.text = t;
            }
        } else {
            // Another word count: the line's box shared out by the words' lengths.
            let (x0, y0, x1, y1) = line
                .words
                .iter()
                .fold((f32::MAX, f32::MAX, 0f32, 0f32), |b, w| {
                    (b.0.min(w.x0), b.1.min(w.y0), b.2.max(w.x1), b.3.max(w.y1))
                });
            let total: usize = merged.iter().map(|t| t.chars().count() + 1).sum();
            let style = line.words[0].style;
            let mut x = x0;
            line.words = merged
                .into_iter()
                .map(|t| {
                    let share = (x1 - x0) * (t.chars().count() + 1) as f32 / total as f32;
                    let word = ocr::Word {
                        text: t,
                        x0: x,
                        y0,
                        x1: x + share,
                        y1,
                        style,
                    };
                    x += share;
                    word
                })
                .collect();
        }
        changed += 1;
    }
    changed
}

/// Paragraphs of a Latin page written in another Latin language (`lang::foreign_language`),
/// each read again from its own area with that language's model; the new reading replaces
/// the paragraph when it reads as that language too. Returns the paragraphs replaced.
pub(super) fn foreign_paragraphs(
    engines: &mut Engines,
    lang: Lang,
    image: &image::GrayImage,
    text: &mut PageText,
) -> Result<usize> {
    if !lang.is_latin() {
        return Ok(0);
    }
    let mut replaced = 0;
    for para in text.paragraphs.iter_mut() {
        let plain: String = para
            .lines
            .iter()
            .map(|l| l.text())
            .collect::<Vec<_>>()
            .join(" ");
        let Some(other) = lang::foreign_language(lang, &plain) else {
            continue;
        };
        let words = para.lines.iter().flat_map(|l| &l.words);
        let (x0, y0, x1, y1) = words.fold((f32::MAX, f32::MAX, 0f32, 0f32), |b, w| {
            (b.0.min(w.x0), b.1.min(w.y0), b.2.max(w.x1), b.3.max(w.y1))
        });
        let m = 6.0;
        let x = (x0 - m).max(0.0) as u32;
        let y = (y0 - m).max(0.0) as u32;
        let w = ((x1 + m) as u32).min(image.width()).saturating_sub(x);
        let h = ((y1 + m) as u32).min(image.height()).saturating_sub(y);
        if w < 20 || h < 10 {
            continue;
        }
        let crop = image::imageops::crop_imm(image, x, y, w, h).to_image();
        let mut again = engines.recognize(other, &crop, DPI)?;
        fixups::ocr(&mut again);
        let mut lines: Vec<ocr::Line> = Vec::new();
        for p in again.paragraphs {
            for mut l in p.lines {
                for wd in &mut l.words {
                    wd.x0 += x as f32;
                    wd.x1 += x as f32;
                    wd.y0 += y as f32;
                    wd.y1 += y as f32;
                }
                lines.push(l);
            }
        }
        let new_plain: String = lines.iter().map(|l| l.text()).collect::<Vec<_>>().join(" ");
        let agrees = lang::foreign_language(lang, &new_plain) == Some(other);
        if std::env::var_os("OKRA_DEBUG_LANG").is_some() {
            eprintln!(
                "foreign paragraph ({:?} on a {:?} page, {}): {} | {}",
                other,
                lang,
                if agrees { "kept" } else { "dropped" },
                plain.chars().take(80).collect::<String>(),
                new_plain.chars().take(80).collect::<String>()
            );
        }
        if agrees && !lines.is_empty() {
            para.lines = lines;
            replaced += 1;
        }
    }
    Ok(replaced)
}

/// Puts back the subscripts of formula words OCR garbled: each lowered small glyph of a
/// candidate word read alone as a digit (`repair::subscripts`); on chemistry pages also
/// the subscripts and superscripts of R-group labels (`Rs` → `R₅`, `R%` → `R⁵`,
/// `repair::superscripts`). Returns the words changed.
pub(super) fn formula_subscripts(
    engines: &mut Engines,
    lang: Lang,
    image: &image::GrayImage,
    text: &mut PageText,
) -> Result<usize> {
    use repair::{subscripts, superscripts};
    if !lang.is_latin() {
        return Ok(0);
    }
    let chemistry = superscripts::chemistry_page(text.words().map(|w| w.text.as_str()));
    let mut changed = 0;
    for word in text.words_mut() {
        let sub = subscript_word(&word.text, chemistry);
        let sup = chemistry && superscripts::candidate(&word.text);
        if !sub && !sup {
            continue;
        }
        let (x, y) = (word.x0.max(0.0) as u32, word.y0.max(0.0) as u32);
        if x >= image.width() || y >= image.height() {
            continue;
        }
        let w = ((word.x1 - word.x0) as u32 + 1).min(image.width() - x);
        let h = ((word.y1 - word.y0) as u32 + 1).min(image.height() - y);
        let crop = image::imageops::crop_imm(image, x, y, w, h).to_image();
        let mut fixed = None;
        if sub {
            let numbers = read_numbers(engines, lang, &crop, subscripts::lowered_groups(&crop))?;
            fixed = subscripts::rewrite(&word.text, &numbers);
        }
        if fixed.is_none() && sup {
            let numbers = read_numbers(engines, lang, &crop, superscripts::raised_groups(&crop))?;
            fixed = superscripts::rewrite(&word.text, &numbers);
        }
        if let Some(fixed) = fixed {
            word.text = fixed;
            changed += 1;
        }
    }
    Ok(changed)
}

/// A page of a sequence listing (`content::sequences`, PLAN 38) read again line by line:
/// its printed lines found from the ink, each read as one line, nucleotide lines again in
/// their alphabet (`gtttttgtce` → `gtttttgtcc`), amino-acid lines in the codes' letters
/// and each word set to its code (`G?y` → `Gly`; one that is none, under a codon, to the
/// codon's amino acid), lines of position numbers in digits. Tesseract's own layout splits
/// the groups of ten into columns and runs a codon line into the amino acids under it.
/// Whether the page was one.
pub(super) fn sequence_page(
    engines: &mut Engines,
    lang: Lang,
    image: &image::GrayImage,
    text: &mut PageText,
) -> Result<bool> {
    use crate::pipeline::content::sequences::{self, AMINO, NUCLEOTIDES};
    let lines: Vec<ocr::Line> = text
        .paragraphs
        .iter()
        .flat_map(|p| p.lines.iter().cloned())
        .collect();
    // Where the claims begin on the listing's last page: only the rows above are read again,
    // the lines below kept as the page's OCR read them (laid out as text).
    let cut = sequences::claims_cut(&lines);
    if cut.is_none() && !sequences::listing_page(&lines) {
        return Ok(false);
    }
    let below = |l: &ocr::Line| {
        let n = l.words.len().max(1) as f32;
        cut.is_some_and(|c| l.words.iter().map(|w| (w.y0 + w.y1) / 2.0).sum::<f32>() / n >= c)
    };
    // Residues and numbers are Latin in any document: a CJK page's rows are read again in
    // English (its tags keep the page's own reading, below).
    let lang = if lang.is_latin() { lang } else { Lang::Eng };
    // Columns of a vertical rule left out (an ST.26 printout is a ruled table): with them
    // every pixel row has ink, and the page is one band.
    let (w, h) = image.dimensions();
    let rule: Vec<bool> = (0..w)
        .map(|x| (0..h).filter(|&y| image.get_pixel(x, y).0[0] < 128).count() * 3 > h as usize)
        .collect();
    // Rows of a horizontal rule too; both whitened in the image the rows are read from, or
    // OCR reads them as `|` and `—` among the residues.
    let across: Vec<bool> = (0..h)
        .map(|y| (0..w).filter(|&x| image.get_pixel(x, y).0[0] < 128).count() * 5 > w as usize * 4)
        .collect();
    let mut clean = image.clone();
    for (x, y, p) in clean.enumerate_pixels_mut() {
        if rule[x as usize] || across[y as usize] {
            p.0[0] = 255;
        }
    }
    let image = &clean;
    let profile: Vec<u32> = (0..h)
        .map(|y| match cut {
            Some(c) if y as f32 >= c - 2.0 => 0,
            _ => (0..w).filter(|&x| image.get_pixel(x, y).0[0] < 128).count() as u32,
        })
        .collect();
    let codes: String = {
        let mut c: Vec<char> = AMINO.iter().flat_map(|a| a.chars()).collect();
        c.sort();
        c.dedup();
        c.into_iter().collect::<String>() + " "
    };
    let mut out = Vec::new();
    let mut codons: Option<Vec<String>> = None;
    let mut last_number: Option<usize> = None;
    // The length the last heading gave (`<211> 21`, `(A) LENGTH: 21 base pairs`).
    let mut length: Option<usize> = None;
    // The row before was one of amino acids (its numbers follow).
    let mut after_amino = false;
    for (top, bottom) in sequences::bands(&profile) {
        let pad = 4;
        let y = top.saturating_sub(pad) as u32;
        let h = ((bottom + pad) as u32).min(image.height()) - y;
        let crop = image::imageops::crop_imm(image, 0, y, image.width(), h).to_image();
        // The band (or its part left of `x1`) read as one line.
        // `x1 == 0`: the cells `spaced` holds instead, read as they are.
        let spaced: std::cell::RefCell<Option<image::GrayImage>> = Default::default();
        let mut read = |alphabet: &str, x0: u32, x1: u32| -> Result<Vec<ocr::Word>> {
            if x1 == 0 {
                let Some(cells) = spaced.borrow_mut().take() else {
                    return Ok(Vec::new());
                };
                return Ok(engines
                    .line_in(lang, &cells, DPI, alphabet)?
                    .unwrap_or_default());
            }
            let part =
                image::imageops::crop_imm(&crop, x0, 0, x1.saturating_sub(x0).max(1), h).to_image();
            let mut words = engines
                .line_in(lang, &part, DPI, alphabet)?
                .unwrap_or_default();
            for w in &mut words {
                w.x0 += x0 as f32;
                w.x1 += x0 as f32;
                w.y0 += y as f32;
                w.y1 += y as f32;
            }
            Ok(words)
        };
        let width = image.width();
        let plain = read("", 0, width)?;
        // Older listings print nucleotides in capitals (`ATG TGC`): read and checked as lower
        // case, written as printed.
        let lowered = sequences::lowered(&plain);
        let capitals = !sequences::nucleotide_row(&plain)
            && sequences::nucleotide_row(&lowered)
            && sequences::capitals(sequences::residue_words(&plain));
        let words = if capitals || sequences::nucleotide_row(&plain) {
            let printed = &plain;
            let plain = if capitals { &lowered } else { &plain };
            // In capitals, with the ambiguity codes the row was read with (`CAYACYAARG`:
            // older listings and primers print them).
            let alphabet = if capitals {
                let mut a = NUCLEOTIDES.to_ascii_uppercase();
                for c in "RYKMSWBDHV".chars() {
                    if printed.iter().any(|w| w.text.contains(c)) {
                        a.push(c);
                    }
                }
                a + " "
            } else {
                format!("{NUCLEOTIDES} ")
            };
            let mut read = |x0: u32, x1: u32| -> Result<Vec<ocr::Word>> {
                let mut words = read(&alphabet, x0, x1)?;
                for w in &mut words {
                    w.text.make_ascii_lowercase();
                }
                Ok(words)
            };
            // The residues in their alphabet, left of the position number (OCR takes a `g`
            // for a `9` where digits are allowed); a group of the wrong length read alone.
            let n = sequences::residue_words(plain).len();
            // From the first group (after a label, `3-3-5 Residues`, and a table's rules).
            let first = sequences::label_words(&plain[..n]).min(n.saturating_sub(1));
            // Without a label from the page's edge: a group's box may be short of its letters.
            let start = match first {
                0 => 0,
                _ => plain
                    .get(first)
                    .map_or(0, |w| (w.x0 as u32).saturating_sub(4)),
            };
            let end = plain
                .get(n)
                .map_or(width, |w| (w.x0 as u32).saturating_sub(4));
            let mut again = read(start, end)?;
            let g = sequences::group_size(&plain[first..n]);
            // The position numbers say how many letters the row has: when they make it full,
            // its last group is whole too.
            let number: Option<usize> = plain.get(n).and_then(|w| w.text.parse().ok());
            let full = number
                .zip(last_number)
                .is_some_and(|(b, a)| b.checked_sub(a) == Some(again.len() * g));
            last_number = number.or(last_number);
            // A short sequence of the older form has no position number: its heading's length
            // (`LÄNGE: 21 Basenpaare`) says how long its one row is.
            let k = again.len();
            let whole = match (number, length) {
                (None, Some(len)) if k > 0 && (k - 1) * g < len && len <= k * g => Some(len),
                _ => None,
            };
            // The letters' pitch where the row is set in fixed-width letters: group starts
            // a group and a space apart (`a t g g t g t c a t   c c g c …`).
            let starts: Vec<f32> = again.iter().map(|w| w.x0).collect();
            let pitch = sequences::pitch(&starts, g);
            for (i, group) in again.iter_mut().enumerate() {
                let size = if i + 1 < k || full {
                    Some(g)
                } else {
                    whole.map(|len| len - (k - 1) * g)
                };
                if let Some(size) = size
                    && group.text.len() != size
                {
                    let (x0, x1) = (group.x0 as u32, group.x1 as u32);
                    if let [alone] = &read(x0.saturating_sub(6), x1 + 6)?[..]
                        && alone.text.len() == size
                    {
                        group.text = alone.text.clone();
                    } else if let Some(p) = pitch
                        && group.text.len() < size
                    {
                        // Letters set wide (OCR runs two alike into one: `cc` → `c`): the
                        // group cut into its letters' cells, set apart, read again.
                        *spaced.borrow_mut() =
                            Some(sequences::spaced_cells(&crop, group.x0, p, size));
                        let letters: String = read(0, 0)?
                            .iter()
                            .flat_map(|w| w.text.chars())
                            .collect::<String>()
                            .to_ascii_lowercase();
                        if letters.len() == size {
                            group.text = letters;
                        }
                    }
                }
            }
            let groups: Vec<String> = again.iter().map(|w| w.text.clone()).collect();
            let ok = !groups.is_empty()
                && (sequences::fits(&groups, g, whole)
                    || (whole.is_none() && again.len() == n - first));
            let mut words = printed[..first].to_vec();
            words.extend(if ok { again } else { plain[first..n].to_vec() });
            codons = (g == 3).then(|| words[first..].iter().map(|w| w.text.clone()).collect());
            if capitals {
                for w in &mut words[first..] {
                    w.text.make_ascii_uppercase();
                }
            }
            words.extend(plain[n..].iter().cloned());
            words
        } else if sequences::protein_row(&plain) {
            // One-letter codes (ST.26): read again in their alphabet between the row's label
            // (`3-1-5 Residues`) and its position number, a group of the wrong length alone.
            let n = sequences::residue_words(&plain).len();
            let first = sequences::label_words(&plain[..n]).min(n.saturating_sub(1));
            let k = n - first;
            let number: Option<usize> = plain.get(n).and_then(|w| w.text.parse().ok());
            // As many letters as the numbers say: from the row before, or the first row's own.
            let expected = number.and_then(|b| {
                let since = last_number.and_then(|a| b.checked_sub(a));
                [since, Some(b)]
                    .into_iter()
                    .flatten()
                    .find(|&len| k > 0 && (k - 1) * 10 < len && len <= k * 10)
            });
            last_number = number.or(last_number);
            let x0 = (plain[first].x0 as u32).saturating_sub(4);
            let end = plain
                .get(n)
                .map_or(width, |w| (w.x0 as u32).saturating_sub(4));
            // Without the rare `O` and `U` (pyrrolysine, selenocysteine): OCR's `Q` read as `O`.
            let alphabet: String = sequences::PROTEIN
                .chars()
                .filter(|c| !"OU".contains(*c))
                .chain([' '])
                .collect();
            let mut again = read(&alphabet, x0, end)?;
            if again.len() == k {
                for (i, group) in again.iter_mut().enumerate() {
                    let size = if i + 1 < k {
                        Some(10)
                    } else {
                        expected.map(|len| len - (k - 1) * 10)
                    };
                    if let Some(size) = size
                        && group.text.len() != size
                    {
                        let (a, b) = (group.x0 as u32, group.x1 as u32);
                        if let [alone] = &read(&alphabet, a.saturating_sub(6), b + 6)?[..]
                            && alone.text.len() == size
                        {
                            group.text = alone.text.clone();
                        }
                    }
                }
            }
            let letters: usize = again.iter().map(|w| w.text.len()).sum();
            let ok = again.len() == k
                && again[..k.saturating_sub(1)]
                    .iter()
                    .all(|w| w.text.len() == 10)
                && expected.is_none_or(|len| letters == len);
            let mut words = plain[..first].to_vec();
            words.extend(if ok { again } else { plain[first..n].to_vec() });
            words.extend(plain[n..].iter().cloned());
            words
        } else if sequences::amino_row(&plain) {
            let again = read(&codes, 0, width)?;
            // The read in the codes' letters if it found as many words, or as many as the
            // codons above.
            // More words than codons above: those that stand for no code go.
            let again: Vec<ocr::Word> = match &codons {
                Some(c) if again.len() > c.len() => again
                    .into_iter()
                    .filter(|w| sequences::amino(&w.text).is_some())
                    .collect(),
                _ => again,
            };
            let mut words = match &codons {
                Some(c) if again.len() == c.len() => again,
                Some(c) if plain.len() == c.len() => plain,
                _ if again.len() >= plain.len() => again,
                _ => plain,
            };
            for (k, w) in words.iter_mut().enumerate() {
                let code = sequences::amino(&w.text).or_else(|| {
                    codons
                        .as_ref()
                        .and_then(|c| sequences::translate(c.get(k)?))
                });
                if let Some(code) = code {
                    w.text = code.to_string();
                }
            }
            codons = None;
            words
        } else if sequences::number_row(&plain) {
            let again = read("0123456789 ", 0, width)?;
            let mut numbers: Vec<ocr::Word> = again
                .into_iter()
                .filter(|w| !w.text.is_empty() && w.text.chars().all(|c| c.is_ascii_digit()))
                .collect();
            // Under amino acids, evenly spaced (none lost): they run in fives.
            let gaps: Vec<f32> = numbers.windows(2).map(|p| p[1].x0 - p[0].x0).collect();
            let even = gaps.iter().copied().fold(f32::MAX, f32::min) * 1.5
                >= gaps.iter().copied().fold(0.0, f32::max);
            if after_amino && even && numbers.len() >= 2 {
                let values: Vec<usize> =
                    numbers.iter().filter_map(|w| w.text.parse().ok()).collect();
                if values.len() == numbers.len()
                    && let Some(fixed) = sequences::protein_numbers(&values)
                {
                    for (w, v) in numbers.iter_mut().zip(fixed) {
                        w.text = v.to_string();
                    }
                }
            }
            numbers
        } else {
            // Any other row (tags, headings) as the page's OCR read it: its running header
            // read right (removed later), a band of specks or a stamp no line (TW 202014437 A
            // p. 90).
            let mut ocr: Vec<ocr::Word> = lines
                .iter()
                .flat_map(|l| &l.words)
                .filter(|w| (top..=bottom).contains(&(((w.y0 + w.y1) / 2.0) as usize)))
                .cloned()
                .collect();
            ocr.sort_by(|a, b| a.x0.total_cmp(&b.x0));
            let heading = ocr::Line { words: ocr.clone() };
            if let Some(len) = sequences::heading_length(&heading).or_else(|| match &ocr[..] {
                [t, n, ..] if t.text == "<211>" => n.text.parse().ok(),
                _ => None,
            }) {
                length = Some(len);
            }
            ocr
        };
        after_amino = sequences::amino_row(&words);
        if !words.is_empty() {
            out.push(ocr::Line { words });
        }
    }
    let mut paragraphs = vec![ocr::Paragraph { lines: out }];
    paragraphs.extend(text.paragraphs.iter().filter_map(|p| {
        let lines: Vec<ocr::Line> = p.lines.iter().filter(|l| below(l)).cloned().collect();
        (!lines.is_empty()).then_some(ocr::Paragraph { lines })
    }));
    text.paragraphs = paragraphs;
    Ok(true)
}

/// The numbers of a word's small glyph groups, each glyph read alone as a digit at a few
/// enlargements; empty if any glyph is in doubt (the word then stays as OCR read it).
fn read_numbers(
    engines: &mut Engines,
    lang: Lang,
    crop: &image::GrayImage,
    groups: Vec<Vec<repair::subscripts::Glyph>>,
) -> Result<Vec<String>> {
    use repair::subscripts;
    let mut numbers = Vec::new();
    for group in groups {
        let mut number = String::new();
        for glyph in group {
            let mut reads = Vec::new();
            for k in subscripts::SCALES {
                let img = subscripts::glyph_image(crop, glyph, k);
                reads.push(engines.digit(lang, &img, DPI)?);
            }
            match subscripts::accept(&reads) {
                Some(d) => number.push(d),
                None => return Ok(Vec::new()),
            }
        }
        numbers.push(number);
    }
    Ok(numbers)
}
