//! The release notes are the CHANGELOG section of the version (release workflow): each
//! category heading (`### Added`, `### Fixed` …) at most once per version (owner).

#[test]
fn each_category_appears_once_per_version() {
    let text = std::fs::read_to_string("CHANGELOG.md").unwrap();
    let mut version = String::new();
    let mut seen: Vec<String> = Vec::new();
    for line in text.lines() {
        if let Some(v) = line.strip_prefix("## ") {
            version = v.to_string();
            seen.clear();
        } else if let Some(h) = line.strip_prefix("### ") {
            assert!(
                !seen.iter().any(|s| s == h),
                "CHANGELOG {version}: `### {h}` twice; group the entries under one heading"
            );
            seen.push(h.to_string());
        }
    }
}

/// `docs/ARCHITECTURE.md` had fallen thirty modules behind the code.
#[test]
fn every_module_is_in_the_architecture_page() {
    fn modules(dir: &std::path::Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            if p.is_dir() {
                out.push(format!("{name}/"));
                modules(&p, out);
            } else if name != "lib.rs" && name.ends_with(".rs") {
                out.push(name);
            }
        }
    }
    let page = std::fs::read_to_string("docs/ARCHITECTURE.md").unwrap();
    let mut names = Vec::new();
    modules("src".as_ref(), &mut names);
    names.retain(|n| !page.contains(n.as_str()));
    assert!(names.is_empty(), "not in docs/ARCHITECTURE.md: {names:?}");
}
