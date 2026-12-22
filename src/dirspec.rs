//! Monitored-directory entries (ADR-0039): a path or a pattern, as the user typed it, with
//! `~` for the home directory (also on Windows), `/` or `\` as separators (both on
//! Windows), and wildcards: `*` and `?` within a name (`…/foo*`: directories whose name
//! begins with `foo`; `…/foo/*`: one level under `foo`; `…/foo/*/*`: two levels), `**`
//! for any depth (`…/foo/**`: every directory inside `foo`, at any depth, as in
//! `.gitignore`; `…/foo/**/`: `foo` itself as well). Also Tab completion for the
//! add-directory prompt.

use std::path::{Path, PathBuf};

/// `**` descends at most this deep (a guard against huge trees and link loops).
const MAX_DEPTH: usize = 16;

/// The user's home directory: `$HOME`, else `%USERPROFILE%` (Windows).
pub fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

fn is_sep(c: char) -> bool {
    c == '/' || (cfg!(windows) && c == '\\')
}

/// `~`, `~/…` (or `~\…`) with the home directory put in.
pub fn expand_home(spec: &str) -> String {
    let rest = match spec.strip_prefix('~') {
        Some(r) if r.is_empty() || r.starts_with(is_sep) => r,
        _ => return spec.to_string(),
    };
    match home() {
        Some(h) => format!("{}{rest}", h.display()),
        None => spec.to_string(),
    }
}

/// The path with native separators (on Windows `/` becomes `\`).
pub fn native(path: &str) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(path.replace('/', "\\"))
    } else {
        PathBuf::from(path)
    }
}

pub fn has_wildcard(spec: &str) -> bool {
    spec.contains(['*', '?'])
}

/// The directories an entry stands for, sorted: the path itself (whether or not it exists
/// yet: the watcher picks it up once it appears), or the existing directories a pattern
/// matches now.
pub fn resolve(spec: &str) -> Vec<PathBuf> {
    let spec = expand_home(spec.trim());
    if !has_wildcard(&spec) {
        return vec![native(&spec)];
    }
    // The literal part before the first segment with a wildcard, then the segments.
    let segments: Vec<&str> = spec.split(is_sep).collect();
    let first = segments.iter().position(|s| has_wildcard(s)).unwrap_or(0);
    let base = segments[..first].join("/");
    let base = if base.is_empty() && spec.starts_with(is_sep) {
        "/".to_string()
    } else if base.is_empty() {
        ".".to_string()
    } else if cfg!(windows) && base.ends_with(':') {
        base + "/" // "C:" alone is the current directory of drive C
    } else {
        base
    };
    let mut out = Vec::new();
    walk(&native(&base), &segments[first..], &mut out);
    out.sort();
    out.dedup();
    out
}

/// All entries resolved, each directory with its entry's rank (position, 0 highest); a
/// directory matched by several entries keeps the first.
pub fn resolve_all(specs: &[PathBuf]) -> Vec<(PathBuf, usize)> {
    let mut out: Vec<(PathBuf, usize)> = Vec::new();
    for (rank, spec) in specs.iter().enumerate() {
        for d in resolve(&spec.to_string_lossy()) {
            if !out.iter().any(|(e, _)| *e == d) {
                out.push((d, rank));
            }
        }
    }
    out
}

/// A folder reached through a link in a watched directory (PLAN 45): watched as an entry of
/// its own, `target/**/` when found by a `**` pattern, ranked with the entry where its link
/// was found. Not saved: it goes when its link goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Linked {
    /// The entry it stands for: the target's real path, with `**` when found by one.
    pub spec: PathBuf,
    pub rank: usize,
    /// The link (alias, shortcut, symbolic link or junction).
    pub via: PathBuf,
}

/// The directories watched, each with its entry's rank, and the folders added through
/// links (`resolve_linked`).
pub type Watched = (Vec<(PathBuf, usize)>, Vec<Linked>);

/// At most this many folders added through links (a guard against a tree of them).
const MAX_LINKED: usize = 256;

/// The directories the entries stand for (`resolve_all`), and with `follow` those reached
/// through links to folders in them (`crate::links`), with the entries these add. A folder
/// already watched is not added again, so links in a loop end by themselves.
pub fn resolve_linked(specs: &[PathBuf], follow: bool) -> Watched {
    let mut out = resolve_all(specs);
    let mut linked = Vec::new();
    if !follow {
        return (out, linked);
    }
    let real = |d: &Path| crate::links::real_dir(d).unwrap_or_else(|| d.to_path_buf());
    let mut seen: std::collections::HashSet<PathBuf> = out.iter().map(|(d, _)| real(d)).collect();
    let deep = |rank: usize| specs[rank].to_string_lossy().contains("**");
    let mut queue: Vec<(PathBuf, usize, bool)> =
        out.iter().map(|(d, r)| (d.clone(), *r, deep(*r))).collect();
    let mut i = 0;
    while i < queue.len() && linked.len() < MAX_LINKED {
        let (dir, rank, deep) = queue[i].clone();
        i += 1;
        for (via, target) in crate::links::folder_links(&dir) {
            if seen.contains(&target) {
                continue;
            }
            let spec = if deep {
                PathBuf::from(format!("{}/**/", target.display()))
            } else {
                target.clone()
            };
            let dirs = resolve(&spec.to_string_lossy());
            linked.push(Linked { spec, rank, via });
            for d in dirs {
                if seen.insert(real(&d)) {
                    out.push((d.clone(), rank));
                    queue.push((d, rank, deep));
                }
            }
        }
    }
    (out, linked)
}

fn walk(dir: &Path, segments: &[&str], out: &mut Vec<PathBuf>) {
    let Some((seg, rest)) = segments.split_first() else {
        out.push(dir.to_path_buf());
        return;
    };
    match *seg {
        "" | "." => walk(dir, rest, out),
        "**" => {
            // Any depth below `dir`; with segments after it, also zero levels.
            let mut levels = Vec::new();
            descendants(dir, 0, &mut levels);
            if !rest.is_empty() {
                walk(dir, rest, out);
            }
            for d in levels {
                walk(&d, rest, out);
            }
        }
        s if has_wildcard(s) => {
            for d in subdirs(dir) {
                let name = d
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                // Hidden directories only if the pattern asks for them.
                if (!name.starts_with('.') || s.starts_with('.')) && glob(s, &name) {
                    walk(&d, rest, out);
                }
            }
        }
        s => {
            let d = dir.join(s);
            if d.is_dir() {
                walk(&d, rest, out);
            }
        }
    }
}

/// Every directory below `dir` (not following links), hidden ones left out.
fn descendants(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth >= MAX_DEPTH {
        return;
    }
    for d in subdirs(dir) {
        if d.file_name()
            .is_some_and(|n| !n.to_string_lossy().starts_with('.'))
        {
            out.push(d.clone());
            descendants(&d, depth + 1, out);
        }
    }
}

/// The subdirectories of `dir` (not links to directories), sorted.
fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .collect();
    v.sort();
    v
}

/// Whether `name` matches `pattern` (`*`: any characters, `?`: one character). Case is
/// ignored on macOS and Windows, whose file systems usually do too.
pub fn glob(pattern: &str, name: &str) -> bool {
    let fold = |s: &str| -> Vec<char> {
        if cfg!(any(windows, target_os = "macos")) {
            s.to_lowercase().chars().collect()
        } else {
            s.chars().collect()
        }
    };
    fn go(p: &[char], n: &[char]) -> bool {
        match (p.first(), n.first()) {
            (None, None) => true,
            (Some('*'), _) => go(&p[1..], n) || (!n.is_empty() && go(p, &n[1..])),
            (Some('?'), Some(_)) => go(&p[1..], &n[1..]),
            (Some(a), Some(b)) if a == b => go(&p[1..], &n[1..]),
            _ => false,
        }
    }
    go(&fold(pattern), &fold(name))
}

/// What Tab does in the add-directory prompt.
#[derive(Debug, PartialEq)]
pub struct Completion {
    /// The text completed as far as all matches agree (a single match gets a separator).
    pub text: String,
    /// Names of the matching subdirectories (at most `MAX_MATCHES`).
    pub matches: Vec<String>,
}

const MAX_MATCHES: usize = 50;

/// Completes the last segment of `input` from the subdirectories of its parent. Input
/// with a wildcard before the last segment is not completed.
pub fn complete(input: &str) -> Completion {
    let unchanged = || Completion {
        text: input.to_string(),
        matches: Vec::new(),
    };
    let cut = input.rfind(is_sep).map_or(0, |i| i + 1);
    let (parent, prefix) = input.split_at(cut);
    if has_wildcard(parent) {
        return unchanged();
    }
    // `~` alone: complete to the home directory.
    if input == "~" {
        return Completion {
            text: "~/".into(),
            matches: Vec::new(),
        };
    }
    let dir = if parent.is_empty() {
        PathBuf::from(".")
    } else {
        native(&expand_home(parent))
    };
    let hidden = prefix.starts_with('.');
    let names: Vec<String> = subdirs(&dir)
        .iter()
        .filter_map(|d| d.file_name().map(|n| n.to_string_lossy().into_owned()))
        .filter(|n| (hidden || !n.starts_with('.')) && glob(&format!("{prefix}*"), n))
        .collect();
    let Some(first) = names.first() else {
        return unchanged();
    };
    // Longest common prefix (case-insensitively where names are), in the first's case.
    let mut len = first.chars().count();
    for n in &names[1..] {
        len = len.min(
            first
                .chars()
                .zip(n.chars())
                .take_while(|(a, b)| glob(&a.to_string(), &b.to_string()))
                .count(),
        );
    }
    let common: String = first.chars().take(len).collect();
    let sep = input.chars().rev().find(|&c| is_sep(c)).unwrap_or('/');
    let text = if names.len() == 1 {
        format!("{parent}{common}{sep}")
    } else {
        format!("{parent}{common}")
    };
    Completion {
        text,
        matches: names.into_iter().take(MAX_MATCHES).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn folders_reached_through_links_are_added() {
        let root = std::env::temp_dir().join(format!("okra-dirspec-links-{}", std::process::id()));
        let _t = Tree(root.clone());
        let (ep1, ep2) = (root.join("ep1"), root.join("ep2"));
        for d in [ep1.join("parent-case"), ep2.join("sub")] {
            std::fs::create_dir_all(d).unwrap();
        }
        // ep1 links to its sibling ep2, which links back: a loop.
        std::os::unix::fs::symlink(&ep2, ep1.join("ep2 link")).unwrap();
        std::os::unix::fs::symlink(&ep1, ep2.join("sub/back")).unwrap();
        let real2 = crate::links::real_dir(&ep2).unwrap();
        let spec = PathBuf::from(format!("{}/**/", ep1.display()));
        let (dirs, linked) = resolve_linked(std::slice::from_ref(&spec), true);
        assert_eq!(
            linked,
            [Linked {
                spec: PathBuf::from(format!("{}/**/", real2.display())),
                rank: 0,
                via: ep1.join("ep2 link"),
            }]
        );
        let got: Vec<&PathBuf> = dirs.iter().map(|(d, _)| d).collect();
        assert_eq!(
            got,
            [&ep1, &ep1.join("parent-case"), &real2, &real2.join("sub")]
        );
        // Off: the entry alone; a plain entry adds the target alone.
        assert_eq!(resolve_linked(std::slice::from_ref(&spec), false).1, []);
        let (dirs, linked) = resolve_linked(std::slice::from_ref(&ep1), true);
        assert_eq!(linked[0].spec, real2);
        assert_eq!(dirs.len(), 2);
    }

    struct Tree(PathBuf);
    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// root/{foo, foobar, other, .hidden}/…: foo/a/x, foo/a/y, foo/b, foobar/c.
    fn tree(name: &str) -> Tree {
        let root = std::env::temp_dir().join(format!("okra-dirspec-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for d in [
            "foo/a/x",
            "foo/a/y",
            "foo/b",
            "foobar/c",
            "other",
            ".hidden/z",
        ] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        std::fs::write(root.join("foo/file.pdf"), b"").unwrap();
        Tree(root)
    }

    fn names(root: &Path, dirs: Vec<PathBuf>) -> Vec<String> {
        dirs.iter()
            .map(|d| {
                d.strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect()
    }

    #[test]
    fn wildcards() {
        let t = tree("wild");
        let r = |p: &str| {
            let spec = format!("{}/{p}", t.0.display());
            names(&t.0, resolve(&spec))
        };
        assert_eq!(r("foo*"), ["foo", "foobar"]);
        assert_eq!(r("foo/*"), ["foo/a", "foo/b"]);
        assert_eq!(r("foo/*/*"), ["foo/a/x", "foo/a/y"]);
        assert_eq!(r("foo/**"), ["foo/a", "foo/a/x", "foo/a/y", "foo/b"]);
        assert_eq!(
            r("foo/**/"),
            ["foo", "foo/a", "foo/a/x", "foo/a/y", "foo/b"]
        );
        if cfg!(windows) {
            assert_eq!(
                r("foo\\**\\"),
                ["foo", "foo/a", "foo/a/x", "foo/a/y", "foo/b"]
            );
        }
        assert_eq!(r("*"), ["foo", "foobar", "other"]); // no hidden
        assert_eq!(r("**/c"), ["foobar/c"]);
        assert_eq!(r("fo?bar"), ["foobar"]);
        assert!(r("nothing*").is_empty());
        // A plain path stands for itself, existing or not.
        assert_eq!(r("later"), ["later"]);
    }

    #[test]
    fn home_and_separators() {
        let h = home().unwrap();
        assert_eq!(expand_home("~"), h.display().to_string());
        assert_eq!(expand_home("~/x"), format!("{}/x", h.display()));
        assert_eq!(expand_home("~user/x"), "~user/x");
        assert_eq!(expand_home("a/~"), "a/~");
        if cfg!(windows) {
            assert_eq!(native("C:/a/b"), PathBuf::from(r"C:\a\b"));
        }
    }

    #[test]
    fn completion() {
        let t = tree("complete");
        let base = format!("{}/", t.0.display());
        let c = complete(&format!("{base}fo"));
        assert_eq!(c.text, format!("{base}foo"));
        assert_eq!(c.matches, ["foo", "foobar"]);
        let c = complete(&format!("{base}foob"));
        assert_eq!(c.text, format!("{base}foobar/"));
        let c = complete(&format!("{base}foo/"));
        assert_eq!(c.matches, ["a", "b"]);
        assert_eq!(complete(&format!("{base}zz")).matches, Vec::<String>::new());
        assert_eq!(complete("~").text, "~/");
        assert!(complete(&format!("{base}*/a")).matches.is_empty());
    }

    #[test]
    fn glob_rules() {
        assert!(glob("foo*", "foobar"));
        assert!(glob("*bar", "foobar"));
        assert!(!glob("foo?", "foo"));
        assert!(glob("f*o*r", "foobar"));
    }
}
