//! Word files (`.docx`) with tracked changes (PLAN phase 16, ADR-0139): the EPO accepts
//! amended claims and descriptions as Word files, their deletions and insertions marked by
//! Word itself. They are read directly, no OCR: `word/document.xml`'s paragraphs, the text
//! inside `w:del` (deleted) and `w:ins` (inserted) exact, and the list numbers Word adds
//! itself (claims are usually numbered by it, the number not in the text) rebuilt from
//! `word/numbering.xml`. The paragraphs then go through the text writers as one page, so the
//! claim and numbering rules and the markers are those of a PDF's text.

use crate::pipeline::content::redline::Mark;
use crate::pipeline::layout::{Block, Evidence, PageLayout};
use crate::pipeline::ocr::{Line, Style, Word};
use crate::pipeline::repair::signs;
use crate::pipeline::{Summary, kind, lang, md, patent, report, txt};
use anyhow::{Context, Result};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

/// Whether `path` names a Word file okra reads.
pub fn is_docx(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("docx"))
}

/// A paragraph: its pieces of text with their marks, in order (a piece may hold several
/// words, or part of one).
pub type Para = Vec<(String, Mark)>;

/// The paragraphs of the Word file at `path`.
pub fn read(path: &Path) -> Result<Vec<Para>> {
    let file =
        std::fs::File::open(path).with_context(|| format!("cannot open {}", path.display()))?;
    let mut zip = zip::ZipArchive::new(file)
        .with_context(|| format!("{} is not a Word file (no zip)", path.display()))?;
    let mut part = |name: &str| -> Result<Option<String>> {
        let Ok(mut f) = zip.by_name(name) else {
            return Ok(None);
        };
        let mut s = String::new();
        f.read_to_string(&mut s)
            .with_context(|| format!("cannot read {name} in {}", path.display()))?;
        Ok(Some(s))
    };
    let document = part("word/document.xml")?
        .with_context(|| format!("{} has no word/document.xml", path.display()))?;
    let numbering = part("word/numbering.xml")?;
    Ok(parse(&document, numbering.as_deref()))
}

/// One level of a list: its first number, format (`decimal`, `lowerLetter` …) and text
/// (`%1.`, `(%2)`).
#[derive(Debug, Clone, Default)]
struct Level {
    start: u32,
    format: String,
    text: String,
}

/// The lists of `numbering.xml`: per list (`numId`), its levels (an `abstractNum`'s, with
/// the list's own start values).
fn lists(xml: &str) -> HashMap<String, Vec<Level>> {
    let mut abstracts: HashMap<String, Vec<Level>> = HashMap::new();
    let mut nums: HashMap<String, (String, HashMap<usize, u32>)> = HashMap::new();
    let mut reader = Reader::from_str(xml);
    let (mut abs, mut num): (Option<String>, Option<String>) = (None, None);
    let mut lvl: Option<usize> = None;
    loop {
        let ev = match reader.read_event() {
            Ok(Event::Eof) | Err(_) => break,
            Ok(ev) => ev,
        };
        match &ev {
            Event::Start(e) | Event::Empty(e) => {
                let val = attr(e, "w:val");
                match e.name().as_ref() {
                    "w:abstractNum" => abs = attr(e, "w:abstractNumId"),
                    "w:num" => num = attr(e, "w:numId"),
                    "w:lvl" | "w:lvlOverride" => {
                        lvl = attr(e, "w:ilvl").and_then(|v| v.parse().ok());
                    }
                    "w:abstractNumId" => {
                        if let (Some(n), Some(v)) = (&num, val) {
                            nums.entry(n.clone()).or_default().0 = v;
                        }
                    }
                    "w:startOverride" => {
                        if let (Some(n), Some(l), Some(v)) = (&num, lvl, val)
                            && let Ok(v) = v.parse()
                        {
                            nums.entry(n.clone()).or_default().1.insert(l, v);
                        }
                    }
                    name => {
                        if let (Some(a), Some(l), None) = (&abs, lvl, &num) {
                            let levels = abstracts.entry(a.clone()).or_default();
                            if levels.len() <= l {
                                levels.resize(
                                    l + 1,
                                    Level {
                                        start: 1,
                                        ..Default::default()
                                    },
                                );
                            }
                            let level = &mut levels[l];
                            match (name, val) {
                                ("w:start", Some(v)) => level.start = v.parse().unwrap_or(1),
                                ("w:numFmt", Some(v)) => level.format = v,
                                ("w:lvlText", Some(v)) => level.text = v,
                                _ => {}
                            }
                        }
                    }
                }
            }
            Event::End(e) => match e.name().as_ref() {
                "w:abstractNum" => abs = None,
                "w:num" => num = None,
                "w:lvl" | "w:lvlOverride" => lvl = None,
                _ => {}
            },
            _ => {}
        }
    }
    nums.into_iter()
        .filter_map(|(id, (abs, starts))| {
            let mut levels = abstracts.get(&abs)?.clone();
            for (l, s) in starts {
                if let Some(level) = levels.get_mut(l) {
                    level.start = s;
                }
            }
            Some((id, levels))
        })
        .collect()
}

fn attr(e: &BytesStart, name: &str) -> Option<String> {
    e.attributes()
        .flatten()
        .find_map(|a| (a.key.as_ref() == name).then(|| a.value.to_string()))
}

/// A list number in a level's format.
fn format_number(n: u32, format: &str) -> String {
    let roman = |mut n: u32| {
        let mut s = String::new();
        for (v, r) in [
            (1000, "m"),
            (900, "cm"),
            (500, "d"),
            (400, "cd"),
            (100, "c"),
            (90, "xc"),
            (50, "l"),
            (40, "xl"),
            (10, "x"),
            (9, "ix"),
            (5, "v"),
            (4, "iv"),
            (1, "i"),
        ] {
            while n >= v {
                s += r;
                n -= v;
            }
        }
        s
    };
    let letter = |n: u32| {
        let c = char::from(b'a' + ((n.max(1) - 1) % 26) as u8);
        c.to_string().repeat(((n.max(1) - 1) / 26 + 1) as usize)
    };
    match format {
        "lowerLetter" => letter(n),
        "upperLetter" => letter(n).to_uppercase(),
        "lowerRoman" => roman(n),
        "upperRoman" => roman(n).to_uppercase(),
        "bullet" | "none" => String::new(),
        _ => n.to_string(),
    }
}

/// The paragraphs of `document.xml`, list numbers from `numbering.xml` put in front.
pub fn parse(document: &str, numbering: Option<&str>) -> Vec<Para> {
    let lists = numbering.map(lists).unwrap_or_default();
    // Counters per list and level.
    let mut counters: HashMap<String, Vec<u32>> = HashMap::new();
    let mut out: Vec<Para> = Vec::new();
    let mut reader = Reader::from_str(document);
    reader.config_mut().trim_text(false);
    let mut para: Para = Vec::new();
    let mut num: (Option<String>, usize) = (None, 0);
    // Inside `w:ins` / `w:del` (or moves), a `w:t` / `w:delText`, a paragraph's properties
    // (whose `w:ins` / `w:del` mark the paragraph mark, not text).
    let (mut ins, mut del, mut text, mut ppr) = (0usize, 0usize, false, false);
    let mut in_rpr_of_ppr = false;
    let (mut mark_ins, mut mark_del) = (false, false);
    let push = |para: &mut Para, s: &str, m: Mark| match para.last_mut() {
        Some((t, last)) if *last == m => t.push_str(s),
        _ => para.push((s.to_string(), m)),
    };
    loop {
        let ev = match reader.read_event() {
            Ok(Event::Eof) | Err(_) => break,
            Ok(ev) => ev,
        };
        let mark = if del > 0 {
            Mark::Struck
        } else if ins > 0 {
            Mark::Underlined
        } else {
            Mark::Plain
        };
        match &ev {
            Event::Start(e) => match e.name().as_ref() {
                "w:p" => {
                    para.clear();
                    num = (None, 0);
                    (mark_ins, mark_del) = (false, false);
                }
                "w:pPr" => ppr = true,
                "w:rPr" if ppr => in_rpr_of_ppr = true,
                "w:ins" | "w:moveTo" if !ppr => ins += 1,
                "w:del" | "w:moveFrom" if !ppr => del += 1,
                "w:t" | "w:delText" => text = true,
                _ => {}
            },
            Event::Empty(e) => match e.name().as_ref() {
                "w:numId" if ppr => num.0 = attr(e, "w:val"),
                "w:ilvl" if ppr => {
                    num.1 = attr(e, "w:val").and_then(|v| v.parse().ok()).unwrap_or(0)
                }
                "w:ins" if in_rpr_of_ppr => mark_ins = true,
                "w:del" if in_rpr_of_ppr => mark_del = true,
                "w:tab" | "w:br" | "w:cr" if !ppr => push(&mut para, " ", mark),
                "w:noBreakHyphen" if !ppr => push(&mut para, "-", mark),
                _ => {}
            },
            Event::Text(t) if text => push(&mut para, &t.xml10_content(), mark),
            Event::GeneralRef(r) if text => push(
                &mut para,
                &crate::compare::xml::entity(&r.clone().into_inner()),
                mark,
            ),
            Event::End(e) => match e.name().as_ref() {
                "w:pPr" => ppr = false,
                "w:rPr" if ppr => in_rpr_of_ppr = false,
                "w:ins" | "w:moveTo" if !ppr => ins = ins.saturating_sub(1),
                "w:del" | "w:moveFrom" if !ppr => del = del.saturating_sub(1),
                "w:t" | "w:delText" => text = false,
                "w:p" => {
                    let filled: Vec<Mark> = para
                        .iter()
                        .filter(|(t, _)| !t.trim().is_empty())
                        .map(|(_, m)| *m)
                        .collect();
                    // The list number: struck with a paragraph wholly deleted, inserted
                    // with one wholly inserted (`numId` 0: no list).
                    let label = num
                        .0
                        .as_ref()
                        .filter(|id| id.as_str() != "0")
                        .and_then(|id| {
                            let levels = lists.get(id)?;
                            let l = num.1.min(levels.len().saturating_sub(1));
                            let c = counters.entry(id.clone()).or_default();
                            if c.len() < levels.len() {
                                c.resize(levels.len(), 0);
                            }
                            c[l] = if c[l] == 0 { levels[l].start } else { c[l] + 1 };
                            for v in c.iter_mut().skip(l + 1) {
                                *v = 0;
                            }
                            // A bullet is a character of a symbol font, or the letter `o`; set
                            // in by its level (`page`).
                            let mut s = match &*levels[l].format {
                                "bullet" => "  ".repeat(l) + signs::BULLET,
                                _ => levels[l].text.clone(),
                            };
                            for (k, level) in levels.iter().enumerate().take(l + 1) {
                                let n = if c[k] == 0 { level.start } else { c[k] };
                                s = s.replace(
                                    &format!("%{}", k + 1),
                                    &format_number(n, &level.format),
                                );
                            }
                            (!s.trim().is_empty()).then_some(s)
                        });
                    if !filled.is_empty() {
                        let all = |m: Mark| filled.iter().all(|&f| f == m);
                        let lm = if all(Mark::Struck) || mark_del {
                            Mark::Struck
                        } else if all(Mark::Underlined) || mark_ins {
                            Mark::Underlined
                        } else {
                            Mark::Plain
                        };
                        let mut p: Para = Vec::new();
                        if let Some(label) = label {
                            p.push((label + " ", lm));
                        }
                        p.append(&mut para);
                        out.push(p);
                    }
                    para.clear();
                }
                _ => {}
            },
            _ => {}
        }
    }
    out
}

/// A paragraph's words with their marks. A word changed in part (`re` `e` `d`, the `e`
/// inserted) is written as the old word struck and the new one inserted (`~~red~~
/// <ins>reed</ins>`): the text writers set words apart, so a word's pieces can't keep their
/// own marks.
pub fn words(para: &Para) -> Vec<(String, Mark)> {
    let mut out = Vec::new();
    // Pieces of the current word.
    let mut cur: Vec<(String, Mark)> = Vec::new();
    let flush = |cur: &mut Vec<(String, Mark)>, out: &mut Vec<(String, Mark)>| {
        if cur.is_empty() {
            return;
        }
        let first = cur[0].1;
        if cur.iter().all(|(_, m)| *m == first) {
            out.push((cur.iter().map(|(t, _)| t.as_str()).collect(), first));
        } else {
            let old: String = cur
                .iter()
                .filter(|(_, m)| *m != Mark::Underlined)
                .map(|(t, _)| t.as_str())
                .collect();
            let new: String = cur
                .iter()
                .filter(|(_, m)| *m != Mark::Struck)
                .map(|(t, _)| t.as_str())
                .collect();
            if !old.is_empty() {
                out.push((old, Mark::Struck));
            }
            if !new.is_empty() {
                out.push((new, Mark::Underlined));
            }
        }
        cur.clear();
    };
    for (text, mark) in para {
        for (i, piece) in text.split(char::is_whitespace).enumerate() {
            if i > 0 {
                flush(&mut cur, &mut out);
            }
            if !piece.is_empty() {
                cur.push((piece.to_string(), *mark));
            }
        }
    }
    flush(&mut cur, &mut out);
    out
}

/// The paragraphs as one page for the text writers: a block a paragraph, a line a block.
pub fn page(paras: &[Para]) -> PageLayout {
    let body = paras
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            let y = 100.0 * i as f32;
            let mut x = p.first().map_or(0, |(t, _)| t.len() - t.trim_start().len()) as f32 * 10.0;
            let words: Vec<Word> = words(p)
                .into_iter()
                .map(|(text, mark)| {
                    let w = 10.0 * text.chars().count() as f32;
                    let word = Word {
                        text,
                        x0: x,
                        y0: y,
                        x1: x + w,
                        y1: y + 30.0,
                        style: Style {
                            mark,
                            ..Default::default()
                        },
                    };
                    x += w + 10.0;
                    word
                })
                .collect();
            (!words.is_empty()).then(|| Block {
                listing: false,
                lines: vec![Line { words }],
                continues: false,
                column_label: None,
            })
        })
        .collect::<Vec<_>>();
    PageLayout {
        width: 10_000,
        height: (100 * paras.len().max(1)) as u32,
        body,
        removed: Vec::new(),
        header: Vec::new(),
        footer: Vec::new(),
        page_label: None,
        evidence: Evidence {
            text_page: true,
            born_digital: true,
            ..Default::default()
        },
        drawing: None,
        flowcharts: Vec::new(),
        tables: Vec::new(),
        structures: Vec::new(),
        formulas: Vec::new(),
        pictures: Vec::new(),
    }
}

/// The paragraphs' plain text (the new text: insertions kept, deletions left out), for the
/// document's kind and language.
pub fn plain(paras: &[Para]) -> String {
    paras
        .iter()
        .map(|p| {
            p.iter()
                .filter(|(_, m)| *m != Mark::Struck)
                .map(|(t, _)| t.as_str())
                .collect::<String>()
        })
        .filter(|t| !t.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// A Word file (`docx`, ADR-0153): its text files, no PDF (nothing to OCR). The paragraphs
/// with Word's tracked changes go through the text writers as one page without page markers;
/// the kind and language are decided from the file name and the new text as for a PDF's
/// page 1.
pub fn docx_text(
    path: &Path,
    output_txt: Option<&Path>,
    output_md: Option<&Path>,
    critic_markup: bool,
) -> Result<Summary> {
    let paras = read(path)?;
    let plain = plain(&paras);
    let filename = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let head: String = plain.chars().take(4000).collect();
    let (kind, kind_evidence) = kind::decide(filename, Some(&head));
    let script = {
        let count = |f: fn(char) -> bool| plain.chars().filter(|&c| f(c)).count();
        let hangul = count(|c| ('\u{AC00}'..='\u{D7A3}').contains(&c));
        let kana = count(|c| ('\u{3040}'..='\u{30FF}').contains(&c));
        let han = count(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c));
        let latin = count(|c| c.is_ascii_alphabetic());
        if hangul > latin.max(han) {
            lang::Script::Hangul
        } else if kana > 0 && kana + han > latin {
            lang::Script::Japanese
        } else if han > latin {
            lang::Script::Han
        } else {
            lang::Script::Latin
        }
    };
    let language = lang::decide(&lang::Input {
        filename,
        page1: Some(&head),
        body_script: Some(script),
        sample: Some(&plain),
    });
    let page = page(&paras);
    let contents = [txt::PageContent::Layout(&page)];
    let source = path.file_name().unwrap_or_default().to_string_lossy();
    let opts = txt::Options {
        mermaid: false,
        kind,
        critic_markup,
        paged: false,
    };
    let text = txt::render(&contents, &source, &opts);
    if let Some(p) = output_txt {
        std::fs::write(p, &text).with_context(|| format!("cannot write {}", p.display()))?;
    }
    if let Some(p) = output_md {
        std::fs::write(p, md::render(&contents, &source, &opts))
            .with_context(|| format!("cannot write {}", p.display()))?;
    }
    let numbering = if kind.patent() {
        patent::numbering::check(&text)
    } else {
        Vec::new()
    };
    Ok(Summary {
        pages: 0,
        ocr_pages: 0,
        born_digital_pages: 0,
        overlay_pages: 0,
        language,
        other_languages: Vec::new(),
        dithered_pages: 0,
        low_confidence_pages: 0,
        reread_pages: 0,
        reread_kept: 0,
        drawing_sheets: 0,
        flowcharts: 0,
        reordered_pages: 0,
        turned_pages: 0,
        signed_not_turned: 0,
        numbering,
        figures: report::figures(&text),
        details: vec![format!("Word file: {} paragraphs", paras.len())],
        kind,
        kind_evidence,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NUMBERING: &str = r#"<w:numbering xmlns:w="w">
      <w:abstractNum w:abstractNumId="3"><w:lvl w:ilvl="0"><w:start w:val="1"/><w:numFmt w:val="decimal"/><w:lvlText w:val="%1."/></w:lvl>
      <w:lvl w:ilvl="1"><w:start w:val="1"/><w:numFmt w:val="lowerLetter"/><w:lvlText w:val="(%2)"/></w:lvl></w:abstractNum>
      <w:num w:numId="7"><w:abstractNumId w:val="3"/></w:num></w:numbering>"#;

    fn p(num: Option<(u32, u32)>, runs: &str) -> String {
        let ppr = num.map_or(String::new(), |(id, l)| {
            format!(
                r#"<w:pPr><w:numPr><w:ilvl w:val="{l}"/><w:numId w:val="{id}"/></w:numPr></w:pPr>"#
            )
        });
        format!("<w:p>{ppr}{runs}</w:p>")
    }
    fn r(t: &str) -> String {
        format!(r#"<w:r><w:t xml:space="preserve">{t}</w:t></w:r>"#)
    }
    fn del(t: &str) -> String {
        format!(
            r#"<w:del w:id="1" w:author="A"><w:r><w:delText xml:space="preserve">{t}</w:delText></w:r></w:del>"#
        )
    }
    fn ins(t: &str) -> String {
        format!(r#"<w:ins w:id="2" w:author="A">{}</w:ins>"#, r(t))
    }

    #[test]
    fn bulleted_lists() {
        // Bullets of a symbol font and the letter `o`, on two levels.
        let level = |l: u32, sign: &str| {
            format!(
                r#"<w:lvl w:ilvl="{l}"><w:numFmt w:val="bullet"/><w:lvlText w:val="{sign}"/></w:lvl>"#
            )
        };
        let numbering = format!(
            r#"<w:numbering xmlns:w="w"><w:abstractNum w:abstractNumId="1">{}{}</w:abstractNum>
            <w:num w:numId="2"><w:abstractNumId w:val="1"/></w:num></w:numbering>"#,
            level(0, "\u{f0b7}"),
            level(1, "o")
        );
        let doc = format!(
            r#"<w:document xmlns:w="w"><w:body>{}{}{}{}</w:body></w:document>"#,
            p(None, &r("Features:")),
            p(Some((2, 0)), &r("a housing")),
            p(Some((2, 1)), &r("with a lid")),
            p(Some((2, 0)), &r("a hinge")),
        );
        let page = page(&parse(&doc, Some(&numbering)));
        let options = txt::Options {
            paged: false,
            ..Default::default()
        };
        let md = md::render(&[txt::PageContent::Layout(&page)], "X.docx", &options);
        assert!(md.ends_with("Features:\n\n- a housing\n\n  - with a lid\n\n- a hinge\n\n"));
    }

    #[test]
    fn tracked_changes_and_list_numbers() {
        let doc = format!(
            r#"<w:document xmlns:w="w"><w:body>{}{}{}{}</w:body></w:document>"#,
            p(
                Some((7, 0)),
                &(r("A device comprising a ") + &del("first") + &ins("second") + &r(" housing."))
            ),
            p(Some((7, 1)), &r("a hinge;")),
            p(
                Some((7, 0)),
                &del("The device of claim 1, wherein the lid is red.")
            ),
            p(
                Some((7, 0)),
                &(r("The device of claim 1, wherein the lid is ")
                    + &r("re")
                    + &ins("e")
                    + &r("d."))
            ),
        );
        let paras = parse(&doc, Some(NUMBERING));
        assert_eq!(paras.len(), 4);
        let text = |p: &Para| {
            words(p)
                .iter()
                .map(|(t, m)| match m {
                    Mark::Struck => format!("~~{t}~~"),
                    Mark::Underlined => format!("<ins>{t}</ins>"),
                    Mark::Plain => t.clone(),
                })
                .collect::<Vec<_>>()
                .join(" ")
        };
        assert_eq!(
            text(&paras[0]),
            "1. A device comprising a ~~first~~ <ins>second</ins> housing."
        );
        assert_eq!(text(&paras[1]), "(a) a hinge;");
        // A claim deleted whole: its number struck too, and it still counts.
        assert_eq!(
            text(&paras[2]),
            "~~2.~~ ~~The~~ ~~device~~ ~~of~~ ~~claim~~ ~~1,~~ ~~wherein~~ ~~the~~ ~~lid~~ ~~is~~ ~~red.~~"
        );
        // A word changed in part: the old word struck, the new one inserted.
        assert_eq!(
            text(&paras[3]),
            "3. The device of claim 1, wherein the lid is ~~red.~~ <ins>reed.</ins>"
        );
        assert_eq!(
            plain(&paras),
            "1. A device comprising a second housing.\n(a) a hinge;\n3. The device of claim 1, wherein the lid is reed."
        );
    }

    #[test]
    fn number_formats() {
        assert_eq!(format_number(4, "upperRoman"), "IV");
        assert_eq!(format_number(28, "lowerLetter"), "bb");
        assert_eq!(format_number(12, "decimal"), "12");
    }
}
