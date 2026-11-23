//! Visual rows of a document: one per line, or several when long lines wrap.
//!
//! A line is cut into segments (char ranges) that fit a number of columns, preferably
//! after a space. The first visual row of every line is kept in a prefix table, rebuilt
//! only when the text or the width changes, so mapping a row to its line is a binary
//! search. Without wrapping, a line is one segment and no table is needed.

use ropey::Rope;
use std::ops::Range;

/// Longer lines are cut when drawn without wrapping (the text itself is kept whole).
pub const MAX_DRAWN_CHARS: usize = 4000;
/// Larger documents are not wrapped (the row table would cost too much per keystroke).
pub const MAX_WRAPPED_CHARS: usize = 3_000_000;

#[derive(Default)]
pub struct Rows {
    /// Columns per row when wrapping.
    cols: Option<usize>,
    version: Option<u64>,
    /// First visual row of each line, plus the total at the end (wrapping only).
    first: Vec<u32>,
}

impl Rows {
    /// Rebuild the table if the text (`version`) or the width changed.
    pub fn update(&mut self, rope: &Rope, version: u64, cols: Option<usize>) {
        if self.cols == cols
            && self.version == Some(version)
            && (cols.is_none() || !self.first.is_empty())
        {
            return;
        }
        self.cols = cols;
        self.version = Some(version);
        self.first.clear();
        let Some(cols) = cols else { return };
        self.first.reserve(rope.len_lines() + 1);
        let mut row = 0u32;
        let mut chars = Vec::new();
        for line in rope.lines() {
            self.first.push(row);
            chars.clear();
            chars.extend(line.chars().filter(|c| *c != '\n'));
            row += segments(&chars, cols).len() as u32;
        }
        self.first.push(row);
    }

    pub fn total(&self, rope: &Rope) -> usize {
        match self.cols {
            Some(_) => self.first.last().copied().unwrap_or(0) as usize,
            None => rope.len_lines(),
        }
    }

    /// First visual row of a line.
    pub fn row_of(&self, line: usize) -> usize {
        match self.cols {
            Some(_) => self.first.get(line).copied().unwrap_or(0) as usize,
            None => line,
        }
    }

    /// Line of a visual row, and which of its segments.
    pub fn line_of(&self, row: usize) -> (usize, usize) {
        match self.cols {
            Some(_) => {
                let lines = self.first.len().saturating_sub(1);
                let line = self.first[..lines]
                    .partition_point(|&r| r as usize <= row)
                    .saturating_sub(1);
                (
                    line,
                    row - self.first.get(line).copied().unwrap_or(0) as usize,
                )
            }
            None => (row, 0),
        }
    }

    /// Segments (char ranges) of a line.
    pub fn segments_of(&self, rope: &Rope, line: usize) -> Vec<Range<usize>> {
        let slice = rope.line(line);
        match self.cols {
            Some(cols) => {
                let chars: Vec<char> = slice.chars().filter(|c| *c != '\n').collect();
                segments(&chars, cols)
            }
            None => {
                let len = slice.chars().filter(|c| *c != '\n').count();
                std::iter::once(0..len.min(MAX_DRAWN_CHARS)).collect()
            }
        }
    }
}

/// Display width of a char in columns: tabs 4 (as egui draws them), wide East Asian
/// characters and emoji 2, the rest 1.
pub fn width(c: char) -> usize {
    let u = c as u32;
    if c == '\t' {
        4
    } else if (0x1100..=0x115F).contains(&u)
        || (0x2E80..=0xA4CF).contains(&u)
        || (0xAC00..=0xD7A3).contains(&u)
        || (0xF900..=0xFAFF).contains(&u)
        || (0xFE30..=0xFE4F).contains(&u)
        || (0xFF00..=0xFF60).contains(&u)
        || (0xFFE0..=0xFFE6).contains(&u)
        || (0x1F300..=0x1FAFF).contains(&u)
        || (0x20000..=0x3FFFD).contains(&u)
    {
        2
    } else {
        1
    }
}

/// Cut a line into rows of at most `cols` columns, after the last space when there is
/// one in the second half of the row. An empty line is one empty segment.
pub fn segments(chars: &[char], cols: usize) -> Vec<Range<usize>> {
    let cols = cols.max(1);
    let mut out = Vec::new();
    let mut start = 0;
    while start < chars.len() {
        let mut used = 0;
        let mut end = start;
        let mut last_break = None;
        while end < chars.len() {
            let w = width(chars[end]);
            if used + w > cols && end > start {
                break;
            }
            used += w;
            if chars[end] == ' ' || chars[end] == '\t' {
                last_break = Some(end + 1);
            }
            end += 1;
        }
        if end < chars.len()
            && let Some(b) = last_break.filter(|&b| b > start + (end - start) / 2)
        {
            end = b;
        }
        out.push(start..end);
        start = end;
    }
    if out.is_empty() {
        out.push(0..0);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cut(s: &str, cols: usize) -> Vec<String> {
        let chars: Vec<char> = s.chars().collect();
        segments(&chars, cols)
            .into_iter()
            .map(|r| chars[r].iter().collect())
            .collect()
    }

    #[test]
    fn wraps_after_spaces_when_it_can() {
        assert_eq!(
            cut("hello brave new world", 12),
            ["hello brave ", "new world"]
        );
        assert_eq!(cut("abcdefghij", 4), ["abcd", "efgh", "ij"]);
        assert_eq!(cut("", 10), [""]);
        // Wide characters count twice.
        assert_eq!(cut("漢字漢字", 5), ["漢字", "漢字"]);
    }

    #[test]
    fn maps_rows_and_lines_both_ways() {
        let rope = Rope::from_str("short\nthis line is long enough to wrap\n\nend");
        let mut rows = Rows::default();
        rows.update(&rope, 1, Some(10));
        // short | this line / is long / enough to / wrap | (empty) | end
        assert_eq!(rows.total(&rope), 7);
        assert_eq!(rows.row_of(1), 1);
        assert_eq!(rows.row_of(2), 5);
        assert_eq!(rows.line_of(0), (0, 0));
        assert_eq!(rows.line_of(3), (1, 2));
        assert_eq!(rows.line_of(5), (2, 0));
        assert_eq!(rows.line_of(6), (3, 0));

        rows.update(&rope, 1, None);
        assert_eq!(rows.total(&rope), 4);
        assert_eq!(rows.line_of(3), (3, 0));
    }
}
