//! File operations for in-place processing (ADR-0003, ADR-0029): the `X.ORIG.pdf` backup
//! clone with identical times and permissions, the atomic replacement of `X.pdf` that keeps
//! its creation time and permissions, atomic writes of the text files, and the stability
//! check before a file is taken (ADR-0008).
//!
//! macOS: `clonefile` (copy-on-write, falls back to a copy), then the times are set again
//! explicitly. Windows: `CopyFileW` (via `std::fs::copy`), then creation and modification
//! times are set through a handle opened with `FILE_WRITE_ATTRIBUTES` only, which works on
//! read-only files too. A rename over a file another program holds open fails on Windows,
//! so it is retried.

use std::fs::{self, File, FileTimes, Metadata};
use std::io;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, SystemTime};

/// Suffix of temporary files in the target's directory (not `.pdf`, so a watcher ignores them).
pub const TEMP_SUFFIX: &str = ".okra-tmp";

/// How long to keep retrying a rename that another program blocks (Windows).
#[derive(Debug, Clone, Copy)]
pub struct Retry {
    pub attempts: u32,
    pub delay: Duration,
}

impl Default for Retry {
    /// 30 attempts, 1 s apart: enough for a viewer to be closed.
    fn default() -> Self {
        Retry {
            attempts: 30,
            delay: Duration::from_secs(1),
        }
    }
}

/// The n-th backup name for `dir/X.pdf`: `X.ORIG.pdf` (n = 1), `X.ORIG.2.pdf`, …
pub fn backup_candidate(target: &Path, n: u32) -> PathBuf {
    let stem = target.file_stem().unwrap_or_default().to_string_lossy();
    let ext = target
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    target.with_file_name(match n {
        1 => format!("{stem}.ORIG{ext}"),
        n => format!("{stem}.ORIG.{n}{ext}"),
    })
}

/// The first free backup name for `dir/X.pdf`: `X.ORIG.pdf`, or if that exists already (a
/// backup of an earlier version of the file) `X.ORIG.2.pdf`, …: a backup is never overwritten.
pub fn backup_path(target: &Path) -> PathBuf {
    (1..)
        .map(|n| backup_candidate(target, n))
        .find(|p| !p.exists())
        .expect("unbounded")
}

/// True for backup names (`X.ORIG.pdf`, `X.ORIG.2.pdf`), which must never be processed.
pub fn is_backup(path: &Path) -> bool {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    stem.ends_with(".ORIG")
        || stem
            .rsplit_once(".ORIG.")
            .is_some_and(|(_, n)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

/// A temporary path next to `target` (same directory, so a rename is atomic).
pub fn temp_path(target: &Path, tag: &str) -> PathBuf {
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    target.with_file_name(format!(".{name}.{tag}{TEMP_SUFFIX}"))
}

/// Clones `src` to `dst` (which must not exist): same content, permissions, creation,
/// modification and access times.
pub fn clone_backup(src: &Path, dst: &Path) -> io::Result<()> {
    let meta = fs::metadata(src)?;
    copy_content(src, dst)?;
    fs::set_permissions(dst, meta.permissions())?;
    set_times(dst, times_of(&meta, true))
}

#[cfg(target_os = "macos")]
fn copy_content(src: &Path, dst: &Path) -> io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let c = |p: &Path| CString::new(p.as_os_str().as_bytes()).map_err(io::Error::other);
    let (s, d) = (c(src)?, c(dst)?);
    // SAFETY: both arguments are valid NUL-terminated paths for the duration of the call.
    if unsafe { libc::clonefile(s.as_ptr(), d.as_ptr(), 0) } == 0 {
        return Ok(());
    }
    let err = io::Error::last_os_error();
    match err.raw_os_error() {
        // Volume without cloning (e.g. a network share), or another volume.
        Some(libc::ENOTSUP) | Some(libc::EXDEV) => fs::copy(src, dst).map(|_| ()),
        _ => Err(err),
    }
}

#[cfg(not(target_os = "macos"))]
fn copy_content(src: &Path, dst: &Path) -> io::Result<()> {
    if dst.exists() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "backup exists",
        ));
    }
    fs::copy(src, dst).map(|_| ())
}

/// The times of `meta` to apply elsewhere: creation and (if `all`) modification and access.
fn times_of(meta: &Metadata, all: bool) -> FileTimes {
    let mut t = FileTimes::new();
    if all {
        if let Ok(m) = meta.modified() {
            t = t.set_modified(m);
        }
        if let Ok(a) = meta.accessed() {
            t = t.set_accessed(a);
        }
    }
    if let Ok(c) = meta.created() {
        t = with_created(t, c);
    }
    t
}

#[cfg(target_os = "macos")]
fn with_created(t: FileTimes, c: SystemTime) -> FileTimes {
    use std::os::macos::fs::FileTimesExt;
    t.set_created(c)
}

#[cfg(windows)]
fn with_created(t: FileTimes, c: SystemTime) -> FileTimes {
    use std::os::windows::fs::FileTimesExt;
    t.set_created(c)
}

#[cfg(not(any(target_os = "macos", windows)))]
fn with_created(t: FileTimes, _: SystemTime) -> FileTimes {
    t // no settable creation time
}

/// Sets `times` on `path`, also when it is read-only.
pub fn set_times(path: &Path, times: FileTimes) -> io::Result<()> {
    open_for_attributes(path)?.set_times(times)
}

#[cfg(windows)]
fn open_for_attributes(path: &Path) -> io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_WRITE_ATTRIBUTES: u32 = 0x100;
    fs::OpenOptions::new()
        .access_mode(FILE_WRITE_ATTRIBUTES)
        .open(path)
}

#[cfg(not(windows))]
fn open_for_attributes(path: &Path) -> io::Result<File> {
    // The owner may set times through a read-only descriptor (futimens/setattrlist).
    File::open(path)
}

/// Replaces `target` with `new` (a file in the same directory) atomically. `target` keeps
/// its creation time and permissions; its modification time becomes `new`'s (the time it
/// was written). Retries while another program blocks the rename (Windows).
pub fn replace(target: &Path, new: &Path, retry: Retry) -> io::Result<()> {
    let meta = fs::metadata(target)?;
    let perms = meta.permissions();
    set_times(new, times_of(&meta, false))?;
    let readonly = perms.readonly();
    if cfg!(windows) && readonly {
        // Windows refuses to rename over a read-only file: clear it, restore it after.
        let mut writable = perms.clone();
        #[allow(clippy::permissions_set_readonly_false)]
        writable.set_readonly(false);
        fs::set_permissions(target, writable)?;
    } else {
        fs::set_permissions(new, perms.clone())?;
    }
    match rename_with_retry(new, target, retry) {
        Ok(()) => {
            if cfg!(windows) && readonly {
                fs::set_permissions(target, perms)?;
            }
            Ok(())
        }
        Err(e) => {
            if cfg!(windows) && readonly {
                let _ = fs::set_permissions(target, perms);
            }
            Err(e)
        }
    }
}

/// Moves `temp` to `dest` (replacing it), retrying while another program blocks it.
pub fn persist(temp: &Path, dest: &Path, retry: Retry) -> io::Result<()> {
    rename_with_retry(temp, dest, retry)
}

fn rename_with_retry(from: &Path, to: &Path, retry: Retry) -> io::Result<()> {
    let mut attempt = 1;
    loop {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) if attempt < retry.attempts && is_locked(&e) => {
                attempt += 1;
                sleep(retry.delay);
            }
            Err(e) => return Err(e),
        }
    }
}

/// Errors a rename gets while another program has the file open (Windows: access denied,
/// sharing violation, lock violation).
fn is_locked(e: &io::Error) -> bool {
    matches!(e.raw_os_error(), Some(5 | 32 | 33)) && cfg!(windows)
}

/// Waits until the size and modification time of `path` stay the same for `checks`
/// consecutive polls `interval` apart (a file still being copied isn't taken; ADR-0008).
pub fn wait_stable(path: &Path, interval: Duration, checks: u32) -> io::Result<()> {
    let state = |p: &Path| -> io::Result<(u64, Option<SystemTime>)> {
        let m = fs::metadata(p)?;
        Ok((m.len(), m.modified().ok()))
    };
    let mut last = state(path)?;
    let mut same = 0;
    while same < checks {
        sleep(interval);
        let now = state(path)?;
        if now == last {
            same += 1;
        } else {
            same = 0;
            last = now;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let p = std::env::temp_dir()
                .join(format!("okra-fsops-{tag}-{}-{nanos}", std::process::id()));
            fs::create_dir_all(&p).unwrap();
            TempDir(p)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            // Read-only files block removal on Windows.
            if let Ok(entries) = fs::read_dir(&self.0) {
                for e in entries.flatten() {
                    if let Ok(m) = e.metadata() {
                        let mut p = m.permissions();
                        #[allow(clippy::permissions_set_readonly_false)]
                        p.set_readonly(false);
                        let _ = fs::set_permissions(e.path(), p);
                    }
                }
            }
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn write(path: &Path, content: &[u8]) {
        File::create(path).unwrap().write_all(content).unwrap();
    }

    /// A file with old, distinct creation and modification times.
    fn old_file(path: &Path, content: &[u8]) -> (Option<SystemTime>, SystemTime) {
        write(path, content);
        let created = SystemTime::UNIX_EPOCH + Duration::from_secs(1_500_000_000);
        let modified = SystemTime::UNIX_EPOCH + Duration::from_secs(1_600_000_000);
        let t = with_created(FileTimes::new().set_modified(modified), created);
        set_times(path, t).unwrap();
        let m = fs::metadata(path).unwrap();
        (m.created().ok(), m.modified().unwrap())
    }

    fn set_readonly(path: &Path) {
        let mut p = fs::metadata(path).unwrap().permissions();
        p.set_readonly(true);
        fs::set_permissions(path, p).unwrap();
    }

    #[test]
    fn backup_names() {
        let d = TempDir::new("names");
        let x = d.0.join("US123.pdf");
        assert_eq!(backup_path(&x), d.0.join("US123.ORIG.pdf"));
        write(&d.0.join("US123.ORIG.pdf"), b"old");
        assert_eq!(backup_path(&x), d.0.join("US123.ORIG.2.pdf"));
        assert!(is_backup(Path::new("a/US123.ORIG.pdf")));
        assert!(is_backup(Path::new("US123.ORIG.2.pdf")));
        assert!(!is_backup(Path::new("US123.pdf")));
        assert!(!is_backup(Path::new("ORIGIN.pdf")));
        assert!(!is_backup(Path::new("A.ORIG.x.pdf")));
        assert_eq!(
            temp_path(&x, "pdf"),
            d.0.join(format!(".US123.pdf.pdf{TEMP_SUFFIX}"))
        );
    }

    #[test]
    fn backup_is_a_clone() {
        let d = TempDir::new("clone");
        let src = d.0.join("X.pdf");
        let (created, modified) = old_file(&src, b"%PDF-1.4 original");
        set_readonly(&src);
        let dst = backup_path(&src);
        clone_backup(&src, &dst).unwrap();
        let (a, b) = (fs::metadata(&src).unwrap(), fs::metadata(&dst).unwrap());
        assert_eq!(fs::read(&dst).unwrap(), b"%PDF-1.4 original");
        assert_eq!(b.modified().unwrap(), modified);
        assert_eq!(b.permissions(), a.permissions());
        assert!(b.permissions().readonly());
        if cfg!(any(target_os = "macos", windows)) {
            assert_eq!(b.created().ok(), created);
        }
        // Never overwrites an existing backup.
        assert!(clone_backup(&src, &dst).is_err());
    }

    #[test]
    fn replace_keeps_creation_time_and_permissions() {
        for readonly in [false, true] {
            let d = TempDir::new("replace");
            let target = d.0.join("X.pdf");
            let (created, modified) = old_file(&target, b"old");
            if readonly {
                set_readonly(&target);
            }
            let perms = fs::metadata(&target).unwrap().permissions();
            let new = temp_path(&target, "pdf");
            write(&new, b"new");
            let before = SystemTime::now() - Duration::from_secs(5);
            replace(&target, &new, Retry::default()).unwrap();
            let m = fs::metadata(&target).unwrap();
            assert_eq!(fs::read(&target).unwrap(), b"new");
            assert!(!new.exists());
            assert_eq!(m.permissions(), perms, "readonly={readonly}");
            assert!(m.modified().unwrap() > before && m.modified().unwrap() != modified);
            if cfg!(any(target_os = "macos", windows)) {
                assert_eq!(m.created().ok(), created, "readonly={readonly}");
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn replace_waits_for_a_viewer_to_close_the_file() {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 1;
        let d = TempDir::new("locked");
        let target = d.0.join("X.pdf");
        write(&target, b"old");
        let new = temp_path(&target, "pdf");
        write(&new, b"new");
        // A viewer: read access, no delete sharing, so a rename over it fails.
        let viewer = fs::OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .open(&target)
            .unwrap();
        let retry = Retry {
            attempts: 50,
            delay: Duration::from_millis(50),
        };
        assert!(
            replace(
                &target,
                &new,
                Retry {
                    attempts: 1,
                    ..retry
                }
            )
            .is_err()
        );
        let closer = std::thread::spawn(move || {
            sleep(Duration::from_millis(300));
            drop(viewer);
        });
        replace(&target, &new, retry).unwrap();
        closer.join().unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new");
    }

    #[test]
    fn stability_check() {
        let d = TempDir::new("stable");
        let p = d.0.join("X.pdf");
        write(&p, b"growing");
        let writer = {
            let p = p.clone();
            std::thread::spawn(move || {
                for _ in 0..3 {
                    sleep(Duration::from_millis(30));
                    fs::OpenOptions::new()
                        .append(true)
                        .open(&p)
                        .unwrap()
                        .write_all(b"+")
                        .unwrap();
                }
            })
        };
        wait_stable(&p, Duration::from_millis(50), 2).unwrap();
        writer.join().unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"growing+++");
    }
}
