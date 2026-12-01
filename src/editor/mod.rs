//! The tabs of the main area: open files (with the simple text editor), and the
//! Settings and Extensions pages, which open as tabs like in VS Code.

pub mod buffer;
pub mod history;
pub mod tabs;
pub mod view;
pub mod wrap;

use crate::i18n::tr;
use crate::icons::{FileIcon, Tint};
use buffer::Document;
use lucide_icons::Icon;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Settings,
    Extensions,
    Search,
}

pub enum Tab {
    File(Box<Document>),
    Page(Page),
}

impl Tab {
    pub fn doc(&self) -> Option<&Document> {
        match self {
            Tab::File(d) => Some(d),
            Tab::Page(_) => None,
        }
    }

    pub fn doc_mut(&mut self) -> Option<&mut Document> {
        match self {
            Tab::File(d) => Some(d),
            Tab::Page(_) => None,
        }
    }

    pub fn title(&self) -> &str {
        match self {
            Tab::File(d) => &d.name,
            Tab::Page(Page::Settings) => tr("Réglages", "Settings"),
            Tab::Page(Page::Extensions) => tr("Extensions", "Extensions"),
            Tab::Page(Page::Search) => tr("Recherche", "Search"),
        }
    }

    pub fn icon(&self) -> FileIcon {
        match self {
            Tab::File(d) => d.icon,
            Tab::Page(Page::Settings) => FileIcon {
                glyph: Icon::Settings,
                tint: Tint::Plain,
            },
            Tab::Page(Page::Extensions) => FileIcon {
                glyph: Icon::Puzzle,
                tint: Tint::Plain,
            },
            Tab::Page(Page::Search) => FileIcon {
                glyph: Icon::Search,
                tint: Tint::Plain,
            },
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.doc().is_some_and(|d| d.is_dirty())
    }

    /// Identity for the tab's animations: one per opened file, fixed for pages.
    pub fn serial(&self) -> u64 {
        match self {
            Tab::File(d) => d.serial,
            Tab::Page(Page::Settings) => u64::MAX - 1,
            Tab::Page(Page::Extensions) => u64::MAX - 2,
            Tab::Page(Page::Search) => u64::MAX - 3,
        }
    }
}

#[derive(Default)]
pub struct Editor {
    pub tabs: Vec<Tab>,
    pub active: usize,
}

impl Editor {
    /// Open a file in a new tab, or switch to its tab if it is already open.
    pub fn open(&mut self, path: &Path) -> Result<(), String> {
        if let Some(i) = self
            .tabs
            .iter()
            .position(|t| t.doc().is_some_and(|d| d.path == path))
        {
            self.active = i;
            return Ok(());
        }
        let doc = Document::open(path)?;
        self.insert(Tab::File(Box::new(doc)));
        Ok(())
    }

    /// Show a page, opening its tab if needed.
    pub fn open_page(&mut self, page: Page) {
        match self
            .tabs
            .iter()
            .position(|t| matches!(t, Tab::Page(p) if *p == page))
        {
            Some(i) => self.active = i,
            None => self.insert(Tab::Page(page)),
        }
    }

    /// New tabs open right of the active one, as in VS Code.
    fn insert(&mut self, tab: Tab) {
        let at = if self.tabs.is_empty() {
            0
        } else {
            self.active + 1
        };
        self.tabs.insert(at, tab);
        self.active = at;
    }

    pub fn active(&self) -> Option<&Tab> {
        self.tabs.get(self.active)
    }

    pub fn active_doc(&self) -> Option<&Document> {
        self.active().and_then(Tab::doc)
    }

    pub fn active_doc_mut(&mut self) -> Option<&mut Document> {
        self.tabs.get_mut(self.active).and_then(Tab::doc_mut)
    }

    pub fn docs(&self) -> impl Iterator<Item = &Document> {
        self.tabs.iter().filter_map(Tab::doc)
    }

    pub fn docs_mut(&mut self) -> impl Iterator<Item = &mut Document> {
        self.tabs.iter_mut().filter_map(Tab::doc_mut)
    }

    /// Close a tab without asking (the caller handles unsaved changes).
    pub fn close(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        self.tabs.remove(i);
        if self.active > i || self.active >= self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
    }

    pub fn dirty_count(&self) -> usize {
        self.docs().filter(|d| d.is_dirty()).count()
    }

    pub fn cycle(&mut self, forward: bool) {
        let n = self.tabs.len();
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
            e.tabs.push(Tab::File(Box::new(Document::from_bytes(b"x"))));
        }
        e.active = 2;
        e.close(2);
        assert_eq!(e.active, 1);
        e.close(0);
        assert_eq!(e.active, 0);
        e.close(0);
        assert!(e.tabs.is_empty());
        assert_eq!(e.active, 0);
    }

    #[test]
    fn pages_open_once() {
        let mut e = Editor::default();
        e.open_page(Page::Settings);
        e.open_page(Page::Extensions);
        e.open_page(Page::Settings);
        assert_eq!(e.tabs.len(), 2);
        assert_eq!(e.active, 0);
        assert!(e.active_doc().is_none());
    }
}
