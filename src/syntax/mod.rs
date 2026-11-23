//! Syntax colouring: keywords, functions, types, variables, strings, comments…
//!
//! Each language has a small hand-written lexer (`code.rs` for programming and data
//! languages, driven by a table in `langs.rs`; `markup.rs` for HTML/XML, Markdown and
//! CSS). It reads one line at a time and carries a tiny [`State`] from one line to the
//! next (inside a block comment, a multi-line string, a tag…), so only the lines on
//! screen are coloured each frame. The state at the start of every line is cached by
//! [`Highlighter`]; after an edit, lines are lexed again from the edited line only until
//! their state matches the cached one, so typing at the top of a large file stays cheap.

mod code;
mod langs;
mod markup;

use ropey::Rope;
use std::borrow::Cow;

/// What a piece of text is, which decides its colour (`theme::Syntax`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// Operators, punctuation, plain text.
    Text,
    Comment,
    Keyword,
    String,
    /// `\n` in a string, `&amp;` in HTML.
    Escape,
    Number,
    /// `true`, `None`, `ALL_CAPS`, symbols.
    Constant,
    /// Called or defined functions and methods.
    Function,
    /// Types, classes, CSS classes, TOML tables.
    Type,
    /// Other names: variables, parameters, `$var`.
    Variable,
    /// Fields after a `.`, object and file keys, attribute names.
    Property,
    /// Macros, attributes, decorators, preprocessor lines, lifetimes.
    Meta,
    /// HTML and XML tag names.
    Tag,
    /// Markdown headings.
    Heading,
}

/// Where a line ends inside a construct that continues on the next line.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Mode {
    #[default]
    Normal,
    /// In a block comment, at this nesting depth.
    Comment(u8),
    /// In a multi-line string: index of its quote in the language's table.
    Str(u8),
    /// In a Rust raw string with this many `#`.
    RawStr(u8),
    /// Inside an HTML/XML tag, between its name and `>`.
    Tag,
    /// In an HTML attribute value quoted with `"` (0) or `'` (1).
    TagStr(u8),
    /// In a Markdown code block.
    Fence,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct State {
    pub mode: Mode,
    /// CSS: depth of `{ }` (properties are only inside a block).
    pub depth: u8,
}

/// Coloured pieces of a line: each ends at this byte offset, from the previous one.
pub type Span = (usize, Kind);

/// Collects the spans of a line; inactive while only the end state is wanted.
pub struct Out<'a> {
    spans: Option<&'a mut Vec<Span>>,
}

impl Out<'_> {
    fn active(&self) -> bool {
        self.spans.is_some()
    }

    fn push(&mut self, end: usize, kind: Kind) {
        let Some(spans) = &mut self.spans else { return };
        if end == 0 {
            return;
        }
        if let Some(last) = spans.last_mut() {
            if last.0 >= end {
                return;
            }
            if last.1 == kind {
                last.0 = end;
                return;
            }
        }
        spans.push((end, kind));
    }

    /// Recolour the last spans from byte `from` (a key found after its string).
    fn recolour_from(&mut self, from: usize, kind: Kind) {
        let Some(spans) = &mut self.spans else { return };
        let Some(&(end, _)) = spans.last() else {
            return;
        };
        // Drop the spans that start at or after `from`, cut the one that crosses it.
        while let Some(&(last_end, _)) = spans.last() {
            let start = spans.len().checked_sub(2).map_or(0, |i| spans[i].0);
            if start >= from {
                spans.pop();
            } else {
                if last_end > from {
                    spans.last_mut().expect("not empty").0 = from;
                }
                break;
            }
        }
        self.push(end, kind);
    }
}

/// How a language is lexed.
#[derive(Clone, Copy)]
pub enum Lang {
    Code(&'static langs::Spec),
    Markup,
    Markdown,
    Css { scss: bool },
}

impl Lang {
    /// Lexer for a language id (`languages.rs`), if codix colours it.
    pub fn of(language: &str) -> Option<Lang> {
        Some(match language {
            "html" | "xml" | "vue" | "svelte" => Lang::Markup,
            "markdown" => Lang::Markdown,
            "css" => Lang::Css { scss: false },
            "scss" => Lang::Css { scss: true },
            id => Lang::Code(langs::spec(id)?),
        })
    }

    /// Colour one line (without its line break), starting in `state`; returns the state
    /// at the start of the next line. With `out` inactive, only the state is computed.
    pub fn lex(self, line: &str, state: State, out: &mut Out) -> State {
        match self {
            Lang::Code(spec) => code::lex(spec, line, state, out),
            Lang::Markup => markup::html(line, state, out),
            Lang::Markdown => markup::markdown(line, state, out),
            Lang::Css { scss } => markup::css(scss, line, state, out),
        }
    }
}

/// Lines longer than this are drawn plain (minified files) and keep the state they
/// start with.
const MAX_LINE_BYTES: usize = 20_000;

/// Colours of a document: the language's lexer and the cached line states.
pub struct Highlighter {
    lang: Option<Lang>,
    /// State at the start of each line; `states[..valid]` is known to be right.
    states: Vec<State>,
    valid: usize,
    /// Last line changed by the edits since the states were brought up to date: past it,
    /// a state equal to the cached one means the rest of the cache is right again.
    dirty_end: usize,
}

impl Highlighter {
    pub fn new(language: Option<&str>) -> Self {
        Self {
            lang: language.and_then(Lang::of),
            states: vec![State::default()],
            valid: 1,
            dirty_end: 0,
        }
    }

    pub fn has_language(&self) -> bool {
        self.lang.is_some()
    }

    /// `removed` line breaks were replaced by `inserted` ones, starting on `line`.
    pub fn edited(&mut self, line: usize, removed: usize, inserted: usize) {
        let from = (line + 1).min(self.states.len());
        let to = (line + 1 + removed).min(self.states.len());
        self.states
            .splice(from..to, std::iter::repeat_n(State::default(), inserted));
        if self.valid > line + 1 {
            self.valid = line + 1;
        }
        if self.dirty_end > line + removed {
            self.dirty_end = self.dirty_end - removed + inserted;
        } else if self.dirty_end > line {
            self.dirty_end = line;
        }
        self.dirty_end = self.dirty_end.max(line + inserted);
    }

    /// Something changed from `line` on, without knowing what (undo, redo).
    pub fn reset_from(&mut self, line: usize) {
        self.valid = self.valid.min(line + 1);
        self.states.truncate(self.valid);
        self.dirty_end = 0;
    }

    /// Spans of a line, or `false` (and nothing) if the document is not coloured.
    pub fn spans(&mut self, rope: &Rope, line: usize, out: &mut Vec<Span>) -> bool {
        out.clear();
        let Some(lang) = self.lang else { return false };
        if line >= rope.len_lines() {
            return false;
        }
        self.ensure(rope, lang, line);
        let text = line_text(rope, line);
        if text.len() > MAX_LINE_BYTES {
            return false;
        }
        lang.lex(&text, self.states[line], &mut Out { spans: Some(out) });
        true
    }

    /// Bring `states[..=line]` up to date.
    fn ensure(&mut self, rope: &Rope, lang: Lang, line: usize) {
        while self.valid <= line {
            let k = self.valid;
            let prev = self.states[k - 1];
            let text = line_text(rope, k - 1);
            let next = if text.len() > MAX_LINE_BYTES {
                prev
            } else {
                lang.lex(&text, prev, &mut Out { spans: None })
            };
            if k < self.states.len() {
                if k > self.dirty_end && self.states[k] == next {
                    self.valid = self.states.len();
                    self.dirty_end = 0;
                    continue;
                }
                self.states[k] = next;
            } else {
                self.states.push(next);
            }
            self.valid = k + 1;
        }
    }
}

/// Text of a line without its line break.
pub fn line_text(rope: &Rope, line: usize) -> Cow<'_, str> {
    let slice = rope.line(line);
    let text: Cow<str> = match slice.as_str() {
        Some(s) => Cow::Borrowed(s),
        None => Cow::Owned(slice.to_string()),
    };
    match text {
        Cow::Borrowed(s) => Cow::Borrowed(s.strip_suffix('\n').unwrap_or(s)),
        Cow::Owned(mut s) => {
            if s.ends_with('\n') {
                s.pop();
            }
            Cow::Owned(s)
        }
    }
}

#[cfg(test)]
mod tests;
