//! Lexers for markup and style sheets: HTML/XML (also Vue and Svelte files), Markdown,
//! CSS and SCSS.

use super::{Kind, Mode, Out, State};

fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '-' | '_' | ':' | '.')
}

/// Byte length of the name at the start of `s` (`pred` decides its characters).
fn name_len(s: &str, pred: impl Fn(char) -> bool) -> usize {
    s.find(|c: char| !pred(c)).unwrap_or(s.len())
}

// ── HTML and XML ───────────────────────────────────────────────────────────

pub fn html(s: &str, state: State, out: &mut Out) -> State {
    let mut mode = state.mode;
    let mut i = 0;
    while i < s.len() {
        let rest = &s[i..];
        match mode {
            Mode::Comment(_) => match rest.find("-->") {
                Some(e) => {
                    i += e + 3;
                    out.push(i, Kind::Comment);
                    mode = Mode::Normal;
                }
                None => {
                    out.push(s.len(), Kind::Comment);
                    return State {
                        mode,
                        ..State::default()
                    };
                }
            },
            Mode::TagStr(n) => {
                let quote = if n == 0 { '"' } else { '\'' };
                match rest.find(quote) {
                    Some(e) => {
                        i += e + 1;
                        out.push(i, Kind::String);
                        mode = Mode::Tag;
                    }
                    None => {
                        out.push(s.len(), Kind::String);
                        return State {
                            mode,
                            ..State::default()
                        };
                    }
                }
            }
            Mode::Tag => {
                let c = rest.chars().next().unwrap_or(' ');
                if rest.starts_with("/>") || c == '>' {
                    i += if c == '>' { 1 } else { 2 };
                    out.push(i, Kind::Text);
                    mode = Mode::Normal;
                } else if c == '"' || c == '\'' {
                    i += 1;
                    out.push(i, Kind::String);
                    mode = Mode::TagStr(u8::from(c == '\''));
                } else if c.is_alphabetic() || matches!(c, '@' | ':' | '_' | '#') {
                    // Attribute names, with Vue's `@click` and `:prop`.
                    let len = name_len(&rest[c.len_utf8()..], |c| is_name_char(c) || c == '@')
                        + c.len_utf8();
                    i += len;
                    out.push(i, Kind::Property);
                } else {
                    i += c.len_utf8();
                    out.push(i, Kind::Text);
                }
            }
            _ => {
                if rest.starts_with("<!--") {
                    i += 4;
                    out.push(i, Kind::Comment);
                    mode = Mode::Comment(1);
                    continue;
                }
                let after = rest.strip_prefix('<').unwrap_or("");
                let opener = if after.starts_with(['/', '!', '?']) {
                    2
                } else {
                    1
                };
                if rest.starts_with('<') && rest[opener..].starts_with(char::is_alphabetic) {
                    i += opener;
                    out.push(i, Kind::Text);
                    let len = name_len(&s[i..], is_name_char);
                    i += len;
                    let kind = if opener == 2 && !after.starts_with('/') {
                        Kind::Meta // <!DOCTYPE>, <?xml?>
                    } else {
                        Kind::Tag
                    };
                    out.push(i, kind);
                    mode = Mode::Tag;
                    continue;
                }
                if rest.starts_with('&')
                    && let Some(e) = rest[1..].find(';')
                    && e <= 10
                    && rest[1..1 + e]
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '#')
                {
                    i += e + 2;
                    out.push(i, Kind::Escape);
                    continue;
                }
                let first = rest.chars().next().map_or(1, char::len_utf8);
                let next = rest[first..]
                    .find(['<', '&'])
                    .map_or(s.len(), |e| i + first + e);
                i = next;
                out.push(i, Kind::Text);
            }
        }
    }
    State {
        mode,
        ..State::default()
    }
}

// ── Markdown ───────────────────────────────────────────────────────────────

pub fn markdown(s: &str, state: State, out: &mut Out) -> State {
    let trimmed = s.trim_start();
    let indent = s.len() - trimmed.len();
    let fence = indent <= 3 && (trimmed.starts_with("```") || trimmed.starts_with("~~~"));
    if state.mode == Mode::Fence {
        out.push(s.len(), Kind::String);
        return if fence { State::default() } else { state };
    }
    if fence {
        out.push(s.len(), Kind::String);
        return State {
            mode: Mode::Fence,
            depth: 0,
        };
    }
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if indent <= 3
        && (1..=6).contains(&hashes)
        && (trimmed.len() == hashes || trimmed[hashes..].starts_with(' '))
    {
        out.push(s.len(), Kind::Heading);
        return State::default();
    }
    if trimmed.starts_with('>') {
        out.push(s.len(), Kind::Comment);
        return State::default();
    }
    out.push(indent, Kind::Text);
    let mut i = indent;
    let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
    let marker = if trimmed.starts_with(['-', '*', '+']) && trimmed[1..].starts_with(' ') {
        1
    } else if digits > 0 && trimmed[digits..].starts_with(['.', ')']) {
        digits + 1
    } else {
        0
    };
    if marker > 0 {
        i += marker;
        out.push(i, Kind::Keyword);
    }
    while i < s.len() {
        let rest = &s[i..];
        let c = rest.chars().next().unwrap_or(' ');
        if c == '`'
            && let Some(e) = rest[1..].find('`')
        {
            i += e + 2;
            out.push(i, Kind::String);
            continue;
        }
        if (rest.starts_with("**") || rest.starts_with("__"))
            && let Some(e) = rest[2..].find(&rest[..2])
            && e > 0
        {
            i += e + 4;
            out.push(i, Kind::Keyword);
            continue;
        }
        if c == '['
            && let Some(e) = rest.find("](")
            && let Some(close) = rest[e..].find(')')
        {
            out.push(i + e + 1, Kind::Function);
            i += e + close + 1;
            out.push(i, Kind::Property);
            continue;
        }
        let first = c.len_utf8();
        let next = rest[first..]
            .find(['`', '*', '_', '['])
            .map_or(s.len(), |e| i + first + e);
        i = next;
        out.push(i, Kind::Text);
    }
    State::default()
}

// ── CSS and SCSS ───────────────────────────────────────────────────────────

pub fn css(scss: bool, s: &str, state: State, out: &mut Out) -> State {
    let mut depth = state.depth;
    let mut i = 0;
    if let Mode::Comment(_) = state.mode {
        match s.find("*/") {
            Some(e) => {
                i = e + 2;
                out.push(i, Kind::Comment);
            }
            None => {
                out.push(s.len(), Kind::Comment);
                return state;
            }
        }
    }
    while i < s.len() {
        let rest = &s[i..];
        let c = rest.chars().next().unwrap_or(' ');
        let next = rest[c.len_utf8()..].chars().next();
        // Selectors are outside blocks, and inside them before a nested `{` (SCSS).
        let selector = depth == 0 || {
            let line = &rest[..rest.find(';').unwrap_or(rest.len())];
            line.contains('{')
        };
        let start = i;
        let kind = if c == ' ' || c == '\t' {
            i += rest.len() - rest.trim_start().len();
            Kind::Text
        } else if let Some(body) = rest.strip_prefix("/*") {
            match body.find("*/") {
                Some(e) => {
                    i += e + 4;
                    Kind::Comment
                }
                None => {
                    out.push(s.len(), Kind::Comment);
                    return State {
                        mode: Mode::Comment(1),
                        depth,
                    };
                }
            }
        } else if scss && rest.starts_with("//") {
            i = s.len();
            Kind::Comment
        } else if c == '"' || c == '\'' {
            let mut escaped = false;
            let close = rest[1..].char_indices().find(|&(_, ch)| {
                let end = ch == c && !escaped;
                escaped = ch == '\\' && !escaped;
                end
            });
            i = close.map_or(s.len(), |(k, _)| i + 1 + k + 1);
            Kind::String
        } else if c == '{' {
            depth = depth.saturating_add(1);
            i += 1;
            Kind::Text
        } else if c == '}' {
            depth = depth.saturating_sub(1);
            i += 1;
            Kind::Text
        } else if c == '@' && next.is_some_and(char::is_alphabetic) {
            i += 1 + name_len(&rest[1..], css_name);
            Kind::Keyword
        } else if (c == '$' && scss) || rest.starts_with("--") {
            i += 1 + name_len(&rest[1..], css_name);
            Kind::Variable
        } else if c == '#' && next.is_some_and(css_name) {
            i += 1 + name_len(&rest[1..], css_name);
            if selector {
                Kind::Constant
            } else {
                Kind::Number // colours
            }
        } else if c.is_ascii_digit()
            || (matches!(c, '.' | '-') && next.is_some_and(|n| n.is_ascii_digit()))
        {
            i += 1 + name_len(&rest[1..], |c| {
                c.is_ascii_alphanumeric() || c == '.' || c == '%'
            });
            Kind::Number
        } else if c == '.' && selector && next.is_some_and(css_name) {
            i += 1 + name_len(&rest[1..], css_name);
            Kind::Type
        } else if c == ':' && selector && next.is_some_and(|n| n == ':' || n.is_alphabetic()) {
            let colons = if next == Some(':') { 2 } else { 1 };
            i += colons + name_len(&rest[colons..], css_name);
            Kind::Meta
        } else if c == '&' || rest.starts_with("!important") {
            i += if c == '&' { 1 } else { 10 };
            Kind::Keyword
        } else if css_name(c) {
            let len = name_len(rest, css_name);
            i += len;
            let after = rest[len..].trim_start();
            if after.starts_with('(') {
                Kind::Function
            } else if selector {
                Kind::Tag
            } else if after.starts_with(':') {
                Kind::Property
            } else {
                Kind::Constant
            }
        } else {
            i += c.len_utf8();
            Kind::Text
        };
        debug_assert!(i > start);
        out.push(i, kind);
    }
    State {
        mode: Mode::Normal,
        depth,
    }
}

fn css_name(c: char) -> bool {
    c.is_alphanumeric() || c == '-' || c == '_'
}
