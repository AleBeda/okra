//! Claims (ADR-0043): which paragraphs start a claim, and its number. A claim set is a run
//! of paragraphs numbered 1, 2, 3 … in order (paragraphs in between are the claim's own
//! sub-items; up to two missing numbers in a row, OCR misses, are tolerated); a new 1 starts another set
//! (EP B1: English, German, French). A run counts if a claims heading comes just before
//! it, or if it has at least two claims and refers back to a claim. Pure functions over
//! the paragraph texts.

/// Headings that open a claims section, lower-cased.
const HEADINGS: &[&str] = &[
    "claims",
    "claim",
    "what is claimed is",
    "we claim",
    "i claim",
    "patentansprüche",
    "schutzansprüche",
    "ansprüche",
    // `ü` read as `ii` by OCR (EP 0 197 648 B1, owner's review), or written `ue`.
    "patentanspriiche",
    "patentansprueche",
    "schutzanspriiche",
    "anspriiche",
    "revendications",
    "特許請求の範囲",
    "請求の範囲",
    "청구범위",
    "청구의 범위",
    "权利要求书",
    "申请专利范围",
];

/// Words of a back-reference to a claim, lower-cased.
const REFERENCES: &[&str] = &[
    "claim",
    "anspruch",
    "ansprüche",
    "revendication",
    "請求項",
    "청구항",
    "权利要求",
];

/// How many claim numbers in a row OCR may have missed within a run.
const MISSING: u32 = 2;

/// How many characters into a paragraph a CJK claim label may start.
const LABEL_REACH: usize = 12;

/// How many paragraphs before a run a claims heading may be.
const HEADING_REACH: usize = 3;

/// The claim sets: each a list of (paragraph index, claim number) of its claim starts.
pub fn claim_sets(texts: &[&str]) -> Vec<Vec<(usize, u32)>> {
    let mut numbers: Vec<Option<u32>> = texts.iter().map(|t| leading_number(t)).collect();
    // Claim 1 whose number OCR lost, keeping its full stop (`. An optical see-through …`),
    // when the next numbered paragraph is claim 2 (EP13817261 CLMSABEX).
    for i in 0..texts.len() {
        if numbers[i].is_none()
            && texts[i].trim_start().starts_with(". ")
            && numbers[i + 1..].iter().flatten().next() == Some(&2)
        {
            numbers[i] = Some(1);
        }
    }
    // Claim 1 whose number OCR misread (`4. Strommesseinrichtung …` for `1.`, a German
    // priority document): the first numbered paragraph after a claims heading, independent,
    // when the next numbered paragraph is claim 2 (EP 23715853).
    for i in 0..texts.len() {
        let Some(n) = numbers[i].or_else(|| comma_number(texts[i])) else {
            continue;
        };
        let after_heading = (i.saturating_sub(HEADING_REACH)..i)
            .rev()
            .take_while(|&k| numbers[k].is_none())
            .any(|k| is_heading(texts[k]));
        if n != 1
            && after_heading
            && !refers_back(texts[i])
            && numbers[i + 1..].iter().flatten().next() == Some(&2)
        {
            numbers[i] = Some(1);
        }
    }
    // Old French claims numbered with the degree sign (`1° Sacoche …`, `2° Dispositif …`, FR
    // 2 437 806 A2): only a run of them from 1 right after a claims heading (elsewhere `36°
    // Y-cut` or `120°C` opens a paragraph of the description).
    for h in 0..texts.len() {
        if !is_heading(texts[h]) {
            continue;
        }
        let mut k = 1u32;
        for j in h + 1..texts.len() {
            if numbers[j].is_some() || is_heading(texts[j]) {
                break;
            }
            if texts[j].trim_start().starts_with(&format!("{k}° ")) {
                numbers[j] = Some(k);
                k += 1;
            } else if k == 1 {
                break;
            }
        }
    }
    // Claim 1 whose number OCR lost entirely (`4 rolling mill drive …` for `1. A rolling …`,
    // GB 2 118 084 B; `人一种…`, CN 85201789 U): the first paragraph after a claims heading,
    // unnumbered, of some length and referring to no claim, when the next numbered
    // paragraph is claim 2.
    for i in 1..texts.len() {
        if numbers[i].is_none()
            && is_heading(texts[i - 1])
            && texts[i].chars().count() >= 40
            && !refers_back(texts[i])
            && numbers[i + 1..].iter().flatten().next() == Some(&2)
        {
            numbers[i] = Some(1);
        }
    }
    // A claims heading run into a single claim without a number (`Patentanspriiche
    // Elektromagnetischer Zwei-Achsen-Linearmotor, …`, CH 708 287 B1): claim 1, when the
    // claim's text is long and no claim 1 follows.
    for i in 0..texts.len() {
        if numbers[i].is_none()
            && starts_with_heading(texts[i])
            && texts[i].split_whitespace().count() >= 20
            && texts[i]
                .split_whitespace()
                .nth(1)
                .is_some_and(|w| w.chars().next().is_some_and(char::is_uppercase))
            && !numbers[i + 1..(i + 1 + HEADING_REACH).min(texts.len())].contains(&Some(1))
        {
            numbers[i] = Some(1);
        }
    }
    let mut sets = Vec::new();
    let mut i = 0;
    while i < texts.len() {
        if numbers[i] != Some(1) {
            i += 1;
            continue;
        }
        // Follow the run from this "1". A document labels its claims one way: in a run of
        // word labels (`[Revendication 1]`, `【請求項1】`) a bare `1.` is something else (a
        // list item `c.` read as `1.`: FR3132576), neither a claim nor a new set.
        let worded = word_label(texts[i]);
        let mut run = vec![(i, 1u32)];
        let mut j = i + 1;
        while j < texts.len() {
            let expected = run.last().unwrap().1 + 1;
            if worded && numbers[j].is_some() && !word_label(texts[j]) {
                j += 1;
                continue;
            }
            match numbers[j] {
                // OCR dropped a digit (`11.` read as `1.`): a dependent claim continues the run.
                // Not a claims heading glued onto a new set's claim 1 (`Patentansprüche 1.
                // Guanidinderivat…`: `ansprüche` passed for a reference back).
                Some(n)
                    if dropped_digit(expected, n)
                        && refers_back(texts[j])
                        && !word_label(texts[j])
                        && !starts_with_heading(texts[j]) =>
                {
                    run.push((j, expected))
                }
                Some(1) => break,
                Some(n) if (expected..=expected + MISSING).contains(&n) => {
                    // A gap (`28.` … `31.`): unnumbered paragraphs in it that start with a
                    // capital after a finished claim and refer back (owner) fill it, if there
                    // are exactly as many as missing numbers (`There system of claim 27`).
                    let from = run.last().unwrap().0 + 1;
                    let fill: Vec<usize> = (from..j)
                        .filter(|&k| {
                            numbers[k].is_none()
                                && texts[k - 1].trim_end().ends_with(['.', '。'])
                                && texts[k].chars().next().is_some_and(char::is_uppercase)
                                && refers_back(texts[k])
                        })
                        .collect();
                    if n > expected && fill.len() == (n - expected) as usize {
                        run.extend(fill.into_iter().zip(expected..));
                    }
                    run.push((j, n))
                }
                None if comma_number(texts[j]) == Some(expected) => run.push((j, expected)),
                // The number lost entirely (owner): after a finished claim, a paragraph that
                // opens like the run's dependent claims (`The display … of claim 21`) and
                // refers back is the next claim.
                None if texts[j - 1].trim_end().ends_with(['.', '。'])
                    && refers_back(texts[j])
                    && opener(texts[j]).is_some_and(|o| {
                        run.iter()
                            .filter(|&&(k, _)| opener(texts[k]).as_ref() == Some(&o))
                            .count()
                            >= 2
                    }) =>
                {
                    run.push((j, expected))
                }
                // OCR lost the whole number and kept its full stop (`. The display of claim 1`).
                None if texts[j].starts_with(". ") && refers_back(texts[j]) => {
                    run.push((j, expected))
                }
                _ => {
                    if let Some(m) = renumbered(texts[j], expected) {
                        run.push((j, m));
                    }
                }
            }
            j += 1;
        }
        // A marked-up amended claim set: the sequence that explains the most claims, if it
        // finds more than the greedy run (owner: claims are deleted or merged, so the new
        // numbers run on and the old ones only grow).
        let greedy_max = run.last().map_or(1, |r| r.1);
        if let Some(better) = redline_run(texts, &numbers, i, greedy_max)
            && better.len() > run.len()
        {
            run = better;
        }
        let headed = texts[i.saturating_sub(HEADING_REACH)..i]
            .iter()
            .any(|t| is_heading(t))
            || starts_with_heading(texts[i]);
        let refers = run.iter().any(|&(k, _)| {
            REFERENCES
                .iter()
                .any(|r| texts[k].to_lowercase().contains(r))
        });
        if headed || (run.len() >= 2 && refers) {
            i = run.last().unwrap().0 + 1;
            sets.push(run);
        } else {
            i += 1;
        }
    }
    sets
}

/// The possible new numbers of a marked-up claim's label, and whether the label pairs two
/// numbers. The struck-out old number stands before the new one, separated (`4 2.`, `3:2.`,
/// `6-3.`, `13-7.`, `40:9.`: OCR reads a struck `1` as `4`), or after it, glued (`34.`,
/// `1149.`), where every split is a candidate; the sequence decides (`redline_run`). The
/// label ends with `.` or `,` before a capital (`459, The`), a stray `_` allowed.
fn label_candidates(text: &str) -> Option<(Vec<u32>, bool)> {
    let t = text.trim_start();
    let allowed = |c: char| c.is_ascii_digit() || " :-.,#§+&=*_".contains(c);
    let region: String = t.chars().take(14).take_while(|&c| allowed(c)).collect();
    // The label's end: the last `. ` or `, ` in the region with a capital after it.
    let end = (0..region.len())
        .rev()
        .filter(|&k| region.is_char_boundary(k))
        .find(|&k| {
            (region[k..].starts_with(". ") || region[k..].starts_with(", "))
                && t[k + 1..]
                    .trim_start()
                    .trim_start_matches('_')
                    .chars()
                    .next()
                    .is_some_and(char::is_uppercase)
        })?;
    let groups: Vec<&str> = region[..end]
        .split(|c: char| !c.is_ascii_digit())
        .filter(|g| !g.is_empty() && g.len() <= 5)
        .collect();
    let mut out = Vec::new();
    let paired = match groups.as_slice() {
        [] => return None,
        [g] => {
            for k in 1..=g.len() {
                out.extend(g[..k].parse::<u32>().ok());
                out.extend(g[g.len() - k..].parse::<u32>().ok());
            }
            false
        }
        // Separated, the old number comes first (`4 2.`, `6-3.`, `13-7.`): the new is the last.
        many => {
            out.extend(many.last().and_then(|g| g.parse::<u32>().ok()));
            true
        }
    };
    out.retain(|&n| (1..1000).contains(&n));
    out.sort_unstable();
    out.dedup();
    Some((out, paired))
}

/// The claim run from claim 1 at `start` as a marked-up amended claim set reads it: each
/// paragraph's label gives its possible new numbers (`label_candidates`), and the chosen
/// numbers run 1, 2, 3 … with as few gaps as possible — a deleted claim whose number came
/// out clean (`4. The-compuler-implementied`) would break the longer run that follows and is
/// left out. Only where at least two labels pair two numbers — separated, or glued with a
/// whole value beyond the greedy run's last claim (`83.` after claim 2): an ordinary claim
/// set has no label above its highest claim; `None` otherwise.
fn redline_run(
    texts: &[&str],
    numbers: &[Option<u32>],
    start: usize,
    greedy_max: u32,
) -> Option<Vec<(usize, u32)>> {
    let end = (start + 1..texts.len())
        .find(|&j| numbers[j] == Some(1))
        .unwrap_or(texts.len());
    let labels: Vec<(usize, Vec<u32>, bool)> = (start + 1..end)
        .filter_map(|j| label_candidates(texts[j]).map(|(c, p)| (j, c, p)))
        .collect();
    let glued_beyond = |j: usize| {
        let t = texts[j].trim_start();
        let digits = t.chars().take_while(char::is_ascii_digit).count();
        digits >= 2
            && t[..digits]
                .parse::<u32>()
                .is_ok_and(|n| n > greedy_max + MISSING)
    };
    if labels.iter().filter(|l| l.2 || glued_beyond(l.0)).count() < 2 {
        return None;
    }
    // best[n]: the best score of a run ending with claim n, and its last (paragraph, number)
    // node; a node's score is its predecessor's + 1, less one per number skipped.
    let mut best: std::collections::HashMap<u32, (i32, usize)> = Default::default();
    let mut nodes: Vec<(usize, u32, Option<usize>)> = vec![(start, 1, None)];
    best.insert(1, (1, 0));
    for (j, cands, _) in &labels {
        let mut found = Vec::new();
        for &n in cands {
            let prev = (n.saturating_sub(1 + MISSING).max(1)..n)
                .filter_map(|m| best.get(&m).map(|&(s, k)| (s - (n - 1 - m) as i32, k)))
                .max_by_key(|&(s, _)| s);
            if let Some((score, k)) = prev {
                found.push((n, score + 1, k));
            }
        }
        for (n, score, k) in found {
            if best.get(&n).is_none_or(|&(s, _)| score > s) {
                nodes.push((*j, n, Some(k)));
                best.insert(n, (score, nodes.len() - 1));
            }
        }
    }
    let (_, mut at) = best
        .values()
        .copied()
        .max_by_key(|&(s, k)| (s, std::cmp::Reverse(k)))?;
    let mut run = Vec::new();
    loop {
        let (j, n, prev) = nodes[at];
        run.push((j, n));
        match prev {
            Some(k) => at = k,
            None => break,
        }
    }
    run.reverse();
    Some(run)
}

/// A claim number of a marked-up amended claim set, the new number printed beside the
/// struck-out old one (`34. Strommesseinrichtung` for claim 3, formerly 4; `1149.`, `64H.`,
/// `4*.`: EP 23715853 CLMS-HWA): the leading digits' prefix that is the run's next number
/// (or up to `MISSING` after it), with something left over, before `.` and a capital.
fn renumbered(text: &str, expected: u32) -> Option<u32> {
    let t = text.trim_start();
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    if !(1..=5).contains(&digits) {
        return None;
    }
    let junk = t[digits..]
        .chars()
        .take_while(|&c| c != '.' && !c.is_whitespace())
        .count();
    if junk > 2 {
        return None;
    }
    let rest: String = t[digits..].chars().skip(junk).collect();
    let rest = rest.strip_prefix(". ")?;
    if !rest.chars().next()?.is_uppercase() {
        return None;
    }
    // A digit misread as a mark (`1%.` for `11.`, a German priority document), in a
    // dependent claim: the digits read are the expected number's, the mark where the rest is.
    let e = expected.to_string();
    if junk == 1 && e.len() == digits + 1 && e.starts_with(&t[..digits]) && refers_back(text) {
        return Some(expected);
    }
    (1..=digits)
        .rev()
        .filter(|&k| k < digits || junk > 0)
        .filter_map(|k| t[..k].parse::<u32>().ok())
        .find(|n| (expected..=expected + MISSING).contains(n))
}

/// A word label after the struck-out old one of a marked-up claim set
/// (`{Revendieation4{[Revendication 18]`, `HRevendication3H{Revendication 17]`: a French
/// letter's annex, EP 23715825): the new label's number. The old label is one token, glued
/// to the new one.
fn struck_label(text: &str) -> Option<u32> {
    let t = text.trim_start();
    let close = t.find(']')?;
    let head = &t[..close];
    if head.chars().count() > 40 {
        return None;
    }
    let (word, n) = head.rsplit_once(' ')?;
    if word.contains(char::is_whitespace) || !(1..=3).contains(&n.len()) {
        return None;
    }
    // Something before the label word: a clean `[Revendication 18]` is no struck label.
    let word = word.trim_start_matches('[').to_lowercase();
    ["revendication", "claim", "anspruch"]
        .iter()
        .any(|l| word.ends_with(l) && word.len() > l.len())
        .then(|| n.parse().ok())?
}

/// The first two words of a claim's text after its number (`The display` of `12. The
/// display (300) of claim 1`), starting with a capital: how dependent claims open.
fn opener(text: &str) -> Option<String> {
    let t = text.trim_start();
    let t = t.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == ',' || c == ' ');
    let words: Vec<&str> = t.split_whitespace().take(2).collect();
    (words.len() == 2 && words[0].chars().next()?.is_uppercase())
        .then(|| format!("{} {}", words[0], words[1].trim_end_matches(',')))
}

/// Whether a paragraph starts with a bracketed claim label holding a word
/// (`[Revendication 3]`, `【請求項3】`, `[청구항 3]`), not just a number.
fn word_label(text: &str) -> bool {
    let t = text.trim_start();
    // Also the CJK label words without their opening bracket (OCR lost it: `請求項8】`).
    if t.starts_with("請求項") || t.starts_with("청구항") {
        return true;
    }
    if struck_label(t).is_some() {
        return true;
    }
    let Some(rest) = t.strip_prefix(['[', '【']) else {
        return false;
    };
    let inner: String = rest
        .chars()
        .take_while(|&c| c != ']' && c != '】')
        .collect();
    inner.chars().any(char::is_alphabetic)
}

/// Whether a paragraph starts with a claims heading (`Patentansprüche 1. …`, `CLAIMS`).
fn starts_with_heading(text: &str) -> bool {
    let first = text
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_end_matches([':', '：', '.'])
        .to_lowercase();
    HEADINGS.contains(&first.as_str())
}

/// Whether `read` is `expected` with one digit left out (`1` for 11, `3` for 35).
fn dropped_digit(expected: u32, read: u32) -> bool {
    let e = expected.to_string();
    let r = read.to_string();
    e.len() == r.len() + 1 && (0..e.len()).any(|i| format!("{}{}", &e[..i], &e[i + 1..]) == r)
}

/// Whether a claim refers to another claim (a dependent claim, never a new set's claim 1).
fn refers_back(text: &str) -> bool {
    let t = text.to_lowercase();
    REFERENCES.iter().any(|r| t.contains(r))
}

/// For each paragraph, the number of the claim it starts, if it does.
pub fn claim_starts(texts: &[&str]) -> Vec<Option<u32>> {
    let mut out = vec![None; texts.len()];
    for set in claim_sets(texts) {
        for (k, n) in set {
            out[k] = Some(n);
        }
    }
    out
}

/// Words that introduce claim numbers, lower-cased (`claims 1 to 3`, `Ansprüche 1 bis 3`,
/// `revendications 1 à 3`, `請求項1～3`, `权利要求1-3`).
const CLAIM_WORDS: &[&str] = &[
    "claims",
    "claim",
    "ansprüche",
    "anspruchs",
    "anspruch",
    "revendications",
    "revendication",
    "請求項",
    "权利要求",
];

/// Words that make the numbers on both sides a range.
const RANGE: &[&str] = &[
    "to", "-", "–", "—", "bis", "à", "a", "から", "～", "~", "至", "내지", "through",
];

/// Words that join numbers in a list.
const LIST: &[&str] = &[
    ",", "or", "and", "oder", "und", "ou", "et", "或", "和", "、", "또는", "및",
];

/// Words meaning "the preceding claims" (all earlier ones).
const PRECEDING: &[&str] = &[
    "preceding claim",
    "previous claim",
    "vorhergehenden ansprüche",
    "vorangehenden ansprüche",
    "revendications précédentes",
    "前記いずれかの請求項",
];

/// The earlier claims that claim `own` refers back to, from its text.
pub fn references(text: &str, own: u32) -> Vec<u32> {
    let lower = text.to_lowercase();
    let mut out: Vec<u32> = Vec::new();
    if PRECEDING.iter().any(|p| lower.contains(p)) {
        out.extend(1..own);
    }
    // Korean: 제3항, 제1항 내지 제3항, 제1항 또는 제2항.
    let mut rest = lower.as_str();
    while let Some(i) = rest.find('제') {
        rest = &rest[i + '제'.len_utf8()..];
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        let after = rest[digits.len()..].trim_start();
        if !digits.is_empty() && after.starts_with('항') {
            if let Ok(n) = digits.parse::<u32>() {
                out.push(n);
            }
            // 내지 제N항: a range.
            let tail = after['항'.len_utf8()..].trim_start();
            if let Some(r) = tail.strip_prefix("내지") {
                let r = r.trim_start().trim_start_matches('제');
                let d: String = r.chars().take_while(char::is_ascii_digit).collect();
                if let (Ok(a), Ok(b)) = (digits.parse::<u32>(), d.parse::<u32>()) {
                    out.extend(a..=b);
                }
            }
        }
    }
    // The others: a claim word, then numbers joined by list and range words.
    for word in CLAIM_WORDS {
        let mut from = 0;
        while let Some(i) = lower[from..].find(word) {
            let start = from + i + word.len();
            from = start;
            out.extend(number_list(&lower[start..]));
        }
    }
    let mut out: Vec<u32> = out.into_iter().filter(|&n| n >= 1 && n < own).collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// Numbers at the start of `s`, joined by list and range words: ` 1, 2 or 5` → 1, 2, 5;
/// ` 1 to 3` → 1, 2, 3.
fn number_list(s: &str) -> Vec<u32> {
    let mut out = Vec::new();
    let mut rest = s;
    let mut range_from: Option<u32> = None;
    loop {
        rest = rest.trim_start();
        let digits: String = rest
            .chars()
            .take_while(|c| c.is_ascii_digit() || ('０'..='９').contains(c))
            .collect();
        if digits.is_empty() {
            break;
        }
        let ascii: String = digits
            .chars()
            .map(|c| {
                if c.is_ascii_digit() {
                    c
                } else {
                    char::from_u32(c as u32 - '０' as u32 + '0' as u32).unwrap()
                }
            })
            .collect();
        let Ok(n) = ascii.parse::<u32>() else { break };
        match range_from.take() {
            Some(a) if a <= n && n - a < 100 => out.extend(a..=n),
            _ => out.push(n),
        }
        rest = rest[digits.len()..].trim_start();
        if let Some(r) = RANGE.iter().find_map(|w| strip_word(rest, w)) {
            range_from = out.pop();
            rest = r;
        } else if let Some(r) = LIST.iter().find_map(|w| strip_word(rest, w)) {
            rest = r;
        } else {
            break;
        }
    }
    out
}

/// `s` without a leading `word` (a symbol, or a word followed by a non-letter).
fn strip_word<'a>(s: &'a str, word: &str) -> Option<&'a str> {
    let r = s.strip_prefix(word)?;
    let alpha_word = word.chars().all(|c| c.is_ascii_alphabetic());
    (!alpha_word || !r.starts_with(|c: char| c.is_alphabetic())).then_some(r)
}

/// The claim tree as a mermaid chart (ADR-0043): each dependent claim points to the claims it
/// refers back to, so independent claims (rounded) end up on top.
pub fn tree_mermaid(deps: &[(u32, Vec<u32>)]) -> String {
    let mut out = String::from("flowchart BT\n");
    out += "    %% okra: claim dependencies read from the claim texts (\"according to claim N\" and the like); check the claims\n";
    for (n, refs) in deps {
        if refs.is_empty() {
            out += &format!("    c{n}([\"claim {n}\"])\n");
        } else {
            out += &format!("    c{n}[\"claim {n}\"]\n");
        }
    }
    for (n, refs) in deps {
        for r in refs {
            out += &format!("    c{n} --> c{r}\n");
        }
    }
    out
}

/// The claim tree of a set: each claim with the claims that refer back to it, then the
/// independent claims nobody refers to: `1 ← 2, 3, 4; 4 ← 5; 11 ← 12; 14`.
pub fn tree(deps: &[(u32, Vec<u32>)]) -> String {
    let mut parts = Vec::new();
    for (n, refs) in deps {
        let children: Vec<String> = deps
            .iter()
            .filter(|(_, r)| r.contains(n))
            .map(|(c, _)| c.to_string())
            .collect();
        if !children.is_empty() {
            parts.push(format!("{n} ← {}", children.join(", ")));
        } else if refs.is_empty() {
            parts.push(n.to_string());
        }
    }
    parts.join("; ")
}

/// A claims heading: the whole paragraph is one (`CLAIMS`, `What is claimed is:`).
pub fn is_heading(text: &str) -> bool {
    let t = text
        .trim()
        .trim_end_matches([':', '：', '.', ','])
        .trim()
        .to_lowercase();
    if HEADINGS.contains(&t.as_str()) {
        return true;
    }
    // A one-word heading with OCR noise after it on its line (`Patentansprüche mE m wm 0 08 a`,
    // DE 19 52 862 A1): a few tokens of three characters at most.
    let mut words = t.split_whitespace();
    let first = words
        .next()
        .unwrap_or("")
        .trim_end_matches([':', '：', '.', ',']);
    let rest: Vec<&str> = words.collect();
    // Not `Claim 1` (a reply's heading for a claim it quotes).
    HEADINGS.contains(&first)
        && first != "claim"
        && !rest.is_empty()
        && rest.len() <= 8
        && rest.iter().all(|w| w.chars().count() <= 3)
        && rest.iter().any(|w| w.chars().any(char::is_alphabetic))
}

/// The claim number a paragraph starts with: `1.`, `1 .`, `1)`, `Claim 1`, `1.一种`,
/// `【請求項１】`, `청구항 1`; full-width digits folded.
pub fn leading_number(text: &str) -> Option<u32> {
    // A stray mark OCR put before the number (`{ 1. Verfahren`, DE 19 52 862 A1).
    let text = text.trim_start();
    let text = match text.strip_prefix(['{', '|']) {
        Some(r) if r.trim_start().starts_with(|c: char| c.is_ascii_digit()) => r,
        _ => text,
    };
    let t: String = text
        .trim_start()
        .chars()
        .map(|c| match c {
            '０'..='９' => char::from_u32(c as u32 - '０' as u32 + '0' as u32).unwrap(),
            '．' => '.',
            _ => c,
        })
        .collect();
    let digits = |s: &str| -> Option<(u32, usize)> {
        let n = s.chars().take_while(char::is_ascii_digit).count();
        if !(1..=3).contains(&n) {
            return None;
        }
        Some((s[..n].parse().ok()?, n))
    };
    // A hanging label moved to the front (`[Revendication 3] Matériau …`, FR A1).
    if let Some(i) = t.find(']')
        && crate::pipeline::patent::paranum::is_claim_label(&t[..=i])
    {
        return digits(t[1..i].rsplit(' ').next()?).map(|(n, _)| n);
    }
    if let Some(n) = struck_label(&t) {
        return Some(n);
    }
    for prefix in ["Claim ", "CLAIM "] {
        if let Some(rest) = t.strip_prefix(prefix) {
            return digits(rest.trim_start()).map(|(n, _)| n);
        }
    }
    // The CJK claim labels are unambiguous, also a few characters in (a heading glued on
    // by OCR: `특허청구의범위청구항1 …`).
    // WO pamphlets write `[請求項1]` and `[权利要求1]` with plain brackets (extended corpus:
    // 12 of 18 WO A1 without claims were Japanese or Chinese).
    for label in ["【請求項", "청구항", "[請求項", "[权利要求", "【权利要求"] {
        if let Some(i) = t.find(label)
            && t[..i].chars().count() <= LABEL_REACH
        {
            return digits(t[i + label.len()..].trim_start()).map(|(n, _)| n);
        }
    }
    // `請求項8】如請求項7之設備`: OCR lost the opening bracket (TW scans); the closing one
    // right after the number keeps out references (`如請求項7之`).
    if let Some(rest) = t.strip_prefix("請求項")
        && let Some((n, len)) = digits(rest)
        && rest[len..].starts_with('】')
    {
        return Some(n);
    }
    // The claims heading glued on by OCR (`Claims 1. A mobile robot`).
    let t = [
        "Claims",
        "CLAIMS",
        "Patentansprüche",
        "PATENTANSPRÜCHE",
        "Patentanspriiche",
        // CJK headings OCR ran into claim 1 (`权利要求书 1. 一种…`: WO 2025/255847 A1).
        "权利要求书",
        "特許請求の範囲",
        "청구범위",
        "Revendications",
        "REVENDICATIONS",
    ]
    .iter()
    .find_map(|h| t.strip_prefix(h))
    .map(|r| r.trim_start_matches([':', ' ']).to_string())
    .unwrap_or(t);
    let (n, len) = digits(&t)?;
    let rest = &t[len..];
    let rest = rest.strip_prefix(' ').unwrap_or(rest);
    // `1、一种…`: Chinese claims numbered with the ideographic comma, before CJK text only.
    if let Some(after) = rest.strip_prefix('、') {
        let next = after.trim_start().chars().next()?;
        return crate::pipeline::layout::digital::cjk(next).then_some(n);
    }
    // `2按权利要求1`: a Chinese claim's number run into its text, the full stop lost (CN
    // 85201789 U), when it refers back to a claim.
    if let Some(next) = rest.chars().next()
        && crate::pipeline::layout::digital::cjk(next)
        && rest.contains("权利要求")
    {
        return Some(n);
    }
    let rest = rest.strip_prefix(['.', ')'])?;
    // Something must follow: a word (`1. A method`) or CJK text (`1.一种`); a stray
    // underscore OCR put before it doesn't count (`21. _Herstellungsverfahren`).
    let next = rest.trim_start().trim_start_matches('_').chars().next()?;
    (next.is_alphabetic() || next == '(' || next == '[').then_some(n)
}

/// `4, The image display system …`: a claim number OCR read with a comma for the full stop,
/// or printed without one (`36 The display`, EP13817261 CLMS). Taken only as the next claim
/// of a run (`claim_sets`), and only before a capital letter, so a list like `4, 5 and 6`
/// is not.
fn comma_number(text: &str) -> Option<u32> {
    let t = text.trim_start();
    let n = t.chars().take_while(char::is_ascii_digit).count();
    if !(1..=3).contains(&n) {
        return None;
    }
    let rest = t[n..]
        .strip_prefix(", ")
        .or_else(|| t[n..].strip_prefix(' '))?;
    rest.chars()
        .next()?
        .is_uppercase()
        .then(|| t[..n].parse().ok())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_and_damaged_claim_numbers() {
        // GB 2 118 084 B: the heading with a comma, claim 1's number lost (`1. A` read `4`).
        let gb = [
            "CLAIMS,.",
            "4 rolling mill drive system, suitable for use on a mill comprising at least one stand",
            "2. A rolling mill drive system according to claim 1, in which …",
        ];
        assert_eq!(claim_starts(&gb), [None, Some(1), Some(2)]);
        // FR 2 437 806 A2: claims numbered with the degree sign.
        let fr = [
            "REVENDICATIONS",
            "1° Sacoche d'épaule, en particulier sacoche-photo",
            "2° Dispositif suivant la revendication 1",
        ];
        assert_eq!(claim_starts(&fr), [None, Some(1), Some(2)]);
        // DE 19 52 862 A1: noise after the heading, a stray brace before claim 1.
        let de = [
            "Patentansprüche mE m wm 0 08 a",
            "{ 1. Verfahren zum Herstellen einer Preßverbindung",
            "2. Verfahren nach Anspruch 1, dadurch gekennzeichnet",
        ];
        assert_eq!(claim_starts(&de), [None, Some(1), Some(2)]);
        // CN 85201789 U: claim 1's number misread, claim 2's run into its text.
        let cn = [
            "权利要求书",
            "人一种螺环行星式减速机构，其输入轴上有环回端杆，行星架以流动轴承支承于机体之上并带动输出轴",
            "2按权利要求1所说的机构，其特征在于",
        ];
        assert_eq!(claim_starts(&cn), [None, Some(1), Some(2)]);
        // CH 708 287 B1: the heading run into the single, unnumbered claim.
        let ch = format!(
            "Patentanspriiche Elektromagnetischer Zwei-Achsen-Linearmotor, {}",
            "mit einer Magnetstrecke ".repeat(8)
        );
        assert_eq!(claim_starts(&[ch.as_str()]), [Some(1)]);
        // A heading line followed by real words is no heading, nor `Claim 1`; degree signs
        // outside a claims section are no claim numbers.
        assert!(!is_heading("Claims of the earlier application were"));
        assert!(!is_heading("Claim 1"));
        let desc = [
            "[0018] Avantageusement, le matériau",
            "36° Y-cut LiTaO et 163° Y-cut",
            "2. Dispositif selon la revendication 1",
        ];
        assert_eq!(claim_starts(&desc)[1], None);
    }

    #[test]
    fn claim_one_misread_after_a_heading() {
        let texts = [
            "ANSPRÜCHE",
            "4. Strommesseinrichtung zur Messung eines elektrischen Stroms, mit a) einem Widerstand,",
            "2. Strommesseinrichtung nach Anspruch 1, dadurch gekennzeichnet, dass …",
            "3, Strommesseinrichtung nach Anspruch 1, dadurch gekennzeichnet, dass …",
        ];
        assert_eq!(claim_starts(&texts), [None, Some(1), Some(2), Some(3)]);
        // Not without the heading, nor a dependent claim.
        assert_eq!(claim_starts(&texts[1..]), [None, None, None]);
    }

    #[test]
    fn redline_runs_follow_the_new_numbers() {
        // EP 22741648 CLMS-HWA: deleted claims 3, 6, 9–11 (struck), a deleted claim 4 whose
        // number came out clean, the new numbers after the struck old ones.
        let texts = [
            "WHAT IS CLAIMED IS:",
            "1. A computer-implemented method comprising: receiving a selection.",
            "2. The computer-implemented method of claim 1, wherein …",
            "3—Fhecomputer-implemented-method-of-claim-1,",
            "4. The-compuler-implementied-method-of-claim-1,",
            "6-3. The computer-implemented method of claim 1, wherein …",
            "8-4. The computer-implemented method of claim 1, wherein …",
            "40-The computer-implemented method of claim 1,",
            "13-7. The computer-implemented method of claim 1, wherein …",
            "44-8. The computer-implemented method of claim 7, wherein …",
            "459, The computer-implemented method of claim 7, wherein …",
            "46-10. The computer-implemented method of claim 1, wherein …",
        ];
        let starts = claim_starts(&texts);
        assert_eq!(
            starts,
            [
                None,
                Some(1),
                Some(2),
                None,
                None,
                Some(3),
                Some(4),
                None,
                Some(7),
                Some(8),
                Some(9),
                Some(10)
            ]
        );
        assert_eq!(
            label_candidates("4 2. Mechanism—Bed according to claim 1")
                .unwrap()
                .0,
            [2]
        );
        assert!(label_candidates("3—Mechanism—according—to—Claim").is_none());
        // An ordinary claim set: no paired labels, no redline run.
        let plain = [
            "Claims",
            "1. A method.",
            "2. The method of claim 1.",
            "3. The method of claim 2.",
        ];
        let numbers: Vec<Option<u32>> = plain.iter().map(|t| leading_number(t)).collect();
        assert!(redline_run(&plain, &numbers, 1, 3).is_none());
    }

    #[test]
    fn marked_up_claim_sets() {
        let texts = [
            "Patentansprüche",
            "1. Strommesseinrichtung zur Messung eines Stroms.",
            "2. Strommesseinrichtung nach Anspruch 1, dadurch gekennzeichnet, dass …",
            "34. Strommesseinrichtung nach Anspruch 1, dadurch gekennzeichnet, dass …",
            "4*. Strommesseinrichtung nach einem der vorhergehenden Ansprüche, dass …",
            "64H. Strommesseinrichtung nach Anspruch 4, dadurch gekennzeichnet, dass …",
            "1149. Herstellungsverfahren für eine Strommesseinrichtung.",
        ];
        assert_eq!(
            claim_starts(&texts),
            [None, Some(1), Some(2), Some(3), Some(4), Some(6), None]
        );
        assert_eq!(renumbered("1149. Herstellungsverfahren", 10), Some(11));
        assert_eq!(renumbered("34. Strommesseinrichtung", 3), Some(3));
        assert_eq!(renumbered("34. Strommesseinrichtung", 7), None);
        assert_eq!(renumbered("3. Strommesseinrichtung", 3), None);
        assert_eq!(
            renumbered(
                "1%. Strommesseinrichtung nach einem der vorhergehenden Ansprüche",
                11
            ),
            Some(11)
        );
        assert_eq!(renumbered("1%. Strommesseinrichtung zur Messung", 11), None);
        assert_eq!(
            leading_number("21. _Herstellungsverfahren nach Anspruch 19"),
            Some(21)
        );
        assert_eq!(
            struck_label("{Revendieation4{[Revendication 18] Procédé"),
            Some(18)
        );
        assert_eq!(
            struck_label("HRevendication3H{Revendication 17] Procédé"),
            Some(17)
        );
        assert_eq!(struck_label("[Revendication 18] Procédé"), None);
        assert_eq!(
            leading_number("[Revendication—2HRevendication 16] Vitrage"),
            Some(16)
        );
    }

    #[test]
    fn a_claim_number_with_a_comma_continues_a_run_only() {
        assert_eq!(comma_number("4, The image display system"), Some(4));
        assert_eq!(comma_number("4, 5 and 6 are"), None);
        assert_eq!(comma_number("4. The system"), None);
        let texts = [
            "1. An image display system comprising a unit.",
            "2. The system according to claim 1.",
            "3. The system according to claim 2.",
            "4, The system according to claim 3.",
            "5. The system according to claim 4.",
        ];
        let sets = claim_sets(&texts);
        assert_eq!(
            sets[0].iter().map(|c| c.1).collect::<Vec<_>>(),
            [1, 2, 3, 4, 5]
        );
        // Not as a run's start, and not when it isn't the next number.
        let texts = [
            "1. A system.",
            "2. The system of claim 1.",
            "7, Then something.",
        ];
        assert_eq!(claim_sets(&texts)[0].len(), 2);
    }

    #[test]
    fn a_bare_number_inside_worded_claims_is_not_a_claim() {
        let texts = [
            "Revendications",
            "[Revendication 1] Verre comprenant : a. une lentille,",
            "1. un élément de guidage (20) d'un faisceau lumineux,",
            "[Revendication 2] Verre selon la revendication 1, dans lequel",
            "[Revendication 3] Verre selon la revendication 2, dans lequel",
        ];
        assert_eq!(
            claim_starts(&texts),
            [None, Some(1), None, Some(2), Some(3)]
        );
    }

    #[test]
    fn an_unnumbered_claim_that_opens_like_the_others() {
        let texts = [
            "Claims",
            "1. A display comprising a lens.",
            "2. The display of claim 1, wherein the lens is curved.",
            "3. The display of claim 2, wherein the lens is flat.",
            "The display of claim 3, wherein the lens is glass.",
            "5. The display of claim 4, wherein the lens is thin.",
        ];
        assert_eq!(claim_starts(&texts)[4], Some(4));
        assert_eq!(claim_starts(&texts)[5], Some(5));
    }

    #[test]
    fn unnumbered_claims_that_fill_a_gap_exactly() {
        let texts = [
            "Claims",
            "1. A display comprising a lens.",
            "2. The display of claim 1, wherein the lens is curved.",
            "There system of claim 2, where the lens is flat.",
            "There system of claim 2, where the lens is thin.",
            "5. The display of claim 4, wherein the lens is glass.",
        ];
        assert_eq!(
            claim_starts(&texts),
            [None, Some(1), Some(2), Some(3), Some(4), Some(5)]
        );
    }

    #[test]
    fn claim_one_without_its_number() {
        let texts = [
            ". An optical display comprising a lens.",
            "a. a microdisplay;",
            "2. The display of claim 1, wherein the lens is curved.",
            "3. The display of claim 2, wherein the lens is flat.",
        ];
        assert_eq!(claim_starts(&texts), [Some(1), None, Some(2), Some(3)]);
    }

    #[test]
    fn a_dropped_digit_continues_a_run() {
        let texts = [
            "Claims",
            "1. A display comprising a lens.",
            "2. The display of claim 1, wherein the lens is curved.",
            "3. The display of claim 1, wherein the lens is flat.",
            "4. The display of claim 1, wherein the lens is glass.",
            "5. The display of claim 1, wherein the lens is plastic.",
            "6. The display of claim 1, wherein the lens is red.",
            "7. The display of claim 1, wherein the lens is blue.",
            "8. The display of claim 1, wherein the lens is green.",
            "9. The display of claim 1, wherein the lens is thin.",
            "10. The display of claim 1, wherein the lens is thick.",
            "1. The display of claim 9, wherein the lens is coated.",
            "12. The display of claim 10, wherein the lens is tinted.",
            ". The display of claim 12, wherein the tint is grey.",
            "14. The display of claim 13, wherein the grey is dark.",
        ];
        let starts = claim_starts(&texts);
        assert_eq!(starts[11], Some(11));
        assert_eq!(starts[12], Some(12));
        assert_eq!(starts[13], Some(13));
        assert_eq!(starts[14], Some(14));
        assert!(dropped_digit(35, 3) && dropped_digit(35, 5) && !dropped_digit(35, 4));
        assert!(starts_with_heading(
            "Patentansprüche 1. Guanidinderivat der Formel"
        ));
        assert!(!starts_with_heading("12. Verfahren nach Anspruch 1"));
        assert_eq!(comma_number("36 The display of claim 1"), Some(36));
        assert_eq!(comma_number("36 the display"), None);
    }

    #[test]
    fn numbers() {
        assert_eq!(
            leading_number("Claims 1. A mobile robot (100), comprising:"),
            Some(1)
        );
        assert_eq!(leading_number("CLAIMS: 1. A method"), Some(1));
        assert_eq!(leading_number("請求項8】如請求項7之設備"), Some(8));
        assert_eq!(leading_number("請求項7之設備"), None);
        assert_eq!(leading_number("[Revendication 3] Matériau selon"), Some(3));
        // `[1]` numbers paragraphs in KR WO publications: not a claim number.
        assert_eq!(leading_number("[12] A method according to claim 1"), None);
        assert_eq!(leading_number("[0003] Matériau selon"), None);
        assert_eq!(
            leading_number("1. A wireless keyboard (1), comprising:"),
            Some(1)
        );
        assert_eq!(leading_number("12 . The method of claim 1"), Some(12));
        assert_eq!(leading_number("3) Verfahren nach Anspruch 1"), Some(3));
        assert_eq!(leading_number("1.一种移动终端"), Some(1));
        assert_eq!(leading_number("【請求項１２】前記…"), Some(12));
        assert_eq!(leading_number("청구항 3 제1항에 있어서"), Some(3));
        assert_eq!(leading_number("Claim 2: The device"), Some(2));
        assert_eq!(
            leading_number("특허성구의범위청구항1 디스플레이부;"),
            Some(1)
        );
        for t in [
            "[0012] The device",
            "2023. The year",
            "10 bits wide",
            "FIG. 1",
            "1.5 mm",
        ] {
            assert_eq!(leading_number(t), None, "{t}");
        }
    }

    #[test]
    fn back_references() {
        assert_eq!(
            references("The keyboard according to claim 1, wherein", 2),
            [1]
        );
        assert_eq!(
            references("The method of any one of claims 1 to 3, or claim 5", 6),
            [1, 2, 3, 5]
        );
        assert_eq!(references("as claimed in claims 1, 2 or 4", 7), [1, 2, 4]);
        assert_eq!(
            references("Verfahren nach einem der Ansprüche 1 bis 3", 4),
            [1, 2, 3]
        );
        assert_eq!(
            references("selon l'une quelconque des revendications 1 à 2", 5),
            [1, 2]
        );
        assert_eq!(references("請求項１～３のいずれかに記載の", 4), [1, 2, 3]);
        assert_eq!(references("根据权利要求1-3所述的移动终端", 5), [1, 2, 3]);
        assert_eq!(
            references("제1항 내지 제3항 중 어느 한 항에 있어서", 4),
            [1, 2, 3]
        );
        assert_eq!(references("제8 항에 있어서", 9), [8]);
        assert_eq!(references("according to any preceding claim", 4), [1, 2, 3]);
        // Only earlier claims; a claim number in an independent claim's own text isn't one.
        assert_eq!(
            references("A mobile terminal, comprising: a display (151)", 1),
            Vec::<u32>::new()
        );
        assert_eq!(references("the method of claim 9", 3), Vec::<u32>::new());
    }

    #[test]
    fn tree_as_mermaid() {
        let m = tree_mermaid(&[(1, vec![]), (2, vec![1]), (3, vec![1, 2])]);
        assert!(
            m.starts_with("flowchart BT\n    %% okra: claim dependencies"),
            "{m}"
        );
        for l in [
            "c1([\"claim 1\"])",
            "c2[\"claim 2\"]",
            "c2 --> c1",
            "c3 --> c1",
            "c3 --> c2",
        ] {
            assert!(m.contains(l), "{l} in {m}");
        }
    }

    #[test]
    fn trees() {
        let deps = vec![
            (1, vec![]),
            (2, vec![1]),
            (3, vec![1]),
            (4, vec![1, 2]),
            (5, vec![4]),
            (6, vec![]),
            (7, vec![]),
            (8, vec![7]),
        ];
        assert_eq!(tree(&deps), "1 ← 2, 3, 4; 2 ← 4; 4 ← 5; 6; 7 ← 8");
    }

    #[test]
    fn runs_with_heading_or_references() {
        let texts = [
            "[0050] Steps: 1. first", // a numbered list in the description, not claims
            "1. Measure the value.",
            "2. Store it.",
            "CLAIMS",
            "1. A wireless keyboard, comprising:",
            "a body (10);",
            "2. The wireless keyboard according to claim 1, wherein …",
            "4. The wireless keyboard according to claim 2.", // 3 missed by OCR
            "Patentansprüche",
            "1. Tastatur, umfassend:",
            "2. Tastatur nach Anspruch 1.",
            "Abstract",
        ];
        let got = claim_starts(&texts);
        assert_eq!(
            got,
            [
                None,
                None,
                None,
                None,
                Some(1),
                None,
                Some(2),
                Some(4),
                None,
                Some(1),
                Some(2),
                None
            ]
        );
        // No heading, but back-references: still claims.
        let texts = [
            "1. A method.",
            "2. The method of claim 1.",
            "3. The method of claim 2.",
        ];
        assert_eq!(claim_starts(&texts), [Some(1), Some(2), Some(3)]);
    }
}
