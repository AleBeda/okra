//! File operations for in-place processing (ADR-0003, ADR-0029): the `X.ORIG.pdf` backup
//! clone with identical times and permissions, the atomic replacement of `X.pdf` that keeps
//! its creation time and permissions, atomic writes of the text files, and the stability
//! check before a file is taken (ADR-0008).
//!
//! All attributes are kept (owner, 2026-11-26): times, permissions, ACLs, extended
//! attributes / alternate data streams (e.g. the mark of the web), file attributes.
//!
//! macOS: the backup is a `clonefile` (copy-on-write, with extended attributes; falls back
//! to a copy), then the ACL is copied (`copyfile`) and the times are set again explicitly. The replacement gets the
//! old file's ACL and extended attributes (`copyfile`), mode and creation time, then is
//! renamed over it. Windows: the backup is a `CopyFileW` (content, attributes, streams),
//! then the DACL is copied and the times are set through a handle opened with
//! `FILE_WRITE_ATTRIBUTES` only (works on read-only files). The replacement uses
//! `ReplaceFileW`, which keeps the replaced file's creation time, DACL, attributes and
//! named streams. A replace blocked by a program holding the file open is retried.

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

/// Where the OCR'd PDF goes when `dir/X.pdf` can't be replaced because another program has
/// it open: `X.OKRA.pdf` (ADR-0063). It carries okra's marker, so it is never processed.
pub fn aside_path(target: &Path) -> PathBuf {
    let stem = target.file_stem().unwrap_or_default().to_string_lossy();
    let ext = target
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    target.with_file_name(format!("{stem}.OKRA{ext}"))
}

/// True for `X.OKRA.pdf` names.
pub fn is_aside(path: &Path) -> bool {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .ends_with(".OKRA")
}

/// True when another program has `path` open in a way that blocks replacing it (Windows;
/// elsewhere an open file can be replaced, so never).
#[cfg(windows)]
pub fn in_use(path: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    match fs::OpenOptions::new().read(true).share_mode(0).open(path) {
        Ok(_) => false,
        Err(e) => is_locked(&e),
    }
}

#[cfg(not(windows))]
pub fn in_use(_: &Path) -> bool {
    false
}

/// True for an error from `replace` because another program has the file open (after the
/// retries): Windows' lock codes, or "resource busy".
pub fn is_in_use_error(e: &io::Error) -> bool {
    is_locked(e) || e.kind() == io::ErrorKind::ResourceBusy
}

/// A temporary path next to `target` (same directory, so a rename is atomic).
pub fn temp_path(target: &Path, tag: &str) -> PathBuf {
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    target.with_file_name(format!(".{name}.{tag}{TEMP_SUFFIX}"))
}

/// Removes temporary files okra left in `dir` (killed while writing), if older than
/// `age`. Returns how many.
pub fn clean_temps(dir: &Path, age: Duration) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let now = SystemTime::now();
    entries
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(TEMP_SUFFIX))
        .filter(|e| {
            e.metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|t| now.duration_since(t).unwrap_or_default() >= age)
        })
        .filter(|e| fs::remove_file(e.path()).is_ok())
        .count()
}

/// Clones `src` to `dst` (which must not exist): same content, permissions, creation,
/// modification and access times.
pub fn clone_backup(src: &Path, dst: &Path) -> io::Result<()> {
    let meta = fs::metadata(src)?;
    copy_content(src, dst)?;
    // clonefile drops the ACL (and a fallback copy may rewrite the quarantine attribute);
    // writing them needs a writable file, so the final permissions come after.
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = meta.permissions().mode();
        fs::set_permissions(dst, fs::Permissions::from_mode(mode | 0o200))?;
        copy_acl_and_xattrs(src, dst)?;
    }
    fs::set_permissions(dst, meta.permissions())?;
    // CopyFileW keeps attributes and streams but not the DACL.
    #[cfg(windows)]
    win::copy_dacl(src, dst)?;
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

/// Replaces `target` with `new` (a file in the same directory). `target` keeps its
/// creation time, permissions, ACL, extended attributes / named streams and file
/// attributes; its modification time becomes `new`'s (the time it was written). Retries
/// while another program blocks it (Windows).
pub fn replace(target: &Path, new: &Path, retry: Retry) -> io::Result<()> {
    let meta = fs::metadata(target)?;
    set_times(new, times_of(&meta, false))?;
    replace_keeping_metadata(target, new, &meta, retry)
}

#[cfg(windows)]
fn replace_keeping_metadata(
    target: &Path,
    new: &Path,
    meta: &Metadata,
    retry: Retry,
) -> io::Result<()> {
    let perms = meta.permissions();
    let readonly = perms.readonly();
    if readonly {
        // ReplaceFileW refuses a read-only target: clear it, restore it after.
        let mut writable = perms.clone();
        #[allow(clippy::permissions_set_readonly_false)]
        writable.set_readonly(false);
        fs::set_permissions(target, writable)?;
    }
    let result = with_retry(retry, || win::replace_file(target, new));
    if readonly {
        fs::set_permissions(target, perms)?;
    }
    result
}

#[cfg(not(windows))]
fn replace_keeping_metadata(
    target: &Path,
    new: &Path,
    meta: &Metadata,
    retry: Retry,
) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    copy_acl_and_xattrs(target, new)?;
    fs::set_permissions(new, meta.permissions())?;
    rename_with_retry(new, target, retry)
}

/// The ACL and extended attributes of `from` onto `to` (no data, no times). Extended
/// attributes are copied byte for byte: `copyfile` would rewrite `com.apple.quarantine`.
#[cfg(target_os = "macos")]
fn copy_acl_and_xattrs(from: &Path, to: &Path) -> io::Result<()> {
    use std::ffi::{CStr, CString};
    use std::os::unix::ffi::OsStrExt;
    let c = |p: &Path| CString::new(p.as_os_str().as_bytes()).map_err(io::Error::other);
    let (f, t) = (c(from)?, c(to)?);
    let fail = || Err(io::Error::last_os_error());
    // SAFETY (all calls below): valid NUL-terminated paths and names; buffers sized by the
    // preceding size query; a null copyfile state is allowed.
    unsafe {
        if libc::copyfile(
            f.as_ptr(),
            t.as_ptr(),
            std::ptr::null_mut(),
            libc::COPYFILE_ACL,
        ) != 0
        {
            return fail();
        }
        let opts = libc::XATTR_NOFOLLOW;
        let len = libc::listxattr(f.as_ptr(), std::ptr::null_mut(), 0, opts);
        if len < 0 {
            return fail();
        }
        let mut names = vec![0u8; len as usize];
        let len = libc::listxattr(f.as_ptr(), names.as_mut_ptr().cast(), names.len(), opts);
        if len < 0 {
            return fail();
        }
        for name in names[..len as usize].split_inclusive(|&b| b == 0) {
            let name = CStr::from_bytes_with_nul(name).map_err(io::Error::other)?;
            let size = libc::getxattr(f.as_ptr(), name.as_ptr(), std::ptr::null_mut(), 0, 0, opts);
            if size < 0 {
                return fail();
            }
            let mut value = vec![0u8; size as usize];
            let size = libc::getxattr(
                f.as_ptr(),
                name.as_ptr(),
                value.as_mut_ptr().cast(),
                value.len(),
                0,
                opts,
            );
            if size < 0 {
                return fail();
            }
            if libc::setxattr(
                t.as_ptr(),
                name.as_ptr(),
                value.as_ptr().cast(),
                size as usize,
                0,
                opts,
            ) != 0
            {
                return fail();
            }
        }
    }
    Ok(())
}

/// Moves `temp` to `dest` (replacing it), retrying while another program blocks it; to
/// another volume (a destination directory elsewhere, ADR-0069) by copying.
pub fn persist(temp: &Path, dest: &Path, retry: Retry) -> io::Result<()> {
    match rename_with_retry(temp, dest, retry) {
        Err(e) if crosses_devices(&e) => {
            fs::copy(temp, dest)?;
            fs::remove_file(temp)
        }
        r => r,
    }
}

/// Moves `from` to `to` (a new name; an original into the originals directory, ADR-0069),
/// keeping its times and attributes; to another volume as a backup copy, then removed.
pub fn move_file(from: &Path, to: &Path, retry: Retry) -> io::Result<()> {
    match rename_with_retry(from, to, retry) {
        Err(e) if crosses_devices(&e) => {
            clone_backup(from, to)?;
            fs::remove_file(from)
        }
        r => r,
    }
}

/// The file times of `from` (creation, access, modification) set on `to`.
pub fn copy_times(from: &Path, to: &Path) -> io::Result<()> {
    set_times(to, times_of(&fs::metadata(from)?, true))
}

fn crosses_devices(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::CrossesDevices
        || e.raw_os_error() == Some(if cfg!(windows) { 17 } else { 18 })
}

fn rename_with_retry(from: &Path, to: &Path, retry: Retry) -> io::Result<()> {
    with_retry(retry, || fs::rename(from, to))
}

/// Runs `op` until it succeeds, fails for another reason than a lock, or the attempts are
/// used up.
fn with_retry(retry: Retry, mut op: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    let mut attempt = 1;
    loop {
        match op() {
            Ok(()) => return Ok(()),
            Err(e) if attempt < retry.attempts && is_locked(&e) => {
                attempt += 1;
                sleep(retry.delay);
            }
            Err(e) => return Err(e),
        }
    }
}

/// Errors while another program has the file open (Windows: access denied, sharing
/// violation, lock violation, and ReplaceFileW's "unable to remove/move" codes, which
/// leave both files as they were).
fn is_locked(e: &io::Error) -> bool {
    matches!(e.raw_os_error(), Some(5 | 32 | 33 | 1175 | 1176)) && cfg!(windows)
}

/// Windows API calls std doesn't offer.
#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn ReplaceFileW(
            replaced: *const u16,
            replacement: *const u16,
            backup: *const u16,
            flags: u32,
            exclude: *mut c_void,
            reserved: *mut c_void,
        ) -> i32;
        fn LocalFree(mem: *mut c_void) -> *mut c_void;
    }

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn GetNamedSecurityInfoW(
            name: *const u16,
            object_type: i32,
            info: u32,
            owner: *mut *mut c_void,
            group: *mut *mut c_void,
            dacl: *mut *mut c_void,
            sacl: *mut *mut c_void,
            descriptor: *mut *mut c_void,
        ) -> u32;
        fn SetNamedSecurityInfoW(
            name: *const u16,
            object_type: i32,
            info: u32,
            owner: *mut c_void,
            group: *mut c_void,
            dacl: *mut c_void,
            sacl: *mut c_void,
        ) -> u32;
        fn GetSecurityDescriptorControl(
            descriptor: *mut c_void,
            control: *mut u16,
            revision: *mut u32,
        ) -> i32;
    }

    const REPLACEFILE_IGNORE_MERGE_ERRORS: u32 = 0x2;
    const REPLACEFILE_IGNORE_ACL_ERRORS: u32 = 0x4;
    const SE_FILE_OBJECT: i32 = 1;
    const DACL_SECURITY_INFORMATION: u32 = 0x4;
    const PROTECTED_DACL_SECURITY_INFORMATION: u32 = 0x8000_0000;
    const UNPROTECTED_DACL_SECURITY_INFORMATION: u32 = 0x2000_0000;
    const SE_DACL_PROTECTED: u16 = 0x1000;

    /// `\\?\` form of an absolute path, NUL-terminated (no MAX_PATH limit).
    fn wide(p: &Path) -> io::Result<Vec<u16>> {
        let abs = std::path::absolute(p)?;
        let s = abs.as_os_str().to_string_lossy();
        let verbatim = if s.starts_with(r"\\?\") {
            s.into_owned()
        } else if let Some(unc) = s.strip_prefix(r"\\") {
            format!(r"\\?\UNC\{unc}")
        } else {
            format!(r"\\?\{s}")
        };
        Ok(std::ffi::OsStr::new(&verbatim)
            .encode_wide()
            .chain([0])
            .collect())
    }

    /// `replacement` takes the place of `replaced`, which keeps its creation time, DACL,
    /// attributes and named streams.
    pub fn replace_file(replaced: &Path, replacement: &Path) -> io::Result<()> {
        let (a, b) = (wide(replaced)?, wide(replacement)?);
        let flags = REPLACEFILE_IGNORE_MERGE_ERRORS | REPLACEFILE_IGNORE_ACL_ERRORS;
        // SAFETY: valid NUL-terminated wide paths; optional arguments are null.
        let ok = unsafe {
            ReplaceFileW(
                a.as_ptr(),
                b.as_ptr(),
                std::ptr::null(),
                flags,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if ok != 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    /// The DACL of `src` onto `dst`, with its protection (whether it inherits from the
    /// directory) as on `src`.
    pub fn copy_dacl(src: &Path, dst: &Path) -> io::Result<()> {
        let (s, d) = (wide(src)?, wide(dst)?);
        use std::ptr::null_mut;
        let mut dacl: *mut c_void = null_mut();
        let mut sd: *mut c_void = null_mut();
        // SAFETY: valid path; out-pointers to locals; `sd` is freed with LocalFree below and
        // `dacl` points into it.
        unsafe {
            let err = GetNamedSecurityInfoW(
                s.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                &mut dacl,
                null_mut(),
                &mut sd,
            );
            if err != 0 {
                return Err(io::Error::from_raw_os_error(err as i32));
            }
            let (mut control, mut revision) = (0u16, 0u32);
            let protection = if GetSecurityDescriptorControl(sd, &mut control, &mut revision) != 0
                && control & SE_DACL_PROTECTED != 0
            {
                PROTECTED_DACL_SECURITY_INFORMATION
            } else {
                UNPROTECTED_DACL_SECURITY_INFORMATION
            };
            let err = SetNamedSecurityInfoW(
                d.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | protection,
                null_mut(),
                null_mut(),
                dacl,
                null_mut(),
            );
            LocalFree(sd);
            if err != 0 {
                return Err(io::Error::from_raw_os_error(err as i32));
            }
        }
        Ok(())
    }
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

    /// Extended attribute `name` of `path` (macOS).
    #[cfg(target_os = "macos")]
    fn xattr(path: &Path, name: &str) -> Option<Vec<u8>> {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        let p = CString::new(path.as_os_str().as_bytes()).unwrap();
        let n = CString::new(name).unwrap();
        let mut buf = vec![0u8; 256];
        // SAFETY: valid C strings and buffer.
        let len = unsafe {
            libc::getxattr(
                p.as_ptr(),
                n.as_ptr(),
                buf.as_mut_ptr().cast(),
                buf.len(),
                0,
                0,
            )
        };
        (len >= 0).then(|| buf[..len as usize].to_vec())
    }

    #[cfg(target_os = "macos")]
    fn acl(path: &Path) -> Vec<String> {
        let out = std::process::Command::new("ls")
            .arg("-le")
            .arg(path)
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .skip(1)
            .map(str::to_string)
            .collect()
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn xattrs_and_acl_survive_backup_and_replace() {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;
        let d = TempDir::new("xattr");
        let target = d.0.join("X.pdf");
        write(&target, b"old");
        let p = CString::new(target.as_os_str().as_bytes()).unwrap();
        let name = CString::new("com.apple.quarantine").unwrap();
        let value = b"0081;5f5e1000;Safari;";
        // SAFETY: valid C strings and value buffer.
        let rc = unsafe {
            libc::setxattr(
                p.as_ptr(),
                name.as_ptr(),
                value.as_ptr().cast(),
                value.len(),
                0,
                0,
            )
        };
        assert_eq!(rc, 0);
        let st = std::process::Command::new("chmod")
            .args(["+a", "group:staff allow read"])
            .arg(&target)
            .status()
            .unwrap();
        assert!(st.success());
        let acl_before = acl(&target);
        assert_eq!(acl_before.len(), 1, "{acl_before:?}");

        let backup = backup_path(&target);
        clone_backup(&target, &backup).unwrap();
        assert_eq!(
            xattr(&backup, "com.apple.quarantine").as_deref(),
            Some(&value[..])
        );
        assert_eq!(acl(&backup), acl_before);

        let new = temp_path(&target, "pdf");
        write(&new, b"new");
        replace(&target, &new, Retry::default()).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new");
        assert_eq!(
            xattr(&target, "com.apple.quarantine").as_deref(),
            Some(&value[..])
        );
        assert_eq!(acl(&target), acl_before);
        // The deny-delete ACE would block the temp dir cleanup.
        for f in [&target, &backup] {
            let _ = std::process::Command::new("chmod")
                .args(["-N"])
                .arg(f)
                .status();
        }
    }

    #[cfg(windows)]
    mod win_attrs {
        use super::*;

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn SetFileAttributesW(name: *const u16, attributes: u32) -> i32;
        }
        pub const HIDDEN: u32 = 0x2;

        pub fn set_attributes(p: &Path, attributes: u32) {
            use std::os::windows::ffi::OsStrExt;
            let w: Vec<u16> = p.as_os_str().encode_wide().chain([0]).collect();
            // SAFETY: valid NUL-terminated wide path.
            assert_ne!(unsafe { SetFileAttributesW(w.as_ptr(), attributes) }, 0);
        }

        pub fn attributes(p: &Path) -> u32 {
            use std::os::windows::fs::MetadataExt;
            fs::metadata(p).unwrap().file_attributes()
        }

        /// The ACEs `icacls` lists for `p` (without the path).
        pub fn aces(p: &Path) -> Vec<String> {
            let out = std::process::Command::new("icacls")
                .arg(p)
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&out.stdout).replace(&*p.to_string_lossy(), "");
            text.lines()
                .map(str::trim)
                .filter(|l| l.contains(':') && !l.starts_with("Successfully"))
                .map(str::to_string)
                .collect()
        }
    }

    #[cfg(windows)]
    #[test]
    fn attributes_streams_and_acl_survive_backup_and_replace() {
        use win_attrs::*;
        let d = TempDir::new("attrs");
        let target = d.0.join("X.pdf");
        write(&target, b"old");
        // Mark of the web, an explicit ACE (Users: read), hidden.
        let zone = b"[ZoneTransfer]\r\nZoneId=3\r\n";
        fs::write(format!("{}:Zone.Identifier", target.display()), zone).unwrap();
        let st = std::process::Command::new("icacls")
            .arg(&target)
            .args(["/grant", "*S-1-5-32-545:(R)"])
            .status()
            .unwrap();
        assert!(st.success());
        let aces_before = aces(&target);
        set_attributes(&target, HIDDEN);

        let backup = backup_path(&target);
        clone_backup(&target, &backup).unwrap();
        assert_ne!(attributes(&backup) & HIDDEN, 0);
        assert_eq!(
            fs::read(format!("{}:Zone.Identifier", backup.display())).unwrap(),
            zone
        );
        assert_eq!(aces(&backup), aces_before);

        let new = temp_path(&target, "pdf");
        write(&new, b"new");
        replace(&target, &new, Retry::default()).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new");
        assert_ne!(attributes(&target) & HIDDEN, 0);
        assert_eq!(
            fs::read(format!("{}:Zone.Identifier", target.display())).unwrap(),
            zone
        );
        assert_eq!(aces(&target), aces_before);
    }

    #[test]
    fn stale_temps_are_removed() {
        let d = TempDir::new("temps");
        write(&temp_path(&d.0.join("X.pdf"), "pdf"), b"partial");
        write(&d.0.join("X.pdf"), b"keep");
        assert_eq!(clean_temps(&d.0, Duration::from_secs(3600)), 0);
        assert_eq!(clean_temps(&d.0, Duration::ZERO), 1);
        assert!(d.0.join("X.pdf").exists());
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
