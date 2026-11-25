//! Build identification shown in the UI and by `--version`.

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const BUILD_TIME: &str = env!("OCRAUTO_BUILD_TIME");
/// e.g. "0.1.0 (built 2026-11-25 20:00:00 UTC)"
pub const LONG_VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    " (built ",
    env!("OCRAUTO_BUILD_TIME"),
    ")"
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_version_contains_semver_and_build_time() {
        assert!(LONG_VERSION.starts_with(VERSION));
        assert!(LONG_VERSION.contains(BUILD_TIME));
        assert_eq!(VERSION.split('.').count(), 3);
    }
}
