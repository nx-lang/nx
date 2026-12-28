//! Compiles every shipped Tree-sitter query against the NX grammar.
//!
//! The `.scm` assets under `queries/` are consumed by editors, not by the Rust parser, so nothing
//! else in the suite ever compiles them. A query naming a node or token the grammar no longer has
//! fails at compile time in the consumer and stays green here — which is exactly how the removed
//! `enum` patterns survived. This test closes that gap.

use std::fs;
use std::path::PathBuf;
use tree_sitter::Query;

/// Resolves the query asset directory from either the crate or the workspace root.
fn queries_dir() -> PathBuf {
    let from_crate = PathBuf::from("queries");
    let from_workspace = PathBuf::from("crates/nx-syntax/queries");

    if from_crate.exists() {
        from_crate
    } else {
        from_workspace
    }
}

/// Returns every shipped query asset, so a newly added `.scm` is covered without editing this test.
fn shipped_queries() -> Vec<PathBuf> {
    let dir = queries_dir();
    let mut paths: Vec<PathBuf> = fs::read_dir(&dir)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", dir.display()))
        .map(|entry| entry.expect("failed to read query directory entry").path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "scm"))
        .collect();
    paths.sort();
    paths
}

#[test]
fn shipped_queries_compile_against_the_grammar() {
    let language = nx_syntax::language();
    let paths = shipped_queries();
    assert!(!paths.is_empty(), "no shipped query assets were found");

    for path in paths {
        let source = fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()));
        if let Err(error) = Query::new(&language, &source) {
            panic!(
                "{} does not compile against the grammar: {error}",
                path.display()
            );
        }
    }
}

#[test]
fn shipped_queries_do_not_reference_the_removed_enum_declaration() {
    for path in shipped_queries() {
        let source = fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()));
        assert!(
            !source.contains("enum"),
            "{} still references the removed `enum` declaration form",
            path.display()
        );
    }
}

/// Runs the highlights query over `source` and returns `(capture name, matched text)` pairs in
/// source order.
fn highlight_captures(source: &str) -> Vec<(String, String)> {
    let language = nx_syntax::language();
    let query_source = fs::read_to_string(queries_dir().join("highlights.scm")).unwrap();
    let query = Query::new(&language, &query_source).unwrap();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).unwrap();
    let tree = parser.parse(source, None).unwrap();
    let mut cursor = tree_sitter::QueryCursor::new();
    let mut captures = Vec::new();
    let mut matches = cursor.matches(&query, tree.root_node(), source.as_bytes());
    use tree_sitter::StreamingIterator;
    while let Some(m) = matches.next() {
        for capture in m.captures {
            let name = query.capture_names()[capture.index as usize].to_string();
            let text = capture
                .node
                .utf8_text(source.as_bytes())
                .unwrap()
                .to_string();
            captures.push((capture.node.start_byte(), name, text));
        }
    }
    captures.sort();
    captures
        .into_iter()
        .map(|(_, name, text)| (name, text))
        .collect()
}

#[test]
fn highlights_capture_the_parts_of_a_function_type() {
    let captures = highlight_captures("type T = (<function Item:Contact Index:int />: DrawnNode)?");
    let has = |name: &str, text: &str| captures.iter().any(|(n, t)| n == name && t == text);
    assert!(has("keyword", "function"), "{captures:?}");
    assert!(has("variable.parameter", "Item"), "{captures:?}");
    assert!(has("variable.parameter", "Index"), "{captures:?}");
    assert!(has("type", "Contact"), "{captures:?}");
    assert!(has("type.builtin", "int"), "{captures:?}");
    assert!(has("type", "DrawnNode"), "{captures:?}");
    assert!(has("punctuation.bracket", "("), "{captures:?}");
    assert!(has("punctuation.bracket", ")"), "{captures:?}");
}

#[test]
fn highlights_capture_the_ellipsis_of_a_function_reference_type() {
    let captures = highlight_captures("type T = (<function ... />: Args)+");
    let has = |name: &str, text: &str| captures.iter().any(|(n, t)| n == name && t == text);
    assert!(has("keyword", "function"), "{captures:?}");
    assert!(has("punctuation.special", "..."), "{captures:?}");
    assert!(has("type", "Args"), "{captures:?}");
}

#[test]
fn highlights_do_not_treat_the_identifier_function_as_a_keyword() {
    let captures = highlight_captures("let function = 1\nlet v = {function}");
    assert!(
        !captures
            .iter()
            .any(|(name, text)| name == "keyword" && text == "function"),
        "{captures:?}"
    );
}

#[test]
fn highlights_capture_the_parts_of_an_applied_type() {
    let captures = highlight_captures("type Slots = { s:<Range.Update T=int/>+ }");
    let has = |name: &str, text: &str| captures.iter().any(|(n, t)| n == name && t == text);
    assert!(has("type", "Range"), "{captures:?}");
    assert!(has("type", "Update"), "{captures:?}");
    assert!(has("type.parameter", "T"), "{captures:?}");
    assert!(has("type.builtin", "int"), "{captures:?}");
}

#[test]
fn highlights_capture_doc_comments_as_documentation() {
    let captures = highlight_captures(
        "/// Theme.\ntype Theme = string   /// Trailing.\n//// Section\ntype Size = int\n",
    );
    let has = |name: &str, text: &str| captures.iter().any(|(n, t)| n == name && t == text);
    assert!(has("comment.documentation", "/// Theme."), "{captures:?}");
    assert!(
        has("comment.documentation", "/// Trailing."),
        "{captures:?}"
    );
    assert!(has("comment", "//// Section"), "{captures:?}");
    assert!(
        !has("comment.documentation", "//// Section"),
        "{captures:?}"
    );
}

#[test]
fn highlights_capture_the_range_operators() {
    let captures = highlight_captures("let xs = {for i in 0..count {i}}\nlet r = {1..=5}");
    let has = |name: &str, text: &str| captures.iter().any(|(n, t)| n == name && t == text);
    assert!(has("operator", ".."), "{captures:?}");
    assert!(has("operator", "..="), "{captures:?}");
    assert!(has("number", "0"), "{captures:?}");
    assert!(has("number", "1"), "{captures:?}");
    assert!(has("number", "5"), "{captures:?}");
    assert!(
        !captures
            .iter()
            .any(|(name, text)| name == "punctuation.delimiter" && text == ".."),
        "a range operator is not a member-access dot: {captures:?}"
    );
}

#[test]
fn highlights_keep_member_access_dots_beside_a_range() {
    let captures = highlight_captures("let r = {page.first..page.last}");
    let has = |name: &str, text: &str| captures.iter().any(|(n, t)| n == name && t == text);
    assert!(has("operator", ".."), "{captures:?}");
    assert!(has("punctuation.delimiter", "."), "{captures:?}");
}

#[test]
fn highlights_capture_a_key_clause_and_a_loop_key() {
    let captures = highlight_captures(
        "type Member = { key { workspace email } email: string workspace: string }\n\
         let f(ms: Member*) = { for m in ms key m.email { m } }",
    );
    let keyword_keys = captures
        .iter()
        .filter(|(name, text)| name == "keyword" && text == "key")
        .count();
    assert_eq!(keyword_keys, 2, "{captures:?}");
    let has = |name: &str, text: &str| captures.iter().any(|(n, t)| n == name && t == text);
    assert!(has("property", "workspace"), "{captures:?}");
    assert!(has("property", "email"), "{captures:?}");
}

#[test]
fn highlights_do_not_treat_a_name_key_as_a_keyword() {
    let captures = highlight_captures(
        "type Pair = { key: string value: int }\nlet k(p: Pair) = { p.key }\n\
         let r = <Row key={item.id} />\nlet l(key: int*) = { for k in key { k } }\n\
         let b(keys: int*) = { for key in keys { key } }",
    );
    assert!(
        !captures
            .iter()
            .any(|(name, text)| name == "keyword" && text == "key"),
        "{captures:?}"
    );
}

#[test]
fn highlights_capture_an_implicit_case() {
    let captures =
        highlight_captures("type Length = | implicit px { value: float64 } | implicit | auto");
    let named = |name: &str| -> Vec<&str> {
        let found = captures
            .iter()
            .filter(|(n, t)| n == name && t == "implicit");
        found.map(|(_, t)| t.as_str()).collect()
    };
    assert_eq!(named("keyword").len(), 1, "{captures:?}");
    assert_eq!(named("constant").len(), 1, "{captures:?}");
}

#[test]
fn highlights_capture_units() {
    let captures = highlight_captures(
        "type Amount = float64 units { ms  s=1000  %=0.01 }\nlet units: Amount = 1.5s\n\
         let left = {7 % 2}\nlet half = 50%",
    );
    let count = |name: &str, text: &str| {
        captures
            .iter()
            .filter(|(n, t)| n == name && t == text)
            .count()
    };
    assert_eq!(count("keyword", "units"), 1, "{captures:?}");
    for name in ["ms", "s", "%"] {
        assert_eq!(count("attribute", name), 1, "{name}: {captures:?}");
    }
    for number in ["1000", "0.01", "1.5s", "50%"] {
        assert_eq!(count("number", number), 1, "{number}: {captures:?}");
    }
    assert_eq!(count("operator", "%"), 1, "{captures:?}");
}

/// Spec: "Suffixed literals and units are scoped".
#[test]
fn highlights_capture_optional_only_before_units() {
    let captures = highlight_captures(
        "type Opacity = float64 optional units { %=0.01 }\ntype Field = { optional: boolean }",
    );
    let names: Vec<_> = captures
        .iter()
        .filter(|(_, text)| text == "optional")
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(names.iter().filter(|name| **name == "keyword").count(), 1);
    assert!(names.len() > 1, "{captures:?}");
}

/// Spec: "Spreads are highlighted".
#[test]
fn highlights_capture_a_spread_apart_from_a_function_types_dots() {
    let captures = highlight_captures(
        "let box = <Box ...theme.card padding=24 />\ntype View = <function ... />: object",
    );
    let dots = (captures.iter())
        .filter(|(_, text)| text == "...")
        .map(|(name, _)| name.as_str())
        .collect::<Vec<_>>();
    assert_eq!(dots, ["operator", "punctuation.special"], "{captures:?}");
    let has = |name: &str, text: &str| captures.iter().any(|(n, t)| n == name && t == text);
    assert!(has("variable", "theme"), "{captures:?}");
    assert!(has("property", "padding"), "{captures:?}");
}

/// Spec: "Positional declarations and constructions are scoped".
#[test]
fn highlights_capture_records_written_by_position() {
    let source = "export type Step = (seconds: float64, state: State = idle)\n\
         type Turn = | none | rotate(degrees: float64)\n\
         let first: Step = (1, none)\n\
         let turn = rotate(-45)\n\
         let steps = {(2, #f00) Step(3, waiting)}";
    let captures = highlight_captures(source);
    let of = |text: &str| -> Vec<&str> {
        let found = captures.iter().filter(|(_, t)| t == text);
        found.map(|(name, _)| name.as_str()).collect()
    };
    for (field, count) in [("seconds", 1), ("state", 1), ("degrees", 1)] {
        assert!(of(field).contains(&"property"), "{field}: {captures:?}");
        assert_eq!(of(field).len(), count, "{field}: {captures:?}");
    }
    assert_eq!(of("idle"), ["constant"], "{captures:?}");
    assert_eq!(of("rotate"), ["constant", "constant"], "{captures:?}");
    assert_eq!(of("State"), ["type"], "{captures:?}");
    assert_eq!(of("waiting"), ["variable"], "{captures:?}");
    assert!(
        of("Step").contains(&"variable"),
        "a call's name: {captures:?}"
    );
    for number in ["1", "45", "2", "3"] {
        assert_eq!(of(number), ["number"], "{number}: {captures:?}");
    }
    assert_eq!(of("#f00"), ["constant"], "{captures:?}");
    assert_eq!(of("(").len(), 6, "{captures:?}");
    assert!(of("(").iter().all(|name| *name == "punctuation.bracket"));
    assert!(of(",").iter().all(|name| *name == "punctuation.delimiter"));
}
