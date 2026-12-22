//! `okra stitch` (ADR-0070): several text or Markdown files in one "collection" file, for
//! LLM harnesses that limit how many files can be uploaded. A warning at the top says the
//! file is a composite, an index lists each document with the line its text begins on, and
//! every document sits between its own BEGIN and END lines naming it (so a chunk taken from
//! the middle still says where it comes from). With a size limit the collection is split in
//! parts, each complete in itself. `.md.txt` and `_md.txt` work like `.md`, for harnesses
//! that refuse `.md` uploads.

use std::path::{Path, PathBuf};

/// The first line of a collection; inputs that start with it are skipped (no nesting).
pub const MARK: &str = "<!-- okra collection:";

/// A document to stitch: the name the index shows, and its text.
#[derive(Debug, Clone, PartialEq)]
pub struct Doc {
    pub name: String,
    pub text: String,
}

/// Whether a file name is one of okra's Markdown names (`.md`, `.md.txt`, `_md.txt`) or
/// plain text (`.txt`): what a folder given to `stitch` contributes.
pub fn is_text_file(name: &str) -> bool {
    let n = name.to_lowercase();
    n.ends_with(".md") || n.ends_with(".txt")
}

/// The files the arguments name, in order, without repeats: files as given; folders give
/// their text and Markdown files (top level, sorted by name); a name with `*` or `?` is
/// matched in its folder (Windows shells don't expand them).
pub fn expand(args: &[PathBuf]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let push = |p: PathBuf, out: &mut Vec<PathBuf>| {
        if !out.contains(&p) {
            out.push(p);
        }
    };
    for a in args {
        let name = a
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if a.is_dir() {
            for p in sorted_files(a, is_text_file) {
                push(p, &mut out);
            }
        } else if crate::dirspec::has_wildcard(&name) {
            let dir = a
                .parent()
                .filter(|d| !d.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            for p in sorted_files(dir, |_| true).into_iter().filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| crate::dirspec::glob(&name, n))
            }) {
                push(p, &mut out);
            }
        } else {
            push(a.clone(), &mut out);
        }
    }
    out
}

fn sorted_files(dir: &Path, keep: fn(&str) -> bool) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| !n.starts_with('.') && keep(n))
        })
        .collect();
    v.sort();
    v
}

/// The names the index shows: the file names, or the paths as given where two files share
/// a name.
pub fn names(paths: &[PathBuf]) -> Vec<String> {
    let file = |p: &PathBuf| {
        p.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| p.display().to_string())
    };
    paths
        .iter()
        .map(|p| {
            let f = file(p);
            if paths.iter().filter(|q| file(q) == f).count() > 1 {
                p.display().to_string()
            } else {
                f
            }
        })
        .collect()
}

/// The documents in parts of at most `max` bytes each (a document larger than `max` gets a
/// part of its own), in their order.
pub fn parts(docs: &[Doc], max: Option<usize>) -> Vec<Vec<Doc>> {
    let Some(max) = max else {
        return vec![docs.to_vec()];
    };
    // Room for the warning, the index and the separators.
    let cost = |d: &Doc| d.text.len() + 2 * d.name.len() + 200;
    let mut out: Vec<Vec<Doc>> = Vec::new();
    let mut size = 0;
    for d in docs {
        if out.is_empty() || (size + cost(d) > max && !out.last().unwrap().is_empty()) {
            out.push(Vec::new());
            size = 1000;
        }
        size += cost(d);
        out.last_mut().unwrap().push(d.clone());
    }
    out
}

/// One collection: the warning, the index (each document with the line its BEGIN line is
/// on) and the documents between their BEGIN and END lines. `part`: (this part, all parts)
/// when the collection is split, with the documents of the other parts named.
pub fn collection(
    docs: &[Doc],
    part: Option<(usize, usize)>,
    elsewhere: &[String],
    date: &str,
) -> String {
    let n = docs.len();
    let mut head: Vec<String> = Vec::new();
    let docs_word = if n == 1 {
        "1 document".to_string()
    } else {
        format!("{n} separate documents")
    };
    head.push(format!(
        "{MARK} {docs_word} stitched together by okra stitch on {date} -->"
    ));
    head.push(String::new());
    let which = match part {
        Some((k, m)) => format!(" This is part {k} of {m} of the collection."),
        None => String::new(),
    };
    let what = if n == 1 {
        "**COMPOSITE FILE: one part of a collection; this part holds 1 document.**".to_string()
    } else {
        format!("**COMPOSITE FILE: {n} separate documents, not one.**")
    };
    head.push(format!(
        "{what} Each document stands between its own `BEGIN FILE` and `END FILE` lines below, \
         which name it. A statement belongs only to the document whose lines enclose it: do not \
         mix information from different documents, and name the document when you cite one.{which}"
    ));
    head.push(String::new());
    head.push("Index (document: the line where it begins):".into());
    let index_at = head.len();
    for _ in 0..n {
        head.push(String::new());
    }
    if !elsewhere.is_empty() {
        head.push(String::new());
        head.push(format!(
            "In the other parts of this collection: {}.",
            elsewhere.join(", ")
        ));
    }
    head.push(String::new());
    let mut body: Vec<String> = Vec::new();
    let mut begins = Vec::with_capacity(n);
    for (i, d) in docs.iter().enumerate() {
        let tag = format!("FILE {} of {n}: {}", i + 1, d.name);
        begins.push(head.len() + body.len() + 1);
        body.push(format!("======== BEGIN {tag} ========"));
        body.extend(
            d.text
                .trim_end_matches(['\n', '\r'])
                .lines()
                .map(str::to_string),
        );
        body.push(format!("======== END {tag} ========"));
        body.push(String::new());
    }
    for (i, d) in docs.iter().enumerate() {
        head[index_at + i] = format!("{}. {}: line {}", i + 1, d.name, begins[i]);
    }
    let mut out = head.join("\n");
    out.push('\n');
    out.push_str(&body.join("\n"));
    out
}

/// One file of a collection to write: where, its text, how many documents.
pub type Part = (PathBuf, String, usize);

/// A collection of `paths` (or its parts, with `max`), to write: each file and its text.
/// Inputs that are collections already are left out (returned second).
pub fn build(
    paths: &[PathBuf],
    output: &Path,
    max: Option<usize>,
    date: &str,
) -> std::io::Result<(Vec<Part>, Vec<PathBuf>)> {
    let mut kept = Vec::new();
    let mut texts = Vec::new();
    let mut skipped = Vec::new();
    for p in paths {
        let text = String::from_utf8_lossy(&std::fs::read(p)?).into_owned();
        if text.starts_with(MARK) {
            skipped.push(p.clone());
            continue;
        }
        kept.push(p.clone());
        texts.push(text);
    }
    if kept.is_empty() {
        return Ok((Vec::new(), skipped));
    }
    let docs: Vec<Doc> = names(&kept)
        .into_iter()
        .zip(texts)
        .map(|(name, text)| Doc { name, text })
        .collect();
    let parts = parts(&docs, max);
    let m = parts.len();
    let mut out = Vec::new();
    for (k, part) in parts.iter().enumerate() {
        let target = if m == 1 {
            output.to_path_buf()
        } else {
            part_path(output, k + 1)
        };
        let elsewhere: Vec<String> = parts
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != k)
            .flat_map(|(j, p)| {
                p.iter()
                    .map(move |d| format!("{} (part {})", d.name, j + 1))
            })
            .collect();
        let text = collection(part, (m > 1).then_some((k + 1, m)), &elsewhere, date);
        out.push((target, text, part.len()));
    }
    Ok((out, skipped))
}

/// Whether two collections hold the same, whatever the day each was stitched (first line).
pub fn same_collection(a: &str, b: &str) -> bool {
    let body = |s: &str| s.split_once('\n').map_or("", |(_, rest)| rest).to_string();
    body(a) == body(b)
}

/// The name of part `k` of `output`: the number goes before the extension, which may be
/// compound (`collection.md.txt` → `collection-2.md.txt`, `c_md.txt` → `c-2_md.txt`).
pub fn part_path(output: &Path, k: usize) -> PathBuf {
    let name = output
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "collection.md".into());
    let lower = name.to_lowercase();
    let cut = [".md.txt", "_md.txt", ".md", ".txt"]
        .iter()
        .find(|e| lower.ends_with(*e))
        .map_or(name.len(), |e| name.len() - e.len());
    output.with_file_name(format!("{}-{k}{}", &name[..cut], &name[cut..]))
}

/// A size such as `2MB`, `500KB`, `1.5 MB` or a number of bytes.
pub fn parse_size(s: &str) -> Option<usize> {
    let t = s.trim().to_lowercase().replace(' ', "");
    let (num, mult) = if let Some(n) = t.strip_suffix("mb") {
        (n, 1_000_000.0)
    } else if let Some(n) = t.strip_suffix("kb") {
        (n, 1_000.0)
    } else if let Some(n) = t.strip_suffix('b') {
        (n, 1.0)
    } else {
        (t.as_str(), 1.0)
    };
    let v: f64 = num.parse().ok()?;
    (v > 0.0).then_some((v * mult) as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(name: &str, text: &str) -> Doc {
        Doc {
            name: name.into(),
            text: text.into(),
        }
    }

    #[test]
    fn the_index_points_at_each_begin_line() {
        let docs = [doc("A.md", "alpha\nbeta\n"), doc("B.md.txt", "gamma")];
        let c = collection(&docs, None, &[], "2026-11-30");
        let lines: Vec<&str> = c.lines().collect();
        assert!(lines[0].starts_with(MARK));
        assert!(c.contains("COMPOSITE FILE: 2 separate documents"));
        for (i, name) in ["A.md", "B.md.txt"].iter().enumerate() {
            let entry = lines
                .iter()
                .find(|l| l.starts_with(&format!("{}. {name}: line ", i + 1)))
                .unwrap();
            let at: usize = entry.rsplit(' ').next().unwrap().parse().unwrap();
            assert_eq!(
                lines[at - 1],
                format!("======== BEGIN FILE {} of 2: {name} ========", i + 1)
            );
        }
        assert!(c.contains("alpha\nbeta\n======== END FILE 1 of 2: A.md ========"));
        assert!(c.contains("gamma\n======== END FILE 2 of 2: B.md.txt ========"));
    }

    #[test]
    fn parts_and_their_names() {
        let docs = [
            doc("A", &"a".repeat(600)),
            doc("B", &"b".repeat(600)),
            doc("C", "c"),
        ];
        // Each part allows 1,000 bytes for its warning and index, each document 200 for its
        // separators: A and B (802 each) fit in 2,700 bytes, C goes to a second part.
        let p = parts(&docs, Some(2700));
        assert_eq!(p.iter().map(Vec::len).collect::<Vec<_>>(), [2, 1]);
        assert_eq!(parts(&docs, None).len(), 1);
        assert_eq!(
            part_path(Path::new("out/collection.md.txt"), 2),
            Path::new("out/collection-2.md.txt")
        );
        assert_eq!(part_path(Path::new("c_md.txt"), 1), Path::new("c-1_md.txt"));
        assert_eq!(part_path(Path::new("c.md"), 3), Path::new("c-3.md"));
        assert_eq!(parse_size("2MB"), Some(2_000_000));
        assert_eq!(parse_size("500 kb"), Some(500_000));
        assert_eq!(parse_size("1200"), Some(1200));
        assert_eq!(parse_size("x"), None);
    }

    #[test]
    fn markdown_names_and_shared_names() {
        assert!(is_text_file("X.md") && is_text_file("X.md.txt") && is_text_file("X_md.txt"));
        assert!(!is_text_file("X.pdf"));
        let n = names(&[
            PathBuf::from("a/X.md"),
            PathBuf::from("b/X.md"),
            PathBuf::from("b/Y.md"),
        ]);
        assert_eq!(n, ["a/X.md", "b/X.md", "Y.md"]);
    }
}
