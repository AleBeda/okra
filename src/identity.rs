//! Recognising a born-digital PDF okra processed before, after someone saved it again with
//! comments or other annotations (owner: Acrobat re-saves sent such files through okra once
//! more). okra leaves born-digital PDFs untouched, so they carry no okra marker and their
//! content hash changes with every save. Three read-only signs, from cheap to thorough:
//! - an incremental save appends to the file: the processed file is byte for byte the
//!   beginning of the new one (`prefix_hash`);
//! - the XMP `xmpMM:DocumentID`, which stays the same across saves of one document (the
//!   instance ID changes; owner), not proof alone (templates can share it), so confirmed by
//! - the page text (`fingerprint`): annotations don't change it; editing the text does.
//!   Nothing is ever written into the PDF.

use std::io::Read;
use std::path::Path;

/// BLAKE3 of the first `n` bytes of `path` (lowercase hex), or `None` if it is shorter.
pub fn prefix_hash(path: &Path, n: u64) -> std::io::Result<Option<String>> {
    let mut file = std::fs::File::open(path)?.take(n);
    let mut hasher = blake3::Hasher::new();
    let read = std::io::copy(&mut file, &mut hasher)?;
    Ok((read == n).then(|| hasher.finalize().to_hex().to_string()))
}

/// The XMP `xmpMM:DocumentID` in the file's bytes (the metadata packet is stored as plain
/// XML), as an element or an attribute; the last one if an incremental save added a packet.
pub fn document_id(bytes: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(bytes);
    let mut found = None;
    for (i, _) in text.match_indices("xmpMM:DocumentID") {
        let rest = &text[i + "xmpMM:DocumentID".len()..];
        let value = if let Some(r) = rest.strip_prefix('>') {
            r.split('<').next()
        } else if let Some(r) = rest.trim_start().strip_prefix('=') {
            let r = r.trim_start();
            let q = r.chars().next()?;
            (q == '"' || q == '\'')
                .then(|| r[1..].split(q).next())
                .flatten()
        } else {
            None
        };
        if let Some(v) = value
            .map(str::trim)
            .filter(|v| !v.is_empty() && v.len() < 200)
        {
            found = Some(v.to_string());
        }
    }
    found
}

/// The page text of a PDF, as a fingerprint: the number of pages and a BLAKE3 of each
/// page's text with spaces normalised, hashed together. Annotations are not page text, so
/// adding comments leaves it unchanged. `None` if the PDF can't be read.
pub fn fingerprint(path: &Path) -> Option<String> {
    let doc = lopdf::Document::load(path).ok()?;
    let pages: Vec<u32> = doc.get_pages().keys().copied().collect();
    let mut all = blake3::Hasher::new();
    all.update(&(pages.len() as u64).to_le_bytes());
    for p in &pages {
        let text = doc.extract_text(&[*p]).unwrap_or_default();
        let norm: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
        all.update(blake3::hash(norm.as_bytes()).as_bytes());
    }
    Some(all.finalize().to_hex().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn document_id_as_element_or_attribute() {
        let el = b"<x:xmpmeta><xmpMM:DocumentID>uuid:1234-abcd</xmpMM:DocumentID></x:xmpmeta>";
        assert_eq!(document_id(el).as_deref(), Some("uuid:1234-abcd"));
        let attr = b"<rdf:Description xmpMM:DocumentID=\"uuid:99\" xmpMM:InstanceID=\"uuid:1\"/>";
        assert_eq!(document_id(attr).as_deref(), Some("uuid:99"));
        assert_eq!(document_id(b"%PDF-1.4 no metadata"), None);
    }

    #[test]
    fn an_appended_file_starts_with_the_old_one() {
        let dir = std::env::temp_dir().join(format!("okra-identity-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (old, new) = (dir.join("old.pdf"), dir.join("new.pdf"));
        std::fs::write(&old, b"%PDF-1.4 the processed file").unwrap();
        std::fs::write(
            &new,
            b"%PDF-1.4 the processed file\n% an incremental update",
        )
        .unwrap();
        let n = std::fs::metadata(&old).unwrap().len();
        let old_hash = crate::state::hash_file(&old).unwrap();
        assert_eq!(prefix_hash(&new, n).unwrap(), Some(old_hash.clone()));
        assert_eq!(prefix_hash(&old, n + 10).unwrap(), None);
        std::fs::write(&new, b"%PDF-1.4 a different file entirely").unwrap();
        assert_ne!(prefix_hash(&new, n).unwrap(), Some(old_hash));
        let _ = std::fs::remove_file(&old);
        let _ = std::fs::remove_file(&new);
        let _ = std::fs::remove_dir(&dir);
    }
}
