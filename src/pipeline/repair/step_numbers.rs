//! Box numbers of flowcharts taken from the description (owner's goal: > 95 % correct
//! charts). The description cites each step by its number next to the step's words
//! ("… for entry into a database 1502. (Step 1602)", "registering the user, step 1606"), so
//! a box whose number OCR missed (handwritten `1604`), cut (`16` for `1602`) or misread
//! (`s12` for `812`, a stray `4`) gets the number whose surrounding words match its text,
//! within the chart's own family of numbers (16xx). Pure functions on the Mermaid text.

use std::collections::{HashMap, HashSet};

/// Words on each side of a number cited without `step` that may describe it.
const AROUND: usize = 6;
/// Share of a box's words found around a number for it to count, and the lead it needs
/// over the next number.
const MIN_SHARE: f32 = 0.5;
const MIN_LEAD: f32 = 0.2;

/// Words that say nothing about a step.
const STOP: &[&str] = &[
    "the", "and", "for", "with", "from", "into", "that", "this", "are", "was", "has", "have",
    "not", "its", "then", "than", "step", "steps", "which", "said", "such", "will", "can", "may",
    "each", "one", "all", "any", "being", "been", "there", "their", "where",
];

/// The step words (stems) of one citation: those that describe the step, and those near
/// it that may (counted half).
type Context = (HashSet<String>, HashSet<String>);

/// Where each number is cited in the description, with the words that describe its step.
/// How a citation reads decides which words those are, within its sentence:
/// - `… first authenticates the user. (Step 1612)`: the sentence before;
/// - `At step 810, the embodiment uses the admask …`: the rest of its sentence;
/// - `… proceeds to step 818`, `From step 810, …`: a transition, not a description: none;
/// - `step 1606` otherwise: its sentence;
/// - a number without `step` (`database 1502`): the words just around it, counted half.
pub struct Citations {
    near: HashMap<String, Vec<Context>>,
    /// How telling each stem is: ln(contexts / contexts with it). `TAGMASK` against
    /// `ADMASK` tells neighbouring steps apart; `mask` and `bits` do not.
    weight: HashMap<String, f32>,
}

/// The description's citations of numbers of three or four digits (`1602`, `812`).
pub fn citations(description: &str) -> Citations {
    let mut near: HashMap<String, Vec<Context>> = HashMap::new();
    let stems = |ts: &[String]| -> HashSet<String> {
        ts.iter().filter(|w| content(w)).map(|w| stem(w)).collect()
    };
    let words = |t: &str| -> Vec<String> {
        t.split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_lowercase)
            .collect()
    };
    let number = |t: &str| (3..=4).contains(&t.len()) && t.chars().all(|c| c.is_ascii_digit());
    let sentences = sentences(description);
    for (si, sentence) in sentences.iter().enumerate() {
        let toks = words(sentence);
        let lead = sentence.trim_start();
        // `(Step 1612)` standing after the sentence it closes.
        let closing =
            lead.starts_with('(') && toks.first().is_some_and(|w| w == "step") && toks.len() <= 3;
        for (k, t) in toks.iter().enumerate() {
            if !number(t) {
                continue;
            }
            let prev = k.checked_sub(1).map(|p| toks[p].as_str());
            let prev2 = k.checked_sub(2).map(|p| toks[p].as_str());
            let ctx: Context = if prev == Some("step") {
                match prev2 {
                    Some("to" | "from") => continue,
                    _ if closing => match si.checked_sub(1) {
                        Some(p) => (stems(&words(&sentences[p])), HashSet::new()),
                        None => continue,
                    },
                    Some("at" | "during" | "in" | "by") => (stems(&toks[k + 1..]), HashSet::new()),
                    _ if k <= 1 => (stems(&toks[k + 1..]), HashSet::new()),
                    _ if sentence[..].contains(&format!("(step {t})"))
                        || sentence.to_lowercase().contains(&format!("(step {t})")) =>
                    {
                        (stems(&toks[..k.saturating_sub(1)]), HashSet::new())
                    }
                    _ => (stems(&toks), HashSet::new()),
                }
            } else {
                let lo = k.saturating_sub(AROUND);
                let hi = (k + 1 + AROUND).min(toks.len());
                (HashSet::new(), stems(&toks[lo..hi]))
            };
            near.entry(t.clone()).or_default().push(ctx);
        }
    }
    let total = near.values().map(Vec::len).sum::<usize>().max(1) as f32;
    let mut df: HashMap<String, usize> = HashMap::new();
    for (main, minor) in near.values().flatten() {
        for w in main.union(minor) {
            *df.entry(w.clone()).or_insert(0) += 1;
        }
    }
    let weight = df
        .into_iter()
        .map(|(w, n)| (w, (total / n as f32).ln().max(0.1)))
        .collect();
    Citations { near, weight }
}

/// The description cut into sentences (at `.` `;` `!` `?` followed by a space), keeping a
/// figure reference whole (`FIG. 2`).
fn sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = text.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        cur.push(c);
        let end = matches!(c, '.' | ';' | '!' | '?')
            && chars.get(i + 1).is_some_and(|n| n.is_whitespace())
            && !cur.trim_end_matches('.').to_uppercase().ends_with("FIG")
            && !cur.trim_end_matches('.').to_uppercase().ends_with("NO");
        if end {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur);
    }
    out
}

/// A word that can describe a step: three letters or more, not a stop word.
fn content(w: &str) -> bool {
    w.len() >= 3 && w.chars().all(char::is_alphabetic) && !STOP.contains(&w)
}

/// A word without its ending, cut to six letters: `registering`, `registered` → `regist`.
fn stem(w: &str) -> String {
    let mut w = w.to_string();
    for end in ["ations", "ation", "ings", "ing", "ed", "es", "s"] {
        if w.len() >= end.len() + 4 && w.ends_with(end) {
            w.truncate(w.len() - end.len());
            break;
        }
    }
    w.chars().take(6).collect()
}

/// A box of the chart: its id, its number as written, its text.
struct Box_ {
    id: String,
    number: Option<String>,
    text: String,
}

/// `chart` with box numbers checked against the description. A box's number is kept when
/// the description cites it and its words fit the box, and replaced by a cited number of
/// the chart's family that clearly fits better when it is missing, uncited, shorter than
/// the family's (`4` for `604`), claimed by a box that fits it better (`518` read beside box
/// 516), or barely fits. A number OCR read into a decision's text (`518 -Are the Cards …`)
/// is taken out of it. `figure`: the sheet's figure label (`FIG. 16`), for the family when
/// OCR read no number. Returns the chart and how many numbers changed.
pub fn fix_chart(chart: &str, cites: &Citations, figure: Option<&str>) -> (String, usize) {
    let mut boxes = parse(chart);
    if boxes.is_empty() {
        return (chart.to_string(), 0);
    }
    let cited = |n: &str| cites.near.contains_key(n);
    // A cited number at the start of the text: the box's number, read into its text.
    let mut moved = 0;
    for b in &mut boxes {
        let first: String = b.text.chars().take_while(char::is_ascii_digit).collect();
        // A number on its own: a space or a mark follows (`518 -Are …`), not a letter (`604h`).
        let alone = b.text[first.len()..]
            .chars()
            .next()
            .is_some_and(|c| c.is_whitespace() || matches!(c, '-' | '—' | ':' | '.'));
        if (3..=4).contains(&first.len())
            && alone
            && cited(&first)
            && b.number.as_deref().is_none_or(|n| n == first || !cited(n))
        {
            let rest = b.text[first.len()..].trim_start_matches([' ', '-', '—', ':']);
            b.text = rest.to_string();
            if b.number.as_deref() != Some(first.as_str()) {
                b.number = Some(first);
            }
            moved += 1;
        }
    }
    // The chart's family: the hundreds of its cited numbers, else the figure's number.
    let mut families: HashMap<String, usize> = HashMap::new();
    for n in boxes
        .iter()
        .filter_map(|b| b.number.as_deref())
        .filter(|n| cited(n))
    {
        *families.entry(family(n)).or_insert(0) += 1;
    }
    // Ties broken by the family itself, not by hash order (outputs must not change from run
    // to run: US4041467 Fig. 2's box number did).
    let fam = families
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)))
        .map(|(f, _)| f)
        .or_else(|| {
            figure
                .map(|f| {
                    f.chars()
                        .skip_while(|c| !c.is_ascii_digit())
                        .take_while(char::is_ascii_digit)
                        .collect::<String>()
                })
                .filter(|f| !f.is_empty())
        });
    let Some(fam) = fam else {
        return (chart.to_string(), 0);
    };
    // In order: equal fits are then decided the same way every run.
    let mut candidates: Vec<String> = cites
        .near
        .keys()
        .filter(|n| family(n) == fam)
        .cloned()
        .collect();
    candidates.sort();
    let words_of = |b: &Box_| -> HashSet<String> {
        b.text
            .split(|c: char| !c.is_alphanumeric())
            .map(str::to_lowercase)
            .filter(|w| content(w))
            .map(|w| stem(&w))
            .collect()
    };
    // Share of the box's words (weighted by how telling they are) that the citation has.
    let w = |x: &String| cites.weight.get(x).copied().unwrap_or(0.0);
    let fit = |words: &HashSet<String>, n: &str| -> f32 {
        let all: f32 = words.iter().map(w).sum();
        if all == 0.0 {
            return 0.0;
        }
        cites.near.get(n).map_or(0.0, |ctxs| {
            ctxs.iter()
                .map(|(main, minor)| {
                    let b: f32 = words.iter().filter(|x| main.contains(*x)).map(w).sum();
                    let a: f32 = words
                        .iter()
                        .filter(|x| minor.contains(*x) && !main.contains(*x))
                        .map(w)
                        .sum();
                    (b + 0.5 * a) / all
                })
                .fold(0.0, f32::max)
        })
    };
    let words: Vec<HashSet<String>> = boxes.iter().map(words_of).collect();
    // Numbers that stand: cited, of the family, fitting, and not claimed by a box that
    // fits them better.
    let keeps = |k: usize, boxes: &[Box_]| -> bool {
        let Some(n) = boxes[k].number.as_deref() else {
            return false;
        };
        if !cited(n) || family(n) != fam {
            return false;
        }
        let mine = fit(&words[k], n);
        let rival = boxes
            .iter()
            .enumerate()
            .any(|(o, b)| o != k && b.number.as_deref() == Some(n) && fit(&words[o], n) > mine);
        !rival
    };
    let mut assigned: HashMap<usize, String> = HashMap::new();
    // How clearly each number taken from the words won (for clashes in the order check).
    let mut lead: HashMap<usize, f32> = HashMap::new();
    let mut used: HashSet<String> = (0..boxes.len())
        .filter(|&k| keeps(k, &boxes))
        .filter_map(|k| boxes[k].number.clone())
        .collect();
    // Twice: a number freed by one box can go to the box it belongs to.
    for k in (0..boxes.len()).chain(0..boxes.len()) {
        if assigned.contains_key(&k) {
            continue;
        }
        let standing = keeps(k, &boxes)
            && !assigned
                .values()
                .any(|n| Some(n.as_str()) == boxes[k].number.as_deref());
        // A stray short numeral (`5` beside START, `4` for `604`): not the box's number.
        let stray = !standing
            && boxes[k]
                .number
                .as_deref()
                .is_some_and(|n| n.len() < fam.len() + 2);
        if words[k].len() < 2 {
            if stray {
                assigned.insert(k, String::new());
            }
            continue;
        }
        let own = if standing {
            fit(&words[k], boxes[k].number.as_deref().unwrap())
        } else {
            0.0
        };
        let mut scored: Vec<(f32, &String)> = candidates
            .iter()
            .filter(|n| !used.contains(*n))
            .map(|n| (fit(&words[k], n), n))
            .collect();
        scored.sort_by(|a, b| b.0.total_cmp(&a.0));
        let (Some(&(s1, n1)), s2) = (scored.first(), scored.get(1).map_or(0.0, |x| x.0)) else {
            continue;
        };
        let clear = s1 >= MIN_SHARE && s1 - s2.max(own) >= MIN_LEAD;
        // A number OCR read and the description cites gives way only to a clearly better fit on
        // enough words (a formula box keeps few: `SET qTO Q, SET g`; `816` read beside box
        // 814, whose words the description gives at step 814).
        let replace = !standing || (words[k].len() >= 3 && s1 >= 0.6);
        if clear && replace {
            if standing {
                used.remove(boxes[k].number.as_deref().unwrap());
            }
            used.insert(n1.clone());
            assigned.insert(k, n1.clone());
            lead.insert(k, s1 - s2.max(own));
        } else if stray {
            assigned.insert(k, String::new());
        }
    }
    let from_words: Vec<usize> = assigned
        .iter()
        .filter(|(_, n)| !n.is_empty())
        .map(|(k, _)| *k)
        .collect();
    let mut changed = assigned.len() + moved;
    let before: Vec<Option<String>> = boxes.iter().map(|b| b.number.clone()).collect();
    for (k, n) in assigned {
        boxes[k].number = (!n.is_empty()).then_some(n);
    }
    let links = Links::of(chart, &boxes);
    // Numbers that leave no room clash with one another: the one that won least clearly
    // goes first, and the check repeats (`1604` on box 1606 against `1602` on box 1602).
    let mut left: Vec<usize> = from_words;
    loop {
        let bad: Vec<usize> = left
            .iter()
            .copied()
            .filter(|&k| !links.room(k, &boxes, &candidates))
            .collect();
        let Some(&worst) = bad.iter().min_by(|a, b| lead[a].total_cmp(&lead[b])) else {
            break;
        };
        boxes[worst].number = before[worst].clone().filter(|n| cited(n));
        changed -= 1;
        left.retain(|&k| k != worst);
    }
    changed += fill_chains(&links, &mut boxes, &candidates, |k, b: &[Box_]| keeps(k, b));
    if changed == 0 {
        return (chart.to_string(), 0);
    }
    (rewrite(chart, &boxes), changed)
}

/// An arrow token: two dashes or more, then `>` (`-->`, `--->`, `-->|Yes|`).
fn arrow(tok: &str) -> bool {
    let rest = tok.trim_start_matches('-');
    tok.len() - rest.len() >= 2 && rest.starts_with('>')
}

/// The chart's arrows: each box's successors and predecessors.
struct Links {
    succ: HashMap<usize, Vec<usize>>,
    pred: HashMap<usize, Vec<usize>>,
}

impl Links {
    fn of(chart: &str, boxes: &[Box_]) -> Links {
        let index: HashMap<&str, usize> = boxes
            .iter()
            .enumerate()
            .map(|(k, b)| (b.id.as_str(), k))
            .collect();
        let mut l = Links {
            succ: HashMap::new(),
            pred: HashMap::new(),
        };
        for line in chart.lines() {
            let t: Vec<&str> = line.split_whitespace().collect();
            if t.len() >= 3
                && arrow(t[1])
                && let (Some(&x), Some(&y)) = (index.get(t[0]), index.get(t[t.len() - 1]))
            {
                l.succ.entry(x).or_default().push(y);
                l.pred.entry(y).or_default().push(x);
            }
        }
        l
    }

    /// The one box after `k` in a plain chain (one arrow out of `k`, one into the next).
    fn next(&self, k: usize) -> Option<usize> {
        match self.succ.get(&k).map(Vec::as_slice) {
            Some([n]) if self.pred.get(n).is_some_and(|p| p.len() == 1) => Some(*n),
            _ => None,
        }
    }

    /// The one box before `k` in a plain chain.
    fn prev(&self, k: usize) -> Option<usize> {
        match self.pred.get(&k).map(Vec::as_slice) {
            Some([p]) if self.succ.get(p).is_some_and(|s| s.len() == 1) => Some(*p),
            _ => None,
        }
    }

    /// Box `k`'s number leaves room in its chain: back to the nearest numbered box and on to
    /// the next, there are at least as many cited numbers in between as boxes, in order
    /// (`registering the user` two boxes after 1602 cannot be 1604).
    fn room(&self, k: usize, boxes: &[Box_], candidates: &[String]) -> bool {
        let num = |b: &Box_| b.number.as_deref().and_then(|n| n.parse::<u32>().ok());
        let Some(me) = num(&boxes[k]) else {
            return true;
        };
        let cited: Vec<u32> = candidates.iter().filter_map(|n| n.parse().ok()).collect();
        let between = |a: u32, b: u32| cited.iter().filter(|&&n| n > a && n < b).count();
        for back in [true, false] {
            let (mut at, mut gap) = (k, 0);
            for _ in 0..12 {
                let Some(n) = (if back { self.prev(at) } else { self.next(at) }) else {
                    break;
                };
                if n == k {
                    break;
                }
                if let Some(other) = num(&boxes[n]) {
                    let ok = if back {
                        other < me && between(other, me) >= gap
                    } else {
                        other > me && between(me, other) >= gap
                    };
                    if !ok {
                        return false;
                    }
                    break;
                }
                gap += 1;
                at = n;
            }
        }
        true
    }
}

/// Unnumbered boxes in a chain between two numbered boxes, given the cited numbers that lie
/// between those two, in order, when there are exactly as many (charts number their steps in
/// flow order: 1608 → ? → 1612 with 1610 cited).
fn fill_chains(
    links: &Links,
    boxes: &mut [Box_],
    candidates: &[String],
    keeps: impl Fn(usize, &[Box_]) -> bool,
) -> usize {
    let num = |b: &Box_| b.number.as_deref().and_then(|n| n.parse::<u32>().ok());
    let mut used: HashSet<String> = boxes.iter().filter_map(|b| b.number.clone()).collect();
    let mut filled = 0;
    for start in 0..boxes.len() {
        if boxes[start].number.is_none()
            || !keeps(start, boxes) && !candidates.contains(boxes[start].number.as_ref().unwrap())
        {
            continue;
        }
        let Some(lo) = num(&boxes[start]) else {
            continue;
        };
        let mut chain = Vec::new();
        let mut at = start;
        let end = loop {
            let Some(next) = links.next(at) else {
                break None;
            };
            if next == start || chain.len() > 8 {
                break None;
            }
            if boxes[next].number.is_some() {
                break Some(next);
            }
            chain.push(next);
            at = next;
        };
        let Some(end) = end else { continue };
        let Some(hi) = num(&boxes[end]) else { continue };
        if chain.is_empty() || hi <= lo || !candidates.contains(boxes[end].number.as_ref().unwrap())
        {
            continue;
        }
        let mut between: Vec<u32> = candidates
            .iter()
            .filter(|n| !used.contains(*n))
            .filter_map(|n| n.parse::<u32>().ok())
            .filter(|&n| n > lo && n < hi)
            .collect();
        between.sort_unstable();
        if between.len() == chain.len() {
            for (k, n) in chain.into_iter().zip(between) {
                boxes[k].number = Some(n.to_string());
                used.insert(n.to_string());
                filled += 1;
            }
        }
    }
    filled
}

/// The chart's weak arrows (`--->`: direction by the top rule only) pointed from the lower
/// to the higher step number when both boxes now carry comparable numbers (as many digits;
/// a column flowing upward, US8676707 Fig. 3: 320 → 322), and written as plain arrows.
/// Run after `fix_chart`, so the numbers are the repaired ones.
pub fn orient(chart: &str) -> String {
    let numbers: HashMap<String, u32> = parse(chart)
        .into_iter()
        .filter_map(|b| Some((b.id, b.number?.parse::<u32>().ok()?)))
        .collect();
    let mut out = String::with_capacity(chart.len());
    for line in chart.split_inclusive('\n') {
        let t = line.trim_start();
        let Some(i) = t.find(" --->") else {
            out.push_str(line);
            continue;
        };
        let indent = &line[..line.len() - t.len()];
        let a = &t[..i];
        let rest = &t[i + " --->".len()..];
        // `|label| b` or ` b`, with the line's end.
        let (label, b_end) = match rest.strip_prefix('|') {
            Some(r) => match r.split_once('|') {
                Some((l, b)) => (Some(l), b),
                None => (None, rest),
            },
            None => (None, rest),
        };
        let b = b_end.trim();
        let newline = if line.ends_with('\n') { "\n" } else { "" };
        let turn = match (numbers.get(a), numbers.get(b)) {
            (Some(&p), Some(&q)) => p > q && p.to_string().len() == q.to_string().len(),
            _ => false,
        };
        let (from, to) = if turn { (b, a) } else { (a, b) };
        match label {
            Some(l) => out.push_str(&format!("{indent}{from} -->|{l}| {to}{newline}")),
            None => out.push_str(&format!("{indent}{from} --> {to}{newline}")),
        }
    }
    out
}

/// `1602` → `16`, `812` → `8`: the hundreds.
fn family(n: &str) -> String {
    n[..n.len() - 2].to_string()
}

/// How a mermaid subgraph line (a box drawn around boxes) starts.
const SUBGRAPH: &str = "subgraph ";

fn parse(chart: &str) -> Vec<Box_> {
    let mut out = Vec::new();
    for line in chart.lines() {
        let t = line.trim_start();
        if t.starts_with("%%") || t.contains("-->") || t.contains("---") {
            continue;
        }
        let (Some(i), Some(j)) = (line.find('"'), line.rfind('"')) else {
            continue;
        };
        if j <= i {
            continue;
        }
        // A box drawn around boxes is a subgraph: `subgraph n1200["1200: …"]`.
        let t = t.strip_prefix(SUBGRAPH).unwrap_or(t);
        let id: String = t
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        if id.is_empty() {
            continue;
        }
        let label = &line[i + 1..j];
        let (number, text) = match label.split_once(": ") {
            Some((n, rest)) if !n.is_empty() && n.len() <= 6 && !n.contains(' ') => {
                (Some(n.to_string()), rest.to_string())
            }
            _ => (None, label.to_string()),
        };
        out.push(Box_ { id, number, text });
    }
    out
}

fn rewrite(chart: &str, boxes: &[Box_]) -> String {
    // New ids: `n<number>` for a numbered box when free, else the old id.
    let mut taken: HashSet<String> = HashSet::new();
    let mut ids: HashMap<String, String> = HashMap::new();
    for b in boxes {
        let want = b.number.as_ref().map(|n| format!("n{n}"));
        let id = match want {
            Some(w) if !taken.contains(&w) => w,
            _ if !taken.contains(&b.id) => b.id.clone(),
            _ => format!("{}_", b.id),
        };
        taken.insert(id.clone());
        ids.insert(b.id.clone(), id);
    }
    let rename_id = |tok: &str| ids.get(tok).cloned().unwrap_or_else(|| tok.to_string());
    let mut out = String::with_capacity(chart.len());
    for line in chart.split_inclusive('\n') {
        let t = line.trim_start();
        let indent = &line[..line.len() - t.len()];
        if t.contains("-->") || t.contains("---") {
            let mut s = String::new();
            for (k, part) in t.split(' ').enumerate() {
                if k > 0 {
                    s.push(' ');
                }
                let (core, rest) = part.split_at(part.trim_end().len());
                s.push_str(&rename_id(core));
                s.push_str(rest);
            }
            out.push_str(indent);
            out.push_str(&s);
            continue;
        }
        let keyword = if t.starts_with(SUBGRAPH) {
            SUBGRAPH
        } else {
            ""
        };
        let id: String = t[keyword.len()..]
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        match (boxes.iter().find(|b| b.id == id), line.find('"')) {
            (Some(b), Some(q)) if !id.is_empty() => {
                let close = line.rfind('"').unwrap_or(q);
                out.push_str(indent);
                out.push_str(keyword);
                out.push_str(&rename_id(&id));
                out.push_str(&line[indent.len() + keyword.len() + id.len()..=q]);
                match &b.number {
                    Some(n) if b.text.is_empty() => out.push_str(n),
                    Some(n) => out.push_str(&format!("{n}: {}", b.text)),
                    None => out.push_str(&b.text),
                }
                out.push_str(&line[close..]);
            }
            _ => out.push_str(line),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const DESC: &str = "To register, the user submits authentication information and the master \
        account number for entry into a database 1502. (Step 1602). To register with RAD system \
        1500, the user must be a valid holder of the master credit card. (Step 1604). Once \
        registered, step 1606, the user obtains a RAD 1504, step 1608. When the user initiates \
        communication with the support server, step 1610, the server authenticates the user. \
        (Step 1612).";

    #[test]
    fn missing_and_misread_numbers_from_the_description() {
        let chart = "flowchart TD\n    n16[\"16: submitting user authentication information and the master account number for entry into a database\"]\n    b2[\"determining whether the user is a valid user\"]\n    b3[\"registering the user if a valid user\"]\n    n1608[\"1608: obtaining a software package\"]\n    n16 --> b2\n    b2 --> b3\n    b3 --> n1608\n";
        let (out, n) = fix_chart(chart, &citations(DESC), None);
        assert!(out.contains("n1602[\"1602: submitting user"), "{out}");
        assert!(out.contains("n1604[\"1604: determining whether"), "{out}");
        assert!(out.contains("n1602 --> n1604"), "{out}");
        assert!(n >= 2);
    }

    #[test]
    fn weak_arrows_change_nothing_in_the_repair() {
        let chart = "flowchart TD\n    n16[\"16: submitting user authentication information and the master account number for entry into a database\"]\n    b2[\"determining whether the user is a valid user\"]\n    b3[\"registering the user if a valid user\"]\n    n1608[\"1608: obtaining a software package\"]\n    n16 --> b2\n    b2 --> b3\n    b3 --> n1608\n";
        let weak = chart.replace(" --> ", " ---> ");
        let (a, _) = fix_chart(chart, &citations(DESC), None);
        let (b, _) = fix_chart(&weak, &citations(DESC), None);
        assert_eq!(a, b.replace(" ---> ", " --> "));
    }

    #[test]
    fn weak_arrows_follow_the_numbers() {
        let chart = "flowchart TD\n    n320[\"320: Add\"]\n    n322[\"322: Add more\"]\n    b1[\"Start\"]\n    n322 ---> n320\n    b1 ---> n320\n    n320 --> n322\n";
        let out = orient(chart);
        assert!(
            out.contains("    n320 --> n322\n    b1 --> n320\n"),
            "{out}"
        );
        assert!(!out.contains("--->"), "{out}");
    }

    #[test]
    fn a_cited_number_stays() {
        let chart = "flowchart TD\n    n1608[\"1608: obtaining a software package\"]\n";
        let (out, n) = fix_chart(chart, &citations(DESC), None);
        assert_eq!((out.as_str(), n), (chart, 0));
    }

    #[test]
    fn a_number_read_into_the_text_and_a_stray_numeral() {
        let chart = "flowchart TD\n    b1[\"1612 authenticating the user\"]\n    n5([\"5: START\"])\n    n1608[\"1608: obtaining a software package\"]\n";
        let (out, _) = fix_chart(chart, &citations(DESC), None);
        assert!(
            out.contains("n1612[\"1612: authenticating the user\"]"),
            "{out}"
        );
        assert!(out.contains("([\"START\"])"), "{out}");
        let chart =
            "flowchart TD\n    b1[\"1612h\"]\n    n1608[\"1608: obtaining a software package\"]\n";
        let (out, _) = fix_chart(chart, &citations(DESC), None);
        assert!(out.contains("[\"1612h\"]"), "{out}");
    }
}
