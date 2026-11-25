use std::process::Command;

#[test]
fn version_flag_prints_semver_and_build_time() {
    let out = Command::new(env!("CARGO_BIN_EXE_ocrauto"))
        .arg("--version")
        .output()
        .unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(stdout.contains(env!("CARGO_PKG_VERSION")));
    assert!(stdout.contains("built "));
}
