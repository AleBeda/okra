//! End-to-end: `okra process` in place (ADR-0003, ADR-0007, ADR-0008, ADR-0015). Needs the
//! runtime files next to the test binary (`scripts/fetch-runtime.sh`); skipped otherwise.

use std::fs::{self, FileTimes};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, SystemTime};

fn exe() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_okra"))
}

fn runtime_present() -> bool {
    let dir = exe().parent().unwrap();
    ["libpdfium.dylib", "pdfium.dll", "libpdfium.so"]
        .iter()
        .any(|lib| dir.join(lib).exists())
        && dir.join("tessdata/eng.traineddata").exists()
}

fn temp_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("okra-inplace-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn okra(dir: &Path, args: &[&str]) -> Output {
    Command::new(exe())
        .arg("process")
        .args(args)
        .args(["-l", "eng", "--state"])
        .arg(dir.join("state.sqlite"))
        .output()
        .unwrap()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn has_marker(p: &Path) -> bool {
    let b = fs::read(p).unwrap();
    b.windows(12).any(|w| w == b"/OkraVersion")
}

fn temp_files(dir: &Path) -> Vec<String> {
    fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".okra-tmp"))
        .collect()
}

/// Old creation and modification times, as a file from an earlier download would have.
fn age(p: &Path) {
    // Linux cannot set a creation time: only the modification time is aged there.
    #[cfg_attr(not(any(target_os = "macos", windows)), allow(unused_mut))]
    let mut t =
        FileTimes::new().set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_600_000_000));
    #[cfg(target_os = "macos")]
    {
        use std::os::macos::fs::FileTimesExt;
        t = t.set_created(SystemTime::UNIX_EPOCH + Duration::from_secs(1_500_000_000));
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileTimesExt;
        t = t.set_created(SystemTime::UNIX_EPOCH + Duration::from_secs(1_500_000_000));
    }
    fs::OpenOptions::new()
        .write(true)
        .open(p)
        .unwrap()
        .set_times(t)
        .unwrap();
}

#[test]
fn scan_is_replaced_with_backup_and_skipped_afterwards() {
    if !runtime_present() {
        eprintln!("skipped: runtime files missing (run scripts/fetch-runtime.sh)");
        return;
    }
    let dir = temp_dir("scan");
    let x = dir.join("X.pdf");
    fs::copy("tests/data/sample.pdf", &x).unwrap();
    age(&x);
    let before = fs::metadata(&x).unwrap();
    let original = fs::read(&x).unwrap();

    let o = okra(&dir, &[x.to_str().unwrap()]);
    assert!(o.status.success(), "{}", stderr(&o));
    let orig = dir.join("ORIGINALS").join("X.ORIG.pdf");
    let (b, after) = (fs::metadata(&orig).unwrap(), fs::metadata(&x).unwrap());
    assert_eq!(fs::read(&orig).unwrap(), original);
    assert_eq!(b.modified().unwrap(), before.modified().unwrap());
    assert_eq!(b.permissions(), before.permissions());
    assert!(has_marker(&x) && !has_marker(&orig));
    assert!(after.modified().unwrap() > before.modified().unwrap());
    if cfg!(any(target_os = "macos", windows)) {
        assert_eq!(b.created().ok(), before.created().ok());
        assert_eq!(after.created().ok(), before.created().ok());
    }
    let txt = fs::read_to_string(dir.join("X.txt")).unwrap();
    assert!(txt.contains("[0012] In one embodiment"), "{txt}");
    assert!(temp_files(&dir).is_empty());

    // Again: our own output is known; nothing changes, no second backup.
    let o = okra(&dir, &[x.to_str().unwrap()]);
    assert!(
        o.status.success() && stderr(&o).contains("already has okra's text layer"),
        "{}",
        stderr(&o)
    );
    assert!(!dir.join("ORIGINALS").join("X.ORIG.2.pdf").exists());

    // The original under another name: same content, known as done.
    let y = dir.join("Y.pdf");
    fs::write(&y, &original).unwrap();
    let o = okra(&dir, &[y.to_str().unwrap()]);
    assert!(stderr(&o).contains("processed before"), "{}", stderr(&o));

    // The output moved elsewhere, with a fresh state database: the marker tells.
    let other = temp_dir("scan-other");
    let z = other.join("Z.pdf");
    fs::copy(&x, &z).unwrap();
    let o = okra(&other, &[z.to_str().unwrap()]);
    assert!(
        stderr(&o).contains("already has okra's text layer"),
        "{}",
        stderr(&o)
    );
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&other);
}

#[test]
fn broken_file_fails_twice_and_stays_untouched() {
    if !runtime_present() {
        eprintln!("skipped: runtime files missing");
        return;
    }
    let dir = temp_dir("broken");
    let bad = dir.join("bad.pdf");
    fs::write(&bad, b"not a pdf at all").unwrap();
    let o = okra(&dir, &[bad.to_str().unwrap()]);
    assert!(!o.status.success());
    assert!(stderr(&o).contains("after 2 attempts"), "{}", stderr(&o));
    assert_eq!(fs::read(&bad).unwrap(), b"not a pdf at all");
    assert!(!dir.join("ORIGINALS").exists() && !dir.join("bad.txt").exists());
    assert!(temp_files(&dir).is_empty());
    // Same content again: left alone until it changes.
    let o = okra(&dir, &[bad.to_str().unwrap()]);
    assert!(
        o.status.success() && stderr(&o).contains("failed twice before"),
        "{}",
        stderr(&o)
    );
    let _ = fs::remove_dir_all(&dir);
}

/// A one-page born-digital PDF (Helvetica text).
fn born_digital(path: &Path) {
    use lopdf::{Document, Object, Stream, dictionary};
    let mut doc = Document::with_version("1.4");
    let pages = doc.new_object_id();
    let font = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica",
    });
    let text =
        "BT /F1 12 Tf 72 720 Td ([0001] The present invention relates to a mobile terminal.) Tj ET";
    let content = doc.add_object(Stream::new(dictionary! {}, text.as_bytes().to_vec()));
    let page = doc.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages, "Contents" => content,
        "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
        "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
    });
    doc.objects.insert(
        pages,
        Object::Dictionary(
            dictionary! { "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1 },
        ),
    );
    let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    doc.trailer.set("Root", catalog);
    doc.save(path).unwrap();
}

#[test]
fn born_digital_file_is_left_as_is() {
    if !runtime_present() {
        eprintln!("skipped: runtime files missing");
        return;
    }
    let dir = temp_dir("digital");
    let x = dir.join("D.pdf");
    born_digital(&x);
    let original = fs::read(&x).unwrap();
    let o = okra(&dir, &[x.to_str().unwrap()]);
    assert!(o.status.success(), "{}", stderr(&o));
    assert_eq!(fs::read(&x).unwrap(), original);
    assert!(!dir.join("ORIGINALS").join("D.ORIG.pdf").exists());
    let txt = fs::read_to_string(dir.join("D.txt")).unwrap();
    assert!(
        txt.contains("[0001] The present invention relates to a mobile terminal."),
        "{txt}"
    );
    assert!(temp_files(&dir).is_empty());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn outputs_go_to_their_directories_and_the_original_to_the_originals() {
    if !runtime_present() {
        eprintln!("skipped: runtime files missing (run scripts/fetch-runtime.sh)");
        return;
    }
    let dir = temp_dir("dests");
    let x = dir.join("X.pdf");
    fs::copy("tests/data/sample.pdf", &x).unwrap();
    age(&x);
    let original = fs::read(&x).unwrap();
    let keep = dir.join("keep");
    let o = okra(
        &dir,
        &[
            x.to_str().unwrap(),
            "--pdf-dir",
            "out",
            "--originals-dir",
            keep.to_str().unwrap(),
            "--txt-dir",
            "text",
        ],
    );
    assert!(o.status.success(), "{}", stderr(&o));
    // The input is gone from its folder: OCR'd in out/, the original in keep/.
    assert!(!x.exists());
    let out = dir.join("out").join("X.pdf");
    assert!(has_marker(&out));
    assert_eq!(fs::read(keep.join("X.ORIG.pdf")).unwrap(), original);
    assert!(dir.join("text").join("X.txt").exists());
    assert!(!dir.join("X.txt").exists() && !dir.join("ORIGINALS").exists());
    // The output is okra's: skipped if it turns up again.
    let o = okra(&dir, &[out.to_str().unwrap()]);
    assert!(
        o.status.success() && stderr(&o).contains("already has okra's text layer"),
        "{}",
        stderr(&o)
    );
    let _ = fs::remove_dir_all(&dir);
}
