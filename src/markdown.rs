//! Markdown preview: a small parser for the common subset of CommonMark and GitHub
//! Markdown (headings, paragraphs, emphasis, code, links, lists, quotes, rules, tables)
//! and its view, drawn with the theme's colours and type.
//!
//! Also: reference links, footnotes, table alignment, heading anchors, the common
//! inline HTML tags and entities. No crate: the subset fits in this file, and the code
//! blocks reuse codix's own syntax colouring. shortcut: images show as links and other
//! HTML tags are dropped (their text stays); move to pulldown-cmark if that is not enough.

use crate::i18n::tr;
use crate::theme::{self, pal};
use eframe::egui::{
    self, Color32, CursorIcon, FontFamily, FontId, Label, RichText, Sense, Stroke, TextFormat, Ui,
    text::LayoutJob, vec2,
};
use lucide_icons::Icon;
use std::collections::HashMap;
use std::sync::Arc;

/// How a Markdown file is shown in its tab.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum View {
    #[default]
    Source,
    Preview,
    /// Source and preview side by side.
    Side,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Block {
    Heading(u8, String),
    Paragraph(String),
    Code {
        lang: String,
        text: String,
    },
    Quote(Vec<Block>),
    /// `start` is the first number of an ordered list.
    List {
        start: Option<u64>,
        items: Vec<Vec<Block>>,
    },
    Rule,
    Table {
        head: Vec<String>,
        align: Vec<Align>,
        rows: Vec<Vec<String>>,
    },
}

/// Alignment of a table column, from its `:--`, `:-:` or `--:` delimiter.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// A parsed document.
#[derive(Clone, Default, Debug)]
pub struct Doc {
    pub blocks: Vec<Block>,
    /// First source line of each block of `blocks`, to follow the editor's scrolling.
    pub lines: Vec<usize>,
    /// `[label]: url` definitions, by normalised label.
    pub refs: HashMap<String, String>,
    /// `[^id]: text` footnotes, in the order they are defined.
    pub notes: Vec<(String, Vec<Block>)>,
}

/// `[Label]` and `[label]` are the same reference.
fn normalise(label: &str) -> String {
    label
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// `[label]: rest` at the start of a line.
fn definition(t: &str) -> Option<(&str, &str)> {
    let close = t.strip_prefix('[')?.find(']')? + 1;
    let label = &t[1..close];
    let rest = t[close + 1..].strip_prefix(':')?;
    (!label.trim().is_empty() && !label.contains('[')).then(|| (label, rest.trim()))
}

// ── Blocks ─────────────────────────────────────────────────────────────────

pub fn parse(text: &str) -> Doc {
    let mut lines: Vec<&str> = text.lines().collect();
    let mut doc = Doc::default();
    // Take the definitions out first (outside code fences), leaving blank lines so the
    // line numbers still match the source.
    let mut fence = None;
    let mut i = 0;
    while i < lines.len() {
        let t = lines[i].trim_start();
        let shallow = indent_of(lines[i]) < 4;
        if let Some((c, n)) = fence {
            if shallow && is_fence_close(t.trim_end(), c, n) {
                fence = None;
            }
        } else if let Some((c, n, _)) = fence_open(t).filter(|_| shallow) {
            fence = Some((c, n));
        } else if let Some((label, rest)) = definition(t).filter(|_| shallow) {
            if let Some(id) = label.strip_prefix('^') {
                // The note goes on over the following indented lines.
                let mut body = vec![rest];
                lines[i] = "";
                while i + 1 < lines.len() {
                    let next = lines[i + 1];
                    let more = indent_of(next) >= 4
                        || (next.trim().is_empty()
                            && lines.get(i + 2).is_some_and(|l| indent_of(l) >= 4));
                    if !more {
                        break;
                    }
                    i += 1;
                    body.push(strip_indent(next, 4));
                    lines[i] = "";
                }
                doc.notes
                    .push((id.to_owned(), blocks(&body, 1, &mut Vec::new())));
            } else if !rest.is_empty() {
                let url = match rest.strip_prefix('<') {
                    Some(r) => r.split('>').next().unwrap_or(""),
                    None => rest.split_whitespace().next().unwrap_or(""),
                };
                doc.refs.entry(normalise(label)).or_insert(url.to_owned());
                lines[i] = "";
            }
        }
        i += 1;
    }
    doc.blocks = blocks(&lines, 0, &mut doc.lines);
    doc
}

/// Deepest nesting of quotes, lists, links and emphasis; deeper markers stay text, so
/// `>>>>…` a hundred thousand times cannot overflow the stack.
const MAX_DEPTH: usize = 32;

/// Width of the leading whitespace, a tab counting 4.
fn indent_of(line: &str) -> usize {
    let mut n = 0;
    for c in line.chars() {
        match c {
            ' ' => n += 1,
            '\t' => n += 4,
            _ => break,
        }
    }
    n
}

/// `line` without up to `n` columns of leading whitespace.
fn strip_indent(line: &str, n: usize) -> &str {
    let mut col = 0;
    for (i, c) in line.char_indices() {
        if col >= n || !matches!(c, ' ' | '\t') {
            return &line[i..];
        }
        col += if c == '\t' { 4 } else { 1 };
    }
    ""
}

fn heading(t: &str) -> Option<(u8, String)> {
    let level = t.bytes().take_while(|&b| b == b'#').count();
    let rest = &t[level..];
    if !(1..=6).contains(&level) || !(rest.is_empty() || rest.starts_with([' ', '\t'])) {
        return None;
    }
    let rest = rest.trim();
    // Closing hashes go when a space precedes them: `## Title ##`.
    let without = rest.trim_end_matches('#');
    let text = if without.is_empty() || without.ends_with(' ') {
        without.trim_end()
    } else {
        rest
    };
    Some((level as u8, text.to_owned()))
}

fn is_rule(t: &str) -> bool {
    let mut chars = t.chars().filter(|c| !c.is_whitespace());
    let Some(first) = chars.next() else {
        return false;
    };
    matches!(first, '-' | '*' | '_')
        && t.chars().filter(|c| !c.is_whitespace()).count() >= 3
        && chars.all(|c| c == first)
}

/// The fence character and length, and the language, of an opening code fence.
fn fence_open(t: &str) -> Option<(char, usize, String)> {
    let c = t.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let n = t.chars().take_while(|&x| x == c).count();
    let info = t[n..].trim();
    if n < 3 || (c == '`' && info.contains('`')) {
        return None;
    }
    let lang = info.split_whitespace().next().unwrap_or("").to_owned();
    Some((c, n, lang))
}

fn is_fence_close(t: &str, c: char, n: usize) -> bool {
    let run = t.chars().take_while(|&x| x == c).count();
    run >= n && t[run..].trim().is_empty()
}

struct Marker {
    /// Number of an ordered item; `None` for a bullet.
    number: Option<u64>,
    /// `-`, `*`, `+`, or `.` / `)` after a number: items of one list share it.
    kind: char,
    /// Columns from the marker to the item's text.
    width: usize,
    /// Byte where the item's text starts.
    text: usize,
}

fn list_marker(t: &str) -> Option<Marker> {
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    let (number, kind, len) = if digits > 0 {
        let kind = t[digits..]
            .chars()
            .next()
            .filter(|c| matches!(c, '.' | ')'))?;
        (Some(t[..digits].parse().ok()?), kind, digits + 1)
    } else {
        let kind = t.chars().next().filter(|c| matches!(c, '-' | '*' | '+'))?;
        (None, kind, 1)
    };
    if digits > 9 {
        return None;
    }
    let rest = &t[len..];
    if !rest.is_empty() && !rest.starts_with([' ', '\t']) {
        return None;
    }
    let spaces = indent_of(rest);
    // An empty item, or text indented as code: the text starts one space after.
    let (width, text) = if rest.trim().is_empty() {
        (len + 1, t.len())
    } else if spaces > 4 {
        (len + 1, len + 1)
    } else {
        (len + spaces, t.len() - rest.trim_start().len())
    };
    Some(Marker {
        number,
        kind,
        width,
        text,
    })
}

/// Cells of a table row: `| a | b |` or `a | b`.
fn cells(line: &str) -> Vec<String> {
    let t = line.trim();
    let t = t.strip_prefix('|').unwrap_or(t);
    let t = if t.ends_with('|') && !t.ends_with("\\|") {
        &t[..t.len() - 1]
    } else {
        t
    };
    let mut out = vec![String::new()];
    let mut chars = t.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('|') => out.last_mut().expect("one cell").push('|'),
                Some(n) => {
                    let cell = out.last_mut().expect("one cell");
                    cell.push('\\');
                    cell.push(n);
                }
                None => out.last_mut().expect("one cell").push('\\'),
            },
            '|' => out.push(String::new()),
            c => out.last_mut().expect("one cell").push(c),
        }
    }
    out.iter().map(|c| c.trim().to_owned()).collect()
}

/// The `| --- | :---: |` line under a table's header.
fn is_delimiter_row(line: &str) -> bool {
    line.contains('|')
        && line.contains('-')
        && cells(line).iter().all(|c| {
            let c = c.trim_start_matches(':').trim_end_matches(':');
            !c.is_empty() && c.chars().all(|x| x == '-')
        })
}

fn alignment(cell: &str) -> Align {
    match (cell.starts_with(':'), cell.ends_with(':')) {
        (true, true) => Align::Center,
        (false, true) => Align::Right,
        _ => Align::Left,
    }
}

/// A paragraph's lines as one text: soft breaks become spaces, a line ending in two
/// spaces or `\` keeps its break.
fn join(lines: &[&str]) -> String {
    let mut out = String::new();
    for (i, line) in lines.iter().enumerate() {
        let last = i + 1 == lines.len();
        let trimmed = line.trim_end();
        // `\\` at the end is an escaped backslash, not a break.
        let slash = (trimmed.len() - trimmed.trim_end_matches('\\').len()) % 2 == 1;
        if !last && (line.ends_with("  ") || slash) {
            out.push_str(if slash {
                &trimmed[..trimmed.len() - 1]
            } else {
                trimmed
            });
            out.push('\n');
        } else {
            out.push_str(trimmed);
            if !last {
                out.push(' ');
            }
        }
    }
    out
}

fn flush(para: &mut Vec<&str>, out: &mut Vec<Block>, starts: &mut Vec<usize>, at: usize) {
    if !para.is_empty() {
        out.push(Block::Paragraph(join(para)));
        starts.push(at);
        para.clear();
    }
}

/// The blocks of `lines`; `starts` gets the line each one starts on.
fn blocks(lines: &[&str], depth: usize, starts: &mut Vec<usize>) -> Vec<Block> {
    let mut out = Vec::new();
    let mut para: Vec<&str> = Vec::new();
    let mut para_start = 0;
    // Blocks pushed by the previous turn of the loop started on its first line.
    let mut start = 0;
    let mut i = 0;
    while i < lines.len() {
        starts.resize(out.len(), start);
        start = i;
        let line = lines[i];
        let t = line.trim_start();
        let indent = indent_of(line);
        if t.is_empty() {
            flush(&mut para, &mut out, starts, para_start);
            i += 1;
            continue;
        }
        // Setext headings: a paragraph underlined with `===` or `---`.
        if !para.is_empty() && indent < 4 {
            let s = t.trim_end();
            for (c, level) in [('=', 1), ('-', 2)] {
                if s.chars().all(|x| x == c) {
                    out.push(Block::Heading(level, join(&para)));
                    starts.push(para_start);
                    para.clear();
                    break;
                }
            }
            if para.is_empty() {
                i += 1;
                continue;
            }
        }
        if indent >= 4 {
            if para.is_empty() {
                let mut code = Vec::new();
                while i < lines.len() && (lines[i].trim().is_empty() || indent_of(lines[i]) >= 4) {
                    code.push(strip_indent(lines[i], 4));
                    i += 1;
                }
                while code.last().is_some_and(|l| l.trim().is_empty()) {
                    code.pop();
                }
                out.push(Block::Code {
                    lang: String::new(),
                    text: code.join("\n"),
                });
            } else {
                para.push(t);
                i += 1;
            }
            continue;
        }
        if let Some((c, n, lang)) = fence_open(t) {
            flush(&mut para, &mut out, starts, para_start);
            let mut code = Vec::new();
            i += 1;
            while i < lines.len() {
                if indent_of(lines[i]) < 4 && is_fence_close(lines[i].trim(), c, n) {
                    i += 1;
                    break;
                }
                code.push(strip_indent(lines[i], indent));
                i += 1;
            }
            out.push(Block::Code {
                lang,
                text: code.join("\n"),
            });
            continue;
        }
        if let Some((level, text)) = heading(t) {
            flush(&mut para, &mut out, starts, para_start);
            out.push(Block::Heading(level, text));
            i += 1;
            continue;
        }
        if is_rule(t) {
            flush(&mut para, &mut out, starts, para_start);
            out.push(Block::Rule);
            i += 1;
            continue;
        }
        if depth < MAX_DEPTH && t.starts_with('>') {
            flush(&mut para, &mut out, starts, para_start);
            let mut inner = Vec::new();
            while let Some(rest) = lines.get(i).and_then(|l| l.trim_start().strip_prefix('>')) {
                inner.push(rest.strip_prefix(' ').unwrap_or(rest));
                i += 1;
            }
            out.push(Block::Quote(blocks(&inner, depth + 1, &mut Vec::new())));
            continue;
        }
        if para.is_empty()
            && t.contains('|')
            && lines
                .get(i + 1)
                .is_some_and(|l| is_delimiter_row(l) && cells(l).len() == cells(t).len())
        {
            let head = cells(t);
            let align = cells(lines[i + 1]).iter().map(|c| alignment(c)).collect();
            i += 2;
            let mut rows = Vec::new();
            while let Some(l) = lines
                .get(i)
                .filter(|l| !l.trim().is_empty() && l.contains('|'))
            {
                let mut row = cells(l);
                row.resize(head.len(), String::new());
                rows.push(row);
                i += 1;
            }
            out.push(Block::Table { head, align, rows });
            continue;
        }
        // Only a list starting at 1 may interrupt a paragraph (`2019. was a year` may not).
        if let Some(first) = list_marker(t)
            .filter(|m| depth < MAX_DEPTH && (para.is_empty() || m.number.is_none_or(|n| n == 1)))
        {
            flush(&mut para, &mut out, starts, para_start);
            let start = first.number;
            let kind = first.kind;
            let mut items = Vec::new();
            let (mut marker, mut indent, mut t) = (first, indent, t);
            loop {
                let content = indent + marker.width;
                let mut item = vec![&t[marker.text..]];
                i += 1;
                let mut blank = false;
                while i < lines.len() {
                    let l = lines[i];
                    let ind = indent_of(l);
                    let lt = l.trim_start();
                    if lt.is_empty() {
                        item.push("");
                        blank = true;
                    } else if ind >= content || (ind > indent && list_marker(lt).is_some()) {
                        item.push(strip_indent(l, ind.min(content)));
                        blank = false;
                    } else if !blank && !starts_block(lt) {
                        // Lazy continuation of the item's paragraph.
                        item.push(lt);
                    } else {
                        break;
                    }
                    i += 1;
                }
                while item.last().is_some_and(|l| l.is_empty()) {
                    item.pop();
                }
                items.push(blocks(&item, depth + 1, &mut Vec::new()));
                let next = lines.get(i).and_then(|l| {
                    let lt = l.trim_start();
                    list_marker(lt)
                        .filter(|m| m.kind == kind)
                        .map(|m| (m, indent_of(l), lt))
                });
                match next {
                    Some(n) => (marker, indent, t) = n,
                    None => break,
                }
            }
            out.push(Block::List { start, items });
            continue;
        }
        // HTML comments are not shown.
        if t.starts_with("<!--") {
            flush(&mut para, &mut out, starts, para_start);
            while i < lines.len() && !lines[i].contains("-->") {
                i += 1;
            }
            i += 1;
            continue;
        }
        if para.is_empty() {
            para_start = i;
        }
        para.push(t);
        i += 1;
    }
    starts.resize(out.len(), start);
    flush(&mut para, &mut out, starts, para_start);
    out
}

/// Lines that end a list item's lazy paragraph.
fn starts_block(t: &str) -> bool {
    heading(t).is_some()
        || is_rule(t)
        || fence_open(t).is_some()
        || t.starts_with('>')
        || list_marker(t).is_some()
}

// ── Inline text ────────────────────────────────────────────────────────────

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    /// Footnote numbers.
    pub raised: bool,
    pub link: Option<String>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Span {
    pub text: String,
    pub style: Style,
}

/// Inline text of `doc` (its reference links and footnotes).
pub fn inline(s: &str, doc: &Doc) -> Vec<Span> {
    let mut out = Vec::new();
    walk(s, &Style::default(), &mut out, 0, doc);
    out
}

/// End (exclusive) of the code span whose opening backticks are at the start of `s`.
fn code_span_end(s: &str) -> Option<usize> {
    let n = run(s, '`');
    let mut j = n;
    loop {
        let k = s[j..].find('`')?;
        let m = run(&s[j + k..], '`');
        if m == n {
            return Some(j + k + m);
        }
        j += k + m;
    }
}

/// Value of an HTML attribute: `name="value"`, `name='value'` or `name=value`.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(k) = lower[from..].find(name) {
        let at = from + k;
        from = at + name.len();
        let boundary = lower[..at].ends_with(char::is_whitespace);
        let rest = lower[from..].trim_start();
        if !boundary || !rest.starts_with('=') {
            continue;
        }
        let value = tag[tag.len() - rest.len() + 1..].trim_start();
        return Some(match value.chars().next() {
            Some(q @ ('"' | '\'')) => value[1..].split(q).next().unwrap_or("").to_owned(),
            _ => value
                .split(|c: char| c.is_whitespace() || c == '>' || c == '/')
                .next()
                .unwrap_or("")
                .to_owned(),
        });
    }
    None
}

/// `&amp;`, `&#233;`, `&#x1F600;` at the start of `s`: the character and its length.
fn entity(s: &str) -> Option<(char, usize)> {
    let end = s[..s.len().min(12)].find(';')?;
    let name = &s[1..end];
    let c = match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        "copy" => '©',
        "reg" => '®',
        "trade" => '™',
        "hellip" => '…',
        "mdash" => '—',
        "ndash" => '–',
        "laquo" => '«',
        "raquo" => '»',
        "middot" => '·',
        "times" => '×',
        "rarr" => '→',
        "larr" => '←',
        _ => {
            let n = name.strip_prefix('#')?;
            let code = match n.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => n.parse().ok()?,
            };
            char::from_u32(code)?
        }
    };
    Some((c, end + 1))
}

/// Byte just after `</name>` in `s`, and where that closing tag starts.
fn closing_tag(s: &str, name: &str) -> Option<(usize, usize)> {
    let lower = s.to_ascii_lowercase();
    let close = format!("</{name}");
    let at = lower.find(&close)?;
    let end = at + s[at..].find('>')? + 1;
    Some((at, end))
}

fn push(out: &mut Vec<Span>, text: &str, style: &Style) {
    if text.is_empty() {
        return;
    }
    match out.last_mut() {
        Some(last) if last.style == *style => last.text.push_str(text),
        _ => out.push(Span {
            text: text.to_owned(),
            style: style.clone(),
        }),
    }
}

fn run(s: &str, c: char) -> usize {
    s.chars().take_while(|&x| x == c).count()
}

/// `[label](url)`, `[label][ref]`, `[label][]` or `[label]` (with a `[label]: url`
/// definition) at the start of `s`: the label, the url and the length used.
fn link<'a>(s: &'a str, refs: &HashMap<String, String>) -> Option<(&'a str, String, usize)> {
    let mut depth = 0;
    let mut escaped = false;
    let close = s.char_indices().find_map(|(i, c)| {
        if std::mem::take(&mut escaped) {
            return None;
        }
        match c {
            '\\' => escaped = true,
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        None
    })?;
    let label = &s[1..close];
    let Some(rest) = s[close + 1..].strip_prefix('(') else {
        // A reference: `[label][ref]`, `[label][]`, or `[label]` alone.
        let after = &s[close + 1..];
        let (key, len) = match after
            .strip_prefix('[')
            .and_then(|a| Some((a, a.find(']')?)))
        {
            Some((_, 0)) => (label, close + 3),
            Some((a, e)) => (&a[..e], close + 1 + e + 2),
            None => (label, close + 1),
        };
        let url = refs.get(&normalise(key))?;
        return Some((label, url.clone(), len));
    };
    let mut depth = 1;
    let end = rest.char_indices().find_map(|(i, c)| {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        None
    })?;
    let target = rest[..end].trim();
    // `(<url with spaces> "title")` or `(url "title")`: the title is dropped.
    let url = match target.strip_prefix('<') {
        Some(t) => t.split('>').next().unwrap_or(""),
        None => target.split_whitespace().next().unwrap_or(""),
    };
    Some((&s[1..close], url.to_owned(), close + 2 + end + 1))
}

fn walk(s: &str, style: &Style, out: &mut Vec<Span>, depth: usize, doc: &Doc) {
    let mut text = String::new();
    let mut i = 0;
    while i < s.len() {
        let rest = &s[i..];
        let c = rest.chars().next().expect("not at the end");
        let prev = s[..i].chars().next_back();
        match c {
            '\\' => {
                if let Some(n) = rest[1..].chars().next().filter(char::is_ascii_punctuation) {
                    text.push(n);
                    i += 2;
                    continue;
                }
            }
            '`' => {
                let n = run(rest, '`');
                // The closing run has exactly as many backticks.
                match code_span_end(rest) {
                    Some(end) => {
                        push(out, &text, style);
                        text.clear();
                        let k = end - 2 * n;
                        let code = rest[n..n + k].replace('\n', " ");
                        let code = match code.strip_prefix(' ').and_then(|c| c.strip_suffix(' ')) {
                            Some(inner) if !inner.trim().is_empty() => inner.to_owned(),
                            _ => code,
                        };
                        let st = Style {
                            code: true,
                            ..style.clone()
                        };
                        push(out, &code, &st);
                        i += n + k + n;
                    }
                    None => {
                        text.push_str(&rest[..n]);
                        i += n;
                    }
                }
                continue;
            }
            '*' | '_' | '~' => {
                let n = run(rest, c);
                if let Some(len) = emphasis(s, i, c, n).filter(|_| depth < MAX_DEPTH) {
                    push(out, &text, style);
                    text.clear();
                    let mut st = style.clone();
                    if c == '~' {
                        st.strike = true;
                    } else {
                        st.italic |= n != 2;
                        st.bold |= n >= 2;
                    }
                    walk(&rest[n..n + len], &st, out, depth + 1, doc);
                    i += n + len + n;
                } else {
                    text.push_str(&rest[..n]);
                    i += n;
                }
                continue;
            }
            '[' if rest.starts_with("[^") => {
                // A footnote reference: its number, raised.
                if let Some(end) = rest.find(']')
                    && let Some(k) = doc.notes.iter().position(|(id, _)| *id == rest[2..end])
                {
                    push(out, &text, style);
                    text.clear();
                    let st = Style {
                        raised: true,
                        link: Some(format!("#fn-{}", &rest[2..end])),
                        ..style.clone()
                    };
                    push(out, &(k + 1).to_string(), &st);
                    i += end + 1;
                    continue;
                }
            }
            '!' | '[' => {
                let at = usize::from(c == '!');
                if depth < MAX_DEPTH
                    && rest[at..].starts_with('[')
                    && let Some((label, url, len)) = link(&rest[at..], &doc.refs)
                {
                    push(out, &text, style);
                    text.clear();
                    let st = Style {
                        link: Some(url.clone()),
                        ..style.clone()
                    };
                    match label.is_empty() {
                        true => push(out, &url, &st),
                        false => walk(label, &st, out, depth + 1, doc),
                    }
                    i += at + len;
                    continue;
                }
            }
            '&' => {
                if let Some((ch, len)) = entity(rest) {
                    text.push(ch);
                    i += len;
                    continue;
                }
            }
            '<' if rest.starts_with("<!--") => {
                i += rest.find("-->").map_or(rest.len(), |e| e + 3);
                continue;
            }
            '<' => {
                if let Some(end) = rest.find('>') {
                    let url = &rest[1..end];
                    let tag = &rest[..=end];
                    let name: String = url
                        .trim_start_matches('/')
                        .chars()
                        .take_while(char::is_ascii_alphanumeric)
                        .collect::<String>()
                        .to_ascii_lowercase();
                    let starts_tag = url
                        .trim_start_matches('/')
                        .starts_with(|c: char| c.is_ascii_alphabetic());
                    if starts_tag && !is_url(url) {
                        push(out, &text, style);
                        text.clear();
                        i += end + 1;
                        if url.starts_with('/') {
                            continue; // A closing tag without its opening one.
                        }
                        let mut st = style.clone();
                        match name.as_str() {
                            "br" => {
                                text.push('\n');
                                // The source's line break after `<br>` is not a space.
                                i = s.len() - s[i..].trim_start().len();
                            }
                            "img" => {
                                let src = attribute(tag, "src").unwrap_or_default();
                                let alt = attribute(tag, "alt").filter(|a| !a.is_empty());
                                st.link = Some(src.clone());
                                push(out, &alt.unwrap_or(src), &st);
                            }
                            _ => {
                                match name.as_str() {
                                    "b" | "strong" => st.bold = true,
                                    "i" | "em" => st.italic = true,
                                    "s" | "del" | "strike" => st.strike = true,
                                    "code" | "kbd" | "tt" | "samp" => st.code = true,
                                    "sup" => st.raised = true,
                                    "a" => st.link = attribute(tag, "href").or(st.link),
                                    // Other tags (p, div, details…) only hold text.
                                    _ => continue,
                                }
                                if let Some((close, after)) = closing_tag(&s[i..], &name)
                                    && depth < MAX_DEPTH
                                {
                                    walk(&s[i..i + close], &st, out, depth + 1, doc);
                                    i += after;
                                }
                            }
                        }
                        continue;
                    }
                    if is_url(url) && !url.contains(char::is_whitespace) {
                        push(out, &text, style);
                        text.clear();
                        let st = Style {
                            link: Some(url.to_owned()),
                            ..style.clone()
                        };
                        push(out, url, &st);
                        i += end + 1;
                        continue;
                    }
                }
            }
            'h' if style.link.is_none()
                && !prev.is_some_and(char::is_alphanumeric)
                && (rest.starts_with("https://") || rest.starts_with("http://")) =>
            {
                let end = rest
                    .find(|c: char| c.is_whitespace() || c == '<')
                    .unwrap_or(rest.len());
                let mut url = rest[..end].trim_end_matches(['.', ',', ':', ';', '!', '?']);
                // `…/Rust_(language)` keeps its `)`; `(see https://x.org)` does not.
                while url.ends_with(')') && url.matches(')').count() > url.matches('(').count() {
                    url = url[..url.len() - 1].trim_end_matches(['.', ',', ':', ';', '!', '?']);
                }
                push(out, &text, style);
                text.clear();
                let st = Style {
                    link: Some(url.to_owned()),
                    ..style.clone()
                };
                push(out, url, &st);
                i += url.len();
                continue;
            }
            _ => {}
        }
        text.push(c);
        i += c.len_utf8();
    }
    push(out, &text, style);
}

fn is_url(s: &str) -> bool {
    ["https://", "http://", "mailto:"]
        .iter()
        .any(|p| s.starts_with(p))
}

/// Length of the emphasised text after the run of `n` × `c` at byte `i`, when a
/// matching closing run follows.
fn emphasis(s: &str, i: usize, c: char, n: usize) -> Option<usize> {
    if n > 3 || (c == '~' && n != 2) {
        return None;
    }
    let before = s[..i].chars().next_back();
    let open_end = i + n;
    // The opening run touches its text; `_` also needs a word boundary (snake_case).
    if s[open_end..].chars().next().is_none_or(char::is_whitespace)
        || (c == '_' && before.is_some_and(char::is_alphanumeric))
    {
        return None;
    }
    let mut j = open_end;
    while let Some(k) = s[j..].find([c, '`']) {
        let at = j + k;
        if s[at..].starts_with('`') && c != '`' {
            // A code span cannot hold the closing run.
            j = at + code_span_end(&s[at..]).unwrap_or_else(|| run(&s[at..], '`'));
            continue;
        }
        let m = run(&s[at..], c);
        let inner = &s[open_end..at];
        let after = s[at + m..].chars().next();
        if m == n
            && !inner.is_empty()
            && !inner.ends_with(char::is_whitespace)
            && !(c == '_' && after.is_some_and(char::is_alphanumeric))
        {
            return Some(at - open_end);
        }
        j = at + m;
    }
    None
}

// ── View ───────────────────────────────────────────────────────────────────

/// Parsed blocks of a document, parsed again only when its text changes.
pub fn cached(
    ui: &Ui,
    id: egui::Id,
    version: (u64, u64),
    text: impl FnOnce() -> String,
) -> Arc<Doc> {
    type Cache = Option<((u64, u64), Arc<Doc>)>;
    if let Some((v, blocks)) = ui.data(|d| d.get_temp::<Cache>(id)).flatten()
        && v == version
    {
        return blocks;
    }
    let blocks = Arc::new(parse(&text()));
    ui.data_mut(|d| d.insert_temp::<Cache>(id, Some((version, blocks.clone()))));
    blocks
}

struct Render<'a> {
    doc: &'a Doc,
    /// The link clicked this frame.
    clicked: Option<String>,
    /// Ids for the scroll areas and grids, in drawing order.
    n: usize,
    /// Top of the content, for the positions below.
    top: f32,
    /// Heading and footnote anchors, and where they are.
    anchors: Vec<(String, f32)>,
    /// Source line and position of each top-level block.
    marks: Vec<(usize, f32)>,
}

/// What the preview remembers between frames.
#[derive(Clone, Default)]
struct Memory {
    anchors: Vec<(String, f32)>,
    marks: Vec<(usize, f32)>,
    /// The editor line last followed.
    followed: Option<f32>,
    /// Scroll here on the next frame (an anchor was clicked).
    jump: Option<f32>,
}

const BODY: f32 = 14.5;

/// GitHub's anchor for a heading: `## Hello, World!` → `hello-world`.
pub fn slug(text: &str) -> String {
    text.trim()
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('-'),
            c if c.is_alphanumeric() || c == '-' || c == '_' => Some(c),
            _ => None,
        })
        .collect()
}

/// Where the preview shows source line `line`, between the blocks around it.
fn follow(marks: &[(usize, f32)], line: f32) -> f32 {
    let after = marks.partition_point(|&(l, _)| l as f32 <= line);
    match (after.checked_sub(1).map(|k| marks[k]), marks.get(after)) {
        (None, _) => 0.0,
        (Some((l0, y0)), Some(&(l1, y1))) => {
            y0 + (y1 - y0) * (line - l0 as f32) / (l1 - l0).max(1) as f32
        }
        (Some((_, y0)), None) => y0,
    }
}

/// Draw the preview; returns the target of a clicked link that leaves the page.
/// With `top_line` (the first line the editor shows), the preview follows the editor.
pub fn show(ui: &mut Ui, id: egui::Id, doc: &Doc, top_line: Option<f32>) -> Option<String> {
    let c = pal();
    ui.painter().rect_filled(ui.max_rect(), 0.0, c.canvas);
    let mut memory: Memory = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let mut offset = memory.jump.take();
    if let Some(line) = top_line
        && memory.followed != Some(line)
    {
        memory.followed = Some(line);
        offset = offset.or(Some(follow(&memory.marks, line)));
    }
    let mut r = Render {
        doc,
        clicked: None,
        n: 0,
        top: 0.0,
        anchors: Vec::new(),
        marks: Vec::new(),
    };
    let mut area = egui::ScrollArea::vertical().id_salt(id).auto_shrink(false);
    if let Some(y) = offset {
        area = area.vertical_scroll_offset(y.max(0.0));
    }
    area.show(ui, |ui| {
        // The theme's 32 px minimum row height is for buttons, not lines of text.
        ui.spacing_mut().interact_size.y = 0.0;
        r.top = ui.min_rect().top();
        let width = ui.available_width();
        let column = (width - 48.0).clamp(120.0, 780.0);
        ui.horizontal_top(|ui| {
            ui.add_space(((width - column) / 2.0).max(0.0));
            ui.vertical(|ui| {
                ui.set_width(column);
                ui.add_space(24.0);
                if doc.blocks.is_empty() {
                    ui.label(theme::muted(tr("Document vide.", "Empty document.")));
                }
                draw_blocks(ui, &doc.blocks, &doc.lines, &mut r, 0, c.body);
                footnotes(ui, &mut r);
                ui.add_space(48.0);
            });
        });
    });
    memory.anchors = std::mem::take(&mut r.anchors);
    memory.marks = std::mem::take(&mut r.marks);
    let mut clicked = r.clicked;
    // Links within the page scroll to their heading or footnote.
    if let Some(anchor) = clicked.as_deref().and_then(|u| u.strip_prefix('#')) {
        let anchor = anchor.to_lowercase();
        if let Some((_, y)) = memory.anchors.iter().find(|(a, _)| *a == anchor) {
            memory.jump = Some(y - 12.0);
            ui.ctx().request_repaint();
        }
        clicked = None;
    }
    ui.data_mut(|d| d.insert_temp(id, memory));
    clicked
}

fn footnotes(ui: &mut Ui, r: &mut Render) {
    let notes = &r.doc.notes;
    if notes.is_empty() {
        return;
    }
    let c = pal();
    ui.add_space(24.0);
    let x = ui.max_rect().x_range();
    ui.painter()
        .hline(x, ui.cursor().top(), Stroke::new(1.0, c.hairline));
    ui.add_space(12.0);
    for (n, (id, blocks)) in notes.iter().enumerate() {
        let y = ui.cursor().top() - r.top;
        r.anchors.push((format!("fn-{}", id.to_lowercase()), y));
        list_item(ui, Some(1), n, blocks, r, 0, c.muted);
        ui.add_space(4.0);
    }
}

fn draw_blocks(
    ui: &mut Ui,
    blocks: &[Block],
    lines: &[usize],
    r: &mut Render,
    depth: usize,
    color: Color32,
) {
    let c = pal();
    let doc = r.doc;
    for (i, block) in blocks.iter().enumerate() {
        if i > 0 {
            ui.add_space(10.0);
        }
        if let Some(&line) = lines.get(i) {
            r.marks.push((line, ui.cursor().top() - r.top));
        }
        match block {
            Block::Heading(level, text) => {
                let (size, family) = match level {
                    1 => (26.0, theme::display()),
                    2 => (21.0, theme::display()),
                    3 => (17.5, theme::semibold()),
                    4 => (15.5, theme::semibold()),
                    _ => (BODY, theme::semibold()),
                };
                if i > 0 {
                    ui.add_space(8.0);
                }
                let spans = inline(text, doc);
                // Duplicate headings get `-1`, `-2`… as on GitHub.
                let plain: String = spans.iter().map(|s| s.text.as_str()).collect();
                let base = slug(&plain);
                let mut anchor = base.clone();
                let mut k = 0;
                while r.anchors.iter().any(|(a, _)| *a == anchor) {
                    k += 1;
                    anchor = format!("{base}-{k}");
                }
                r.anchors.push((anchor, ui.cursor().top() - r.top));
                paragraph(ui, &spans, size, Some(family), c.text, r, None);
                if *level <= 2 {
                    ui.add_space(4.0);
                    let x = ui.max_rect().x_range();
                    let y = ui.cursor().top();
                    ui.painter().hline(x, y, Stroke::new(1.0, c.hairline));
                    ui.add_space(2.0);
                }
            }
            Block::Paragraph(text) => {
                paragraph(ui, &inline(text, doc), BODY, None, color, r, None);
            }
            Block::Code { lang, text } => code_block(ui, lang, text, r),
            Block::Quote(inner) => {
                let resp = egui::Frame::new()
                    .inner_margin(egui::Margin {
                        left: 16,
                        right: 0,
                        top: 2,
                        bottom: 2,
                    })
                    .show(ui, |ui| draw_blocks(ui, inner, &[], r, depth, c.muted));
                let rect = resp.response.rect;
                ui.painter().vline(
                    rect.left() + 1.5,
                    rect.y_range(),
                    Stroke::new(3.0, c.hairline),
                );
            }
            Block::List { start, items } => {
                for (n, item) in items.iter().enumerate() {
                    if n > 0 {
                        ui.add_space(4.0);
                    }
                    list_item(ui, *start, n, item, r, depth, color);
                }
            }
            Block::Rule => {
                ui.add_space(4.0);
                let x = ui.max_rect().x_range();
                let y = ui.cursor().top();
                ui.painter().hline(x, y, Stroke::new(1.0, c.hairline));
                ui.add_space(5.0);
            }
            Block::Table { head, align, rows } => {
                let align = |k: usize| align.get(k).copied().unwrap_or(Align::Left);
                r.n += 1;
                egui::ScrollArea::horizontal()
                    .id_salt(("md-table", r.n))
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        egui::Grid::new(("md-grid", r.n))
                            .striped(true)
                            .spacing(vec2(18.0, 6.0))
                            .show(ui, |ui| {
                                for (k, cell) in head.iter().enumerate() {
                                    let family = Some(theme::semibold());
                                    let spans = inline(cell, doc);
                                    paragraph(ui, &spans, BODY, family, c.text, r, Some(align(k)));
                                }
                                ui.end_row();
                                for row in rows {
                                    for (k, cell) in row.iter().enumerate() {
                                        let spans = inline(cell, doc);
                                        paragraph(ui, &spans, BODY, None, color, r, Some(align(k)));
                                    }
                                    ui.end_row();
                                }
                            });
                    });
            }
        }
    }
}

fn list_item(
    ui: &mut Ui,
    start: Option<u64>,
    n: usize,
    item: &[Block],
    r: &mut Render,
    depth: usize,
    color: Color32,
) {
    let c = pal();
    // `- [ ]` and `- [x]`: a box instead of the bullet.
    let (task, item) = match item.split_first() {
        Some((Block::Paragraph(p), rest)) if start.is_none() => {
            match p.get(..4).map(str::to_ascii_lowercase).as_deref() {
                Some("[ ] ") | Some("[x] ") => {
                    let mut item = vec![Block::Paragraph(p[4..].to_owned())];
                    item.extend_from_slice(rest);
                    (Some(p.as_bytes()[1] != b' '), std::borrow::Cow::Owned(item))
                }
                _ => (None, std::borrow::Cow::Borrowed(item)),
            }
        }
        _ => (None, std::borrow::Cow::Borrowed(item)),
    };
    let (marker, family) = match (task, start) {
        (Some(done), _) => {
            let glyph = if done {
                Icon::SquareCheck
            } else {
                Icon::Square
            };
            (glyph.unicode().to_string(), theme::icons())
        }
        (None, Some(s)) => (format!("{}.", s + n as u64), FontFamily::Proportional),
        (None, None) => (
            ["•", "◦", "▪"][depth % 3].to_owned(),
            FontFamily::Proportional,
        ),
    };
    let width: i8 = if start.is_some() { 28 } else { 22 };
    let resp = egui::Frame::new()
        .inner_margin(egui::Margin {
            left: width,
            ..Default::default()
        })
        .show(ui, |ui| draw_blocks(ui, &item, &[], r, depth + 1, color));
    // On the first line of the item, in the paragraph's font so they share a baseline.
    let top = resp.response.rect.left_top();
    ui.painter().text(
        top + vec2(f32::from(width) - 8.0, 0.0),
        egui::Align2::RIGHT_TOP,
        marker,
        FontId::new(BODY, family),
        c.muted,
    );
}

fn paragraph(
    ui: &mut Ui,
    spans: &[Span],
    size: f32,
    family: Option<FontFamily>,
    color: Color32,
    r: &mut Render,
    // `Some`: a table cell, on one line.
    cell: Option<Align>,
) {
    let c = pal();
    if let Some(align) = cell {
        table_cell(ui, spans, size, family, color, r, align);
        return;
    }
    let draw = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
        for span in spans {
            let s = &span.style;
            let mut text = RichText::new(&span.text).size(size);
            text = if s.code {
                text.family(FontFamily::Monospace)
                    .size(size * 0.9)
                    .background_color(c.fill)
            } else if s.bold {
                text.family(theme::semibold())
            } else if let Some(f) = &family {
                text.family(f.clone())
            } else {
                text
            };
            if s.italic {
                text = text.italics();
            }
            if s.strike {
                text = text.strikethrough();
            }
            if s.raised {
                text = text.size(size * 0.72).raised();
            }
            match &s.link {
                Some(url) => {
                    let resp = ui
                        .add(Label::new(text.color(c.link).underline()).sense(Sense::click()))
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(url);
                    if resp.clicked() {
                        r.clicked = Some(url.clone());
                    }
                }
                None => {
                    ui.label(text.color(if s.code { c.text } else { color }));
                }
            }
        }
    };
    ui.horizontal_wrapped(draw);
}

/// A table cell: one galley placed in the column's width (the column is as wide as on
/// the previous frame), so cells line up whatever their alignment. The cell's first
/// link is its target.
fn table_cell(
    ui: &mut Ui,
    spans: &[Span],
    size: f32,
    family: Option<FontFamily>,
    color: Color32,
    r: &mut Render,
    align: Align,
) {
    let c = pal();
    let mut job = LayoutJob::default();
    for span in spans {
        let s = &span.style;
        let font_family = match (s.code, s.bold, &family) {
            (true, _, _) => FontFamily::Monospace,
            (_, true, _) => theme::semibold(),
            (_, _, Some(f)) => f.clone(),
            _ => FontFamily::Proportional,
        };
        let mut format = TextFormat::simple(
            FontId::new(size, font_family),
            if s.link.is_some() { c.link } else { color },
        );
        format.italics = s.italic;
        if s.strike {
            format.strikethrough = Stroke::new(1.0, format.color);
        }
        if s.link.is_some() {
            format.underline = Stroke::new(1.0, format.color);
        }
        if s.code {
            format.background = c.fill;
        }
        job.append(&span.text, 0.0, format);
    }
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let width = ui.available_width().max(galley.size().x);
    let link = spans.iter().find_map(|s| s.style.link.clone());
    let sense = if link.is_some() {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(width, galley.size().y), sense);
    let x = match align {
        Align::Left => rect.left(),
        Align::Center => rect.center().x - galley.size().x / 2.0,
        Align::Right => rect.right() - galley.size().x,
    };
    ui.painter()
        .galley(egui::pos2(x, rect.top()), galley, color);
    if let Some(url) = link {
        let resp = resp
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(&url);
        if resp.clicked() {
            r.clicked = Some(url);
        }
    }
}

fn code_block(ui: &mut Ui, lang: &str, text: &str, r: &mut Render) {
    let c = pal();
    // Fence tags are names (`rust`) or extensions (`rs`, `sh`).
    let id = crate::languages::of_path(std::path::Path::new(&format!("x.{lang}"))).unwrap_or(lang);
    let mut colours = crate::syntax::Highlighter::new(Some(id));
    let rope = ropey::Rope::from_str(text);
    let font = FontId::new(theme::code_size(), FontFamily::Monospace);
    let mut job = LayoutJob::default();
    let mut spans = Vec::new();
    for line in 0..rope.len_lines() {
        let line_text = crate::syntax::line_text(&rope, line);
        let format = |color| TextFormat::simple(font.clone(), color);
        if colours.spans(&rope, line, &mut spans) {
            let mut from = 0;
            for &(end, kind) in &spans {
                let colour = c.syntax.colour(kind, c.text);
                job.append(&line_text[from..end], 0.0, format(colour));
                from = end;
            }
            job.append(&line_text[from..], 0.0, format(c.text));
        } else {
            job.append(&line_text, 0.0, format(c.text));
        }
        if line + 1 < rope.len_lines() {
            job.append("\n", 0.0, format(c.text));
        }
    }
    r.n += 1;
    egui::Frame::new()
        .fill(c.panel)
        .stroke(Stroke::new(1.0, c.hairline))
        .corner_radius(6)
        .inner_margin(12)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::ScrollArea::horizontal()
                .id_salt(("md-code", r.n))
                .auto_shrink([false, true])
                .show(ui, |ui| ui.add(Label::new(job).extend()));
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The blocks alone (the tests below predate `Doc`).
    fn parse(text: &str) -> Vec<Block> {
        super::parse(text).blocks
    }

    /// Inline text of a document without definitions.
    fn inline(s: &str) -> Vec<Span> {
        super::inline(s, &Doc::default())
    }

    fn para(s: &str) -> Block {
        Block::Paragraph(s.to_owned())
    }

    #[test]
    fn headings_paragraphs_and_rules() {
        let doc = "# Title #\n\nSome text\nwrapped here.\n\nSub\n---\n\n***\n####### not a heading";
        assert_eq!(
            parse(doc),
            [
                Block::Heading(1, "Title".into()),
                para("Some text wrapped here."),
                Block::Heading(2, "Sub".into()),
                Block::Rule,
                para("####### not a heading"),
            ]
        );
        assert_eq!(parse("a  \nb\\\nc"), [para("a\nb\nc")]);
        assert_eq!(parse("a\\\\\nb"), [para("a\\\\ b")]);
    }

    #[test]
    fn code_blocks_keep_their_text() {
        let doc =
            "```rust\nfn main() {\n    # not a heading\n}\n```\n\n    indented\n    code\n\nafter";
        assert_eq!(
            parse(doc),
            [
                Block::Code {
                    lang: "rust".into(),
                    text: "fn main() {\n    # not a heading\n}".into(),
                },
                Block::Code {
                    lang: String::new(),
                    text: "indented\ncode".into(),
                },
                para("after"),
            ]
        );
        // An indented fence inside the block is code, not its end.
        assert_eq!(parse("```\n    ```\nkept\n```").len(), 1);
        // An unclosed fence runs to the end of the document.
        assert_eq!(
            parse("~~~\na\n"),
            [Block::Code {
                lang: String::new(),
                text: "a".into(),
            }]
        );
    }

    #[test]
    fn nested_lists_and_quotes() {
        let doc = "- one\n  - inner\n- two\ncontinued\n\n3. three\n4. four\n\n> quoted\n> - item";
        assert_eq!(
            parse(doc),
            [
                Block::List {
                    start: None,
                    items: vec![
                        vec![
                            para("one"),
                            Block::List {
                                start: None,
                                items: vec![vec![para("inner")]],
                            },
                        ],
                        vec![para("two continued")],
                    ],
                },
                Block::List {
                    start: Some(3),
                    items: vec![vec![para("three")], vec![para("four")]],
                },
                Block::Quote(vec![
                    para("quoted"),
                    Block::List {
                        start: None,
                        items: vec![vec![para("item")]],
                    },
                ]),
            ]
        );
        // A different bullet starts a new list; `2019.` does not break a paragraph.
        assert_eq!(parse("- a\n+ b").len(), 2);
        assert_eq!(parse("In\n2019. it rained"), [para("In 2019. it rained")]);
    }

    #[test]
    fn tables() {
        let doc = "| Key | Value |\n|:---|---:|\n| `a\\|b` | 1 |\n| short |\n\nafter";
        assert_eq!(
            parse(doc),
            [
                Block::Table {
                    head: vec!["Key".into(), "Value".into()],
                    align: vec![Align::Left, Align::Right],
                    rows: vec![
                        vec!["`a|b`".into(), "1".into()],
                        vec!["short".into(), String::new()],
                    ],
                },
                para("after"),
            ]
        );
        assert_eq!(
            parse("a | b\nnot a delimiter"),
            [para("a | b not a delimiter")]
        );
        assert_eq!(parse("| A | B |\n| --- |"), [para("| A | B | | --- |")]);
    }

    fn styled(spans: &[Span]) -> Vec<(&str, bool, bool, bool, Option<&str>)> {
        spans
            .iter()
            .map(|s| {
                let st = &s.style;
                (
                    s.text.as_str(),
                    st.bold,
                    st.italic,
                    st.code,
                    st.link.as_deref(),
                )
            })
            .collect()
    }

    #[test]
    fn emphasis_code_and_links() {
        assert_eq!(
            styled(&inline(
                "a **b *c* d** `e*f` [g](h.md \"t\") snake_case_name"
            )),
            [
                ("a ", false, false, false, None),
                ("b ", true, false, false, None),
                ("c", true, true, false, None),
                (" d", true, false, false, None),
                (" ", false, false, false, None),
                ("e*f", false, false, true, None),
                (" ", false, false, false, None),
                ("g", false, false, false, Some("h.md")),
                (" snake_case_name", false, false, false, None),
            ]
        );
        assert_eq!(
            styled(&inline("2 * 3 * 4, \\*lit\\*, ***both***")),
            [
                ("2 * 3 * 4, *lit*, ", false, false, false, None),
                ("both", true, true, false, None),
            ]
        );
        let spans = inline("see https://x.org/a. or <mailto:me@x.org> ~~old~~");
        assert_eq!(spans[1].style.link.as_deref(), Some("https://x.org/a"));
        assert_eq!(spans[3].text, "mailto:me@x.org");
        assert!(spans.last().unwrap().style.strike);
        assert_eq!(inline("``a ` b``")[0].text, "a ` b");
        assert_eq!(inline(r"[a\]b](g.md)")[0].text, "a]b");
        let wiki = "https://en.wikipedia.org/wiki/Rust_(language)";
        assert_eq!(inline(&format!("({wiki})."))[1].text, wiki);
        assert_eq!(
            inline("![logo](img.png)")[0].style.link.as_deref(),
            Some("img.png")
        );
    }

    #[test]
    fn deep_nesting_does_not_overflow_the_stack() {
        // A small stack, so a missing depth limit fails here and not in the app.
        std::thread::Builder::new()
            .stack_size(256 << 10)
            .spawn(|| {
                parse(&(">".repeat(100_000) + "x"));
                parse(&("- ".repeat(100_000) + "x"));
                inline(&("[".repeat(50_000) + "x" + &"](u)".repeat(50_000)));
                inline(&("*_".repeat(50_000) + "x" + &"_*".repeat(50_000)));
            })
            .unwrap()
            .join()
            .unwrap();
    }

    #[test]
    fn references_footnotes_and_start_lines() {
        let text = "# Title\n\nSee [the guide][g], [Guide] and [^1].\n\n[g]: guide.md\n[guide]: <other.md> \"t\"\n[^1]: A *note*\n    on two lines.\n\n```\n[x]: not a definition\n```\npara\nnext";
        let doc = super::parse(text);
        assert_eq!(doc.refs["g"], "guide.md");
        assert_eq!(doc.refs["guide"], "other.md");
        assert_eq!(doc.notes.len(), 1);
        assert_eq!(doc.notes[0].1, [para("A *note* on two lines.")]);
        // Definitions leave the blocks; the code block keeps its text.
        assert_eq!(doc.blocks.len(), 4);
        assert_eq!(doc.lines, [0, 2, 9, 12]);
        let spans = super::inline("See [the guide][g], [Guide] and [^1]. [nope]", &doc);
        let links: Vec<_> = spans
            .iter()
            .filter_map(|s| s.style.link.as_deref())
            .collect();
        assert_eq!(links, ["guide.md", "other.md", "#fn-1"]);
        assert!(spans.iter().any(|s| s.style.raised && s.text == "1"));
        assert!(spans.last().unwrap().text.ends_with("[nope]"));
    }

    #[test]
    fn inline_html_and_entities() {
        assert_eq!(
            styled(&inline(
                "<b>bold</b> &amp; <a href=\"x.md\">link</a><br><!-- hidden -->&#233;<div>t</div>"
            )),
            [
                ("bold", true, false, false, None),
                (" & ", false, false, false, None),
                ("link", false, false, false, Some("x.md")),
                // `<div>` only holds text, which joins the text before it.
                ("\nét", false, false, false, None),
            ]
        );
        let img = inline("<img src='logo.png' alt=\"Logo\" width=80>");
        assert_eq!(
            (img[0].text.as_str(), img[0].style.link.as_deref()),
            ("Logo", Some("logo.png"))
        );
        assert_eq!(parse("<!-- a\nb -->\ntext"), [para("text")]);
        assert_eq!(inline("a < b, 1 &lt 2")[0].text, "a < b, 1 &lt 2");
    }

    #[test]
    fn code_spans_and_marker_lines() {
        // The emphasis closes after the code span, not inside it.
        let spans = inline("*use `a*b` here*");
        assert!(spans.iter().all(|s| s.style.italic));
        assert!(spans.iter().any(|s| s.style.code && s.text == "a*b"));
        // Text indented as code right after the marker is code.
        assert_eq!(
            parse("-     echo hi"),
            [Block::List {
                start: None,
                items: vec![vec![Block::Code {
                    lang: String::new(),
                    text: "echo hi".into(),
                }]],
            }]
        );
    }

    #[test]
    fn anchors_and_following() {
        assert_eq!(slug("Hello, World! 2"), "hello-world-2");
        assert_eq!(slug("Aperçu `code`"), "aperçu-code");
        let marks = [(0, 0.0), (10, 100.0), (20, 400.0)];
        assert_eq!(follow(&marks, 5.0), 50.0);
        assert_eq!(follow(&marks, 15.0), 250.0);
        assert_eq!(follow(&marks, 30.0), 400.0);
        assert_eq!(follow(&[], 3.0), 0.0);
    }
}
