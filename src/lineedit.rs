//! A one-line text field for the terminal UI (ADR-0045): cursor movement by character and
//! word, selection with Shift, select all, and the text operations the UI maps to the
//! clipboard and bracketed paste. Pure; positions are character indices.

#[derive(Debug, Clone, Default, PartialEq)]
pub struct LineEdit {
    text: Vec<char>,
    /// Cursor position, 0..=len.
    cursor: usize,
    /// The other end of the selection, if any.
    anchor: Option<usize>,
}

/// Cursor moves.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Move {
    Left,
    Right,
    WordLeft,
    WordRight,
    Home,
    End,
}

impl LineEdit {
    pub fn new(text: &str) -> Self {
        let text: Vec<char> = text.chars().collect();
        LineEdit {
            cursor: text.len(),
            text,
            anchor: None,
        }
    }

    pub fn text(&self) -> String {
        self.text.iter().collect()
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// The selected range, if non-empty.
    pub fn selection(&self) -> Option<(usize, usize)> {
        let a = self.anchor?;
        let (s, e) = (a.min(self.cursor), a.max(self.cursor));
        (s < e).then_some((s, e))
    }

    pub fn selected_text(&self) -> Option<String> {
        self.selection()
            .map(|(s, e)| self.text[s..e].iter().collect())
    }

    /// Moves the cursor; with `select`, extends the selection (Shift).
    pub fn go(&mut self, m: Move, select: bool) {
        if select {
            self.anchor.get_or_insert(self.cursor);
        } else if let Some((s, e)) = self.selection() {
            // Left/Right without Shift collapse a selection to its edge.
            match m {
                Move::Left => {
                    self.cursor = s;
                    self.anchor = None;
                    return;
                }
                Move::Right => {
                    self.cursor = e;
                    self.anchor = None;
                    return;
                }
                _ => self.anchor = None,
            }
        } else {
            self.anchor = None;
        }
        let word = |c: char| c.is_alphanumeric();
        self.cursor = match m {
            Move::Left => self.cursor.saturating_sub(1),
            Move::Right => (self.cursor + 1).min(self.text.len()),
            Move::Home => 0,
            Move::End => self.text.len(),
            Move::WordLeft => {
                let mut i = self.cursor;
                while i > 0 && !word(self.text[i - 1]) {
                    i -= 1;
                }
                while i > 0 && word(self.text[i - 1]) {
                    i -= 1;
                }
                i
            }
            Move::WordRight => {
                let mut i = self.cursor;
                while i < self.text.len() && !word(self.text[i]) {
                    i += 1;
                }
                while i < self.text.len() && word(self.text[i]) {
                    i += 1;
                }
                i
            }
        };
    }

    pub fn select_all(&mut self) {
        self.anchor = Some(0);
        self.cursor = self.text.len();
    }

    /// Inserts `s` at the cursor, replacing the selection.
    pub fn insert(&mut self, s: &str) {
        self.delete_selection();
        for c in s.chars().filter(|c| !c.is_control()) {
            self.text.insert(self.cursor, c);
            self.cursor += 1;
        }
    }

    /// Backspace: the selection, else the character before the cursor.
    pub fn backspace(&mut self) {
        if !self.delete_selection() && self.cursor > 0 {
            self.cursor -= 1;
            self.text.remove(self.cursor);
        }
    }

    /// Delete: the selection, else the character at the cursor.
    pub fn delete(&mut self) {
        if !self.delete_selection() && self.cursor < self.text.len() {
            self.text.remove(self.cursor);
        }
    }

    /// Removes and returns the selected text (cut).
    pub fn cut(&mut self) -> Option<String> {
        let t = self.selected_text()?;
        self.delete_selection();
        Some(t)
    }

    /// Replaces the whole text (Tab completion, the folder chooser).
    pub fn set(&mut self, text: &str) {
        *self = LineEdit::new(text);
    }

    fn delete_selection(&mut self) -> bool {
        let Some((s, e)) = self.selection() else {
            self.anchor = None;
            return false;
        };
        self.text.drain(s..e);
        self.cursor = s;
        self.anchor = None;
        true
    }
}

/// A path as a terminal pastes or drops it, made plain: surrounding quotes removed (`"C:\My
/// Folder"`, `'/Users/a/My Folder'`), and on macOS and Linux shell escapes undone
/// (`My\ Folder`), surrounding whitespace trimmed. Spaces need no escaping in okra.
pub fn unescape_path(s: &str) -> String {
    let t = s.trim();
    for q in ['"', '\''] {
        if let Some(inner) = t.strip_prefix(q).and_then(|r| r.strip_suffix(q)) {
            return inner.to_string();
        }
    }
    if cfg!(windows) {
        return t.to_string();
    }
    let mut out = String::with_capacity(t.len());
    let mut chars = t.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            ('\\', Some(&n)) if " '\"()&;!$`[]{}*?#~".contains(n) => {
                out.push(n);
                chars.next();
            }
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editing_in_place() {
        let mut e = LineEdit::new("/data/inbox");
        e.go(Move::Home, false);
        e.go(Move::WordRight, false); // after "data"
        e.insert("2");
        assert_eq!(e.text(), "/data2/inbox");
        e.go(Move::End, false);
        e.backspace();
        assert_eq!(e.text(), "/data2/inbo");
        e.go(Move::WordLeft, false);
        e.delete();
        assert_eq!(e.text(), "/data2/nbo");
    }

    #[test]
    fn selection_copy_cut_paste() {
        let mut e = LineEdit::new("/data/inbox");
        e.go(Move::End, false);
        e.go(Move::WordLeft, true);
        assert_eq!(e.selected_text().as_deref(), Some("inbox"));
        assert_eq!(e.cut().as_deref(), Some("inbox"));
        assert_eq!(e.text(), "/data/");
        e.insert("later");
        assert_eq!(e.text(), "/data/later");
        e.select_all();
        e.insert("/x");
        assert_eq!(e.text(), "/x");
        // A plain Left collapses a selection to its start.
        e.select_all();
        e.go(Move::Left, false);
        assert_eq!((e.cursor(), e.selection()), (0, None));
    }

    #[test]
    fn pasted_paths_are_made_plain() {
        assert_eq!(unescape_path("'/Users/a/My Folder' "), "/Users/a/My Folder");
        assert_eq!(unescape_path("\"C:\\My Folder\""), "C:\\My Folder");
        if !cfg!(windows) {
            assert_eq!(
                unescape_path("/Users/a/My\\ Folder\\ (2)"),
                "/Users/a/My Folder (2)"
            );
        }
        assert_eq!(unescape_path("/plain/path"), "/plain/path");
    }
}
