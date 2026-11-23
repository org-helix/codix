//! Lexer for programming and data languages, driven by a [`Spec`].

use super::langs::{FUNCTION_INTRO, Keys, Meta, Quote, Spec, TYPE_INTRO};
use super::{Kind, Mode, Out, State};

pub fn lex(spec: &Spec, s: &str, state: State, out: &mut Out) -> State {
    let mut i = 0;
    match state.mode {
        Mode::Comment(depth) => {
            let (end, open) = block_comment(spec, s, 0, depth);
            out.push(end, Kind::Comment);
            if let Some(depth) = open {
                return State {
                    mode: Mode::Comment(depth),
                    ..state
                };
            }
            i = end;
        }
        Mode::Str(n) => {
            let Some(quote) = spec.quotes.get(n as usize) else {
                return State::default();
            };
            let (end, closed) = string_body(quote, s, 0, out);
            if !closed {
                return state;
            }
            i = end;
        }
        Mode::RawStr(hashes) => match raw_end(s, 0, hashes) {
            Some(end) => {
                out.push(end, Kind::String);
                i = end;
            }
            None => {
                out.push(s.len(), Kind::String);
                return state;
            }
        },
        _ => {}
    }
    Lexer {
        spec,
        s,
        i,
        out,
        prev: [0, 0],
        intro: None,
        line_start: i == 0,
        include: false,
    }
    .run()
}

struct Lexer<'s, 'o, 'a> {
    spec: &'s Spec,
    s: &'s str,
    i: usize,
    out: &'o mut Out<'a>,
    /// Last two punctuation bytes since the last word (`.` or `->` make a property).
    prev: [u8; 2],
    /// The previous word was `fn`/`class`…: what the next name is.
    intro: Option<Kind>,
    /// Only blanks so far on this line.
    line_start: bool,
    /// After `#include`: `<file>` is a string.
    include: bool,
}

impl Lexer<'_, '_, '_> {
    fn run(mut self) -> State {
        let spec = self.spec;
        let s = self.s;
        let b = s.as_bytes();
        while self.i < s.len() {
            let i = self.i;
            let rest = &s[i..];
            let c = rest.chars().next().unwrap_or(' ');
            if c == ' ' || c == '\t' {
                let end = i + rest.len() - rest.trim_start_matches([' ', '\t']).len();
                self.emit(end, Kind::Text);
                continue;
            }
            // Variables first: `$#` in a shell is not a comment.
            if !spec.sigils.is_empty()
                && spec.sigils.contains(&b[i])
                && let Some(end) = sigil_end(s, i)
            {
                self.word(end, Kind::Variable);
                continue;
            }
            if let Some((open, _)) = spec.block_comment
                && rest.starts_with(open)
            {
                let (end, still_open) = block_comment(spec, s, i + open.len(), 1);
                self.emit(end, Kind::Comment);
                if let Some(depth) = still_open {
                    return State {
                        mode: Mode::Comment(depth),
                        depth: 0,
                    };
                }
                continue;
            }
            if spec.line_comments.iter().any(|p| rest.starts_with(p)) {
                self.emit(s.len(), Kind::Comment);
                break;
            }
            if let Some(end) = self.meta(c, rest) {
                self.word(end, Kind::Meta);
                continue;
            }
            if self.include && c == '<' {
                let end = rest.find('>').map_or(s.len(), |e| i + e + 1);
                self.word(end, Kind::String);
                continue;
            }
            if spec.table_headers && self.line_start && c == '[' {
                let end = rest.rfind(']').map_or(s.len(), |e| i + e + 1);
                self.word(end, Kind::Type);
                continue;
            }
            if let Some(n) = quote_at(spec, rest) {
                if let Some(state) = self.string(n, i) {
                    return state;
                }
                continue;
            }
            if spec.lifetimes && c == '\'' {
                self.quote_or_lifetime(rest);
                continue;
            }
            if c.is_ascii_digit() || (c == '.' && b.get(i + 1).is_some_and(u8::is_ascii_digit)) {
                let end = number_end(s, i);
                self.word(end, Kind::Number);
                continue;
            }
            if spec.symbols
                && c == ':'
                && self.prev[0] != b':'
                && rest[1..].starts_with(is_name_start)
            {
                let end = name_end(spec, s, i + 1);
                self.word(end, Kind::Constant);
                continue;
            }
            if is_name_start(c) {
                if let Some(state) = self.name() {
                    return state;
                }
                continue;
            }
            // Punctuation and operators.
            let end = i + c.len_utf8();
            if c.is_ascii() {
                self.prev = [b[i], self.prev[0]];
            }
            self.intro = None;
            self.line_start = false;
            self.emit(end, Kind::Text);
        }
        State::default()
    }

    fn emit(&mut self, end: usize, kind: Kind) {
        self.out.push(end, kind);
        self.i = end;
    }

    /// A token that is not punctuation.
    fn word(&mut self, end: usize, kind: Kind) {
        self.emit(end, kind);
        self.prev = [0, 0];
        self.intro = None;
        self.line_start = false;
    }

    /// End of an attribute, decorator or preprocessor word starting here.
    fn meta(&mut self, c: char, rest: &str) -> Option<usize> {
        let i = self.i;
        match self.spec.meta {
            Meta::Hash if c == '#' && self.line_start => {
                let after = rest[1..].trim_start();
                let start = rest.len() - after.len();
                let len = after
                    .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    .unwrap_or(after.len());
                self.include = matches!(&after[..len], "include" | "import");
                Some(i + start + len)
            }
            Meta::RustAttr if rest.starts_with("#[") || rest.starts_with("#![") => {
                let mut depth = 0;
                for (k, ch) in rest.char_indices() {
                    match ch {
                        '[' => depth += 1,
                        ']' => {
                            depth -= 1;
                            if depth == 0 {
                                return Some(i + k + 1);
                            }
                        }
                        _ => {}
                    }
                }
                Some(self.s.len())
            }
            Meta::At if c == '@' && rest[1..].starts_with(is_name_start) => {
                let mut end = i + 1;
                loop {
                    end = name_end(self.spec, self.s, end);
                    // Dotted decorators: `@app.route`.
                    if self.s[end..].starts_with('.')
                        && self.s[end + 1..].starts_with(is_name_start)
                    {
                        end += 1;
                    } else {
                        break;
                    }
                }
                Some(end)
            }
            _ => None,
        }
    }

    /// A string starting at `start` whose quote is `spec.quotes[n]` at `self.i`.
    fn string(&mut self, n: usize, start: usize) -> Option<State> {
        let quote = &self.spec.quotes[n];
        let body = self.i + quote.open.len();
        self.out.push(body, Kind::String);
        let (end, closed) = string_body(quote, self.s, body, self.out);
        self.i = end;
        self.prev = [0, 0];
        self.intro = None;
        self.line_start = false;
        if !closed {
            return quote.multiline.then_some(State {
                mode: Mode::Str(n as u8),
                depth: 0,
            });
        }
        // `"key": value`
        if self.spec.keys == Keys::Colon && self.s[end..].trim_start().starts_with(':') {
            self.out.recolour_from(start, Kind::Property);
        }
        None
    }

    /// Rust: `'x'` and `'\n'` are characters, `'a` a lifetime.
    fn quote_or_lifetime(&mut self, rest: &str) {
        let i = self.i;
        let mut chars = rest.char_indices().skip(1);
        let Some((_, first)) = chars.next() else {
            return self.emit(i + 1, Kind::Text);
        };
        if first == '\\' {
            // Skip the escaped character, so that `'\''` ends at the last quote.
            let skip = 2 + rest[2..].chars().next().map_or(0, char::len_utf8);
            let end = rest[skip..]
                .find('\'')
                .map_or(self.s.len(), |e| i + skip + e + 1);
            self.out.push(i + 1, Kind::String);
            self.out
                .push(end.saturating_sub(1).max(i + 1), Kind::Escape);
            return self.word(end, Kind::String);
        }
        if let Some((k, '\'')) = chars.next() {
            return self.word(i + k + 1, Kind::String);
        }
        if is_name_start(first) {
            let end = name_end(self.spec, self.s, i + 1);
            return self.word(end, Kind::Meta);
        }
        self.emit(i + 1, Kind::Text)
    }

    /// A name, or a string with a prefix (`f"…"`, `r#"…"#`).
    fn name(&mut self) -> Option<State> {
        let spec = self.spec;
        let s = self.s;
        let i = self.i;
        let end = name_end(spec, s, i);
        let word = &s[i..end];
        let after = &s[end..];
        // String prefixes.
        if spec.raw_strings
            && matches!(word, "r" | "br" | "cr")
            && (after.starts_with('"') || after.starts_with("#"))
        {
            let hashes = after.bytes().take_while(|&b| b == b'#').count();
            if after[hashes..].starts_with('"') {
                let body = end + hashes + 1;
                return match raw_end(s, body, hashes as u8) {
                    Some(close) => {
                        self.word(close, Kind::String);
                        None
                    }
                    None => {
                        self.word(s.len(), Kind::String);
                        Some(State {
                            mode: Mode::RawStr(hashes as u8),
                            depth: 0,
                        })
                    }
                };
            }
        }
        if !spec.string_prefixes.is_empty()
            && let Some(n) = quote_at(spec, after)
            && spec
                .string_prefixes
                .iter()
                .any(|p| p.eq_ignore_ascii_case(word))
        {
            self.out.push(end, Kind::String);
            self.i = end;
            return self.string(n, i);
        }
        if !self.out.active() {
            // Only the end state is wanted: names do not change it.
            self.i = end;
            self.line_start = false;
            return None;
        }
        let kind = self.classify(word, after);
        let intro = self.keyword_intro(word, kind);
        let end = if kind == Kind::Meta && after.starts_with('!') {
            end + 1
        } else {
            end
        };
        self.word(end, kind);
        self.intro = intro;
        None
    }

    fn classify(&self, word: &str, after: &str) -> Kind {
        let spec = self.spec;
        let listed = |list: &[&str]| {
            if spec.ignore_case {
                list.iter().any(|k| k.eq_ignore_ascii_case(word))
            } else {
                list.contains(&word)
            }
        };
        if listed(spec.keywords) {
            return Kind::Keyword;
        }
        if listed(spec.constants) {
            return Kind::Constant;
        }
        if let Some(kind) = self.intro {
            return kind;
        }
        if spec.bang_macros && after.starts_with('!') && !after.starts_with("!=") {
            return Kind::Meta;
        }
        let first_upper = word.starts_with(|c: char| c.is_uppercase());
        let shouting = !spec.ignore_case
            && word.len() > 1
            && first_upper
            && !word.chars().any(char::is_lowercase);
        if shouting {
            return Kind::Constant;
        }
        let after_dot = (self.prev[0] == b'.' && self.prev[1] != b'.')
            || (self.spec.arrow_members && self.prev == *b">-");
        if after.starts_with('(') || after.starts_with("::<") {
            return if first_upper && spec.caps_are_types && !spec.pascal_methods && !after_dot {
                Kind::Type
            } else {
                Kind::Function
            };
        }
        if after_dot {
            return Kind::Property;
        }
        if listed(spec.types) || (first_upper && spec.caps_are_types) {
            return Kind::Type;
        }
        if spec.dash_in_names && word.contains('-') && first_upper {
            return Kind::Function;
        }
        match spec.keys {
            // `key: value`, not `http://` or `a::b`.
            Keys::Colon
                if after.starts_with(':')
                    && (after.len() == 1 || after[1..].starts_with([' ', '\t'])) =>
            {
                Kind::Property
            }
            Keys::Equals => {
                let rest = after.trim_start();
                if (rest.starts_with('=') && !rest.starts_with("==")) || rest.starts_with('.') {
                    Kind::Property
                } else {
                    spec.bare
                }
            }
            _ => spec.bare,
        }
    }

    /// After `fn`, `class`…, what the next name is.
    fn keyword_intro(&self, word: &str, kind: Kind) -> Option<Kind> {
        if kind != Kind::Keyword {
            return None;
        }
        let word = word.to_ascii_lowercase();
        if FUNCTION_INTRO.contains(&word.as_str()) {
            Some(Kind::Function)
        } else if TYPE_INTRO.contains(&word.as_str()) {
            Some(Kind::Type)
        } else {
            None
        }
    }
}

fn is_name_start(c: char) -> bool {
    c == '_' || c.is_alphabetic()
}

fn is_name_char(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}

/// End of the name starting at `from`.
fn name_end(spec: &Spec, s: &str, from: usize) -> usize {
    let mut end = from;
    let mut chars = s[from..].char_indices().peekable();
    while let Some((k, c)) = chars.next() {
        let inner_dash = spec.dash_in_names
            && c == '-'
            && end > from
            && chars.peek().is_some_and(|&(_, n)| is_name_char(n));
        if is_name_char(c) || inner_dash {
            end = from + k + c.len_utf8();
        } else if c == '?' && end > from && s[from..end] == *"defined" {
            end = from + k + 1; // Ruby `defined?`
        } else {
            break;
        }
    }
    end
}

/// End of `$name`, `${…}`, `$(…)`, `$1`, `$?`… starting at `from`, if it is one.
fn sigil_end(s: &str, from: usize) -> Option<usize> {
    let rest = &s[from + 1..];
    let c = rest.chars().next()?;
    match c {
        '{' | '(' => {
            let close = if c == '{' { '}' } else { ')' };
            Some(rest.find(close).map_or(s.len(), |e| from + 1 + e + 1))
        }
        c if is_name_char(c) => {
            let len = rest.find(|c: char| !is_name_char(c)).unwrap_or(rest.len());
            Some(from + 1 + len)
        }
        '?' | '#' | '@' | '!' | '$' | '*' | '-' if s.as_bytes()[from] == b'$' => Some(from + 2),
        _ => None,
    }
}

/// Which quote of the language opens here.
fn quote_at(spec: &Spec, rest: &str) -> Option<usize> {
    spec.quotes.iter().position(|q| rest.starts_with(q.open))
}

/// From inside a string at `from`: its end, and whether it was closed on this line.
fn string_body(quote: &Quote, s: &str, from: usize, out: &mut Out) -> (usize, bool) {
    let b = s.as_bytes();
    let mut j = from;
    while j < s.len() {
        if quote.escapes && b[j] == b'\\' {
            out.push(j, Kind::String);
            let next = s[j + 1..].chars().next().map_or(0, char::len_utf8);
            j += 1 + next;
            out.push(j, Kind::Escape);
            continue;
        }
        if s[j..].starts_with(quote.close) {
            let end = j + quote.close.len();
            out.push(end, Kind::String);
            return (end, true);
        }
        j += s[j..].chars().next().map_or(1, char::len_utf8);
    }
    out.push(s.len(), Kind::String);
    (s.len(), false)
}

/// End of a block comment whose body starts at `from`, or the depth still open at the
/// end of the line.
fn block_comment(spec: &Spec, s: &str, from: usize, mut depth: u8) -> (usize, Option<u8>) {
    let Some((open, close)) = spec.block_comment else {
        return (s.len(), None);
    };
    let mut j = from;
    while j < s.len() {
        let rest = &s[j..];
        if rest.starts_with(close) {
            depth -= 1;
            j += close.len();
            if depth == 0 {
                return (j, None);
            }
        } else if spec.nested_comments && rest.starts_with(open) {
            depth = depth.saturating_add(1);
            j += open.len();
        } else {
            j += rest.chars().next().map_or(1, char::len_utf8);
        }
    }
    (s.len(), Some(depth))
}

/// End of a Rust raw string (`"` and `hashes` × `#`) after `from`.
fn raw_end(s: &str, from: usize, hashes: u8) -> Option<usize> {
    let mut close = String::from("\"");
    close.extend(std::iter::repeat_n('#', hashes as usize));
    s[from..].find(&close).map(|e| from + e + close.len())
}

fn number_end(s: &str, from: usize) -> usize {
    let b = s.as_bytes();
    let hex = s[from..].starts_with("0x") || s[from..].starts_with("0X");
    let mut j = from;
    while j < b.len() {
        let c = b[j];
        let exponent_sign = (c == b'+' || c == b'-')
            && !hex
            && j > from
            && matches!(b[j - 1], b'e' | b'E')
            && b.get(j + 1).is_some_and(u8::is_ascii_digit);
        if c.is_ascii_alphanumeric()
            || c == b'_'
            || (c == b'.' && b.get(j + 1).is_some_and(u8::is_ascii_digit))
            || exponent_sign
        {
            j += 1;
        } else {
            break;
        }
    }
    j.max(from + 1)
}
