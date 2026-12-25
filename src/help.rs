//! The user guide, shared by the terminal UI's help overlay (`?`) and `okra --help`
//! (ADR-0036). Text only; each front end formats it.

/// What okra does, its outputs and how files are handled. A macro so that `concat!` can
/// build the `--help` text at compile time.
#[macro_export]
macro_rules! help_overview {
    () => {
        "okra OCRs PDF files (mainly patent publications) in place and writes their text.

For each X.pdf:
  X.pdf       gets an invisible, searchable text layer; pages look unchanged
  X.ORIG.pdf  the original, an exact copy (times, permissions, attributes),
              kept in the ORIGINALS folder next to X.pdf
  X.txt       the text in reading order: paragraphs joined, line numbers, running
              headers and footers removed, [[page N]] / [[col. N]] where printed
              pages and columns begin, claims, drawing sheets, tables tagged
  X.md        the same as Markdown: headings, tables and code formatted, the
              [[markers]] in backticks; easier to read and to give to an LLM
              (X.txt and X.md are settings: either, both or none)
A Word file X.docx (amended claims with tracked changes, say) gets X.txt and
X.md only, read directly: no OCR, the file stays as it is.

Languages: English, German, French (Tesseract); Chinese, Japanese, Korean
(PaddleOCR). The language is detected per document from the file name, the
script and the text, and checked per page; or set one language for all files.

The terminal UI (okra without a command) watches folders: new PDFs are
processed once they stop changing; the first folder has priority. Pages of a
file are OCR'd in parallel on the cores allowed."
    };
}

/// The parts of the notes that differ by platform (owner: Windows help without macOS
/// details and the reverse).
#[cfg(windows)]
#[macro_export]
macro_rules! help_os_open {
    () => {
        "- X.pdf open in another program when okra saves: it stays unchanged and the
  result is saved as X.OKRA.pdf, which replaces X.pdf once it is closed (watched
  folders: by themselves; okra process: run it again). A file open in a viewer
  is first retried for 30 seconds.
"
    };
}
#[cfg(not(windows))]
#[macro_export]
macro_rules! help_os_open {
    () => {
        ""
    };
}
#[cfg(windows)]
#[macro_export]
macro_rules! help_os_window {
    () => {
        "- The terminal UI asks for a readable window (110×34) and remembers the size it
  had at quit. Windows Terminal ignores such requests: set 'Launch size' in its
  profile settings instead.
"
    };
}
#[cfg(not(windows))]
#[macro_export]
macro_rules! help_os_window {
    () => {
        "- The terminal UI asks for a readable window (110×34) and remembers the size it
  had at quit.
"
    };
}
#[cfg(windows)]
#[macro_export]
macro_rules! help_os_select {
    () => {
        "- The mouse wheel scrolls the pane with the focus, Shift+wheel pans it. To select
  text with the mouse, hold Shift while dragging.
"
    };
}
#[cfg(target_os = "linux")]
#[macro_export]
macro_rules! help_os_select {
    () => {
        "- The mouse wheel scrolls the pane with the focus, ⇧+wheel pans it. To select
  text with the mouse, hold ⇧ (Shift) while dragging.
"
    };
}
#[cfg(not(any(windows, target_os = "linux")))]
#[macro_export]
macro_rules! help_os_select {
    () => {
        "- The mouse wheel scrolls the pane with the focus, ⇧+wheel pans it. To select
  text with the mouse, hold ⌥ (Option) while dragging.
"
    };
}
#[cfg(windows)]
#[macro_export]
macro_rules! help_os_patterns {
    () => {
        "- Monitored directories can be patterns: ~ for your user folder, / or \\ as
  separators, foo* (names beginning with foo), foo/* (one level under foo),
  foo/*/* (two levels), foo/** (every folder inside foo, at any depth, but not
  foo itself), foo/**/ (the same, and foo itself). A trailing / or \\ matters
  only after **: for a plain folder, foo and foo\\ are the same. New folders
  that match are picked up within 30 seconds.
- A relative folder (., foo, ..\\foo) is made absolute from the folder okra
  was started in.
- Settings: okra\\settings.toml in %APPDATA%. State: okra\\state.sqlite in
  %LOCALAPPDATA%, with okra.log next to it: per file the folder, when it was
  detected, started and finished, pages OCR'd or born-digital, dithering,
  language and the files written.
"
    };
}
#[cfg(target_os = "linux")]
#[macro_export]
macro_rules! help_os_patterns {
    () => {
        "- Monitored directories can be patterns: ~ for the home folder, foo* (names
  beginning with foo), foo/* (one level under foo), foo/*/* (two levels),
  foo/** (every folder inside foo, at any depth, but not foo itself), foo/**/
  (the same, and foo itself). A trailing / matters only after **: for a plain
  folder, foo and foo/ are the same. New folders that match are picked up
  within 30 seconds.
- A relative folder (., foo, ../foo) is made absolute from the folder okra
  was started in.
- Settings: okra/settings.toml in ~/.config ($XDG_CONFIG_HOME). State:
  okra/state.sqlite in ~/.local/share ($XDG_DATA_HOME), with okra.log next to
  it: per file the folder, when it was detected, started and finished, pages
  OCR'd or born-digital, dithering, language and the files written.
- The folder chooser (Ctrl+O) needs zenity; without it, type the folder.
"
    };
}
#[cfg(not(any(windows, target_os = "linux")))]
#[macro_export]
macro_rules! help_os_patterns {
    () => {
        "- Monitored directories can be patterns: ~ for the home folder, foo* (names
  beginning with foo), foo/* (one level under foo), foo/*/* (two levels),
  foo/** (every folder inside foo, at any depth, but not foo itself), foo/**/
  (the same, and foo itself). A trailing / matters only after **: for a plain
  folder, foo and foo/ are the same. New folders that match are picked up
  within 30 seconds.
- A relative folder (., foo, ../foo) is made absolute from the folder okra
  was started in.
- Settings: okra/settings.toml in ~/Library/Application Support. State:
  okra/state.sqlite there too, with okra.log next to it: per file the folder,
  when it was detected, started and finished, pages OCR'd or born-digital,
  dithering, language and the files written.
"
    };
}

/// Behaviour worth knowing.
#[macro_export]
macro_rules! help_notes {
    () => {
        concat!(
            "Good to know:
- Files okra converted carry a marker and are never OCR'd again, even after a
  rename or 'forget'. To OCR one again, copy its X.ORIG.pdf to a new name.
- Processed files are remembered by content in a state database. A file that
  fails twice is left alone until it changes; 'forget' (F in the UI) retries
  failed and dismissed files.
- Backups are never overwritten: a second backup is X.ORIG.2.pdf, and so on.
- Where things go (keys P, O, T, M; --pdf-dir, --originals-dir, --txt-dir,
  --md-dir): the OCR'd PDF and the text files next to X.pdf, the original in
  ORIGINALS, unless set otherwise. A relative directory is relative to each
  file's folder; an absolute one collects the files of all folders. With the
  PDF elsewhere, X.pdf leaves its folder: OCR'd to the PDF directory, the
  original to the originals directory.
",
            $crate::help_os_open!(),
            "- Scanned pages are straightened, their dark borders cropped, and laid out on US
  Letter (US documents) or A4 (deskew: s then d, --no-deskew); OCR uses that page.
- PDFs that already have visible text (born-digital) are not modified; only
  their text files are written. With turn sheets (s then u, --turn-sheets),
  their landscape drawing sheets are turned upright (the original kept).
- After three minutes with nothing to do okra is in standby (header, in
  orange like paused): it looks at the folders less often; a key, the window
  or a new file wakes it.
- An old invisible OCR layer is replaced by okra's.
",
            $crate::help_os_window!(),
            "- Q (clear the queue), L (clear the log), D (clear the directories) and F
  (forget) ask first: only an upper-case Y confirms, any other key cancels.
",
            $crate::help_os_select!(),
            $crate::help_os_patterns!(),
            "- Feedback, bug reports, ideas: https://github.com/AleBeda/okra/issues
  Sample PDFs only if they are not confidential, as a temporary link (Dropbox,
  WeTransfer, Storage.to), not attached to the issue (attachments are public)."
        )
    };
}

/// The commands, for the help overlay (`okra --help` lists them itself).
/// The commands with their exact syntax (`okra --help`, the help overlay).
#[macro_export]
macro_rules! help_commands {
    () => {
        "Commands (okra COMMAND --help for all options):
  okra [OPTIONS]                       terminal UI; its options (--dir, --cores,
                                       --lang, --text, --md-name …) apply to this
                                       session only, the settings file keeps the rest
  okra process FILE... [OPTIONS]       OCR the files in place
  okra process FILE -o OUT [OPTIONS]   one file, written to OUT instead (no backup,
                                       no state database)
  okra watch DIR... [OPTIONS]          watch folders without the UI (patterns: quote)
  okra stitch FILE... [-o OUT]         several text files in one collection, for
                                       upload limits (.md or .md.txt; --max-size)
  okra stitch --recipes FOLDER...      a case's collections by recipes (stitch.toml,
                                       okra-stitch.toml); --explain shows the plan
  okra demo [DIR]                      try okra on two sample patents
  okra crash-report                    the newest crash report, and how to send it
  okra forget FILE...                  forget these files: checked again when seen
  okra forget --all                    forget every processed, failed and dismissed
                                       file (files okra converted stay skipped: to
                                       OCR one again, copy its X.ORIG.pdf to a new name)
  okra --version

Options can come before or after the command (okra --text md process X.pdf)."
    };
}

pub const COMMANDS: &str = help_commands!();

pub const OVERVIEW: &str = help_overview!();
pub const NOTES: &str = help_notes!();

/// Terminal UI keys: (key, what it does), in help-overlay order; `None` key = heading.
pub const KEYS: &[(Option<&str>, &str)] = &[
    (None, "Everywhere"),
    (Some("?"), "this help (↑↓ PgUp/PgDn scroll, Esc close)"),
    (Some("Tab"), "next pane: Directories, Queue, Log"),
    (
        Some("↑↓ PgUp PgDn Home End"),
        "scroll the pane (Directories, Queue: select); the mouse wheel too",
    ),
    (
        Some(if cfg!(windows) {
            "← → Shift+wheel"
        } else {
            "← → ⇧+wheel"
        }),
        "pan the pane sideways for long lines (Tab: back to the left edge)",
    ),
    (Some("Space"), "pause / resume"),
    (
        Some("s"),
        "settings: the overlay below (Esc closes); the line above the keys shows the active ones",
    ),
    (
        Some("a"),
        "add a directory or pattern (Tab completes; ~ = home, foo* · foo/* · foo/** inside foo · foo/**/ foo too)",
    ),
    (
        Some("^O"),
        "add directories chosen in the system's folder browser (one or several)",
    ),
    (
        Some("Q"),
        "clear the queue (queued files are dismissed; Y confirms)",
    ),
    (Some("L"), "clear the log"),
    (Some("F"), "forget processed, failed and dismissed files"),
    (Some("R"), "resize mode: arrows move the dividers, Esc done"),
    (
        Some("q"),
        "quit at once, Ctrl+C too (files being written finish; files in work go on from their last page next time)",
    ),
    (None, "Directories pane (▶: its files are in work)"),
    (Some("e"), "edit the selected directory"),
    (Some("x"), "remove the selected directory"),
    (Some("K J"), "move it up / down (priority)"),
    (Some("D"), "clear all directories"),
    (
        Some("T"),
        "with no directory yet: try okra on two sample patents (okra-demo in your home folder)",
    ),
    (None, "Queue pane"),
    (
        Some("h"),
        "hold the selected file (it waits, also after a restart); h again releases it",
    ),
    (
        Some("l"),
        "later: move it behind the other files of its directory",
    ),
    (
        Some("x"),
        "remove it from the queue (dismissed: taken again only if it changes, or after F)",
    ),
    (
        None,
        "Settings (s): ↑↓ select, Space/Enter/→ change, ← back, Esc close; or a key:",
    ),
    (Some("+ -"), "more / fewer cores"),
    (
        Some("p"),
        "preset fast / accurate: accurate re-reads damaged scans and adds costlier passes (slower)",
    ),
    (
        Some("d"),
        "deskew scanned pages on / off: straightened, borders cropped, laid out on Letter (US) or A4",
    ),
    (
        Some("r"),
        "reorder PDF on / off: line numbers no longer text in the PDF, so passages copy without them (born-digital PDFs rewritten too)",
    ),
    (
        Some("u"),
        "turn sheets on / off: landscape drawing sheets of born-digital PDFs turned upright too (scans always are)",
    ),
    (Some("l"), "language: auto, or one for all files"),
    (Some("t"), "write X.txt on / off"),
    (Some("m"), "write the Markdown file on / off"),
    (Some("n"), "Markdown file name: X.md, X.md.txt, X_md.txt"),
    (
        Some("c"),
        "mermaid charts on / off: claim trees, and flowcharts and block diagrams on drawing sheets",
    ),
    (
        Some("g"),
        "per-file log off / summary / detail: X.okra.log and X.okra.json with counts, checks and (detail) each page",
    ),
    (
        Some("P O T M G"),
        "where the OCR'd PDF, the originals, X.txt, the Markdown file and the logs go (empty: next to X.pdf)",
    ),
    (
        Some("S"),
        "advanced: chemical structures also as SMILES on / off (needs the chemistry model add-on)",
    ),
    (
        Some("X"),
        "advanced: lone formulas (scanned, or pictures in a PDF) also as LaTeX on / off (needs the formula model add-on)",
    ),
    (
        Some("f"),
        "advanced: with charts, literature figures that are pictures read by OCR for charts on / off (slow)",
    ),
    (
        Some("K"),
        "advanced: struck and inserted text as CriticMarkup ({--…--}, {++…++}) on / off",
    ),
    (
        Some("L"),
        "advanced: folders that aliases, shortcuts and links in a watched directory lead to also watched on / off",
    ),
    (
        Some("A"),
        "advanced: a folder's collections stitched by its recipes once its documents are converted on / off",
    ),
    (
        Some("E"),
        "advanced: with A, the texts stitched moved to the folder's STITCHED on / off",
    ),
    (
        Some("U"),
        "advanced: once a day, ask GitHub whether a newer okra is out (shown at the top) on / off",
    ),
    (None, "Directory field (a, ^O, e)"),
    (
        Some("← → Home End"),
        if cfg!(windows) {
            "move (with Ctrl: by word; with Shift: select)"
        } else {
            "move (with ⌥ or Ctrl: by word; with ⇧: select)"
        },
    ),
    (
        Some("^A ^C ^X ^V"),
        "select all, copy, cut, paste (copy/cut: selection or all)",
    ),
    (
        Some("^O"),
        "browse folders; Tab completes; pasted paths are unescaped",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guide_mentions_every_key_and_command() {
        for k in [
            "?",
            "Tab",
            "Space",
            "s",
            "l",
            "t",
            "m",
            "n",
            "c",
            "d",
            "p",
            "r",
            "g",
            "a",
            "Q",
            "L",
            "F",
            "R",
            "q",
            "x",
            "D",
            "h",
            "P O T M G",
        ] {
            assert!(KEYS.iter().any(|(key, _)| *key == Some(k)), "{k}");
        }
        for c in ["process", "watch", "forget"] {
            assert!(COMMANDS.contains(c), "{c}");
        }
        assert!(OVERVIEW.contains("X.ORIG.pdf") && NOTES.contains("forget"));
        assert!(NOTES.contains("https://github.com/AleBeda/okra/issues"));
    }
}
