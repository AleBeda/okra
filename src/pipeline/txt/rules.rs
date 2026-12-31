//! Rules on the finished paragraphs: a patent's numbered paragraphs and claims, its
//! embodiments and front-page fields, an office communication's sections, an NPL text's
//! run-in headings.

use super::{MARK, Marker, Options, PageContent, Paragraph, marks, visible_text};
use crate::pipeline::content::{communications, sections};
use crate::pipeline::kind::Kind;
use crate::pipeline::patent::{claims, embodiments};

/// The rules for a document of this kind.
pub(super) fn apply(out: &mut Vec<Paragraph>, pages: &[PageContent], opts: &Options) {
    if opts.kind.npl() {
        tag_run_in(out);
    }
    // Paragraphs of pages that carry an office form number (a communication's or form's
    // pages in a bundle, a cover form) are left by the patent rules: marked to skip while
    // they run (owner).
    let office_pages: Vec<bool> = pages
        .iter()
        .map(|p| matches!(p, PageContent::Layout(l) if l.evidence.form.is_some()))
        .collect();
    if office_pages.iter().any(|&o| o) {
        let mut page = 0usize;
        for p in out.iter_mut() {
            // The page a paragraph starts on: its leading page marker, else the page before.
            let leading =
                p.text.starts_with(MARK) && matches!(p.markers.first(), Some(Marker::Page(_)));
            let pages_in = p
                .markers
                .iter()
                .filter(|m| matches!(m, Marker::Page(_)))
                .count();
            let start = if leading {
                page
            } else {
                page.saturating_sub(1)
            };
            if office_pages.get(start).copied().unwrap_or(false) && !p.raw {
                p.office = true;
                p.raw = true;
            }
            page += pages_in;
        }
    }
    // An office or party document with a claims heading (a reply carrying amended claims:
    // `Claims 1. A … (paragraphs [0322]-[0325])`, WOREPLY) gets the claim rules only; a
    // communication's numbered points have no such heading.
    let claims_heading = opts.kind == Kind::Office
        && out
            .iter()
            .any(|p| !p.raw && claims::is_heading(&visible_text(&p.text)));
    if claims_heading {
        join_lone_labels(out);
        split_run_together_claims(out);
        tag_claims(out, opts.mermaid);
    }
    if opts.kind.patent() {
        join_cited_paragraphs(out);
        join_lone_labels(out);
        restore_label_brackets(out);
        split_damaged_labels(out);
        split_run_together_claims(out);
        split_trailing_headlines(out);
        tag_claims(out, opts.mermaid);
        tag_embodiments(out);
        tag_inid(out);
    }
    for p in out.iter_mut().filter(|p| p.office) {
        p.raw = false;
    }
    if opts.kind == Kind::Office || out.iter().any(|p| p.office) {
        communication_sections(out, opts.kind == Kind::Office);
    }
}

/// An office communication's sections (PLAN 25, `communications`): a heading run into its
/// section and the next one split into paragraphs of their own, a section number that lost
/// its dot read again from its neighbours. `all`: the whole document is an office document;
/// otherwise only the paragraphs of its office pages.
fn communication_sections(paragraphs: &mut Vec<Paragraph>, all: bool) {
    let eligible = |p: &Paragraph| !p.raw && (all || p.office);
    // Leading markers (a page marker) and spaces: their length in bytes.
    let lead = |t: &str| {
        t.len()
            - t.trim_start_matches(|c: char| c == MARK || c.is_whitespace())
                .len()
    };
    let mut i = 0;
    while i < paragraphs.len() {
        let cuts = if eligible(&paragraphs[i]) {
            communications::run_in(&paragraphs[i].text, lead(&paragraphs[i].text))
        } else {
            Vec::new()
        };
        if cuts.is_empty() {
            i += 1;
            continue;
        }
        let p = paragraphs.remove(i);
        let mut markers = p.markers.into_iter();
        let mut from = 0;
        let ends: Vec<usize> = cuts.iter().copied().chain([p.text.len()]).collect();
        for (k, end) in ends.into_iter().enumerate() {
            let piece = &p.text[from..end];
            let n = piece.matches(MARK).count();
            paragraphs.insert(
                i + k,
                Paragraph {
                    text: piece.trim_end().to_string(),
                    markers: markers.by_ref().take(n).collect(),
                    raw: false,
                    office: p.office,
                },
            );
            from = end;
        }
        i += cuts.len() + 1;
    }
    // The section numbers paragraphs start with, in order.
    let starts: Vec<(usize, usize, String)> = paragraphs
        .iter()
        .enumerate()
        .filter(|(_, p)| eligible(p))
        .filter_map(|(i, p)| {
            let at = lead(&p.text);
            let mut words = p.text[at..].split_whitespace();
            let first = words.next()?;
            (communications::numeric(first) && words.next().is_some())
                .then(|| (i, at, first.to_string()))
        })
        .collect();
    let mut prev: Option<Vec<u32>> = None;
    for j in 0..starts.len() {
        let (i, at, token) = &starts[j];
        let next = starts
            .get(j + 1)
            .and_then(|(_, _, t)| communications::number(t));
        let fixed = match (&prev, &next) {
            (Some(prev), Some(next)) => communications::renumber(prev, token, next),
            _ => None,
        };
        if let Some(f) = &fixed {
            let p = &mut paragraphs[*i];
            p.text.replace_range(*at..*at + token.len(), f);
        }
        let read = fixed.as_deref().unwrap_or(token);
        if let Some(n) = communications::number(read) {
            prev = Some(n);
        }
    }
}

/// An embodiment's headline OCR ran into the end of the paragraph before (`… can be reduced.
/// Embodiment 3.`, EP 1 725 046 B1) made a paragraph of its own.
fn split_trailing_headlines(paragraphs: &mut Vec<Paragraph>) {
    let mut i = 0;
    while i < paragraphs.len() {
        if !paragraphs[i].raw
            && let Some(at) = embodiments::trailing_headline(&paragraphs[i].text)
        {
            let p = &mut paragraphs[i];
            let rest = p.text[at..].to_string();
            let kept = p.text[..at].matches(MARK).count();
            let moved = p.markers.split_off(kept.min(p.markers.len()));
            p.text = p.text[..at].trim_end().to_string();
            paragraphs.insert(
                i + 1,
                Paragraph {
                    text: rest,
                    markers: moved,
                    raw: false,
                    office: false,
                },
            );
            i += 1;
        }
        i += 1;
    }
}

/// `[[embodiment N]]` where the description explains embodiment N in detail (owner): in the
/// detailed description (from its heading, `DESCRIPTION OF EMBODIMENTS`, `具体实施方式`…, else
/// after the list of drawings) up to the claims, at embodiment N's headline if it has one
/// (Japanese publications head each embodiment: owner), else at its first explicit mention
/// (`Embodiment 1`, `第2実施形態`), numbered 1, 2, 3 … in order; at least two, or none (a lone
/// `embodiment 1` elsewhere is no numbering).
fn tag_embodiments(paragraphs: &mut [Paragraph]) {
    let visible: Vec<String> = paragraphs
        .iter()
        .map(|p| {
            if p.raw {
                String::new()
            } else {
                visible_text(&p.text).trim().to_string()
            }
        })
        .collect();
    let claims = paragraphs
        .iter()
        .position(|p| {
            p.markers
                .iter()
                .any(|m| matches!(m, Marker::Claim(_) | Marker::ClaimTree))
        })
        .unwrap_or(paragraphs.len());
    let figure_item = |t: &str| {
        let t = t
            .split_once(' ')
            .filter(|(first, _)| crate::pipeline::patent::numbering::label(first).is_some())
            .map_or(t, |(_, rest)| rest)
            .trim_start_matches(['[', '【']);
        ["FIG", "Fig", "図", "图", "圖", "도 ", "도"]
            .iter()
            .any(|f| t.starts_with(f))
    };
    let start = match visible[..claims]
        .iter()
        .position(|t| embodiments::detailed_heading(t))
    {
        Some(h) => h + 1,
        // No heading: after the last item of the list of drawings, if there is one.
        None => {
            let first = visible[..claims].iter().position(|t| figure_item(t));
            match first {
                Some(f) => {
                    f + visible[f..claims]
                        .iter()
                        .take_while(|t| figure_item(t))
                        .count()
                }
                None => 0,
            }
        }
    };
    let mut found: Vec<(usize, u32)> = Vec::new();
    let mut from = start;
    for n in 1.. {
        let range = from..claims;
        let head = range
            .clone()
            .find(|&i| embodiments::headline(&visible[i]) == Some(n));
        let first = range
            .clone()
            .find(|&i| embodiments::mentions(&visible[i]).contains(&n));
        let Some(at) = head.or(first) else { break };
        found.push((at, n));
        from = at + 1;
    }
    if found.len() < 2 {
        return;
    }
    for (at, n) in found {
        let p = &mut paragraphs[at];
        // A headline whose opening bracket went to the paragraph number (`[0097] 第2実施形態]`):
        // given back (`[0097] [第2実施形態]`).
        if let Some(label) = visible_text(&p.text)
            .split_whitespace()
            .next()
            .map(str::to_string)
            && crate::pipeline::patent::numbering::label(&label).is_some()
            && let Some(at_label) = p.text.find(&label)
        {
            let after = at_label + label.len();
            let rest = p.text[after..].trim_start();
            if let Some(close) = rest.find([']', '】', '）', ')'])
                && close <= 40
                && !rest[..close].contains(['[', '【', '（', '('])
                && embodiments::mentions(&rest[..close]) == [n]
            {
                let open = match rest[close..].chars().next() {
                    Some('】') => '【',
                    Some('）') => '（',
                    Some(')') => '(',
                    _ => '[',
                };
                let at_rest = p.text.len() - rest.len();
                p.text.insert(at_rest, open);
            }
        }
        let rest = p.text.trim_start_matches([MARK, ' ']).to_string();
        let lead = p.text.len() - rest.len();
        let lead = p.text[..lead].chars().filter(|&c| c == MARK).count();
        p.text = format!("{} {rest}", marks(lead + 1));
        p.markers.insert(lead, Marker::Embodiment(n));
    }
}

/// The lists at the end of an EP specification (`Patent documents cited in the description`):
/// each entry ends with the paragraphs that cite it (`• Leiter. Endocrinology, 1989 [0005]`).
/// Such a number on a line of its own, or in front of the entry's second line, opens no
/// paragraph: joined to its entry.
fn join_cited_paragraphs(paragraphs: &mut Vec<Paragraph>) {
    use crate::pipeline::patent::numbering::label;
    const HEADINGS: [&str; 5] = [
        "cited in the description",
        "in der beschreibung aufgeführte",
        "citées dans la description",
        "citée dans la description",
        "cités dans la description",
    ];
    let heading = |p: &Paragraph| {
        let t = visible_text(&p.text).trim().to_lowercase();
        t.chars().count() <= 70 && HEADINGS.iter().any(|h| t.contains(h))
    };
    let Some(start) = paragraphs.iter().position(|p| !p.raw && heading(p)) else {
        return;
    };
    let mut i = start + 1;
    while i < paragraphs.len() {
        let entry = &paragraphs[i - 1];
        let item = !entry.raw && visible_text(&entry.text).trim_start().starts_with('•');
        let number = !paragraphs[i].raw
            && label(visible_text(&paragraphs[i].text).trim_start())
                .is_some_and(|(_, width)| width >= 4);
        if item && number {
            let p = paragraphs.remove(i);
            let entry = &mut paragraphs[i - 1];
            entry.text = format!("{} {}", entry.text.trim_end(), p.text);
            entry.markers.extend(p.markers);
        } else {
            i += 1;
        }
    }
}

/// Paragraph numbers that lost their brackets at a paragraph's start (`0096`, `[0102`:
/// most labels of the Japanese WO pamphlet of EP 17830981) written with them again, in the
/// document's style, when the document numbers its paragraphs so: at least two intact labels
/// of that width, or at least five such starts in increasing order.
fn restore_label_brackets(paragraphs: &mut [Paragraph]) {
    use crate::pipeline::patent::numbering::{bare_start, label};
    let first = |p: &Paragraph| {
        visible_text(&p.text)
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .to_string()
    };
    let intact: Vec<(String, usize)> = paragraphs
        .iter()
        .filter(|p| !p.raw)
        .filter_map(|p| {
            let t = first(p);
            label(&t).map(|(_, w)| (t, w))
        })
        .collect();
    let bare: Vec<(usize, u32, usize)> = paragraphs
        .iter()
        .enumerate()
        .filter(|(_, p)| !p.raw)
        .filter_map(|(i, p)| bare_start(&first(p)).map(|(_, n, w)| (i, n, w)))
        .collect();
    for width in [4, 5] {
        let style = intact
            .iter()
            .find(|(_, w)| *w == width)
            .map(|(t, _)| t.clone());
        let ours: Vec<&(usize, u32, usize)> = bare.iter().filter(|b| b.2 == width).collect();
        let increasing = ours.windows(2).filter(|w| w[1].1 > w[0].1).count();
        let enough = intact.iter().filter(|(_, w)| *w == width).count() >= 2
            || (ours.len() >= 5 && increasing + 1 >= ours.len() * 4 / 5);
        if !enough {
            continue;
        }
        let (open, close) = match style.as_deref().and_then(|s| s.chars().next()) {
            Some('【') => ("【", "】"),
            Some('(') => ("(", ")"),
            _ => ("[", "]"),
        };
        for &&(i, n, w) in &ours {
            let p = &mut paragraphs[i];
            let token = first(p);
            let Some((len, ..)) = bare_start(&token) else {
                continue;
            };
            if let Some(at) = p.text.find(&token) {
                p.text
                    .replace_range(at..at + len, &format!("{open}{n:0w$}{close}"));
            }
        }
    }
}

/// A paragraph number missing between its neighbours looked for between them as OCR may
/// have misread its brackets (`.0177]` for `[0177]`, `numbering::damaged_label`): where it
/// follows the end of a sentence, the paragraph is split there and the label written as its
/// neighbours are; at a paragraph's start the label is repaired (owner: double-check gaps in
/// the numbering; KR 10-1444091 B1 ran paragraph 0177 into 0176). Four- or five-digit labels
/// only.
fn split_damaged_labels(paragraphs: &mut Vec<Paragraph>) {
    use crate::pipeline::patent::numbering::label;
    let visible = |p: &Paragraph| visible_text(&p.text).trim().to_string();
    // The last numbered paragraph: (index, number, width, its label token).
    let mut last: Option<(usize, u32, usize, String)> = None;
    let mut i = 0;
    while i < paragraphs.len() {
        let v = visible(&paragraphs[i]);
        let Some((m, width)) = (!paragraphs[i].raw).then(|| label(&v)).flatten() else {
            i += 1;
            continue;
        };
        let token = v.split_whitespace().next().unwrap_or_default().to_string();
        if let Some((from, n, w, ref neighbour)) = last
            && w == width
            && width >= 4
            && m > n + 1
            // The first of the missing ones that is there; the search goes on after it.
            && let Some((k, at, (start, end))) = (n + 1..m.min(n + 20)).find_map(|k| {
                (from..i).find_map(|j| Some((k, j, find_damaged(&paragraphs[j].text, k, width)?)))
            })
        {
            let digits = format!("{k:0width$}");
            let open: String = neighbour
                .chars()
                .take_while(|c| !c.is_ascii_digit())
                .collect();
            let close: String = neighbour
                .chars()
                .skip_while(|c| !c.is_ascii_digit())
                .skip_while(|c| c.is_ascii_digit())
                .collect();
            let fixed = format!("{open}{digits}{close}");
            i = split_paragraph(paragraphs, at, start, end, &fixed);
            last = Some((i, k, width, fixed));
            i += 1;
            continue;
        }
        last = Some((i, m, width, token));
        i += 1;
    }
}

/// Paragraph `at` split at byte `start`: its text before stays, `label` and the text from
/// `end` on become a new paragraph after it, with the markers that were there. When nothing
/// but markers comes before, the label is put in place (`start..end` replaced) instead.
/// Returns the index of the paragraph that now starts with `label`.
fn split_paragraph(
    paragraphs: &mut Vec<Paragraph>,
    at: usize,
    start: usize,
    end: usize,
    label: &str,
) -> usize {
    let p = &mut paragraphs[at];
    let before = p.text[..start].trim_end().to_string();
    let rest = &p.text[end..];
    let after = if rest.is_empty() || rest.starts_with(char::is_whitespace) {
        rest.to_string()
    } else {
        format!(" {rest}")
    };
    // Only markers before the label, or a mark of noise (`~ 11.`): the paragraph starts here.
    let visible = visible_text(&before);
    if visible.trim().chars().count() <= 2 && !visible.chars().any(char::is_alphanumeric) {
        let before: String = before.chars().filter(|&c| c == MARK).collect();
        let gap = if before.is_empty() { "" } else { " " };
        p.text = format!("{before}{gap}{label}{after}");
        return at;
    }
    let kept = before.matches(MARK).count();
    let moved = p.markers.split_off(kept.min(p.markers.len()));
    p.text = before;
    paragraphs.insert(
        at + 1,
        Paragraph {
            text: format!("{label}{after}"),
            markers: moved,
            raw: false,
            office: false,
        },
    );
    at + 1
}

/// Claims run together into the claim before (`청구항3 삭제청구항4 삭제청구항5 제1항에…`:
/// deleted claims on one line, KR 10-1444091 B1), split where a missing claim's label stands
/// inside the claims between its neighbours: `청구항N` (KR), `【請求項N】` (JP), or `N.`
/// after the end of a sentence and before a capital or CJK text (owner: double-check gaps in
/// the numbering).
fn split_run_together_claims(paragraphs: &mut Vec<Paragraph>) {
    for _ in 0..200 {
        let visible: Vec<String> = paragraphs
            .iter()
            .map(|p| {
                if p.raw {
                    String::new()
                } else {
                    visible_text(&p.text).trim_start().to_string()
                }
            })
            .collect();
        let texts: Vec<&str> = visible.iter().map(String::as_str).collect();
        let sets = claims::claim_sets(&texts);
        let found = sets.iter().find_map(|set| {
            set.windows(2).find_map(|w| {
                let ((i, n), (j, m)) = (w[0], w[1]);
                (m > n + 1)
                    .then(|| {
                        (i..j).find_map(|k| {
                            claim_label_inside(&paragraphs[k].text, n + 1).map(|r| (k, r))
                        })
                    })
                    .flatten()
            })
        });
        let found = found.or_else(|| sets.iter().find_map(|s| unnumbered_claim(paragraphs, s)));
        let Some((at, (start, end, label))) = found else {
            return;
        };
        split_paragraph(paragraphs, at, start, end, &label);
    }
}

/// A claim whose number OCR lost, run on into the claim before (`… which is labelled. The DNA
/// molecule of claim 1, 2 or 3 which …`, EP 0 730 648 B1): one claim missing between two of a
/// set, and one sentence there that opens like the claim before or after and refers back. Its
/// paragraph, and its first word as `claim_label_inside` gives a label.
fn unnumbered_claim(
    paragraphs: &[Paragraph],
    set: &[(usize, u32)],
) -> Option<(usize, (usize, usize, String))> {
    set.windows(2).find_map(|w| {
        let ((i, n), (j, m)) = (w[0], w[1]);
        if m != n + 2 {
            return None;
        }
        let opens = |k: usize| visible_text(&paragraphs[k].text).trim_start().to_string();
        let (before, after) = (opens(i), opens(j));
        let mut found = Vec::new();
        for (k, p) in paragraphs.iter().enumerate().take(j).skip(i) {
            for (dot, _) in p.text.match_indices(". ") {
                let start = dot + 2;
                let sentence = &p.text[start..];
                // Not the claim's own first words after its number.
                if visible_text(&p.text[..start]).trim().chars().count() > 20
                    && (claims::open_alike(sentence, &before)
                        || claims::open_alike(sentence, &after))
                    && claims::dependent_opening(sentence)
                {
                    let word = sentence.split(' ').next().unwrap_or_default();
                    found.push((k, (start, start + word.len(), word.to_string())));
                }
            }
        }
        (found.len() == 1).then(|| found.remove(0))
    })
}

/// Where claim `k`'s label stands inside `text` (not at its start): byte range of the label
/// and the label as written (with a space after).
fn claim_label_inside(text: &str, k: u32) -> Option<(usize, usize, String)> {
    let not_digit_after = |i: usize| !text[i..].starts_with(|c: char| c.is_ascii_digit());
    for label in [
        format!("청구항{k}"),
        format!("청구항 {k}"),
        format!("【請求項{k}】"),
        format!("[請求項{k}]"),
        format!("[权利要求{k}]"),
        format!("[Revendication {k}]"),
        format!("[Claim {k}]"),
        format!("[Anspruch {k}]"),
    ] {
        let mut from = 0;
        while let Some(i) = text[from..].find(&label).map(|i| i + from) {
            let end = i + label.len();
            // A struck-out old label glued on before it (`verre. {Revendication-9}[Revendication
            // 13]`, a marked-up claim set) goes with it, and is dropped.
            let glued = text[..i]
                .char_indices()
                .rev()
                .take_while(|(_, c)| !c.is_whitespace())
                .last()
                .map_or(i, |(j, _)| j);
            let start =
                if label.starts_with("[R") || label.starts_with("[C") || label.starts_with("[A") {
                    glued
                } else {
                    i
                };
            if start > 0 && not_digit_after(end) && !visible_text(&text[..start]).trim().is_empty()
            {
                return Some((start, end, label));
            }
            from = end;
        }
    }
    // `N.` after a sentence's end, before a capital or CJK text; also `N,` (OCR's comma for
    // the full stop: `H. 4, A compound as claimed`), after page and column markers (`… -4-ol.
    // [[page 21]] [[col. 35]] 9. The method`), or after a lone mark of noise opening the
    // paragraph (`~ 11. The mobile terminal`).
    let label = format!("{k}.");
    let comma = format!("{k},");
    let mut prev: Option<&str> = None;
    let mut noise_only = false;
    let mut skipped = 0;
    let mut offset = 0;
    let tokens: Vec<&str> = text.split_inclusive(char::is_whitespace).collect();
    for (t, token) in tokens.iter().enumerate() {
        let word = token.trim_end();
        let start = offset;
        offset += token.len();
        if (word == label || word == comma)
            && (prev.is_some_and(|p| p.ends_with(['.', ';', '。', '；']))
                || (prev.is_none() && noise_only))
            && tokens
                .get(t + 1)
                // `17. (Canceled.)`
                .and_then(|n| n.trim_start_matches('(').chars().next())
                .is_some_and(|c| {
                    c.is_uppercase()
                        || ('\u{3040}'..='\u{9FFF}').contains(&c)
                        || ('\u{AC00}'..='\u{D7AF}').contains(&c)
                })
        {
            return Some((start, start + word.len(), label.clone()));
        }
        let markers_only = word.chars().all(|c| c == MARK);
        if prev.is_none() && !word.is_empty() && !markers_only {
            // A mark of noise (`~`, `'`, `·`) before anything else.
            let mark = word.chars().count() <= 2 && !word.chars().any(char::is_alphanumeric);
            noise_only = mark
                && (t == 0
                    || noise_only
                    || tokens[..t]
                        .iter()
                        .all(|w| w.trim_end().chars().all(|c| c == MARK)));
            if mark {
                continue;
            }
        }
        // Up to three short tokens of margin noise between a sentence's end and the number
        // (`méthyle. ; C Le 7. Dérivé`, EP 0 014 057 B1 read by PaddleOCR) keep the end.
        let short = word.chars().count() <= 2 && !word.ends_with('.');
        if short && prev.is_some_and(|p| p.ends_with(['.', ';', '。', '；'])) && skipped < 3 {
            skipped += 1;
            continue;
        }
        skipped = 0;
        if !word.is_empty() && !markers_only {
            prev = Some(word);
        }
    }
    // `N.` in the middle of a sentence OCR did not end (`a liquid tight container, 19. An
    // article as claimed in claim 1`), before a dependent claim; not `claim 19. An …`.
    const NUMBERED: &[&str] = &[
        "claim",
        "claims",
        "fig",
        "figs",
        "no",
        "nos",
        "nr",
        "table",
        "and",
        "or",
        "to",
        "anspruch",
        "ansprüche",
        "ansprüchen",
        "und",
        "oder",
        "bis",
        "revendication",
        "revendications",
        "et",
        "ou",
        "à",
    ];
    let mut offset = 0;
    for (t, token) in tokens.iter().enumerate() {
        let (word, start) = (token.trim_end(), offset);
        offset += token.len();
        let before = tokens[..t].iter().rev().map(|w| {
            w.trim_matches(|c: char| !c.is_alphanumeric())
                .to_lowercase()
        });
        if word == label
            && before
                .into_iter()
                .find(|w| !w.is_empty())
                .is_some_and(|w| !NUMBERED.contains(&w.as_str()))
            && text[offset..].starts_with(char::is_uppercase)
            && claims::dependent_opening(&text[offset..])
        {
            return Some((start, start + word.len(), label));
        }
    }
    None
}

/// Where in `text` (bytes) paragraph number `k` stands, misread (`numbering::damaged_label`) or
/// bare, also with its text right after it: at the text's start (after markers), after the end
/// of a sentence (`.`, `:`, `;`, `)`, `。` …), or after CJK text, which has no spaces of its own
/// (`図面の簡単な説明 0014 図1は`).
fn find_damaged(text: &str, k: u32, width: usize) -> Option<(usize, usize)> {
    use crate::pipeline::patent::numbering::{bare_start, cjk, damaged_label, glued_label, label};
    let mut prev: Option<&str> = None;
    let mut offset = 0;
    for token in text.split_inclusive(char::is_whitespace) {
        let word = token.trim_end();
        let start = offset;
        offset += token.len();
        if word.is_empty() {
            continue;
        }
        let boundary = match prev {
            None => true,
            Some(p) => {
                p.chars().all(|c| c == MARK)
                    || p.ends_with(['.', ':', ';', ')', '。', '！', '？', '」', '）'])
                    || p.ends_with(cjk)
            }
        };
        prev = Some(word);
        if !boundary {
            continue;
        }
        if damaged_label(word, k, width) {
            return Some((start, start + word.len()));
        }
        // The bare number (`0098 第2実施形態では`) and one glued to its text (`0045バンド`,
        // `[0103]この`), only where exactly it is missing.
        let end = match bare_start(word) {
            Some((end, n, w)) => ((n, w) == (k, width)).then_some(end),
            None if glued_label(word) && label(word) == Some((k, width)) => word
                .find([']', '】'])
                .map(|i| i + word[i..].chars().next().map_or(0, char::len_utf8)),
            None => None,
        };
        if let Some(end) = end {
            return Some((start, start + end));
        }
    }
    None
}

/// A claim or paragraph number alone as a paragraph (`1.`, `[0012]`: the label pass found it
/// but its text line went elsewhere) put in front of the next paragraph, when the next one
/// has no number of its own and the label continues the numbering: 1, or at most two past
/// the last number before it (EP 0 197 648 B1: `1.` above `Verfahren, um …`, so the German
/// claims went unrecognised, owner's review; a stray `31.` among claims 17–18 of
/// WO2005011681 stays as it is).
fn join_lone_labels(paragraphs: &mut Vec<Paragraph>) {
    let visible = |p: &Paragraph| visible_text(&p.text).trim().to_string();
    // The number of a label (`12.`, `[0012]`) or of a paragraph starting with one.
    let number = |t: &str| -> Option<(u32, bool)> {
        let (digits, alone) = if let Some(r) = t.strip_prefix('[') {
            let end = r.find(']')?;
            (&r[..end], end + 2 == t.len())
        } else {
            let end = t.find(|c: char| !c.is_ascii_digit())?;
            if !t[end..].starts_with('.') {
                return None;
            }
            (&t[..end], end + 1 == t.len())
        };
        let n =
            (!digits.is_empty() && digits.len() <= 5 && digits.bytes().all(|b| b.is_ascii_digit()))
                .then(|| digits.parse().ok())??;
        Some((n, alone))
    };
    let mut last: Option<u32> = None;
    let mut i = 0;
    while i + 1 < paragraphs.len() {
        let (a, b) = (visible(&paragraphs[i]), visible(&paragraphs[i + 1]));
        let label = number(&a);
        // A heading after a bracketed number is no text of it: the number stands above a
        // formula or table image (EP 1 725 046 B1: `[0265]`, image, `1-3) Isotropic
        // Transformation (required number of motion vectors: 2)`).
        let heading = a.starts_with('[')
            && b.split_whitespace().count() <= 12
            && !b.trim_end().ends_with(['.', ':', ';', '。', '：']);
        if let Some((n, true)) = label
            && !heading
            && !paragraphs[i].raw
            && !paragraphs[i + 1].raw
            && !b.is_empty()
            && number(&b).is_none()
            && (n == 1 || last.is_some_and(|l| l < n && n <= l + 2))
        {
            let first = paragraphs.remove(i);
            let next = &mut paragraphs[i];
            next.text = format!("{} {}", first.text.trim_end(), next.text.trim_start());
            let mut markers = first.markers;
            markers.append(&mut next.markers);
            next.markers = markers;
            last = Some(n);
            i += 1;
            continue;
        }
        if let Some((n, _)) = label {
            last = Some(n);
        }
        i += 1;
    }
}

/// Marks paragraphs that start with a run-in label (`Abstract—…`, `Keywords: …`,
/// `References 1. …`; `sections::run_in`), after the markers already there.
fn tag_run_in(paragraphs: &mut [Paragraph]) {
    for p in paragraphs.iter_mut().filter(|p| !p.raw) {
        let tagged = p
            .markers
            .iter()
            .any(|m| matches!(m, Marker::Abstract | Marker::Keywords | Marker::References));
        let rest = p.text.trim_start_matches([MARK, ' ']);
        let marker = if sections::epo_stamp(rest) {
            Marker::Stamp
        } else if let Some(kind) = sections::run_in(rest).filter(|_| !tagged) {
            Marker::from(kind)
        } else {
            continue;
        };
        let lead = p.text[..p.text.len() - rest.len()]
            .chars()
            .filter(|&c| c == MARK)
            .count();
        p.text = format!("{} {rest}", marks(lead + 1));
        p.markers.insert(lead, marker);
    }
}

/// Puts an `[[INID NN]]` marker before each bibliographic field of the front page
/// (`patent::inid`): the paragraphs of the first page (all cover pages, or page 1), and on the
/// page after it the fields that page 1 opened and it carries on (US 9,977,536 B2: `(51)`,
/// `(52)`, `(56)` again on page 2; KR: `(52)`, `(72)`), printed with both brackets, two at
/// least. Not past a drawing sheet: a long US grant has no `[[page 2]]` (its text pages
/// follow the drawings), and `Priority Signals.` opening a paragraph of its description was
/// marked as a field.
fn tag_inid(paragraphs: &mut [Paragraph]) {
    let mut found: Vec<(usize, Vec<(usize, u32)>)> = Vec::new();
    let mut next_page: Vec<(usize, Vec<(usize, u32)>)> = Vec::new();
    let mut pages_seen = 0;
    for (i, p) in paragraphs.iter().enumerate() {
        let mut stop = false;
        for m in &p.markers {
            if let Marker::Page(n) = m {
                // Cover pages are all front page (a WO pamphlet's `[[cover page 2]]` with the
                // rest of `(84)` and the abstract `(57)`).
                if pages_seen == 1 && n.starts_with("cover page") {
                    continue;
                }
                pages_seen += 1;
                // The second page: a text page carries the front page on, anything else
                // (a drawing sheet) ends it; the third ends it.
                stop |= pages_seen > 2 || (pages_seen == 2 && !n.starts_with("page "));
            }
        }
        if stop {
            break;
        }
        let sheet = p
            .markers
            .iter()
            .any(|m| matches!(m, Marker::Page(n) if n.starts_with("drawing")));
        if p.raw || p.office || sheet {
            continue;
        }
        let fields = crate::pipeline::patent::inid::fields(&p.text);
        if pages_seen <= 1 {
            found.push((i, fields));
        } else {
            next_page.push((i, fields));
        }
    }
    // A front page has two fields or more: a page 1 of description with one stray code
    // (a French A1 begins with its description) gets none.
    if found.iter().map(|(_, f)| f.len()).sum::<usize>() < 2 {
        return;
    }
    let opened: Vec<u32> = found
        .iter()
        .flat_map(|(_, f)| f.iter().map(|x| x.1))
        .collect();
    for (i, fields) in &mut next_page {
        let text = &paragraphs[*i].text;
        fields.retain(|&(at, code)| {
            let token = text[at..].split_whitespace().next().unwrap_or("");
            opened.contains(&code) && crate::pipeline::patent::inid::printed(token) == Some(code)
        });
    }
    if next_page.iter().map(|(_, f)| f.len()).sum::<usize>() >= 2 {
        found.extend(next_page);
    }
    for (i, fields) in found {
        let p = &mut paragraphs[i];
        // From the end, so earlier offsets stay valid.
        for &(at, code) in fields.iter().rev() {
            let lead = p.text[..at].chars().filter(|&c| c == MARK).count();
            p.text.insert_str(at, &format!("{MARK} "));
            p.markers.insert(lead, Marker::Inid(code));
        }
    }
}

/// Puts a `[[claim N]]` marker at the start of each claim (`claims::claim_starts`), after
/// the page and column markers already there.
fn tag_claims(paragraphs: &mut Vec<Paragraph>, mermaid: bool) {
    let visible: Vec<String> = paragraphs
        .iter()
        .map(|p| {
            if p.raw {
                String::new()
            } else {
                visible_text(&p.text).trim_start().to_string()
            }
        })
        .collect();
    let texts: Vec<&str> = visible.iter().map(String::as_str).collect();
    let sets = claims::claim_sets(&texts);
    // Each set's tree, from what each claim refers back to: its paragraphs up to the next
    // claim (the last claim: its first paragraph, as what follows may be another section).
    let mut trees: Vec<(usize, String, String)> = Vec::new();
    for set in &sets {
        let whole: Vec<String> = set
            .iter()
            .enumerate()
            .map(|(k, &(at, _))| {
                let end = set.get(k + 1).map_or(at + 1, |&(next, _)| next);
                texts[at..end].join(" ")
            })
            .collect();
        let deps: Vec<(u32, Vec<u32>)> = set
            .iter()
            .zip(&whole)
            .map(|(&(_, n), text)| (n, claims::references(text, n)))
            .collect();
        // Independent claims of another category defined by reference (PLAN 17), with the
        // first paragraph of each claim they refer to.
        let first: std::collections::HashMap<u32, &str> =
            set.iter().map(|&(at, n)| (n, texts[at])).collect();
        let by_reference: Vec<u32> = whole
            .iter()
            .zip(&deps)
            .filter(|(text, (_, refs))| {
                let referenced: Vec<&str> =
                    refs.iter().filter_map(|r| first.get(r).copied()).collect();
                !refs.is_empty() && claims::other_category(text, &referenced)
            })
            .map(|(_, (n, _))| *n)
            .collect();
        trees.push((
            set[0].0,
            claims::tree(&deps, &by_reference),
            claims::tree_mermaid(&deps, &by_reference),
        ));
    }
    for set in &sets {
        for &(at, n) in set {
            let p = &mut paragraphs[at];
            // Leading markers (`MARK MARK text`) stay first; the claim's comes after them.
            let rest = p.text.trim_start_matches([MARK, ' ']);
            let lead = p.text.len() - rest.len();
            let lead = p.text[..lead].chars().filter(|&c| c == MARK).count();
            p.text = format!("{} {rest}", marks(lead + 1));
            p.markers.insert(lead, Marker::Claim(n));
        }
    }
    // The tree goes just before the set's first claim (later sets first, so the indices
    // of earlier ones hold).
    for (at, tree, chart) in trees.into_iter().rev() {
        // With the mermaid switch, the tree also as a chart (after the line).
        if mermaid {
            paragraphs.insert(
                at,
                Paragraph {
                    text: format!("```mermaid\n{chart}```"),
                    markers: Vec::new(),
                    raw: true,
                    office: false,
                },
            );
        }
        paragraphs.insert(
            at,
            Paragraph {
                text: format!("{MARK} {tree}"),
                markers: vec![Marker::ClaimTree],
                raw: false,
                office: false,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn para(t: &str) -> Paragraph {
        Paragraph {
            text: t.to_string(),
            markers: Vec::new(),
            raw: false,
            office: false,
        }
    }

    #[test]
    fn a_damaged_paragraph_label_starts_its_paragraph_again() {
        let mut p = vec![
            para("[0176] First sentence. .0177] Second paragraph text."),
            para("[0178] Third."),
        ];
        split_damaged_labels(&mut p);
        let t: Vec<&str> = p.iter().map(|p| p.text.as_str()).collect();
        assert_eq!(
            t,
            [
                "[0176] First sentence.",
                "[0177] Second paragraph text.",
                "[0178] Third."
            ]
        );
        // Two missing, the first one not found; bare, glued to CJK text, after a heading.
        let mut p = vec![
            para("[0025] また、説明する。 0028 本実施の形態の図面の簡単な説明 0029図1は"),
            para("[0030] x"),
        ];
        split_damaged_labels(&mut p);
        let t: Vec<&str> = p.iter().map(|p| p.text.as_str()).collect();
        assert_eq!(
            t,
            [
                "[0025] また、説明する。",
                "[0028] 本実施の形態の図面の簡単な説明",
                "[0029] 図1は",
                "[0030] x"
            ]
        );
        // A plain number in a sentence stays.
        let mut p = vec![para("[0010] It is 0011 mm. Next."), para("[0012] x")];
        split_damaged_labels(&mut p);
        assert_eq!(p.len(), 2);
    }

    #[test]
    fn cited_paragraphs_stay_in_the_list_of_references() {
        let mut p = vec![
            para("• An item of the description [0004]"),
            para("[0005] Text."),
            para("Non-patent literature cited in the description"),
            para("• BRAY et al. Am. J. Clin. Nutr., 1989, vol. 50, 891-902"),
            para("[0005] [0326]"),
            para("• BODER; WITTRUP. Yeast surface display for"),
            para("[0048] screening libraries. Nat Biotechnol., 1997 [0099]"),
            para("• LEITER. Endocrinology, 1989, vol. 124 [0005]"),
        ];
        join_cited_paragraphs(&mut p);
        let t: Vec<&str> = p.iter().skip(1).map(|p| p.text.as_str()).collect();
        assert_eq!(
            t,
            [
                "[0005] Text.",
                "Non-patent literature cited in the description",
                "• BRAY et al. Am. J. Clin. Nutr., 1989, vol. 50, 891-902 [0005] [0326]",
                "• BODER; WITTRUP. Yeast surface display for [0048] screening libraries. Nat \
                 Biotechnol., 1997 [0099]",
                "• LEITER. Endocrinology, 1989, vol. 124 [0005]",
            ]
        );
    }

    #[test]
    fn claims_run_together_are_split_at_the_missing_label() {
        let mut p = vec![
            para("Claims"),
            para("1. A device comprising a part."),
            para("2. The device of claim 1. 3. The device of claim 2, wherein x."),
            para("4. The device of claim 3."),
        ];
        split_run_together_claims(&mut p);
        let t: Vec<&str> = p.iter().map(|p| p.text.as_str()).collect();
        assert_eq!(
            t[2..],
            [
                "2. The device of claim 1.",
                "3. The device of claim 2, wherein x.",
                "4. The device of claim 3."
            ]
        );
    }

    #[test]
    fn damaged_or_spaced_claim_labels_split_too() {
        let split = |paras: &[&str]| -> Vec<String> {
            let mut p: Vec<Paragraph> = paras.iter().map(|t| para(t)).collect();
            split_run_together_claims(&mut p);
            p.iter().map(|p| p.text.clone()).collect()
        };
        // A comma for the full stop (WO2005011681).
        let t = split(&[
            "1. A compound of formula I.",
            "3. A compound as claimed in claim 1, wherein R is H. 4, A compound as claimed in claim 1.",
            "5. A compound as claimed in claim 4.",
        ]);
        assert_eq!(t[2], "4. A compound as claimed in claim 1.");
        // A mark of noise before the number (EP 19193791 CLMS).
        let t = split(&[
            "1. A terminal.",
            "2. The terminal of claim 1.",
            "~ 3. The terminal of claim 2.",
            "4. The terminal of claim 3.",
        ]);
        assert_eq!(t[2], "3. The terminal of claim 2.");
        // In a sentence OCR did not end (EP 0 804 331 B1), not after a reference; the number
        // lost too (EP 0 730 648 B1).
        let t = split(&[
            "1. An article made of starch.",
            "2. An article as claimed in claim 1, a cup or a container, 3. An article as claimed in claim 1, a box.",
            "4. An article as claimed in claim 1, a plate.",
        ]);
        assert_eq!(t[2], "3. An article as claimed in claim 1, a box.");
        let t = split(&[
            "1. A molecule of DNA.",
            "2. The molecule of claim 1 which is labelled. The molecule of claim 1 or 2 which is long.",
            "4. The molecule of claim 3.",
        ]);
        assert_eq!(t[2], "The molecule of claim 1 or 2 which is long.");
        // KR: `청구항 N` with a space, deleted claims on one line (KR 10-1444091 B1).
        let t = split(&[
            "청구항 1 이동 단말기.",
            "청구항 2 제1 항에 있어서.",
            "청구항 3 삭제청구항 4 삭제청구항 5 제1 항에 있어서.",
            "청구항 6 제1 항에 있어서.",
        ]);
        assert_eq!(
            t[2..5],
            [
                "청구항 3 삭제",
                "청구항 4 삭제",
                "청구항 5 제1 항에 있어서."
            ]
        );
    }
}
