//! The crash hook (PLAN 47) writes a report when a thread panics: a test of its own, in its
//! own process, since the hook is global.

#[test]
fn a_panic_writes_a_report_beside_the_state_database() {
    let dir = std::env::temp_dir().join(format!("okra-crash-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let state = dir.join("state.sqlite");
    okra::state::State::open(&state)
        .unwrap()
        .log(
            Some("/cases/secret.pdf"),
            "failed",
            "cannot read /cases/secret.pdf",
        )
        .unwrap();
    okra::crash::install(state.clone());
    let r = std::thread::Builder::new()
        .name("worker-9".into())
        .spawn(|| panic!("index out of bounds"))
        .unwrap()
        .join();
    assert!(r.is_err());
    let reports = okra::crash::take();
    assert_eq!(reports.len(), 1);
    let p = okra::crash::newest(&okra::crash::dir(&state)).unwrap();
    assert_eq!(p, reports[0]);
    let text = std::fs::read_to_string(&p).unwrap();
    assert!(
        text.contains("Error (thread worker-9): index out of bounds"),
        "{text}"
    );
    assert!(text.contains("failed <file>: cannot read <file>"), "{text}");
    assert!(!text.contains("secret"), "{text}");
    assert!(text.contains("Backtrace:"));
    let _ = std::fs::remove_dir_all(&dir);
}
