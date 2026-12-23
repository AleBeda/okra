//! Links to folders in a watched directory (PLAN 45): symbolic links and junctions, macOS
//! Finder aliases and Windows shortcuts (`.lnk`). Each gives the real path of the folder it
//! leads to; a link to a file, to nothing, or to a folder that cannot be reached (an
//! unplugged disk: no volume is mounted, no dialog shown) gives none.

use std::fs;
use std::path::{Path, PathBuf};

/// The links to folders in `dir` (hidden ones left out): each link's path and its target's
/// real path, sorted by link.
pub fn folder_links(dir: &Path) -> Vec<(PathBuf, PathBuf)> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<(PathBuf, PathBuf)> = entries
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .filter_map(|e| {
            let path = e.path();
            let kind = e.file_type().ok()?;
            let target = if kind.is_symlink() {
                Some(path.clone())
            } else if kind.is_file() {
                alias_target(&path).or_else(|| shortcut_target(&path))
            } else {
                None
            }?;
            let real = real_dir(&target)?;
            Some((path, real))
        })
        .collect();
    out.sort();
    out
}

/// The real path of `path` if it is a folder (links resolved; on Windows without the `\\?\`
/// prefix `canonicalize` adds).
pub fn real_dir(path: &Path) -> Option<PathBuf> {
    if !fs::metadata(path).ok()?.is_dir() {
        return None;
    }
    let real = fs::canonicalize(path).ok()?;
    Some(plain(real))
}

fn plain(path: PathBuf) -> PathBuf {
    if cfg!(windows) {
        let s = path.to_string_lossy();
        if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{rest}"));
        }
        if let Some(rest) = s.strip_prefix(r"\\?\") {
            return PathBuf::from(rest);
        }
    }
    path
}

/// A Finder alias begins with these bytes (bookmark data).
const ALIAS_MAGIC: &[u8; 16] = b"book\0\0\0\0mark\0\0\0\0";

/// A macOS Finder alias's target.
#[cfg(target_os = "macos")]
fn alias_target(path: &Path) -> Option<PathBuf> {
    use objc2_foundation::{NSString, NSURL, NSURLBookmarkResolutionOptions};
    if !starts_with(path, ALIAS_MAGIC) {
        return None;
    }
    let url = NSURL::fileURLWithPath(&NSString::from_str(path.to_str()?));
    let options =
        NSURLBookmarkResolutionOptions::WithoutUI | NSURLBookmarkResolutionOptions::WithoutMounting;
    let target = NSURL::URLByResolvingAliasFileAtURL_options_error(&url, options).ok()?;
    Some(PathBuf::from(target.path()?.to_string()))
}

#[cfg(not(target_os = "macos"))]
fn alias_target(_path: &Path) -> Option<PathBuf> {
    let _ = ALIAS_MAGIC;
    None
}

#[cfg(target_os = "macos")]
fn starts_with(path: &Path, magic: &[u8]) -> bool {
    use std::io::Read as _;
    let mut head = vec![0u8; magic.len()];
    fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut head))
        .is_ok()
        && head == magic
}

/// A Windows shortcut's target (`X.lnk`), read on any system: shortcuts copied to a Mac
/// lead nowhere there, as their paths are Windows paths.
fn shortcut_target(path: &Path) -> Option<PathBuf> {
    let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
    if ext != "lnk" || fs::metadata(path).ok()?.len() > 1 << 20 {
        return None;
    }
    let target = lnk_target(&fs::read(path).ok()?)?;
    cfg!(windows).then(|| PathBuf::from(target))
}

/// The target path stored in a shell link ([MS-SHLLINK]): the LinkInfo's local base path,
/// or its network share, with the common path suffix. A link without LinkInfo (one to a
/// virtual folder) gives none.
pub fn lnk_target(b: &[u8]) -> Option<String> {
    let u32_at = |o: usize| -> Option<usize> {
        Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?) as usize)
    };
    let u16_at = |o: usize| -> Option<usize> {
        Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?) as usize)
    };
    // Header: size 0x4C, the shell link CLSID.
    const CLSID: [u8; 16] = [
        0x01, 0x14, 0x02, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46,
    ];
    if u32_at(0)? != 0x4C || b.get(4..20)? != CLSID {
        return None;
    }
    let flags = u32_at(0x14)?;
    let mut at = 0x4C;
    if flags & 0x1 != 0 {
        at += 2 + u16_at(at)?; // the target's ID list
    }
    if flags & 0x2 == 0 {
        return None;
    }
    let info = at;
    let header = u32_at(info + 4)?;
    let info_flags = u32_at(info + 8)?;
    // A string inside LinkInfo: ANSI (NUL-ended) or UTF-16 (two NULs).
    let ansi = |o: usize| -> Option<String> {
        let s = b.get(info + o..)?;
        let end = s.iter().position(|&c| c == 0)?;
        Some(String::from_utf8_lossy(&s[..end]).into_owned())
    };
    let wide = |o: usize| -> Option<String> {
        let s = b.get(info + o..)?;
        let units: Vec<u16> = s
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .take_while(|&u| u != 0)
            .collect();
        Some(String::from_utf16_lossy(&units))
    };
    let unicode = header >= 0x24;
    let suffix = if unicode && u32_at(info + 0x20)? != 0 {
        wide(u32_at(info + 0x20)?)?
    } else {
        ansi(u32_at(info + 0x18)?)?
    };
    let join = |base: String| {
        if suffix.is_empty() {
            base
        } else if base.ends_with('\\') {
            base + &suffix
        } else {
            format!("{base}\\{suffix}")
        }
    };
    if info_flags & 0x1 != 0 {
        let base = if unicode && u32_at(info + 0x1C)? != 0 {
            wide(u32_at(info + 0x1C)?)?
        } else {
            ansi(u32_at(info + 0x10)?)?
        };
        return Some(join(base));
    }
    if info_flags & 0x2 != 0 {
        // CommonNetworkRelativeLink: its net name (`\\server\share`).
        let net = info + u32_at(info + 0x14)?;
        let name_at = u32_at(net + 8)?;
        let s = b.get(net + name_at..)?;
        let end = s.iter().position(|&c| c == 0)?;
        return Some(join(String::from_utf8_lossy(&s[..end]).into_owned()));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A shell link as Windows writes one to a local folder: header, LinkInfo with a local
    /// base path and an empty suffix.
    fn lnk(base: &str) -> Vec<u8> {
        let mut b = vec![0u8; 0x4C];
        b[0] = 0x4C;
        b[4..20].copy_from_slice(&[
            0x01, 0x14, 0x02, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46,
        ]);
        b[0x14] = 0x2; // HasLinkInfo
        let header = 0x1Cu32;
        let base_at = header;
        let suffix_at = base_at + base.len() as u32 + 1;
        let size = suffix_at + 1;
        for v in [size, header, 1, 0, base_at, 0, suffix_at] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(base.as_bytes());
        b.extend_from_slice(&[0, 0]);
        b
    }

    #[test]
    fn a_shortcut_gives_its_folder() {
        assert_eq!(
            lnk_target(&lnk(r"C:\patents\EP87654321")).as_deref(),
            Some(r"C:\patents\EP87654321")
        );
        assert_eq!(lnk_target(b"not a link"), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_finder_alias_gives_its_folder() {
        use objc2_foundation::{NSString, NSURL, NSURLBookmarkCreationOptions};
        let d = std::env::temp_dir().join(format!("okra-alias-{}", std::process::id()));
        let (case, other) = (d.join("ep1"), d.join("ep2"));
        fs::create_dir_all(&case).unwrap();
        fs::create_dir_all(&other).unwrap();
        let url = |p: &Path| NSURL::fileURLWithPath(&NSString::from_str(p.to_str().unwrap()));
        let data = url(&other)
            .bookmarkDataWithOptions_includingResourceValuesForKeys_relativeToURL_error(
                NSURLBookmarkCreationOptions::SuitableForBookmarkFile,
                None,
                None,
            )
            .unwrap();
        NSURL::writeBookmarkData_toURL_options_error(&data, &url(&case.join("ep2 alias")), 0)
            .unwrap();
        let (found, want) = (folder_links(&case), real_dir(&other).unwrap());
        let _ = fs::remove_dir_all(&d);
        assert_eq!(found, [(case.join("ep2 alias"), want)]);
    }

    #[cfg(unix)]
    #[test]
    fn symbolic_links_to_folders_found() {
        let d = std::env::temp_dir().join(format!("okra-links-{}", std::process::id()));
        let (case, other) = (d.join("ep1"), d.join("ep2"));
        fs::create_dir_all(&case).unwrap();
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join("a.pdf"), b"x").unwrap();
        std::os::unix::fs::symlink(&other, case.join("parent")).unwrap();
        std::os::unix::fs::symlink(other.join("a.pdf"), case.join("a.pdf")).unwrap();
        std::os::unix::fs::symlink(&other, case.join(".hidden")).unwrap();
        let found = folder_links(&case);
        assert_eq!(found, [(case.join("parent"), real_dir(&other).unwrap())]);
        let _ = fs::remove_dir_all(&d);
    }
}
