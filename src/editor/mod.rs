//! Open files, one tab each, and the simple text editor that shows the active one.

pub mod buffer;
pub mod history;
pub mod tabs;
pub mod view;

use buffer::Document;
use std::path::Path;

#[derive(Default)]
pub struct Editor {
    pub docs: Vec<Document>,
    pub active: usize,
}

impl Editor {
    /// Open a file in a new tab, or switch to its tab if it is already open.
    pub fn open(&mut self, path: &Path) -> Result<(), String> {
        if let Some(i) = self.docs.iter().position(|d| d.path == path) {
            self.active = i;
            return Ok(());
        }
        let doc = Document::open(path)?;
        // New tabs open right of the active one, as in VS Code.
        let at = if self.docs.is_empty() {
            0
        } else {
            self.active + 1
        };
        self.docs.insert(at, doc);
        self.active = at;
        Ok(())
    }

    pub fn active(&self) -> Option<&Document> {
        self.docs.get(self.active)
    }

    pub fn active_mut(&mut self) -> Option<&mut Document> {
        self.docs.get_mut(self.active)
    }

    /// Close a tab without asking (the caller handles unsaved changes).
    pub fn close(&mut self, i: usize) {
        if i >= self.docs.len() {
            return;
        }
        self.docs.remove(i);
        if self.active > i || self.active >= self.docs.len() {
            self.active = self.active.saturating_sub(1);
        }
    }

    pub fn dirty_count(&self) -> usize {
        self.docs.iter().filter(|d| d.is_dirty()).count()
    }

    pub fn cycle(&mut self, forward: bool) {
        let n = self.docs.len();
        if n > 1 {
            self.active = if forward {
                (self.active + 1) % n
            } else {
                (self.active + n - 1) % n
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_tabs_keeps_a_sensible_active_tab() {
        let mut e = Editor::default();
        for _ in 0..3 {
            e.docs.push(Document::from_bytes(b"x"));
        }
        e.active = 2;
        e.close(2);
        assert_eq!(e.active, 1);
        e.close(0);
        assert_eq!(e.active, 0);
        e.close(0);
        assert!(e.docs.is_empty());
        assert_eq!(e.active, 0);
    }
}
