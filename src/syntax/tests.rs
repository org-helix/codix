use super::*;
use Kind::{
    Comment, Constant, Escape, Function, Heading, Keyword, Meta, Number, Property, Tag, Text, Type,
    Variable,
};

/// Lex lines of a language and list each non-blank piece with its kind.
fn pieces(lang: &str, text: &str) -> Vec<(String, Kind)> {
    let lang = Lang::of(lang).expect("known language");
    let mut state = State::default();
    let mut found = Vec::new();
    for line in text.lines() {
        let mut spans = Vec::new();
        state = lang.lex(
            line,
            state,
            &mut Out {
                spans: Some(&mut spans),
            },
        );
        let mut start = 0;
        for (end, kind) in spans {
            assert!(end > start, "empty or backward span in {line:?}");
            let piece = line[start..end].trim();
            if !piece.is_empty() && kind != Text {
                found.push((piece.to_owned(), kind));
            }
            start = end;
        }
        assert_eq!(start, line.len(), "spans do not cover {line:?}");
    }
    found
}

fn kind_of(found: &[(String, Kind)], piece: &str) -> Kind {
    found
        .iter()
        .find(|(p, _)| p == piece)
        .unwrap_or_else(|| panic!("{piece:?} not found in {found:?}"))
        .1
}

#[test]
fn rust_names_are_classified_by_their_place() {
    let found = pieces(
        "rust",
        "#[derive(Debug)]\npub struct Point<'a> { x: &'a str }\nfn main() {\n    let p = Point::new(1.5e3);\n    println!(\"{}\\n\", p.dist); // done\n    const MAX: u32 = 0xFF;\n}",
    );
    assert_eq!(kind_of(&found, "#[derive(Debug)]"), Meta);
    assert_eq!(kind_of(&found, "struct"), Keyword);
    assert_eq!(kind_of(&found, "Point"), Type);
    assert_eq!(kind_of(&found, "'a"), Meta);
    assert_eq!(kind_of(&found, "main"), Function);
    assert_eq!(kind_of(&found, "new"), Function);
    assert_eq!(kind_of(&found, "p"), Variable);
    assert_eq!(kind_of(&found, "1.5e3"), Number);
    assert_eq!(kind_of(&found, "println!"), Meta);
    assert_eq!(kind_of(&found, "\\n"), Escape);
    assert_eq!(kind_of(&found, "dist"), Property);
    // `->` is a return type here, not a field access as in C.
    let arrow = pieces("rust", "fn f() -> Thing {}");
    assert_eq!(kind_of(&arrow, "Thing"), Type);
    assert_eq!(kind_of(&found, "// done"), Comment);
    assert_eq!(kind_of(&found, "MAX"), Constant);
    assert_eq!(kind_of(&found, "u32"), Type);
    assert_eq!(kind_of(&found, "0xFF"), Number);
}

#[test]
fn rust_chars_and_raw_strings() {
    let found = pieces("rust", "let c = '\\''; let r = r#\"a \"quoted\" b\"#;");
    assert_eq!(kind_of(&found, "\\'"), Escape);
    assert_eq!(kind_of(&found, "r#\"a \"quoted\" b\"#"), Kind::String);
}

#[test]
fn block_comments_and_strings_continue_on_the_next_lines() {
    let found = pieces("c", "int a; /* one\ntwo */ int b;");
    assert_eq!(kind_of(&found, "two */"), Comment);
    assert_eq!(kind_of(&found, "b"), Variable);

    let found = pieces("python", "x = \"\"\"doc\nstill doc\n\"\"\"\ndef f(): pass");
    assert_eq!(kind_of(&found, "still doc"), Kind::String);
    assert_eq!(kind_of(&found, "f"), Function);

    // Rust comments nest.
    let found = pieces("rust", "/* a /* b */ still */ fn g() {}");
    assert_eq!(kind_of(&found, "/* a /* b */ still */"), Comment);
    assert_eq!(kind_of(&found, "g"), Function);
}

#[test]
fn python_decorators_prefixes_and_classes() {
    let found = pieces(
        "python",
        "@app.route('/')\nclass Shop(Base):\n    def total(self): return f\"{self.n}\" # sum\nprint(None)",
    );
    assert_eq!(kind_of(&found, "@app.route"), Meta);
    assert_eq!(kind_of(&found, "Shop"), Type);
    assert_eq!(kind_of(&found, "Base"), Type);
    assert_eq!(kind_of(&found, "total"), Function);
    assert_eq!(kind_of(&found, "self"), Keyword);
    assert_eq!(kind_of(&found, "f\"{self.n}\""), Kind::String);
    assert_eq!(kind_of(&found, "# sum"), Comment);
    assert_eq!(kind_of(&found, "print"), Function);
    assert_eq!(kind_of(&found, "None"), Constant);
}

#[test]
fn javascript_templates_and_methods() {
    let found = pieces(
        "javascript",
        "const el = document.querySelector(`#a\n${b}`);",
    );
    assert_eq!(kind_of(&found, "const"), Keyword);
    assert_eq!(kind_of(&found, "document"), Variable);
    assert_eq!(kind_of(&found, "querySelector"), Function);
    assert_eq!(kind_of(&found, "`#a"), Kind::String);
    assert_eq!(kind_of(&found, "${b}`"), Kind::String);
}

#[test]
fn php_and_shell_variables() {
    let found = pieces("php", "<?php $name = strtoupper($user->name);");
    assert_eq!(kind_of(&found, "$name"), Variable);
    assert_eq!(kind_of(&found, "strtoupper"), Function);
    assert_eq!(kind_of(&found, "name"), Property);

    let found = pieces("shell", "echo \"$HOME\" $# ${PATH} # comment");
    assert_eq!(kind_of(&found, "echo"), Keyword);
    assert_eq!(kind_of(&found, "$#"), Variable);
    assert_eq!(kind_of(&found, "${PATH}"), Variable);
    assert_eq!(kind_of(&found, "# comment"), Comment);
}

#[test]
fn c_preprocessor_lines() {
    let found = pieces("cpp", "#include <vector>\nstd::vector<int> v;");
    assert_eq!(kind_of(&found, "#include"), Meta);
    assert_eq!(kind_of(&found, "<vector>"), Kind::String);
    assert_eq!(kind_of(&found, "int"), Type);
}

#[test]
fn data_files_colour_their_keys() {
    let found = pieces("json", "{ \"name\": \"codix\", \"n\": 2, \"ok\": true }");
    assert_eq!(kind_of(&found, "\"name\""), Property);
    assert_eq!(kind_of(&found, "\"codix\""), Kind::String);
    assert_eq!(kind_of(&found, "2"), Number);
    assert_eq!(kind_of(&found, "true"), Constant);

    let found = pieces("toml", "[package]\nname = \"codix\" # app\nopt-level = 2");
    assert_eq!(kind_of(&found, "[package]"), Type);
    assert_eq!(kind_of(&found, "name"), Property);
    assert_eq!(kind_of(&found, "opt-level"), Property);
    assert_eq!(kind_of(&found, "# app"), Comment);

    let found = pieces("yaml", "runs-on: ubuntu-latest\nurl: http://x");
    assert_eq!(kind_of(&found, "runs-on"), Property);
    assert_eq!(kind_of(&found, "ubuntu-latest"), Kind::String);
    assert_eq!(kind_of(&found, "http"), Kind::String);
}

#[test]
fn markup_tags_attributes_and_comments() {
    let found = pieces(
        "html",
        "<!DOCTYPE html>\n<a href=\"/x\" class='b'>caf&eacute;</a>\n<!-- a\nb -->",
    );
    assert_eq!(kind_of(&found, "DOCTYPE"), Meta);
    assert_eq!(kind_of(&found, "a"), Tag);
    assert_eq!(kind_of(&found, "href"), Property);
    assert_eq!(kind_of(&found, "\"/x\""), Kind::String);
    assert_eq!(kind_of(&found, "&eacute;"), Escape);
    assert_eq!(kind_of(&found, "b -->"), Comment);
}

#[test]
fn markdown_headings_code_and_links() {
    let found = pieces(
        "markdown",
        "# Titre\n- item with `code` and [link](http://x)\n```rust\nfn x() {}\n```\nafter",
    );
    assert_eq!(kind_of(&found, "# Titre"), Heading);
    assert_eq!(kind_of(&found, "-"), Keyword);
    assert_eq!(kind_of(&found, "`code`"), Kind::String);
    assert_eq!(kind_of(&found, "[link]"), Function);
    assert_eq!(kind_of(&found, "fn x() {}"), Kind::String);
    assert!(!found.iter().any(|(p, _)| p == "after"));
}

#[test]
fn css_selectors_properties_and_values() {
    let found = pieces(
        "scss",
        "$gap: 4px;\n.card:hover > a {\n  color: #b24e30; /* red\n */ margin: 0 auto;\n  &.on { width: calc(100% - $gap); }\n}",
    );
    assert_eq!(kind_of(&found, "$gap"), Variable);
    assert_eq!(kind_of(&found, ".card"), Type);
    assert_eq!(kind_of(&found, ":hover"), Meta);
    assert_eq!(kind_of(&found, "color"), Property);
    assert_eq!(kind_of(&found, "#b24e30"), Number);
    assert_eq!(kind_of(&found, "*/"), Comment);
    assert_eq!(kind_of(&found, "margin"), Property);
    assert_eq!(kind_of(&found, "auto"), Constant);
    assert_eq!(kind_of(&found, ".on"), Type);
    assert_eq!(kind_of(&found, "calc"), Function);
}

#[test]
fn accented_text_never_splits_a_character() {
    for lang in [
        "rust",
        "python",
        "html",
        "markdown",
        "css",
        "shell",
        "yaml",
        "powershell",
        "lua",
    ] {
        // `pieces` slices every span, so a bad offset would panic.
        pieces(lang, "é ü \"à\" 'ç' `ñ` <é> # ß é\\ [é](ø) { ö: é; } $é @é");
    }
}

#[test]
fn edits_relex_only_until_the_state_is_back() {
    let mut text = String::from("/* open\n");
    for i in 0..1000 {
        text.push_str(&format!("line {i}\n"));
    }
    let mut rope = Rope::from_str(&text);
    let mut h = Highlighter::new(Some("c"));
    let mut spans = Vec::new();
    h.spans(&rope, 900, &mut spans);
    assert_eq!(spans, vec![(8, Comment)], "inside the open comment");

    // Closing the comment on line 0 changes every line below.
    rope.insert(7, " */");
    h.edited(0, 0, 0);
    h.spans(&rope, 900, &mut spans);
    assert_eq!(spans.first().map(|s| s.1), Some(Variable));

    // Typing on line 10 settles at line 11: the cache below is kept.
    rope.insert(rope.line_to_char(10), "x");
    h.edited(10, 0, 0);
    h.spans(&rope, 900, &mut spans);
    assert_eq!(h.valid, h.states.len());

    // Adding a line keeps the states aligned with their lines.
    rope.insert(rope.line_to_char(5), "new\n");
    h.edited(5, 0, 1);
    h.spans(&rope, 1000, &mut spans);
    assert_eq!(h.states.len(), rope.len_lines().min(1001));
}
