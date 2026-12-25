//! The first line of the text files: what the file is and how to read its markers.

use super::{MARK, Marker, Paragraph};
use crate::version::VERSION;

/// The first line of the `.txt` and Markdown files: what the file is and how to read the
/// markers it uses, and only those (a paper gets no claim notes, a patent no reference
/// notes), as an HTML comment (hidden when Markdown is rendered). `source` is the PDF's
/// file name.
pub fn declaration(source: &str, paragraphs: &[Paragraph], markdown: bool) -> String {
    let used = |f: fn(&Marker) -> bool| paragraphs.iter().any(|p| p.markers.iter().any(f));
    let mut out = format!(
        "<!-- {} as text, by okra {VERSION}.",
        source.replace("-->", "->")
    );
    let mut say = |s: &str| {
        out.push(' ');
        out.push_str(s);
    };
    if used(|m| matches!(m, Marker::Page(_))) {
        say("[[page N]] marks where printed page N begins");
    }
    if used(|m| matches!(m, Marker::Page(p) if p.starts_with("cover"))) {
        say(
            "([[cover page N]]: unnumbered front pages; the PDF page number where none is printed)",
        );
    }
    if used(|m| matches!(m, Marker::Column(_))) {
        say("and [[col. N]] where printed column N begins");
    }
    if used(|m| matches!(m, Marker::Page(_))) {
        say("; paragraphs and hyphenated words run on across them.");
    }
    if used(|m| matches!(m, Marker::Page(p) if p.starts_with("drawing"))) {
        say(
            "[[drawing sheet N/M]] is a drawing sheet: its figures ([[FIG. N]]), its reference \
             signs with the terms the description gives them, and its other words.",
        );
    }
    if used(|m| matches!(m, Marker::Claim(_))) {
        say("[[claim N]] marks where claim N begins.");
    }
    if used(|m| matches!(m, Marker::Inid(_))) {
        say(
            "[[INID NN]] marks a bibliographic field of the front page by its INID code (WIPO \
             ST.9: 21 application number, 22 filing date, 72 inventor …), restored from the \
             field's label where OCR garbled the printed code.",
        );
    }
    if used(|m| matches!(m, Marker::Embodiment(_))) {
        say("[[embodiment N]] marks where the description explains embodiment N in detail.");
    }
    if used(|m| matches!(m, Marker::ClaimTree)) {
        say(
            "[[claim tree]] before a claim set gives its dependencies (`1 ← 2, 3` means \
             claims 2 and 3 refer back to claim 1; a claim never right of an arrow is \
             independent; `1 ⇠ 8`: claim 8, an independent claim of another category, is \
             defined by reference to claim 1).",
        );
    }
    if used(|m| matches!(m, Marker::Section(_))) {
        say("[[section N]] marks the heading of section N, as numbered in the document.");
    }
    if used(|m| matches!(m, Marker::Abstract | Marker::Keywords)) {
        say("[[abstract]] and [[keywords]] mark the abstract and the keywords.");
    }
    if used(|m| matches!(m, Marker::Stamp)) {
        say(
            "[[epo stamp]] marks the stamp the EPO added to the document (its XP number, the download date): not part of the document.",
        );
    }
    if used(|m| matches!(m, Marker::Contents)) {
        say(
            "[[contents]] marks a table of contents: a list of headings and page numbers, not text.",
        );
    }
    if used(|m| matches!(m, Marker::References)) {
        say(
            "[[references]] marks the start of the bibliography: what follows are cited \
             works, whose words are not this document's own content.",
        );
    }
    if used(|m| matches!(m, Marker::Table)) {
        say(
            "[[table]] … [[end table]] enclose a table, as a pipe table, or as an HTML table \
             where a cell spans columns (first row: the header; a cell spanning rows appears \
             in one of them).",
        );
    }
    if used(|m| matches!(m, Marker::Code)) {
        say(
            "[[code]] … [[end code]] enclose program code (set in a monospace font), with its \
             line breaks and indentation as printed.",
        );
    }
    if used(|m| matches!(m, Marker::Sequences)) {
        say(
            "[[sequence listing]] … [[end sequence listing]] enclose a page of a sequence \
             listing (WIPO ST.25), a row a line as printed: its nucleotides read again in \
             their alphabet and its amino-acid codes set right where OCR misread a letter.",
        );
    }
    if used(|m| matches!(m, Marker::Footnote)) {
        say(
            "[[footnote]] marks a footnote, moved out of the text it interrupted to after \
             that paragraph.",
        );
    }
    if used(|m| matches!(m, Marker::Formula(..))) {
        say(
            "[[formula (N)]] marks a display formula (numbered N if printed): its line(s) are \
             as read, so symbols, sub- and superscripts, fractions and roots may be missing or \
             wrong; check the PDF.",
        );
    }
    if used(|m| matches!(m, Marker::Formula(_, Some(_)))) {
        say(
            "[[formula (N)]] followed by LaTeX on its line: a formula set apart on a scanned \
             page or drawn as a picture, read by the formula model in place of its OCR'd \
             lines; check it against the PDF.",
        );
    }
    // A formula picture that wasn't read (PLAN 53): its marker alone.
    let unread = |p: &Paragraph| {
        matches!(p.markers.last(), Some(Marker::Formula(_, None)))
            && p.text.chars().all(|c| c == MARK || c == ' ')
    };
    if paragraphs.iter().any(unread) {
        say(
            "[[formula (N)]] with nothing after it: the formula is a picture in the PDF, not \
             read; see the PDF.",
        );
    }
    if used(|m| matches!(m, Marker::Structure(..))) {
        say(
            "[[chemical structure (I)]] marks a chemical structure drawn on the page, with its \
             label if printed beside it or named by the sentence before it, in place of the \
             letters OCR makes of its atoms and bonds; see the PDF.",
        );
    }
    if used(|m| matches!(m, Marker::Structure(_, Some(_)))) {
        say(
            "A SMILES after the marker is the structure as a model (MolScribe) read the \
             drawing, stereocentres and double bonds as it read them, a variable group (R, X, \
             Ar) as *, named after \
             the SMILES as CXSMILES atom labels (`|$;_R1;;X$|`: _R1 the R group R1); check it \
             against the PDF.",
        );
    }
    if markdown {
        say("The markers are in backticks.");
    }
    out.replace(" ;", ";") + " -->"
}
