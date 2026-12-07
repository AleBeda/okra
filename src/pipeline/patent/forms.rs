//! Form numbers printed on office pages (owner, 2026-12-06): the EPO prints its form number on
//! each page of its communications, opinions, search reports and forms (`EPO Form 2906`,
//! `EPA/EPO/OEB Form 1001`, `Formblatt 1038`), the PCT on its forms (`Form PCT/ISA/237`),
//! the USPTO on its own (`PTO/SB/08`, `PTO-1449`) — small, at the foot or sideways, and on
//! every page, also within a bundle of several forms. Patent text (claims, description,
//! drawings, publications) carries none, so a page with one is an office or party page,
//! where the patent rules don't apply. Pure functions.

/// Office names before `Form` (and their combination `EPA/EPO/OEB`).
const OFFICES: &[&str] = &["EPO", "EPA", "OEB"];

/// The form number in a page's words, normalised (`EPO Form 2906`, `PCT/ISA/237`,
/// `PTO/SB/08`), if any.
pub fn form_number<'a>(words: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let words: Vec<&str> = words.into_iter().collect();
    for (i, w) in words.iter().enumerate() {
        let next = |k: usize| words.get(i + k).copied().unwrap_or("");
        let bare = w.trim_matches(|c: char| !c.is_alphanumeric() && c != '/');
        // `EPO Form 2906`, `EPA/EPO/OEB Form 1001`, `EPO Form 2906 01.91`.
        let office = bare
            .split('/')
            .all(|o| OFFICES.contains(&o.to_ascii_uppercase().as_str()))
            && !bare.is_empty();
        if office
            && next(1).eq_ignore_ascii_case("form")
            && let Some(n) = number(next(2))
        {
            return Some(format!("EPO Form {n}"));
        }
        // `Formblatt 1038`, `Formulaire 1038`.
        if (bare.eq_ignore_ascii_case("formblatt") || bare.eq_ignore_ascii_case("formulaire"))
            && let Some(n) = number(next(1))
        {
            return Some(format!("EPO Form {n}"));
        }
        // `Form PCT/ISA/237`, `PCT/ISA/220`, `Formblatt PCT/ISA/ 237` (a space before the
        // number: a German written opinion's foot).
        let named = ["form", "formblatt", "formulaire"]
            .iter()
            .any(|f| bare.eq_ignore_ascii_case(f));
        let (pct, k) = if named { (next(1), 1) } else { (*w, 0) };
        let joined = if pct.ends_with('/') {
            format!("{pct}{}", next(k + 1))
        } else {
            pct.to_string()
        };
        if let Some(f) = pct_form(&joined).or_else(|| named.then(|| pct_misread(&joined)).flatten())
        {
            return Some(f);
        }
        // USPTO: `PTO/SB/08`, `PTO/AIA/14`, `PTO-1449`.
        if let Some(f) = uspto_form(w) {
            return Some(f);
        }
    }
    None
}

/// An EPO form number: four digits and an optional suffix (`2906`, `2006A`, `1703.1`), or
/// `P` and four or five letters and digits (`P0459`, the search report's annex, printed
/// sideways; `P04C01`).
fn number(token: &str) -> Option<String> {
    let t = token.trim_end_matches(|c: char| !c.is_alphanumeric());
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    if digits == 4
        && t[digits..]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.')
    {
        return Some(t.to_string());
    }
    let rest = t.strip_prefix(['P', 'p'])?;
    ((4..=5).contains(&rest.len())
        && rest.starts_with(|c: char| c.is_ascii_digit())
        && rest
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()))
    .then(|| format!("P{rest}"))
}

/// `PCT/ISA/237` and the like: `PCT/` + office letters + `/` + three digits.
fn pct_form(token: &str) -> Option<String> {
    let t = token.trim_matches(|c: char| !c.is_alphanumeric() && c != '/');
    let mut parts = t.split('/');
    let (p, office, n) = (parts.next()?, parts.next()?, parts.next()?);
    (p.eq_ignore_ascii_case("PCT")
        && (2..=5).contains(&office.len())
        && office.chars().all(|c| c.is_ascii_uppercase())
        && n.len() == 3
        && n.chars().all(|c| c.is_ascii_digit())
        && parts.next().is_none())
    .then(|| format!("PCT/{office}/{n}"))
}

/// A PCT form number OCR misread at its small size, after `Form`/`Formblatt`/`Formulaire`
/// only: the slashes lost or merged into the letters (`PCTASA/237` for `PCT/ISA/237`: a
/// German written opinion's foot, owner).
fn pct_misread(token: &str) -> Option<String> {
    let t: String = token
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    let rest = t.strip_prefix("PCT")?;
    let digits = rest.chars().rev().take_while(char::is_ascii_digit).count();
    if digits != 3 {
        return None;
    }
    let (office, n) = rest.split_at(rest.len() - 3);
    // The slash before the office is often read as `I`, `1`, `L` or `A`, or lost.
    let office = match office {
        o if o.len() <= 4 && o.ends_with("SA") => "ISA",
        o if o.len() <= 5 && o.ends_with("PEA") => "IPEA",
        o if o.len() <= 3 && o.ends_with('B') => "IB",
        o if o.len() <= 3 && o.ends_with("RO") => "RO",
        _ => return None,
    };
    Some(format!("PCT/{office}/{n}"))
}

/// `PTO/SB/08`, `PTO/AIA/14`, `PTO-1449`.
fn uspto_form(token: &str) -> Option<String> {
    let t = token.trim_matches(|c: char| !c.is_alphanumeric() && c != '/' && c != '-');
    if let Some(rest) = t.strip_prefix("PTO/") {
        let mut parts = rest.split('/');
        let (series, n) = (parts.next()?, parts.next()?);
        return (series.chars().all(|c| c.is_ascii_uppercase())
            && (2..=3).contains(&series.len())
            && n.chars().all(|c| c.is_ascii_digit())
            && !n.is_empty())
        .then(|| format!("PTO/{series}/{n}"));
    }
    let n = t.strip_prefix("PTO-")?;
    (n.len() == 4 && n.chars().all(|c| c.is_ascii_digit())).then(|| format!("PTO-{n}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find(text: &str) -> Option<String> {
        form_number(text.split_whitespace())
    }

    #[test]
    fn form_numbers_are_found() {
        assert_eq!(
            find("EPO Form 2906 01.91TRI").as_deref(),
            Some("EPO Form 2906")
        );
        assert_eq!(
            find("EPA/EPO/OEB Form 1001 11.20").as_deref(),
            Some("EPO Form 1001")
        );
        assert_eq!(
            find("Formblatt 1038 02.07").as_deref(),
            Some("EPO Form 1038")
        );
        assert_eq!(find("EPO Form 2006A").as_deref(), Some("EPO Form 2006A"));
        assert_eq!(
            find("Form PCT/ISA/237 (Box No. V)").as_deref(),
            Some("PCT/ISA/237")
        );
        assert_eq!(find("PTO/SB/08 (03-24)").as_deref(), Some("PTO/SB/08"));
        assert_eq!(find("FORM PTO-1449").as_deref(), Some("PTO-1449"));
        assert_eq!(find("EPO FORM P0459").as_deref(), Some("EPO Form P0459"));
        assert_eq!(
            find("Formblatt PCT/ISA/ 237 (April 2007)").as_deref(),
            Some("PCT/ISA/237")
        );
        assert_eq!(
            find("Formblatt PCTASA/237 (April 2007)").as_deref(),
            Some("PCT/ISA/237")
        );
        // Form 237 in the three languages of a written opinion, clean and misread.
        for foot in [
            "Form PCT/ISA/237 (Box No. I) (April 2007)",
            "Form PCTASA/237 (cover sheet) (January 2004)",
            "Form PCT1ISA/237",
            "Formblatt PCT/ISA/237 (Feld Nr. V) (April 2005)",
            "Formblatt PCT/1SA/237",
            "Formulaire PCT/ISA/237 (feuille de couverture) (avril 2007)",
            "Formulaire PCTIISA/237 (Cadre No. V)",
            "Formulaire PCT/ISA/ 237",
        ] {
            assert_eq!(find(foot).as_deref(), Some("PCT/ISA/237"), "{foot}");
        }
    }

    #[test]
    fn patent_text_has_none() {
        for t in [
            "The form of claim 1, wherein the EPO",
            "a form 2906 of the device",
            "[0012] PCT/EP2014/050597 discloses",
            "WO 2016/001908 PCT/IL2014/050597",
            "PCTASA/237 without the word",
            "1. A method according to claim 2906",
        ] {
            assert_eq!(find(t), None, "{t}");
        }
    }
}
