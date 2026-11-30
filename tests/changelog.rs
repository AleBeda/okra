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
