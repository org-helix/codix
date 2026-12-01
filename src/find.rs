//! Text search shared by "Find in file" and "Search in folder": plain text (no regular
//! expressions), optionally case-sensitive and whole-word. Positions are char indices,
//! like everywhere in the editor.

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Options {
    pub case_sensitive: bool,
    pub whole_word: bool,
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// One char per char: lowercasing that would change the length (rare) keeps the char.
fn fold(c: char, opt: Options) -> char {
    if opt.case_sensitive {
        return c;
    }
    let mut lower = c.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(l), None) => l,
        _ => c,
    }
}

/// Every non-overlapping match of `query` in `text`, as `(start, end)` char ranges.
/// Stops after `limit` matches.
pub fn find_all(text: &str, query: &str, opt: Options, limit: usize) -> Vec<(usize, usize)> {
    let needle: Vec<char> = query.chars().map(|c| fold(c, opt)).collect();
    if needle.is_empty() {
        return Vec::new();
    }
    let hay: Vec<char> = text.chars().collect();
    let n = needle.len();
    let mut out = Vec::new();
    let mut i = 0;
    while i + n <= hay.len() && out.len() < limit {
        let hit = hay[i..i + n]
            .iter()
            .zip(&needle)
            .all(|(h, q)| fold(*h, opt) == *q);
        let bounded = !opt.whole_word
            || ((i == 0 || !is_word(hay[i - 1])) && (i + n == hay.len() || !is_word(hay[i + n])));
        if hit && bounded {
            out.push((i, i + n));
            i += n;
        } else {
            i += 1;
        }
    }
    out
}

/// `text` with every match replaced by `with`, and how many there were.
pub fn replace_all(text: &str, query: &str, with: &str, opt: Options) -> (String, usize) {
    let hits = find_all(text, query, opt, usize::MAX);
    if hits.is_empty() {
        return (text.to_owned(), 0);
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for &(s, e) in &hits {
        out.extend(&chars[at..s]);
        out.push_str(with);
        at = e;
    }
    out.extend(&chars[at..]);
    (out, hits.len())
}

/// The match to go to from `cursor`: the first one starting after it (forward), or the
/// last one ending before it (backward), wrapping around the file.
pub fn next_from(matches: &[(usize, usize)], cursor: usize, forward: bool) -> Option<usize> {
    if matches.is_empty() {
        return None;
    }
    if forward {
        Some(matches.iter().position(|m| m.0 >= cursor).unwrap_or(0))
    } else {
        Some(
            matches
                .iter()
                .rposition(|m| m.1 <= cursor)
                .unwrap_or(matches.len() - 1),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CASE: Options = Options {
        case_sensitive: true,
        whole_word: false,
    };
    const WORD: Options = Options {
        case_sensitive: false,
        whole_word: true,
    };

    #[test]
    fn finds_ignoring_case_by_default() {
        assert_eq!(
            find_all("Foo foo FOO", "foo", Options::default(), 10),
            vec![(0, 3), (4, 7), (8, 11)]
        );
        assert_eq!(find_all("Foo foo FOO", "foo", CASE, 10), vec![(4, 7)]);
    }

    #[test]
    fn whole_words_and_char_positions() {
        assert_eq!(find_all("é_foo foo foobar", "foo", WORD, 10), vec![(6, 9)]);
        assert_eq!(
            find_all("aaaa", "aa", Options::default(), 10),
            vec![(0, 2), (2, 4)]
        );
        assert!(find_all("abc", "", Options::default(), 10).is_empty());
        assert_eq!(find_all("aaaa", "a", Options::default(), 2).len(), 2);
    }

    #[test]
    fn replaces_every_match() {
        assert_eq!(
            replace_all("let été = été;", "été", "summer", Options::default()),
            ("let summer = summer;".to_owned(), 2)
        );
        assert_eq!(replace_all("abc", "x", "y", CASE), ("abc".to_owned(), 0));
    }

    #[test]
    fn next_match_wraps_around() {
        let m = [(2, 4), (10, 12)];
        assert_eq!(next_from(&m, 0, true), Some(0));
        assert_eq!(next_from(&m, 5, true), Some(1));
        assert_eq!(next_from(&m, 11, true), Some(0));
        assert_eq!(next_from(&m, 5, false), Some(0));
        assert_eq!(next_from(&m, 1, false), Some(1));
        assert_eq!(next_from(&[], 1, false), None);
    }
}
