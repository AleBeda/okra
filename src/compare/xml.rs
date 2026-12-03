//! Patent office XML as a side of a comparison: the EPO's (`ep-patent-document`), the USPTO's
//! (`us-patent-grant`, `us-patent-application`), WIPO's (`wo-patent-document`) and the
//! EPO's Open Patent Services full text (`ftxt:fulltext-documents`) share the element names
//! that matter: `abstract`, `description` with `heading` and `p num="0012"`, `claims` with
//! `claim num="1"` and `claim-text`. They become plain text: paragraphs led by their number
//! (`[0012]`), the claims under a "Claims" heading as `1. …` lines, so the same structure
//! checks apply as to any text. Bibliographic data is left out (it is not prose); of several
//! `claims` blocks (an EP B1 has them in three languages) the one in the description's
//! language is taken, else the first.

use anyhow::{Context, Result};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

#[derive(Clone, Copy, PartialEq)]
enum Section {
    None,
    Abstract,
    Description,
    Claims,
}

/// The document's text: abstract, description and one set of claims.
pub fn text(xml: &str) -> Result<String> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);
    let (mut abstract_, mut description, mut claims) = (Vec::new(), Vec::new(), Vec::new());
    let mut section = Section::None;
    let mut depth_skip = 0usize; // inside a claims block in another language, or bibliography
    let mut description_lang: Option<String> = None;
    let mut have_claims = false;
    let mut current = String::new();
    let mut in_par = false;
    loop {
        let ev = reader.read_event().context("malformed XML")?;
        match ev {
            Event::Start(e) => {
                let name = local(&e);
                if depth_skip > 0 {
                    depth_skip += 1;
                    continue;
                }
                match name.as_str() {
                    "bibliographic-data"
                    | "us-bibliographic-data-grant"
                    | "us-bibliographic-data-application"
                    | "search-report-data" => {
                        depth_skip = 1;
                    }
                    "abstract" => section = Section::Abstract,
                    "description" => {
                        section = Section::Description;
                        if description_lang.is_none() {
                            description_lang = attr(&e, "lang");
                        }
                    }
                    "claims" => {
                        let lang = attr(&e, "lang");
                        let other_lang =
                            matches!((&lang, &description_lang), (Some(l), Some(d)) if l != d);
                        if have_claims || other_lang {
                            depth_skip = 1;
                        } else {
                            section = Section::Claims;
                            have_claims = true;
                        }
                    }
                    "p" | "heading"
                        if matches!(section, Section::Abstract | Section::Description) =>
                    {
                        flush(
                            &mut current,
                            &mut in_par,
                            section,
                            &mut abstract_,
                            &mut description,
                            &mut claims,
                        );
                        in_par = true;
                        if name == "p"
                            && section == Section::Description
                            && let Some(n) =
                                attr(&e, "num").and_then(|n| n.trim().parse::<u32>().ok())
                        {
                            current.push_str(&format!("[{n:04}] "));
                        }
                    }
                    "claim" if section == Section::Claims => {
                        flush(
                            &mut current,
                            &mut in_par,
                            section,
                            &mut abstract_,
                            &mut description,
                            &mut claims,
                        );
                        in_par = true;
                        if let Some(n) = attr(&e, "num").and_then(|n| n.trim().parse::<u32>().ok())
                        {
                            current.push_str(&format!("{n}. "));
                        }
                    }
                    "br" | "claim-text" => current.push(' '),
                    _ => {}
                }
            }
            Event::End(e) => {
                if depth_skip > 0 {
                    depth_skip -= 1;
                    continue;
                }
                let name = e.local_name().as_ref().to_string();
                match name.as_str() {
                    "p" | "heading" if section != Section::Claims => flush(
                        &mut current,
                        &mut in_par,
                        section,
                        &mut abstract_,
                        &mut description,
                        &mut claims,
                    ),
                    "claim" => flush(
                        &mut current,
                        &mut in_par,
                        section,
                        &mut abstract_,
                        &mut description,
                        &mut claims,
                    ),
                    "abstract" | "description" | "claims" => {
                        flush(
                            &mut current,
                            &mut in_par,
                            section,
                            &mut abstract_,
                            &mut description,
                            &mut claims,
                        );
                        section = Section::None;
                    }
                    _ => {}
                }
            }
            Event::Empty(e) => {
                if depth_skip == 0 && local(&e) == "br" {
                    current.push(' ');
                }
            }
            Event::Text(t) => {
                if depth_skip == 0 && section != Section::None {
                    let s = t.xml10_content().into_owned();
                    if !in_par {
                        in_par = true;
                    }
                    current.push_str(&s);
                }
            }
            Event::CData(t) => {
                if depth_skip == 0 && section != Section::None {
                    current.push_str(&t.into_inner());
                }
            }
            Event::GeneralRef(r) => {
                if depth_skip == 0 && section != Section::None {
                    current.push_str(&entity(&r.into_inner()));
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let mut out = String::new();
    for p in abstract_.iter().chain(&description) {
        out.push_str(p);
        out.push_str("\n\n");
    }
    if !claims.is_empty() {
        out.push_str("Claims\n");
        for c in &claims {
            out.push_str(c);
            out.push('\n');
        }
    }
    Ok(out)
}

/// The paragraph being read, into its section, whitespace collapsed.
fn flush(
    current: &mut String,
    in_par: &mut bool,
    section: Section,
    abstract_: &mut Vec<String>,
    description: &mut Vec<String>,
    claims: &mut Vec<String>,
) {
    let t = current.split_whitespace().collect::<Vec<_>>().join(" ");
    current.clear();
    *in_par = false;
    if t.is_empty() {
        return;
    }
    match section {
        Section::Abstract => abstract_.push(t),
        Section::Description => description.push(t),
        Section::Claims => claims.push(t),
        Section::None => {}
    }
}

fn local(e: &BytesStart) -> String {
    e.local_name().as_ref().to_string()
}

fn attr(e: &BytesStart, name: &str) -> Option<String> {
    e.attributes()
        .flatten()
        .find_map(|a| (a.key.local_name().as_ref() == name).then(|| a.value.to_string()))
}

/// A character or entity reference: `#x2014`, `#8212`, `amp`, `lt` …
fn entity(r: &str) -> String {
    if let Some(hex) = r.strip_prefix("#x").or_else(|| r.strip_prefix("#X")) {
        return u32::from_str_radix(hex, 16)
            .ok()
            .and_then(char::from_u32)
            .map(String::from)
            .unwrap_or_default();
    }
    if let Some(dec) = r.strip_prefix('#') {
        return dec
            .parse()
            .ok()
            .and_then(char::from_u32)
            .map(String::from)
            .unwrap_or_default();
    }
    match r {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => " ",
        _ => " ",
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ep_document_becomes_text() {
        let x = r#"<?xml version="1.0"?><ep-patent-document lang="en">
<SDOBI><B100>x</B100></SDOBI>
<bibliographic-data><title>Not prose</title></bibliographic-data>
<abstract><p>An abstract &amp; more.</p></abstract>
<description lang="en"><heading>FIELD</heading>
<p num="0001">The <i>device</i> comprises<br/>a unit.</p>
<p num="0002">Second &#x2014; paragraph.</p></description>
<claims lang="en"><claim num="0001"><claim-text>A device.</claim-text></claim>
<claim num="0002"><claim-text>The device of claim 1, wherein:<claim-text>a unit.</claim-text></claim-text></claim></claims>
<claims lang="de"><claim num="0001"><claim-text>Eine Vorrichtung.</claim-text></claim></claims>
</ep-patent-document>"#;
        let t = text(x).unwrap();
        assert!(!t.contains("Not prose"));
        assert!(t.contains("An abstract & more."));
        assert!(t.contains("[0001] The device comprises a unit."));
        assert!(t.contains("[0002] Second — paragraph."));
        assert!(t.contains("Claims\n1. A device.\n2. The device of claim 1, wherein: a unit.\n"));
        assert!(!t.contains("Vorrichtung"));
    }

    #[test]
    fn ops_full_text_with_namespaces() {
        let x = r#"<ops:world-patent-data xmlns:ops="http://ops.epo.org" xmlns:ftxt="http://www.epo.org/fulltext">
<ftxt:fulltext-documents><ftxt:fulltext-document>
<ftxt:description lang="EN"><ftxt:p num="0001">Text one.</ftxt:p></ftxt:description>
<ftxt:claims lang="EN"><ftxt:claim><ftxt:claim-text>1. A method.</ftxt:claim-text></ftxt:claim></ftxt:claims>
</ftxt:fulltext-document></ftxt:fulltext-documents></ops:world-patent-data>"#;
        let t = text(x).unwrap();
        assert!(t.contains("[0001] Text one."));
        assert!(t.contains("Claims\n1. A method.\n"));
    }
}
