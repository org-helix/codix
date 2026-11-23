//! Undo and redo for one document.
//!
//! Each user action records one or more [`Change`]s (text removed and inserted at a char
//! position). Consecutive typing, or consecutive deleting, merges into one undo step until
//! the cursor moves, a line break is typed, or the file is saved.

use ropey::Rope;

/// A cursor and its selection, as char indices. `anchor == head` means no selection.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Selection {
    pub anchor: usize,
    pub head: usize,
}

impl Selection {
    pub fn caret(pos: usize) -> Self {
        Self {
            anchor: pos,
            head: pos,
        }
    }

    pub fn start(self) -> usize {
        self.anchor.min(self.head)
    }

    pub fn end(self) -> usize {
        self.anchor.max(self.head)
    }

    pub fn is_empty(self) -> bool {
        self.anchor == self.head
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub at: usize,
    pub removed: String,
    pub inserted: String,
}

impl Change {
    fn apply(&self, rope: &mut Rope) {
        let removed = self.removed.chars().count();
        rope.remove(self.at..self.at + removed);
        rope.insert(self.at, &self.inserted);
    }

    fn revert(&self, rope: &mut Rope) {
        let inserted = self.inserted.chars().count();
        rope.remove(self.at..self.at + inserted);
        rope.insert(self.at, &self.removed);
    }
}

/// How an edit was made, to decide whether it merges with the previous one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EditKind {
    Typing,
    Deleting,
    Other,
}

struct Step {
    id: u64,
    kind: EditKind,
    changes: Vec<Change>,
    before: Selection,
    after: Selection,
}

impl Step {
    fn first_at(&self) -> usize {
        self.changes.iter().map(|c| c.at).min().unwrap_or(0)
    }
}

#[derive(Default)]
pub struct History {
    undo: Vec<Step>,
    redo: Vec<Step>,
    next_id: u64,
    /// Id of the state written to disk (0: as opened).
    saved: u64,
    /// The last step may still grow.
    open: bool,
}

impl History {
    fn current(&self) -> u64 {
        self.undo.last().map_or(0, |s| s.id)
    }

    pub fn is_dirty(&self) -> bool {
        self.current() != self.saved
    }

    pub fn mark_saved(&mut self) {
        self.saved = self.current();
        self.open = false;
    }

    /// The next edit starts a new undo step (the cursor moved, for example).
    pub fn close_step(&mut self) {
        self.open = false;
    }

    pub fn record(&mut self, change: Change, kind: EditKind, before: Selection, after: Selection) {
        self.redo.clear();
        let saved = self.saved;
        if self.open
            && kind != EditKind::Other
            && let Some(last) = self.undo.last_mut()
            && last.kind == kind
            && last.id != saved
            && let Some(prev) = last.changes.last()
            && follows(prev, &change, kind)
        {
            last.changes.push(change);
            last.after = after;
            return;
        }
        self.next_id += 1;
        let breaks = change.inserted.contains('\n');
        self.undo.push(Step {
            id: self.next_id,
            kind,
            changes: vec![change],
            before,
            after,
        });
        self.open = kind != EditKind::Other && !breaks;
    }

    /// Undo one step; returns the selection to restore.
    /// Undo the last step: the selection before it, and the first position it touched.
    pub fn undo(&mut self, rope: &mut Rope) -> Option<(Selection, usize)> {
        let step = self.undo.pop()?;
        for change in step.changes.iter().rev() {
            change.revert(rope);
        }
        let selection = step.before;
        let at = step.first_at();
        self.redo.push(step);
        self.open = false;
        Some((selection, at))
    }

    /// Redo the last undone step: the selection after it, and the first position it
    /// touched.
    pub fn redo(&mut self, rope: &mut Rope) -> Option<(Selection, usize)> {
        let step = self.redo.pop()?;
        for change in &step.changes {
            change.apply(rope);
        }
        let selection = step.after;
        let at = step.first_at();
        self.undo.push(step);
        self.open = false;
        Some((selection, at))
    }
}

/// `next` continues `prev`: typing right after it, or deleting right before / at it.
fn follows(prev: &Change, next: &Change, kind: EditKind) -> bool {
    match kind {
        EditKind::Typing => {
            next.removed.is_empty()
                && !next.inserted.contains('\n')
                && next.at == prev.at + prev.inserted.chars().count()
        }
        EditKind::Deleting => {
            next.inserted.is_empty()
                && (next.at + next.removed.chars().count() == prev.at || next.at == prev.at)
        }
        EditKind::Other => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn type_at(h: &mut History, rope: &mut Rope, at: usize, text: &str) {
        let change = Change {
            at,
            removed: String::new(),
            inserted: text.into(),
        };
        change.apply(rope);
        let end = at + text.chars().count();
        h.record(
            change,
            EditKind::Typing,
            Selection::caret(at),
            Selection::caret(end),
        );
    }

    #[test]
    fn typing_merges_into_one_step_and_undoes_back_to_saved() {
        let mut rope = Rope::from_str("fn");
        let mut h = History::default();
        type_at(&mut h, &mut rope, 2, " ");
        type_at(&mut h, &mut rope, 3, "m");
        type_at(&mut h, &mut rope, 4, "é");
        assert_eq!(rope.to_string(), "fn mé");
        assert!(h.is_dirty());
        assert_eq!(h.undo(&mut rope).map(|u| u.0), Some(Selection::caret(2)));
        assert_eq!(rope.to_string(), "fn");
        assert!(!h.is_dirty());
        h.redo(&mut rope);
        assert_eq!(rope.to_string(), "fn mé");
    }

    #[test]
    fn saving_and_moving_start_new_steps() {
        let mut rope = Rope::new();
        let mut h = History::default();
        type_at(&mut h, &mut rope, 0, "a");
        h.mark_saved();
        type_at(&mut h, &mut rope, 1, "b");
        h.close_step();
        type_at(&mut h, &mut rope, 2, "c");
        h.undo(&mut rope);
        assert_eq!(rope.to_string(), "ab");
        h.undo(&mut rope);
        assert_eq!(rope.to_string(), "a");
        assert!(!h.is_dirty());
    }

    #[test]
    fn a_new_edit_clears_redo() {
        let mut rope = Rope::new();
        let mut h = History::default();
        type_at(&mut h, &mut rope, 0, "a");
        h.undo(&mut rope);
        type_at(&mut h, &mut rope, 0, "b");
        assert_eq!(h.redo(&mut rope).map(|u| u.0), None);
        assert_eq!(rope.to_string(), "b");
    }
}
