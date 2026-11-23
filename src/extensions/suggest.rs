//! Completion suggestions: keywords, built-ins and snippets of enabled extensions, plus
//! the words already in the file, filtered by what is typed before the cursor.

use super::CompletionSet;
use std::collections::HashSet;
use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Kind {
    Snippet,
    Keyword,
    Builtin,
    Word,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub label: String,
    pub kind: Kind,
    /// Snippet body, or the word itself.
    pub insert: String,
    pub detail: String,
}

/// Part of an identifier.
pub fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

/// How well `label` matches `typed`: prefix matches first (case-sensitive above
/// insensitive), then matches of every typed char in order. `None`: no match.
fn score(label: &str, typed: &str) -> Option<i32> {
    if typed.is_empty() {
        return Some(0);
    }
    if label.starts_with(typed) {
        return Some(300 - label.len() as i32);
    }
    let (l, t) = (label.to_lowercase(), typed.to_lowercase());
    if l.starts_with(&t) {
        return Some(200 - label.len() as i32);
    }
    let mut chars = l.chars();
    let in_order = t.chars().all(|c| chars.any(|x| x == c));
    in_order.then(|| 100 - label.len() as i32)
}

/// Suggestions for `typed`, best first, at most `limit`.
pub fn candidates(
    sets: &[&CompletionSet],
    words: &[String],
    typed: &str,
    limit: usize,
) -> Vec<Item> {
    let mut seen = HashSet::new();
    let mut scored: Vec<(i32, Item)> = Vec::new();
    let mut add = |label: &str, kind: Kind, insert: &str, detail: &str| {
        // The word being typed is not a suggestion for itself.
        if kind != Kind::Snippet && label == typed {
            return;
        }
        if !seen.insert((label.to_owned(), kind == Kind::Snippet)) {
            return;
        }
        if let Some(s) = score(label, typed) {
            scored.push((
                s,
                Item {
                    label: label.to_owned(),
                    kind,
                    insert: insert.to_owned(),
                    detail: detail.to_owned(),
                },
            ));
        }
    };
    for set in sets {
        for s in &set.snippets {
            add(&s.prefix, Kind::Snippet, &s.body, &s.description);
        }
        for k in &set.keywords {
            add(k, Kind::Keyword, k, "");
        }
        for b in &set.builtins {
            add(b, Kind::Builtin, b, "");
        }
    }
    for w in words {
        add(w, Kind::Word, w, "");
    }
    scored.sort_by(|(sa, a), (sb, b)| {
        sb.cmp(sa)
            .then(a.kind.cmp(&b.kind))
            .then(a.label.cmp(&b.label))
    });
    scored.into_iter().take(limit).map(|(_, i)| i).collect()
}

/// Distinct words of at least 3 chars in `text`, at most `max`.
pub fn words(text: impl Iterator<Item = char>, max: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut current = String::new();
    let mut flush = |w: &mut String, out: &mut Vec<String>| {
        if w.chars().count() >= 3
            && !w.starts_with(|c: char| c.is_ascii_digit())
            && seen.insert(w.clone())
        {
            out.push(w.clone());
        }
        w.clear();
    };
    for c in text {
        if is_word_char(c) {
            current.push(c);
        } else if !current.is_empty() {
            flush(&mut current, &mut out);
            if out.len() >= max {
                return out;
            }
        }
    }
    flush(&mut current, &mut out);
    out
}

/// A snippet ready to insert: its text with placeholders replaced by their defaults
/// (and `\t` by `indent_unit`, new lines continued at `indent`), and the range (in chars)
/// to select afterwards: placeholder 1, or the final cursor `$0`, or the end.
pub fn expand(body: &str, indent: &str, indent_unit: &str) -> (String, Range<usize>) {
    let mut text = String::new();
    let mut len = 0usize; // chars in `text`
    let mut stops: Vec<(u32, Range<usize>)> = Vec::new();
    let mut chars = body.chars().peekable();
    let push = |text: &mut String, len: &mut usize, s: &str| {
        text.push_str(s);
        *len += s.chars().count();
    };
    while let Some(c) = chars.next() {
        match c {
            '\\' if matches!(chars.peek(), Some('$' | '}' | '\\')) => {
                let next = chars.next().expect("peeked");
                push(&mut text, &mut len, &next.to_string());
            }
            '\n' => push(&mut text, &mut len, &format!("\n{indent}")),
            '\t' => push(&mut text, &mut len, indent_unit),
            '$' if chars.peek().is_some_and(|c| c.is_ascii_digit()) => {
                let mut n = String::new();
                while let Some(d) = chars.peek().filter(|c| c.is_ascii_digit()) {
                    n.push(*d);
                    chars.next();
                }
                stops.push((n.parse().unwrap_or(0), len..len));
            }
            '$' if chars.peek() == Some(&'{') => {
                chars.next();
                let mut n = String::new();
                while let Some(d) = chars.peek().filter(|c| c.is_ascii_digit()) {
                    n.push(*d);
                    chars.next();
                }
                let mut default = String::new();
                if chars.peek() == Some(&':') {
                    chars.next();
                    while let Some(d) = chars.next() {
                        match d {
                            '\\' => {
                                if let Some(e) = chars.next() {
                                    default.push(e);
                                }
                            }
                            '}' => break,
                            _ => default.push(d),
                        }
                    }
                } else if chars.peek() == Some(&'}') {
                    chars.next();
                }
                let start = len;
                push(&mut text, &mut len, &default);
                stops.push((n.parse().unwrap_or(0), start..len));
            }
            _ => push(&mut text, &mut len, &c.to_string()),
        }
    }
    let first = stops
        .iter()
        .filter(|(n, _)| *n > 0)
        .min_by_key(|(n, _)| *n)
        .or_else(|| stops.iter().find(|(n, _)| *n == 0))
        .map(|(_, r)| r.clone())
        .unwrap_or(len..len);
    (text, first)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extensions::Snippet;

    fn set() -> CompletionSet {
        CompletionSet {
            languages: vec!["rust".into()],
            keywords: vec!["fn".into(), "for".into(), "false".into()],
            builtins: vec!["format".into(), "Option".into()],
            snippets: vec![Snippet {
                prefix: "fn".into(),
                body: "fn ${1:name}() {\n\t$0\n}".into(),
                description: "Function".into(),
            }],
        }
    }

    #[test]
    fn prefix_matches_come_first() {
        let s = set();
        let items = candidates(&[&s], &["formula".into()], "fo", 10);
        let labels: Vec<_> = items.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(labels, ["for", "format", "formula"]);
        // Fuzzy: every char in order.
        let items = candidates(&[&s], &[], "opn", 10);
        assert_eq!(items[0].label, "Option");
    }

    #[test]
    fn the_typed_word_is_not_suggested_but_its_snippet_is() {
        let s = set();
        let items = candidates(&[&s], &["fn".into()], "fn", 10);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].kind, Kind::Snippet);
    }

    #[test]
    fn collects_words_of_the_file() {
        let w = words("let total = sub_total + tax; total2 12abc".chars(), 100);
        assert_eq!(w, ["let", "total", "sub_total", "tax", "total2"]);
    }

    #[test]
    fn expands_snippets_with_indentation_and_selects_the_first_placeholder() {
        let (text, sel) = expand("fn ${1:name}() {\n\t$0\n}", "    ", "    ");
        assert_eq!(text, "fn name() {\n        \n    }");
        assert_eq!(&text[sel.clone()], "name");
        let (text, sel) = expand("console.log($0);", "", "\t");
        assert_eq!(sel, 12..12);
        assert_eq!(text, "console.log();");
        let (text, _) = expand("foreach (${1:\\$items})", "", "\t");
        assert_eq!(text, "foreach ($items)");
    }
}
