//! The scripts may delete only what is named in full (owner's rule): each path of an `rm`
//! starts, as written, inside a folder of generated files, and a variable in it stops the
//! script when empty (`${name:?}`). Anything else is renamed to `*.TO_BE_DELETED`.

use std::path::{Path, PathBuf};

/// The folders of generated files.
const GENERATED: [&str; 3] = ["dist/", "target/", "tests/derived/"];
/// Other ways to delete, not used at all.
const OTHER: [&str; 6] = [
    " -delete",
    "git clean",
    "rmtree",
    "os.remove",
    ".unlink(",
    "Remove-Item",
];

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files(&path, out);
        } else if path
            .extension()
            .is_some_and(|e| ["sh", "py", "ps1", "yml"].iter().any(|x| e == *x))
        {
            out.push(path);
        }
    }
}

/// Whether `path`, an argument of `rm`, names what it deletes.
fn named(path: &str) -> bool {
    let path = path.trim_matches('"');
    let Some(rest) = GENERATED.iter().find_map(|g| path.strip_prefix(g)) else {
        return false;
    };
    let guarded = rest
        .split('$')
        .skip(1)
        .all(|v| v.starts_with('{') && v.split('}').next().unwrap().ends_with(":?"));
    rest.starts_with(|c: char| c.is_ascii_alphanumeric())
        && guarded
        && !path.contains("..")
        && !path.contains('*')
}

/// What a line of a script deletes against the rule.
fn fault(line: &str) -> bool {
    let code = line.trim_start();
    if code.starts_with('#') {
        return false;
    }
    if OTHER.iter().any(|o| code.contains(o)) {
        return true;
    }
    let mut words = code.split_whitespace().map(|w| w.trim_start_matches('('));
    while words.by_ref().any(|w| w == "rm") {
        let mut paths = 0;
        for w in words.by_ref().skip_while(|w| w.starts_with('-')) {
            let (path, last) = match w.strip_suffix([';', ')']) {
                Some(p) => (p, true),
                None => (w, false),
            };
            if ["&&", "||", "|", ";"].contains(&path) || path.starts_with('#') {
                break;
            }
            if !named(path) {
                return true;
            }
            paths += 1;
            if last {
                break;
            }
        }
        if paths == 0 {
            return true;
        }
    }
    false
}

#[test]
fn scripts_delete_only_what_they_name() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut all = Vec::new();
    for dir in ["scripts", "packaging", ".github"] {
        files(&root.join(dir), &mut all);
    }
    let mut faults = Vec::new();
    for path in all {
        let text = std::fs::read_to_string(&path).unwrap();
        for (i, line) in text.lines().enumerate().filter(|(_, l)| fault(l)) {
            faults.push(format!("{}:{}: {}", path.display(), i + 1, line.trim()));
        }
    }
    assert!(
        faults.is_empty(),
        "name it, or rename it:\n{}",
        faults.join("\n")
    );
}

#[test]
fn the_rule() {
    for ok in [
        "rm -rf dist/work",
        r#"rm -rf "dist/okra-${version:?}-${platform:?}"; mkdir -p x"#,
        "rm -rf target/debug/tessdata target/release/tessdata",
        "# rm -rf \"$d\"",
        "mv \"$out\" \"$out.TO_BE_DELETED\"",
    ] {
        assert!(!fault(ok), "{ok}");
    }
    for bad in [
        r#"rm -rf "$d""#,
        r#"rm -rf "${b:?}" "${work:?}""#,
        r#"rm -rf "$d/tessdata""#,
        r#"rm -rf "dist/okra-$version""#,
        r#"rm -rf "dist/${name:?}""#,
        "rm -rf dist/",
        "rm -rf dist/../src",
        "rm -f dist/work/*",
        r#"(cd "$dist" && rm -f "$archive")"#,
        r#"rm -rf dist/work "$d""#,
        "ls | xargs rm",
        "find . -name x -delete",
        "rm -rf tests/corpus/us",
    ] {
        assert!(fault(bad), "{bad}");
    }
}
