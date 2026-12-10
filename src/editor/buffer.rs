//! One open file: its text in a rope, the cursor, and the editing commands.
//!
//! Positions are char indices into the rope. Line breaks are kept as `\n` in memory and
//! written back as they were found (`\r\n` files stay `\r\n`), as is a UTF-8 BOM.

use super::history::{Change, EditKind, History, Selection};
use crate::i18n::tr;
use crate::icons::{self, FileIcon};
use ropey::Rope;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_SERIAL: AtomicU64 = AtomicU64::new(1);

/// Larger files are not opened.
pub const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;

/// The suggestion list under the cursor.
pub struct Suggest {
    /// Where the typed prefix starts.
    pub start: usize,
    pub items: Vec<crate::extensions::suggest::Item>,
    pub selected: usize,
    /// Opened with Ctrl+Space: stays open on an empty prefix.
    pub explicit: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Indent {
    Spaces(usize),
    Tab,
}

pub struct Document {
    pub path: PathBuf,
    pub name: String,
    pub icon: FileIcon,
    pub rope: Rope,
    pub sel: Selection,
    pub history: History,
    crlf: bool,
    bom: bool,
    pub indent: Indent,
    /// The indentation comes from the file (otherwise from the Tab size setting).
    pub indent_detected: bool,
    /// Why the file cannot be edited (binary, not UTF-8), if so.
    pub read_only: Option<&'static str>,
    /// The file is not shown at all (binary).
    pub hidden: bool,
    /// Longest line seen, in chars, for the horizontal scroll range.
    pub longest_line: usize,
    /// Bring the cursor into view on the next frame.
    pub reveal_cursor: bool,
    /// Changes with every edit, undo and redo (the view snaps the cursor while typing).
    pub version: u64,
    /// Unique per opened document (animation state of its tab).
    pub serial: u64,
    /// Language id (`"rust"`…), for extensions.
    pub language: Option<&'static str>,
    /// Visual rows (wrapping), cached by the view.
    pub rows: super::wrap::Rows,
    /// Open suggestion list, if any.
    pub suggest: Option<Suggest>,
    /// Words of the file for suggestions, with the version they were read at.
    pub words: (u64, Vec<String>),
    /// Syntax colours (lexer and cached line states).
    pub syntax: crate::syntax::Highlighter,
    /// Markdown files: source, preview, or both.
    pub preview: crate::markdown::View,
    /// First source line on screen (with the fraction scrolled past), for the preview.
    pub top_line: f32,
    /// When the file was last modified on disk as codix read or wrote it.
    disk_time: Option<std::time::SystemTime>,
}

impl Document {
    pub fn open(path: &Path) -> Result<Self, String> {
        let meta = fs::metadata(path).map_err(|e| e.to_string())?;
        let size = meta.len();
        if size > MAX_FILE_BYTES {
            return Err(crate::tf!(
                "Fichier trop volumineux ({} Mo, maximum {} Mo)",
                "File too large ({} MB, maximum {} MB)",
                size / 1_048_576,
                MAX_FILE_BYTES / 1_048_576
            ));
        }
        let bytes = fs::read(path).map_err(|e| e.to_string())?;
        let mut doc = Self::from_bytes(&bytes);
        doc.path = path.to_path_buf();
        doc.name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        doc.icon = icons::for_file(&doc.name);
        doc.language = crate::languages::of_path(path);
        doc.syntax = crate::syntax::Highlighter::new(doc.language);
        doc.disk_time = meta.modified().ok();
        Ok(doc)
    }

    pub fn from_bytes(bytes: &[u8]) -> Self {
        let binary = bytes[..bytes.len().min(8192)].contains(&0);
        let (mut text, read_only, hidden) = if binary {
            (
                String::new(),
                Some(tr(
                    "Fichier binaire : il n'est pas affiché.",
                    "Binary file: it is not shown.",
                )),
                true,
            )
        } else {
            match String::from_utf8(bytes.to_vec()) {
                Ok(text) => (text, None, false),
                Err(_) => (
                    String::from_utf8_lossy(bytes).into_owned(),
                    Some(tr(
                        "Ce fichier n'est pas en UTF-8 : lecture seule.",
                        "This file is not UTF-8: read only.",
                    )),
                    false,
                ),
            }
        };
        let bom = text.starts_with('\u{feff}');
        if bom {
            text.remove(0);
        }
        let crlf = text.contains("\r\n");
        if crlf {
            text = text.replace("\r\n", "\n");
        }
        let longest_line = text.lines().map(|l| l.chars().count()).max().unwrap_or(0);
        let detected = detect_indent(&text);
        Self {
            path: PathBuf::new(),
            name: String::new(),
            icon: icons::for_file(""),
            rope: Rope::from_str(&text),
            sel: Selection::default(),
            history: History::default(),
            crlf,
            bom,
            indent: detected.unwrap_or(Indent::Spaces(4)),
            indent_detected: detected.is_some(),
            read_only,
            hidden,
            longest_line,
            reveal_cursor: false,
            version: 0,
            serial: NEXT_SERIAL.fetch_add(1, Ordering::Relaxed),
            language: None,
            rows: Default::default(),
            suggest: None,
            words: (u64::MAX, Vec::new()),
            syntax: crate::syntax::Highlighter::new(None),
            preview: Default::default(),
            top_line: 0.0,
            disk_time: None,
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.history.is_dirty()
    }

    /// The file was renamed or moved: follow it (name, icon, language).
    pub fn retarget(&mut self, path: &Path) {
        self.path = path.to_path_buf();
        self.name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.icon = icons::for_file(&self.name);
        let language = crate::languages::of_path(path);
        if language != self.language {
            self.language = language;
            self.syntax = crate::syntax::Highlighter::new(language);
        }
    }

    /// The file's contents as they are written to disk.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut text = String::with_capacity(self.rope.len_bytes() + 3);
        if self.bom {
            text.push('\u{feff}');
        }
        for chunk in self.rope.chunks() {
            if self.crlf {
                text.push_str(&chunk.replace('\n', "\r\n"));
            } else {
                text.push_str(chunk);
            }
        }
        text.into_bytes()
    }

    pub fn save(&mut self) -> Result<(), String> {
        if self.read_only.is_some() {
            return Err(tr("Fichier en lecture seule", "Read-only file").into());
        }
        fs::write(&self.path, self.to_bytes()).map_err(|e| e.to_string())?;
        self.history.mark_saved();
        self.disk_time = fs::metadata(&self.path).and_then(|m| m.modified()).ok();
        Ok(())
    }

    /// Read the file again after another program changed it. Keeps the tab and the
    /// cursor (clamped); the undo history starts over.
    pub fn reload(&mut self) -> Result<(), String> {
        let mut fresh = Self::open(&self.path)?;
        let len = fresh.rope.len_chars();
        fresh.sel = Selection {
            anchor: self.sel.anchor.min(len),
            head: self.sel.head.min(len),
        };
        fresh.serial = self.serial;
        fresh.version = self.version + 1;
        *self = fresh;
        Ok(())
    }

    /// Another program changed (or removed) the file since codix read or wrote it.
    pub fn changed_on_disk(&self) -> bool {
        self.disk_time.is_some()
            && fs::metadata(&self.path).and_then(|m| m.modified()).ok() != self.disk_time
    }

    // ── Geometry ───────────────────────────────────────────────────────────

    pub fn line_count(&self) -> usize {
        self.rope.len_lines()
    }

    /// Chars on a line, without its line break.
    pub fn line_len(&self, line: usize) -> usize {
        let slice = self.rope.line(line);
        let len = slice.len_chars();
        if len > 0 && slice.char(len - 1) == '\n' {
            len - 1
        } else {
            len
        }
    }

    pub fn line_col(&self, pos: usize) -> (usize, usize) {
        let line = self.rope.char_to_line(pos);
        (line, pos - self.rope.line_to_char(line))
    }

    pub fn pos(&self, line: usize, col: usize) -> usize {
        let line = line.min(self.line_count() - 1);
        self.rope.line_to_char(line) + col.min(self.line_len(line))
    }

    pub fn selected_text(&self) -> String {
        self.rope
            .slice(self.sel.start()..self.sel.end())
            .to_string()
    }

    // ── Editing ────────────────────────────────────────────────────────────

    /// Replace `start..end` with `text` and put the cursor after it.
    fn replace(&mut self, start: usize, end: usize, text: &str, kind: EditKind) {
        if self.read_only.is_some() || (start == end && text.is_empty()) {
            return;
        }
        let before = self.sel;
        let removed = self.rope.slice(start..end).to_string();
        self.syntax.edited(
            self.rope.char_to_line(start),
            removed.matches('\n').count(),
            text.matches('\n').count(),
        );
        self.rope.remove(start..end);
        self.rope.insert(start, text);
        let head = start + text.chars().count();
        self.sel = Selection::caret(head);
        self.reveal_cursor = true;
        let line = self.rope.char_to_line(head);
        self.longest_line = self.longest_line.max(self.line_len(line));
        let change = Change {
            at: start,
            removed,
            inserted: text.to_owned(),
        };
        self.history.record(change, kind, before, self.sel);
        self.version += 1;
    }

    /// Type or paste text over the selection.
    pub fn insert(&mut self, text: &str) {
        let kind = if text.chars().count() == 1 && text != "\n" {
            EditKind::Typing
        } else {
            EditKind::Other
        };
        let longest = text.lines().map(|l| l.chars().count()).max().unwrap_or(0);
        self.longest_line = self.longest_line.max(longest);
        self.replace(self.sel.start(), self.sel.end(), text, kind);
    }

    /// Enter: a line break, keeping the current line's indentation.
    pub fn newline(&mut self) {
        let (line, col) = self.line_col(self.sel.start());
        let indent: String = self
            .rope
            .line(line)
            .chars()
            .take(col)
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect();
        self.replace(
            self.sel.start(),
            self.sel.end(),
            &format!("\n{indent}"),
            EditKind::Other,
        );
    }

    /// Tab: indent the selected lines, or insert indentation up to the next tab stop.
    pub fn tab(&mut self) {
        let (first, _) = self.line_col(self.sel.start());
        let (last, _) = self.line_col(self.sel.end());
        if first != last {
            self.indent_lines(first, last);
            return;
        }
        let text = match self.indent {
            Indent::Tab => "\t".to_owned(),
            Indent::Spaces(n) => {
                let (_, col) = self.line_col(self.sel.start());
                " ".repeat(n - col % n)
            }
        };
        self.replace(self.sel.start(), self.sel.end(), &text, EditKind::Other);
    }

    fn indent_lines(&mut self, first: usize, last: usize) {
        let unit = match self.indent {
            Indent::Tab => "\t".to_owned(),
            Indent::Spaces(n) => " ".repeat(n),
        };
        let start = self.rope.line_to_char(first);
        let end = self.rope.line_to_char(last) + self.line_len(last);
        let block: String = self.rope.slice(start..end).to_string();
        let indented: Vec<String> = block
            .split('\n')
            .map(|l| {
                if l.is_empty() {
                    l.to_owned()
                } else {
                    format!("{unit}{l}")
                }
            })
            .collect();
        self.replace_block(start, end, &indented.join("\n"));
    }

    /// Shift+Tab: remove one level of indentation from the selected lines.
    pub fn outdent(&mut self) {
        let (first, _) = self.line_col(self.sel.start());
        let (last, _) = self.line_col(self.sel.end());
        let width = match self.indent {
            Indent::Tab => 1,
            Indent::Spaces(n) => n,
        };
        let start = self.rope.line_to_char(first);
        let end = self.rope.line_to_char(last) + self.line_len(last);
        let block: String = self.rope.slice(start..end).to_string();
        let outdented: Vec<&str> = block
            .split('\n')
            .map(|l| {
                if let Some(rest) = l.strip_prefix('\t') {
                    rest
                } else {
                    let spaces = l.chars().take(width).take_while(|c| *c == ' ').count();
                    &l[spaces..]
                }
            })
            .collect();
        let text = outdented.join("\n");
        if text != block {
            self.replace_block(start, end, &text);
        }
    }

    /// Replace whole lines and keep them selected.
    fn replace_block(&mut self, start: usize, end: usize, text: &str) {
        self.replace(start, end, text, EditKind::Other);
        self.sel = Selection {
            anchor: start,
            head: start + text.chars().count(),
        };
    }

    /// Backspace (with Ctrl: the word before the cursor).
    pub fn backspace(&mut self, word: bool) {
        if !self.sel.is_empty() {
            return self.delete_selection();
        }
        let head = self.sel.head;
        if head == 0 {
            return;
        }
        let from = if word { self.word_left(head) } else { head - 1 };
        self.replace(from, head, "", EditKind::Deleting);
    }

    /// Delete (with Ctrl: the word after the cursor).
    pub fn delete(&mut self, word: bool) {
        if !self.sel.is_empty() {
            return self.delete_selection();
        }
        let head = self.sel.head;
        if head >= self.rope.len_chars() {
            return;
        }
        let to = if word {
            self.word_right(head)
        } else {
            head + 1
        };
        self.replace(head, to, "", EditKind::Deleting);
    }

    /// Replace the whole text (a formatter's result) as one undoable edit, keeping the
    /// cursor on the same line and column. Nothing happens if the text is the same.
    pub fn replace_all(&mut self, text: &str) {
        if self.rope == text {
            return;
        }
        let (line, col) = self.line_col(self.sel.head);
        self.longest_line = text.lines().map(|l| l.chars().count()).max().unwrap_or(0);
        self.replace(0, self.rope.len_chars(), text, EditKind::Other);
        let pos = self.pos(line, col);
        self.sel = Selection::caret(pos);
    }

    /// Accept a suggestion: replace the typed prefix (from `start` to the cursor) with a
    /// completion (a word or a snippet body) and select its first placeholder.
    pub fn complete(&mut self, start: usize, body: &str) {
        let start = start.min(self.sel.head);
        let (line, _) = self.line_col(start);
        let indent: String = self
            .rope
            .line(line)
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect();
        let unit = match self.indent {
            Indent::Tab => "\t".to_owned(),
            Indent::Spaces(n) => " ".repeat(n),
        };
        let (text, select) = crate::extensions::suggest::expand(body, &indent, &unit);
        self.replace(start, self.sel.head, &text, EditKind::Other);
        self.sel = Selection {
            anchor: start + select.start,
            head: start + select.end,
        };
    }

    /// Start of the identifier ending at the cursor.
    pub fn word_start(&self, pos: usize) -> usize {
        let mut i = pos;
        while i > 0 && crate::extensions::suggest::is_word_char(self.rope.char(i - 1)) {
            i -= 1;
        }
        i
    }

    /// Words of the file for suggestions (re-read when the text changed), from a window
    /// around the cursor in very large files.
    pub fn words(&mut self) -> &[String] {
        if self.words.0 != self.version {
            const WINDOW: usize = 200_000;
            let len = self.rope.len_chars();
            let (from, to) = if len <= 2 * WINDOW {
                (0, len)
            } else {
                let at = self.sel.head;
                (at.saturating_sub(WINDOW), (at + WINDOW).min(len))
            };
            self.words = (
                self.version,
                crate::extensions::suggest::words(self.rope.slice(from..to).chars(), 5000),
            );
        }
        &self.words.1
    }

    pub fn delete_selection(&mut self) {
        self.replace(self.sel.start(), self.sel.end(), "", EditKind::Other);
    }

    pub fn undo(&mut self) {
        if let Some((sel, at)) = self.history.undo(&mut self.rope) {
            self.syntax
                .reset_from(self.rope.char_to_line(at.min(self.rope.len_chars())));
            self.set_selection(sel);
        }
    }

    pub fn redo(&mut self) {
        if let Some((sel, at)) = self.history.redo(&mut self.rope) {
            self.syntax
                .reset_from(self.rope.char_to_line(at.min(self.rope.len_chars())));
            self.set_selection(sel);
        }
    }

    fn set_selection(&mut self, sel: Selection) {
        self.version += 1;
        let len = self.rope.len_chars();
        self.sel = Selection {
            anchor: sel.anchor.min(len),
            head: sel.head.min(len),
        };
        self.reveal_cursor = true;
    }

    // ── Moving ─────────────────────────────────────────────────────────────

    /// Move the cursor; with `extend`, grow the selection instead.
    pub fn move_to(&mut self, pos: usize, extend: bool) {
        let pos = pos.min(self.rope.len_chars());
        self.sel.head = pos;
        if !extend {
            self.sel.anchor = pos;
        }
        self.history.close_step();
        self.reveal_cursor = true;
    }

    pub fn left(&mut self, word: bool, extend: bool) {
        if !extend && !self.sel.is_empty() && !word {
            return self.move_to(self.sel.start(), false);
        }
        let head = self.sel.head;
        let to = if word {
            self.word_left(head)
        } else {
            head.saturating_sub(1)
        };
        self.move_to(to, extend);
    }

    pub fn right(&mut self, word: bool, extend: bool) {
        if !extend && !self.sel.is_empty() && !word {
            return self.move_to(self.sel.end(), false);
        }
        let head = self.sel.head;
        let to = if word {
            self.word_right(head)
        } else {
            head + 1
        };
        self.move_to(to, extend);
    }

    /// Home: first non-blank character of the line, then column 0.
    pub fn home(&mut self, extend: bool) {
        let (line, col) = self.line_col(self.sel.head);
        let start = self.rope.line_to_char(line);
        let indent = self
            .rope
            .line(line)
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .count()
            .min(self.line_len(line));
        let to = if col == indent { 0 } else { indent };
        self.move_to(start + to, extend);
    }

    pub fn end(&mut self, extend: bool) {
        let (line, _) = self.line_col(self.sel.head);
        self.move_to(self.pos(line, usize::MAX), extend);
    }

    pub fn select_all(&mut self) {
        self.sel = Selection {
            anchor: 0,
            head: self.rope.len_chars(),
        };
        self.history.close_step();
    }

    pub fn select_word_at(&mut self, pos: usize) {
        let len = self.rope.len_chars();
        if len == 0 {
            return;
        }
        let pos = pos.min(len - 1);
        let class = char_class(self.rope.char(pos));
        let mut start = pos;
        while start > 0 && char_class(self.rope.char(start - 1)) == class {
            start -= 1;
        }
        let mut end = pos;
        while end < len && char_class(self.rope.char(end)) == class {
            end += 1;
        }
        self.sel = Selection {
            anchor: start,
            head: end,
        };
        self.history.close_step();
    }

    pub fn select_line(&mut self, line: usize) {
        let start = self.rope.line_to_char(line);
        let end = if line + 1 < self.line_count() {
            self.rope.line_to_char(line + 1)
        } else {
            self.rope.len_chars()
        };
        self.sel = Selection {
            anchor: start,
            head: end,
        };
        self.history.close_step();
    }

    /// Start of the word before `pos` (skipping blanks first).
    fn word_left(&self, pos: usize) -> usize {
        let mut i = pos;
        while i > 0 && char_class(self.rope.char(i - 1)) == Class::Blank {
            i -= 1;
        }
        if i > 0 && self.rope.char(i - 1) == '\n' {
            return i - 1;
        }
        if i > 0 {
            let class = char_class(self.rope.char(i - 1));
            while i > 0 && char_class(self.rope.char(i - 1)) == class {
                i -= 1;
            }
        }
        i
    }

    /// End of the word after `pos` (skipping blanks first).
    fn word_right(&self, pos: usize) -> usize {
        let len = self.rope.len_chars();
        let mut i = pos;
        while i < len && char_class(self.rope.char(i)) == Class::Blank {
            i += 1;
        }
        if i < len && self.rope.char(i) == '\n' {
            return i + 1;
        }
        if i < len {
            let class = char_class(self.rope.char(i));
            while i < len && char_class(self.rope.char(i)) == class {
                i += 1;
            }
        }
        i
    }
}

#[derive(PartialEq, Eq)]
enum Class {
    Word,
    Blank,
    Newline,
    Punct,
}

fn char_class(c: char) -> Class {
    if c == '\n' {
        Class::Newline
    } else if c.is_whitespace() {
        Class::Blank
    } else if c.is_alphanumeric() || c == '_' {
        Class::Word
    } else {
        Class::Punct
    }
}

/// The file's own indentation: tabs if more lines start with a tab than with spaces,
/// otherwise 2 or 4 spaces. `None` when no line is indented.
fn detect_indent(text: &str) -> Option<Indent> {
    let (mut tabs, mut spaces, mut twos) = (0, 0, 0);
    for line in text.lines().take(2000) {
        if line.starts_with('\t') {
            tabs += 1;
        } else if line.starts_with(' ') {
            spaces += 1;
            let n = line.chars().take_while(|c| *c == ' ').count();
            if n % 4 != 0 && n % 2 == 0 {
                twos += 1;
            }
        }
    }
    if tabs == 0 && spaces == 0 {
        None
    } else if tabs > spaces {
        Some(Indent::Tab)
    } else if twos * 2 > spaces {
        Some(Indent::Spaces(2))
    } else {
        Some(Indent::Spaces(4))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(text: &str) -> Document {
        Document::from_bytes(text.as_bytes())
    }

    #[test]
    fn keeps_crlf_and_bom_on_save() {
        let d = doc("\u{feff}a\r\nb\r\n");
        assert_eq!(d.rope.to_string(), "a\nb\n");
        assert_eq!(d.to_bytes(), "\u{feff}a\r\nb\r\n".as_bytes());
    }

    #[test]
    fn notices_changes_made_on_disk_by_others() {
        let path = std::env::temp_dir().join(format!("codix-disk-{}.txt", std::process::id()));
        fs::write(&path, "a").unwrap();
        let mut d = Document::open(&path).unwrap();
        assert!(!d.changed_on_disk());
        // Some filesystems keep modification times to the second.
        std::thread::sleep(std::time::Duration::from_millis(1100));
        fs::write(&path, "b").unwrap();
        assert!(d.changed_on_disk());
        d.move_to(1, false);
        d.reload().unwrap();
        assert_eq!(d.rope.to_string(), "b");
        assert_eq!(d.sel.head, 1, "the cursor stays where it was");
        assert!(!d.is_dirty() && !d.changed_on_disk());
        d.insert("c");
        d.save().unwrap();
        assert!(
            !d.changed_on_disk(),
            "our own save is not a change by others"
        );
        fs::remove_file(&path).unwrap();
        assert!(
            d.changed_on_disk(),
            "a deleted file is not silently recreated"
        );
    }

    #[test]
    fn binary_and_non_utf8_files_are_read_only() {
        let bin = Document::from_bytes(b"\x7fELF\0\0\x01");
        assert!(bin.hidden && bin.read_only.is_some());
        let latin1 = Document::from_bytes(b"caf\xe9");
        assert!(!latin1.hidden && latin1.read_only.is_some());
        let mut latin1 = latin1;
        latin1.insert("x");
        assert!(!latin1.is_dirty(), "read-only files ignore edits");
    }

    #[test]
    fn typing_undo_and_dirty_state() {
        let mut d = doc("fn main() {}\n");
        d.move_to(11, false);
        d.newline();
        assert_eq!(d.rope.to_string(), "fn main() {\n}\n");
        assert!(d.is_dirty());
        d.undo();
        assert_eq!(d.rope.to_string(), "fn main() {}\n");
        assert!(!d.is_dirty());
    }

    #[test]
    fn newline_keeps_indentation() {
        let mut d = doc("    let x = 1;");
        d.end(false);
        d.newline();
        assert_eq!(d.rope.to_string(), "    let x = 1;\n    ");
    }

    #[test]
    fn tab_indents_to_the_next_stop_and_selected_lines() {
        let mut d = doc("ab\ncd");
        d.move_to(1, false);
        d.tab();
        assert_eq!(d.rope.to_string(), "a   b\ncd");
        d.select_all();
        d.tab();
        assert_eq!(d.rope.to_string(), "    a   b\n    cd");
        d.outdent();
        assert_eq!(d.rope.to_string(), "a   b\ncd");
    }

    #[test]
    fn word_moves_and_deletes() {
        let mut d = doc("hello brave_new world");
        d.end(false);
        d.backspace(true);
        assert_eq!(d.rope.to_string(), "hello brave_new ");
        d.left(true, false);
        assert_eq!(d.sel.head, 6);
        d.select_word_at(8);
        assert_eq!(d.selected_text(), "brave_new");
    }

    #[test]
    fn home_toggles_between_indent_and_column_zero() {
        let mut d = doc("    code");
        d.end(false);
        d.home(false);
        assert_eq!(d.sel.head, 4);
        d.home(false);
        assert_eq!(d.sel.head, 0);
    }

    #[test]
    fn detects_indentation() {
        assert_eq!(detect_indent("a\n\tb\n\tc"), Some(Indent::Tab));
        assert_eq!(detect_indent("a\n  b\n  c\n    d"), Some(Indent::Spaces(2)));
        assert_eq!(detect_indent("a\n    b"), Some(Indent::Spaces(4)));
        assert_eq!(detect_indent("a\nb"), None);
    }

    #[test]
    fn replacing_everything_is_one_undo_step_and_keeps_the_cursor_line() {
        let mut d = doc("fn main(){\nlet x=1;\n}\n");
        d.move_to(d.pos(1, 3), false);
        d.replace_all("fn main() {\n    let x = 1;\n}\n");
        assert_eq!(d.line_col(d.sel.head), (1, 3));
        d.undo();
        assert_eq!(d.rope.to_string(), "fn main(){\nlet x=1;\n}\n");
        // Same text: nothing recorded.
        d.replace_all("fn main(){\nlet x=1;\n}\n");
        assert!(!d.is_dirty());
    }

    #[test]
    fn completion_replaces_the_typed_prefix_and_selects_the_placeholder() {
        let mut d = doc("    pri");
        d.end(false);
        d.complete(4, "print(${1:value})");
        assert_eq!(d.rope.to_string(), "    print(value)");
        assert_eq!(d.selected_text(), "value");
    }
}
