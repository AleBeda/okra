//! Stitch recipes (PLAN 39, ADR-0192): which of a folder's texts `okra stitch --recipes`
//! puts in which collection. okra only matches file names and the dates in them; what the
//! documents are is the user's to say, in the recipe. A recipe is either
//! - a *set*: `files` (patterns, each must match), `also` (taken if present), `unless`
//!   (other outputs that, written, rule this one out); or
//! - *rounds*: `each` (an anchor pattern: one collection per matching file, by date) and
//!   `with` (companions: each joins the anchor nearest in date, within `days`, and only
//!   one), with `rounds` = all (numbered outputs), first or last.
//!
//! Patterns are `*`, `?` and `{a,b}` alternatives, matched against the documents' names
//! whatever their text suffix (`.md`, `.md.txt`, `_md.txt`; `.txt` only where the pattern
//! says `.txt`); the files one pattern matches come in natural order (`D2` before `D10`).
//! Recipes come from `stitch.toml` in okra's preferences, then from `okra-stitch.toml` in
//! the folder and the folders above it, the nearest last: an entry for the same output
//! replaces the earlier one whole, `off` turns one off.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};

use chrono::NaiveDate;
use serde::Deserialize;

/// The recipe file in okra's preferences.
pub const FILE: &str = "stitch.toml";
/// The recipe file of a folder (and its subfolders).
pub const FOLDER_FILE: &str = "okra-stitch.toml";
/// Where stitched sources are set aside (PLAN 39, second step); read like the folder.
pub const SET_ASIDE: &str = "STITCHED";
/// How many days a companion may be from its anchor, unless the recipes say otherwise.
pub const DEFAULT_DAYS: i64 = 10;
const DEFAULT_DATES: [&str; 2] = ["%Y-%m-%d", "%Y%m%d"];

/// One recipe file as written.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeFile {
    /// Date formats (strftime) looked for in file names, in this order.
    pub dates: Option<Vec<String>>,
    /// Days a companion may be from its anchor.
    pub days: Option<i64>,
    /// Outputs of earlier recipe files not to write here.
    #[serde(default)]
    pub off: Vec<String>,
    #[serde(default)]
    pub stitch: Vec<Recipe>,
}

/// One collection to write (or one per round).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub output: String,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub also: Vec<String>,
    #[serde(default)]
    pub unless: Vec<String>,
    pub each: Option<String>,
    #[serde(default)]
    pub with: Vec<String>,
    #[serde(default)]
    pub rounds: Rounds,
    pub days: Option<i64>,
}

/// Which rounds a recipe with `each` writes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rounds {
    /// Every round, numbered by date: `exre-1.md`, `exre-2.md`, …
    #[default]
    All,
    /// The earliest round only, under the output's own name.
    First,
    /// The latest round only, under the output's own name.
    Last,
}

impl RecipeFile {
    /// A recipe file's text, checked.
    pub fn parse(text: &str) -> Result<RecipeFile, String> {
        let f: RecipeFile = toml::from_str(text).map_err(|e| e.to_string())?;
        for d in f.dates.iter().flatten() {
            if chrono::format::StrftimeItems::new(d)
                .any(|i| matches!(i, chrono::format::Item::Error))
            {
                return Err(format!("dates: `{d}` is not a date format"));
            }
        }
        if f.days.is_some_and(|d| d < 0) || f.stitch.iter().any(|r| r.days.is_some_and(|d| d < 0)) {
            return Err("days: a number of days, 0 or more".into());
        }
        for r in &f.stitch {
            r.check()?;
        }
        Ok(f)
    }
}

impl Recipe {
    fn check(&self) -> Result<(), String> {
        let o = &self.output;
        if o.trim().is_empty() || o.contains(['/', '\\']) {
            return Err(format!("output `{o}`: a file name, without folders"));
        }
        match &self.each {
            Some(_) if !self.files.is_empty() || !self.also.is_empty() => Err(format!(
                "{o}: rounds (`each`) take `with`, not `files` or `also`"
            )),
            None if !self.with.is_empty() => Err(format!("{o}: `with` needs `each`")),
            None if self.files.is_empty() && self.also.is_empty() => {
                Err(format!("{o}: no `files`, `also` or `each`"))
            }
            None if self.rounds != Rounds::All => Err(format!("{o}: `rounds` needs `each`")),
            _ => Ok(()),
        }
    }
}

/// The recipes in force for a folder.
#[derive(Debug, Clone)]
pub struct Recipes {
    pub dates: Vec<String>,
    pub days: i64,
    pub list: Vec<Recipe>,
}

impl Recipes {
    /// Recipe files merged, each over the ones before it: `dates` and `days` replace,
    /// `off` removes an output, an entry for an output already there replaces it whole (in
    /// its place), a new one is added at the end.
    pub fn layered<'a>(layers: impl IntoIterator<Item = &'a RecipeFile>) -> Recipes {
        let mut r = Recipes {
            dates: DEFAULT_DATES.map(String::from).to_vec(),
            days: DEFAULT_DAYS,
            list: Vec::new(),
        };
        for l in layers {
            if let Some(d) = &l.dates {
                r.dates = d.clone();
            }
            if let Some(d) = l.days {
                r.days = d;
            }
            r.list
                .retain(|x| !l.off.iter().any(|o| same_output(o, &x.output)));
            for s in &l.stitch {
                match r
                    .list
                    .iter_mut()
                    .find(|x| same_output(&x.output, &s.output))
                {
                    Some(x) => *x = s.clone(),
                    None => r.list.push(s.clone()),
                }
            }
        }
        r
    }
}

fn same_output(a: &str, b: &str) -> bool {
    split_kind(a).0.to_lowercase() == split_kind(b).0.to_lowercase()
}

const KINDS: [&str; 4] = [".md.txt", "_md.txt", ".md", ".txt"];

/// A name's stem and its text suffix (`.md`, `.md.txt`, `_md.txt`, `.txt`; "" if none).
pub fn split_kind(name: &str) -> (&str, &str) {
    let lower = name.to_ascii_lowercase();
    for k in KINDS {
        if lower.ends_with(k) {
            let cut = name.len() - k.len();
            return (&name[..cut], &name[cut..]);
        }
    }
    (name, "")
}

fn is_markdown(suffix: &str) -> bool {
    !suffix.eq_ignore_ascii_case(".txt")
}

/// A pattern's `{a,b}` alternatives spelt out: `{US,EP}_*` → `US_*`, `EP_*`.
pub fn alternatives(pattern: &str) -> Vec<String> {
    if let Some(open) = pattern.find('{')
        && let Some(len) = pattern[open..].find('}')
    {
        let close = open + len;
        let (head, body, tail) = (
            &pattern[..open],
            &pattern[open + 1..close],
            &pattern[close + 1..],
        );
        return body
            .split(',')
            .flat_map(|alt| alternatives(&format!("{head}{alt}{tail}")))
            .collect();
    }
    vec![pattern.to_string()]
}

/// Whether a text file's name matches a recipe pattern: the stems by glob, Markdown (any
/// of its suffixes, or none in the pattern) with Markdown, `.txt` with `.txt`.
pub fn matches(pattern: &str, name: &str) -> bool {
    let (pn, pk) = split_kind(pattern);
    let (nn, nk) = split_kind(name);
    !nk.is_empty()
        && is_markdown(pk) == is_markdown(nk)
        && alternatives(pn).iter().any(|a| crate::dirspec::glob(a, nn))
}

/// Natural order: runs of digits by value (`D2` before `D10`), the rest ignoring case.
pub fn natural(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return a.cmp(b),
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let run = |it: &mut std::iter::Peekable<std::str::Chars>| {
                    let mut s = String::new();
                    while let Some(c) = it.next_if(char::is_ascii_digit) {
                        s.push(c);
                    }
                    s.trim_start_matches('0').to_string()
                };
                let (n, m) = (run(&mut x), run(&mut y));
                let o = n.len().cmp(&m.len()).then_with(|| n.cmp(&m));
                if o != Ordering::Equal {
                    return o;
                }
            }
            (Some(c), Some(d)) => {
                let o = c.to_lowercase().cmp(d.to_lowercase());
                if o != Ordering::Equal {
                    return o;
                }
                x.next();
                y.next();
            }
        }
    }
}

/// The first date in a file name in one of `formats` (tried in order), not inside a longer
/// run of digits.
pub fn date_in(name: &str, formats: &[String]) -> Option<NaiveDate> {
    let sample = NaiveDate::from_ymd_opt(2000, 11, 22)?;
    let b = name.as_bytes();
    for f in formats {
        let len = sample.format(f).to_string().len();
        for i in 0..b.len().saturating_sub(len - 1) {
            let j = i + len;
            if !b[i].is_ascii_digit()
                || (i > 0 && b[i - 1].is_ascii_digit())
                || b.get(j).is_some_and(u8::is_ascii_digit)
                || !name.is_char_boundary(i)
                || !name.is_char_boundary(j)
            {
                continue;
            }
            if let Ok(d) = NaiveDate::parse_from_str(&name[i..j], f) {
                return Some(d);
            }
        }
    }
    None
}

/// A text the recipes may take.
#[derive(Debug, Clone, PartialEq)]
pub struct Source {
    /// The file name.
    pub name: String,
    pub path: PathBuf,
    pub date: Option<NaiveDate>,
}

/// What one recipe gives: a collection to write, or why none.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    /// The output as the recipe names it.
    pub recipe: String,
    /// The file to write (the recipe's name, numbered for a round, with the sources'
    /// suffix); empty when nothing is written.
    pub output: String,
    /// The sources, in order (indices into the sources given).
    pub files: Vec<usize>,
    /// Why nothing is written.
    pub skipped: Option<String>,
    /// Files left out that came close (a few days too far, two anchors equally near, no
    /// date in the name).
    pub notes: Vec<String>,
    /// What the user should know even when not asking (a round overridden by a later one).
    pub warnings: Vec<String>,
}

/// The collections the recipes make of `sources`, in the recipes' order (one outcome per
/// round of a recipe with `each`).
pub fn plan(sources: &[Source], recipes: &Recipes) -> Vec<Outcome> {
    let matching = |pattern: &str| -> Vec<usize> {
        let mut v: Vec<usize> = (0..sources.len())
            .filter(|&i| matches(pattern, &sources[i].name))
            .collect();
        // By stem: `Claims` before `Claims-2`, whatever the suffix.
        v.sort_by(|&a, &b| {
            natural(
                split_kind(&sources[a].name).0,
                split_kind(&sources[b].name).0,
            )
        });
        v
    };
    let named = |recipe: &str, n: Option<usize>, files: &[usize]| -> String {
        let suffix = files
            .first()
            .map(|&i| split_kind(&sources[i].name).1)
            .unwrap_or("");
        let suffix = if suffix.is_empty() { ".md" } else { suffix };
        let stem = split_kind(recipe).0;
        match n {
            Some(n) => format!("{stem}-{n}{suffix}"),
            None => format!("{stem}{suffix}"),
        }
    };
    let skipped = |r: &Recipe, why: String| Outcome {
        recipe: r.output.clone(),
        output: String::new(),
        files: Vec::new(),
        skipped: Some(why),
        notes: Vec::new(),
        warnings: Vec::new(),
    };
    let mut out: Vec<Outcome> = Vec::new();
    for r in &recipes.list {
        let Some(each) = &r.each else {
            // A set.
            let mut files: Vec<usize> = Vec::new();
            let mut missing = None;
            for g in &r.files {
                let m = matching(g);
                if m.is_empty() && missing.is_none() {
                    missing = Some(format!("no file matches `{g}`"));
                }
                files.extend(
                    m.into_iter()
                        .filter(|i| !files.contains(i))
                        .collect::<Vec<_>>(),
                );
            }
            for g in &r.also {
                files.extend(
                    matching(g)
                        .into_iter()
                        .filter(|i| !files.contains(i))
                        .collect::<Vec<_>>(),
                );
            }
            out.push(match missing {
                Some(why) => skipped(r, why),
                None if files.is_empty() => skipped(r, "no file matches".into()),
                None => Outcome {
                    recipe: r.output.clone(),
                    output: named(&r.output, None, &files),
                    files,
                    skipped: None,
                    notes: Vec::new(),
                    warnings: Vec::new(),
                },
            });
            continue;
        };
        // Rounds.
        let days = r.days.unwrap_or(recipes.days);
        let mut notes = Vec::new();
        let mut anchors: Vec<(usize, NaiveDate)> = Vec::new();
        for i in matching(each) {
            match sources[i].date {
                Some(d) => anchors.push((i, d)),
                None => notes.push(format!("{}: no date in its name", sources[i].name)),
            }
        }
        anchors.sort_by(|a, b| {
            a.1.cmp(&b.1)
                .then_with(|| natural(&sources[a.0].name, &sources[b.0].name))
        });
        if anchors.is_empty() {
            let why = if notes.is_empty() {
                format!("no file matches `{each}`")
            } else {
                format!("no file matching `{each}` has a date in its name")
            };
            let mut o = skipped(r, why);
            o.notes = notes;
            out.push(o);
            continue;
        }
        let mut rounds: Vec<Vec<usize>> = anchors.iter().map(|a| vec![a.0]).collect();
        for g in &r.with {
            for i in matching(g) {
                if rounds.iter().any(|m| m.contains(&i)) {
                    continue;
                }
                let s = &sources[i];
                let Some(d) = s.date else {
                    notes.push(format!("{}: no date in its name", s.name));
                    continue;
                };
                let gap = |a: &(usize, NaiveDate)| (d - a.1).num_days().abs();
                let best = anchors.iter().map(gap).min().unwrap_or(i64::MAX);
                if best > days {
                    // Only near misses are worth showing: the filing's claims are far from
                    // every reply, and that says nothing.
                    if best <= 3 * days.max(1) {
                        notes.push(format!(
                            "{}: {best} days from the nearest `{each}`, more than {days}",
                            s.name
                        ));
                    }
                    continue;
                }
                let near: Vec<usize> = (0..anchors.len())
                    .filter(|&k| gap(&anchors[k]) == best)
                    .collect();
                if near.len() > 1 && near.iter().any(|&k| anchors[k].1 != anchors[near[0]].1) {
                    notes.push(format!(
                        "{}: {best} days from two `{each}` ({} and {}), taken by the earlier",
                        s.name, anchors[near[0]].1, anchors[near[1]].1
                    ));
                }
                rounds[near[0]].push(i);
            }
        }
        // An anchor followed within `days` by another (a reply filed again, usually to
        // correct it) is overridden by the later one: its round is left out, with a warning.
        let mut warnings: Vec<Vec<String>> = vec![Vec::new(); anchors.len()];
        let live: Vec<usize> = (0..anchors.len())
            .filter(|&k| {
                let Some(next) = anchors.get(k + 1) else {
                    return true;
                };
                let gap = (next.1 - anchors[k].1).num_days();
                if gap > days {
                    return true;
                }
                let others: Vec<&str> = rounds[k][1..]
                    .iter()
                    .map(|&i| sources[i].name.as_str())
                    .collect();
                // Shown with the round that overrides it (passed on along a chain).
                let w = std::mem::take(&mut warnings[k]);
                warnings[k + 1].extend(w);
                warnings[k + 1].push(format!(
                    "{} is overridden by {}, filed {gap} days later{}",
                    sources[anchors[k].0].name,
                    sources[next.0].name,
                    if others.is_empty() {
                        String::new()
                    } else {
                        format!("; left out with it: {}", others.join(", "))
                    }
                ));
                false
            })
            .collect();
        let keep: Vec<usize> = match r.rounds {
            Rounds::All => live.clone(),
            Rounds::First => vec![live[0]],
            Rounds::Last => vec![live[live.len() - 1]],
        };
        for (n, &k) in keep.iter().enumerate() {
            let number = (r.rounds == Rounds::All)
                .then(|| live.iter().position(|&x| x == k).unwrap_or(0) + 1);
            let first = n == 0;
            out.push(Outcome {
                recipe: r.output.clone(),
                output: named(&r.output, number, &rounds[k]),
                files: rounds[k].clone(),
                skipped: None,
                notes: if first {
                    std::mem::take(&mut notes)
                } else {
                    Vec::new()
                },
                warnings: std::mem::take(&mut warnings[k]),
            });
        }
    }
    // `unless`: decided on what the recipes give before it applies.
    let written: Vec<String> = out
        .iter()
        .filter(|o| o.skipped.is_none())
        .map(|o| o.recipe.clone())
        .collect();
    for (o, r) in out.iter_mut().filter_map(|o| {
        let r = recipes.list.iter().find(|r| r.output == o.recipe)?;
        Some((o, r))
    }) {
        if o.skipped.is_none()
            && let Some(u) = r
                .unless
                .iter()
                .find(|u| written.iter().any(|w| same_output(u, w)))
        {
            *o = Outcome {
                skipped: Some(format!("`{u}` is written")),
                notes: Vec::new(),
                warnings: Vec::new(),
                files: Vec::new(),
                output: String::new(),
                recipe: o.recipe.clone(),
            };
        }
    }
    // A recipe with rounds ruled out by `unless` leaves one outcome, not one per round.
    out.dedup_by(|a, b| a.skipped.is_some() && a.recipe == b.recipe && b.skipped.is_some());
    out
}

/// Whether a file starts as one of okra's collections (never a source).
fn is_collection(path: &Path) -> bool {
    use std::io::Read;
    let mut head = [0u8; 64];
    let n = std::fs::File::open(path)
        .and_then(|mut f| f.read(&mut head))
        .unwrap_or(0);
    let head = &head[..n];
    let head = head
        .strip_prefix(b"\xEF\xBB\xBF".as_slice())
        .unwrap_or(head);
    head.starts_with(crate::stitch::MARK.as_bytes())
}

/// The texts of `folder` and of its `STITCHED` subfolder (okra's Markdown and plain text,
/// not collections), each name once (the folder's own first).
pub fn sources(folder: &Path, formats: &[String]) -> Vec<Source> {
    let mut out: Vec<Source> = Vec::new();
    for dir in [folder.to_path_buf(), folder.join(SET_ASIDE)] {
        let mut here: Vec<PathBuf> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file())
            .collect();
        here.sort();
        for path in here {
            let Some(name) = path
                .file_name()
                .and_then(|n| n.to_str())
                .map(str::to_string)
            else {
                continue;
            };
            let (stem, kind) = split_kind(&name);
            if name.starts_with('.') || kind.is_empty() || is_collection(&path) {
                continue;
            }
            if out.iter().any(|s| {
                let (t, k) = split_kind(&s.name);
                t == stem && is_markdown(k) == is_markdown(kind)
            }) {
                continue;
            }
            out.push(Source {
                date: date_in(&name, formats),
                name,
                path,
            });
        }
    }
    out
}

/// The recipe files that apply to `folder`, in order: `prefs` (okra's preferences or the
/// one given), then `okra-stitch.toml` in each folder from the outermost down to `folder`.
/// Files that don't exist are left out.
pub fn layers_for(
    folder: &Path,
    prefs: Option<&Path>,
) -> Result<Vec<(PathBuf, RecipeFile)>, String> {
    let mut paths: Vec<PathBuf> = prefs.into_iter().map(Path::to_path_buf).collect();
    let abs = std::path::absolute(folder).unwrap_or_else(|_| folder.to_path_buf());
    let mut above: Vec<PathBuf> = abs.ancestors().map(|d| d.join(FOLDER_FILE)).collect();
    above.reverse();
    paths.extend(above);
    let mut out = Vec::new();
    for p in paths {
        let Ok(text) = std::fs::read_to_string(&p) else {
            continue;
        };
        let f = RecipeFile::parse(&text).map_err(|e| format!("{}: {e}", p.display()))?;
        out.push((p, f));
    }
    Ok(out)
}

/// What stitching a folder did.
#[derive(Debug, Default, PartialEq)]
pub struct Report {
    /// Collections written: (file, documents).
    pub written: Vec<(PathBuf, usize)>,
    /// Collections already up to date.
    pub unchanged: Vec<PathBuf>,
    /// Recipes that wrote nothing, and why: (output, reason).
    pub skipped: Vec<(String, String)>,
    pub warnings: Vec<String>,
    /// Sources moved to `STITCHED`.
    pub moved: usize,
}

/// Stitches `folder` by its recipes (`prefs`, then the folders' `okra-stitch.toml`):
/// writes each collection whose content changed, and with `set_aside` moves the sources
/// that went into a collection to `STITCHED`. No recipes: nothing done.
pub fn stitch_folder(
    folder: &Path,
    prefs: Option<&Path>,
    max: Option<usize>,
    set_aside: bool,
) -> Result<Report, String> {
    let layers = layers_for(folder, prefs)?;
    let r = Recipes::layered(layers.iter().map(|(_, f)| f));
    let mut report = Report::default();
    if r.list.is_empty() {
        return Ok(report);
    }
    let sources = sources(folder, &r.dates);
    let date = chrono::Local::now().format("%Y-%m-%d").to_string();
    let mut used: Vec<usize> = Vec::new();
    for o in plan(&sources, &r) {
        report
            .warnings
            .extend(o.warnings.iter().map(|w| format!("{}: {w}", o.output)));
        if let Some(why) = o.skipped {
            report.skipped.push((o.recipe, why));
            continue;
        }
        let paths: Vec<PathBuf> = o.files.iter().map(|&i| sources[i].path.clone()).collect();
        let (parts, _) = crate::stitch::build(&paths, &folder.join(&o.output), max, &date)
            .map_err(|e| format!("{}: {e}", folder.display()))?;
        for (target, text, n) in parts {
            let old = std::fs::read_to_string(&target).unwrap_or_default();
            if crate::stitch::same_collection(&old, &text) {
                report.unchanged.push(target);
            } else {
                std::fs::write(&target, &text)
                    .map_err(|e| format!("cannot write {}: {e}", target.display()))?;
                report.written.push((target, n));
            }
        }
        used.extend(o.files);
    }
    if set_aside {
        let aside = folder.join(SET_ASIDE);
        used.sort_unstable();
        used.dedup();
        for i in used {
            let from = &sources[i].path;
            if from.parent() != Some(folder) {
                continue;
            }
            std::fs::create_dir_all(&aside)
                .map_err(|e| format!("cannot create {}: {e}", aside.display()))?;
            let to = aside.join(&sources[i].name);
            // A newer text of the same document (converted again) replaces the one there.
            if to.exists() {
                let _ = std::fs::remove_file(&to);
            }
            std::fs::rename(from, &to).map_err(|e| {
                format!("cannot move {} to {}: {e}", from.display(), aside.display())
            })?;
            report.moved += 1;
        }
    }
    Ok(report)
}

/// The folders waiting to be stitched as their documents are converted (PLAN 39, second
/// step): a folder is due once no file of the folder its documents come from is queued or
/// in work, so a batch arriving together is stitched once.
#[derive(Debug, Default)]
pub struct AutoStitch {
    /// (folder of the texts, folder of the documents).
    pending: Vec<(PathBuf, PathBuf)>,
}

impl AutoStitch {
    /// A document converted: `source` the document, `texts` its text files.
    pub fn note(&mut self, source: &Path, texts: &[PathBuf]) {
        let Some(from) = source.parent() else {
            return;
        };
        for t in texts {
            if let Some(dir) = t.parent()
                && !self.pending.iter().any(|(d, _)| d == dir)
            {
                self.pending.push((dir.to_path_buf(), from.to_path_buf()));
            }
        }
    }

    /// The folders to stitch now, given the files queued or in work.
    pub fn due(&mut self, busy: &[&Path]) -> Vec<PathBuf> {
        let (ready, wait): (Vec<_>, Vec<_>) = self
            .pending
            .drain(..)
            .partition(|(_, from)| !busy.iter().any(|b| b.parent() == Some(from.as_path())));
        self.pending = wait;
        ready.into_iter().map(|(d, _)| d).collect()
    }
}

/// The documents a collection holds, in order, from its index.
pub fn listed(collection: &str) -> Option<Vec<String>> {
    if !collection.starts_with(crate::stitch::MARK) {
        return None;
    }
    let mut lines = collection.lines().skip_while(|l| !l.starts_with("Index ("));
    lines.next()?;
    Some(
        lines
            .take_while(|l| !l.trim().is_empty())
            .filter_map(|l| {
                let (_, rest) = l.split_once(". ")?;
                Some(
                    rest.rsplit_once(": line ")
                        .map_or(rest, |(n, _)| n)
                        .to_string(),
                )
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn src(name: &str) -> Source {
        Source {
            name: name.into(),
            path: PathBuf::from(name),
            date: date_in(name, &DEFAULT_DATES.map(String::from)),
        }
    }

    fn names(s: &[Source], o: &Outcome) -> Vec<String> {
        o.files.iter().map(|&i| s[i].name.clone()).collect()
    }

    fn recipes(toml: &str) -> Recipes {
        Recipes::layered([&RecipeFile::parse(toml).unwrap()])
    }

    #[test]
    fn natural_order_braces_and_suffixes() {
        let mut v = ["(D10) US_9.md", "(D2) EP_1.md", "(D1) KR_5.md"];
        v.sort_by(|a, b| natural(a, b));
        assert_eq!(v, ["(D1) KR_5.md", "(D2) EP_1.md", "(D10) US_9.md"]);
        assert_eq!(alternatives("{US,EP}_*.md"), ["US_*.md", "EP_*.md"]);
        assert!(matches("(D*) {US,EP,KR}_*.md", "(D1) KR_5.md.txt"));
        assert!(matches("*-CLMS-*.md", "1-2024-01-02-CLMS-Claims_md.txt"));
        assert!(matches("*-CLMS-*", "1-2024-01-02-CLMS-Claims.md"));
        assert!(!matches("*-CLMS-*.md", "1-2024-01-02-CLMS-Claims.txt"));
        assert!(matches("*-CLMS-*.txt", "1-2024-01-02-CLMS-Claims.txt"));
        assert!(!matches("*-CLMS-*.md", "1-2024-01-02-CLMSABEX-Claims.md"));
        assert_eq!(split_kind("a.md.txt"), ("a", ".md.txt"));
    }

    #[test]
    fn dates_in_names() {
        let f = DEFAULT_DATES.map(String::from);
        let d = |s: &str| date_in(s, &f).map(|d| d.to_string());
        assert_eq!(
            d("21798680-2025-08-05-EXRE3-Reply.md").as_deref(),
            Some("2025-08-05")
        );
        assert_eq!(d("EP_20250805_CLMS.md").as_deref(), Some("2025-08-05"));
        // Not inside a longer number, not an impossible date.
        assert_eq!(d("21798680-CLMS.md"), None);
        assert_eq!(d("120250805-CLMS.md"), None);
        assert!(RecipeFile::parse("dates = [\"%Q\"]").is_err());
    }

    #[test]
    fn rounds_keep_each_reply_with_its_own_claims() {
        let s = [
            src("1-2021-10-22-CLMS-Claims.md"),
            src("1-2021-10-22-DESC-Description.md"),
            src("1-2024-03-10-EXRE3-Reply.md"),
            src("1-2024-03-14-CLMS-Claims.md"),
            src("1-2025-08-05-EXRE3-Reply.md"),
            src("1-2025-08-05-CLMS-Claims-2.md"),
            src("1-2025-08-05-CLMS-Claims.md"),
            src("1-2025-08-27-CLMS-Claims.md"),
        ];
        let r = recipes(
            r#"
            [[stitch]]
            output = "appl.md"
            each = "*-DESC-*.md"
            with = ["*-CLMS-*.md"]
            rounds = "first"
            [[stitch]]
            output = "exre.md"
            each = "*-EXRE3-*.md"
            with = ["*-CLMS-*.md", "*-DESC-*.md"]
            "#,
        );
        let p = plan(&s, &r);
        assert_eq!(p.len(), 3);
        assert_eq!(p[0].output, "appl.md");
        assert_eq!(
            names(&s, &p[0]),
            [
                "1-2021-10-22-DESC-Description.md",
                "1-2021-10-22-CLMS-Claims.md"
            ]
        );
        assert_eq!(p[1].output, "exre-1.md");
        assert_eq!(
            names(&s, &p[1]),
            ["1-2024-03-10-EXRE3-Reply.md", "1-2024-03-14-CLMS-Claims.md"]
        );
        assert_eq!(p[2].output, "exre-2.md");
        assert_eq!(
            names(&s, &p[2]),
            [
                "1-2025-08-05-EXRE3-Reply.md",
                "1-2025-08-05-CLMS-Claims.md",
                "1-2025-08-05-CLMS-Claims-2.md"
            ]
        );
        // 22 days from the second reply: a near miss, reported.
        assert!(
            p[1].notes
                .iter()
                .any(|n| n.starts_with("1-2025-08-27-CLMS") && n.contains("22 days"))
        );
    }

    #[test]
    fn a_reply_filed_again_within_days_overrides_the_first() {
        let s = [
            src("1-2008-07-04-EXRE3-Reply.md"),
            src("1-2008-07-04-CLMS-Claims.md"),
            src("1-2008-07-07-EXRE3-Reply.md"),
            src("1-2008-07-07-CLMS-Claims.md"),
            src("1-2009-01-09-EXRE3-Reply.md"),
        ];
        let r = recipes(
            "[[stitch]]\noutput = \"exre.md\"\neach = \"*-EXRE3-*.md\"\nwith = [\"*-CLMS-*.md\"]\n",
        );
        let p = plan(&s, &r);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].output, "exre-1.md");
        assert_eq!(
            names(&s, &p[0]),
            ["1-2008-07-07-EXRE3-Reply.md", "1-2008-07-07-CLMS-Claims.md"]
        );
        assert_eq!(p[1].output, "exre-2.md");
        assert_eq!(
            p[0].warnings,
            [
                "1-2008-07-04-EXRE3-Reply.md is overridden by 1-2008-07-07-EXRE3-Reply.md, filed 3 days later; left out with it: 1-2008-07-04-CLMS-Claims.md"
            ]
        );
    }

    #[test]
    fn sets_unless_and_suffix_of_the_sources() {
        let s = [
            src("(D2) EP_1.md.txt"),
            src("(D1) US_5.md.txt"),
            src("KR_7.md.txt"),
            src("1-2022-01-01-ISR-Search report.md.txt"),
            src("1-2023-01-01-IPRP-Report.md.txt"),
            src("1-2022-02-01-1503-Search.md.txt"),
            src("1-2022-02-01-1703-Opinion.md.txt"),
        ];
        let r = recipes(
            r#"
            [[stitch]]
            output = "pa.md"
            also = ["(D*) {US,EP,KR}_*.md", "{US,EP,KR}_*.md"]
            [[stitch]]
            output = "eesr.md"
            files = ["*-1503-*.md", "*-1703-*.md"]
            unless = ["wrop.md"]
            [[stitch]]
            output = "wrop.md"
            files = ["*-ISR-*.md", "*-IPRP-*.md"]
            [[stitch]]
            output = "abex.md"
            files = ["*-ABEX-*.md"]
            "#,
        );
        let p = plan(&s, &r);
        assert_eq!(p[0].output, "pa.md.txt");
        assert_eq!(
            names(&s, &p[0]),
            ["(D1) US_5.md.txt", "(D2) EP_1.md.txt", "KR_7.md.txt"]
        );
        assert_eq!(p[1].skipped.as_deref(), Some("`wrop.md` is written"));
        assert_eq!(p[2].output, "wrop.md.txt");
        assert_eq!(
            p[3].skipped.as_deref(),
            Some("no file matches `*-ABEX-*.md`")
        );
    }

    #[test]
    fn layers_replace_whole_entries_and_turn_off() {
        let user = RecipeFile::parse(
            "days = 10\n[[stitch]]\noutput = \"pa.md\"\nfiles = [\"D*\"]\n[[stitch]]\noutput = \"eesr.md\"\nfiles = [\"*-1503-*\"]\n",
        )
        .unwrap();
        let here = RecipeFile::parse(
            "days = 20\noff = [\"eesr.md\"]\n[[stitch]]\noutput = \"pa.md\"\nalso = [\"X*\"]\n",
        )
        .unwrap();
        let r = Recipes::layered([&user, &here]);
        assert_eq!(r.days, 20);
        assert_eq!(r.list.len(), 1);
        assert_eq!(r.list[0].files, Vec::<String>::new());
        assert_eq!(r.list[0].also, ["X*"]);
        assert!(RecipeFile::parse("[[stitch]]\noutput = \"a.md\"\nwith = [\"x\"]\n").is_err());
        assert!(RecipeFile::parse("[[stitch]]\noutput = \"a.md\"\nfile = [\"x\"]\n").is_err());
    }

    #[test]
    fn the_example_recipes_parse() {
        let text = include_str!("../docs/stitch-recipes-example.toml");
        let f = RecipeFile::parse(text).unwrap();
        assert!(f.stitch.len() >= 7);
    }

    #[test]
    fn a_folder_is_stitched_once_its_batch_is_done_and_sources_set_aside() {
        let dir = std::env::temp_dir().join(format!("okra-recipes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let w = |n: &str, t: &str| std::fs::write(dir.join(n), t).unwrap();
        w("1-2025-08-05-EXRE3-Reply.md", "reply");
        w("1-2025-08-05-CLMS-Claims.md", "claims");
        w(
            FOLDER_FILE,
            "[[stitch]]\noutput = \"exre.md\"\neach = \"*-EXRE3-*.md\"\nwith = [\"*-CLMS-*.md\"]\n",
        );
        let pdf = dir.join("1-2025-08-05-CLMS-Claims.pdf");
        let mut auto = AutoStitch::default();
        auto.note(&pdf, &[dir.join("1-2025-08-05-CLMS-Claims.md")]);
        let other = dir.join("1-2025-08-05-EXRE3-Reply.pdf");
        assert!(auto.due(&[other.as_path()]).is_empty());
        assert_eq!(auto.due(&[]), std::slice::from_ref(&dir));
        assert!(auto.due(&[]).is_empty());
        let none = Path::new("/nonexistent/stitch.toml");
        let r = stitch_folder(&dir, Some(none), None, false).unwrap();
        assert_eq!(r.written, [(dir.join("exre-1.md"), 2)]);
        // Again: the same content, nothing written.
        let r = stitch_folder(&dir, Some(none), None, true).unwrap();
        assert_eq!(r.unchanged, [dir.join("exre-1.md")]);
        assert_eq!(r.moved, 2);
        assert!(
            dir.join(SET_ASIDE)
                .join("1-2025-08-05-CLMS-Claims.md")
                .is_file()
        );
        // The sources set aside still make the collection.
        let r = stitch_folder(&dir, Some(none), None, true).unwrap();
        assert_eq!(r.unchanged, [dir.join("exre-1.md")]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_collection_lists_its_documents() {
        let docs = [
            crate::stitch::Doc {
                name: "(D1) US_5.md".into(),
                text: "a".into(),
            },
            crate::stitch::Doc {
                name: "x: line y.md".into(),
                text: "b".into(),
            },
        ];
        let c = crate::stitch::collection(&docs, None, &[], "2026-12-22");
        assert_eq!(listed(&c).unwrap(), ["(D1) US_5.md", "x: line y.md"]);
        assert_eq!(listed("plain text"), None);
    }
}
