//! `else if`, which NX writes as a condition list: one error for a chain, with the form to write.

use nx_syntax::parse_str;

/// Each diagnostic of `source` as the text it points at and its message.
fn errors(source: &str) -> Vec<(String, String)> {
    parse_str(source, "else-if.nx")
        .errors
        .iter()
        .map(|diagnostic| {
            let range = std::ops::Range::<usize>::from(diagnostic.labels()[0].range);
            (source[range].to_string(), diagnostic.message().to_string())
        })
        .collect()
}

#[track_caller]
fn reported(source: &str, count: usize, form: &str) {
    let found = errors(source);
    assert_eq!(found.len(), count, "`{source}`: {found:?}");
    for (at, message) in found {
        assert!(
            at.starts_with("else") && at.ends_with("if"),
            "`{source}`: {at}"
        );
        assert!(message.contains("NX has no `else if`"), "{message}");
        assert!(message.contains(form), "`{source}`: {message}");
    }
}

const LIST: &str = "`if { a => … b => … else => … }`";

#[test]
fn a_chain_is_one_error_wherever_an_if_can_be_written() {
    for source in [
        "let f(n: int): int = { if n == 1 { 1 } else if n == 2 { 2 } else { 3 } }",
        "let f(n: int): int = { if n == 1 { 1 } else if n == 2 { 2 } else if n == 3 { 3 } else { 4 } }",
        "let f(n: int): int = { if n == 1 { 1 } else if n == 2 { 2 } else if n == 3 { 3 } else if n == 4 { 4 } }",
        "let f(n: int): int = { if n == 1 { 1 }\n  else\n  if n == 2 { 2 } else { 3 } }",
        "let f(n: int): int = { if n == 1 { 1 } else // then\n if n == 2 { 2 } }",
        "let f(a: boolean): int* = { 1 if a { 2 } else if !a { 3 } 4 }",
        "let f(a: boolean) = <Box if a { width=1 } else if !a { width=2 } />",
        "let f(a: boolean) = <Box if a { width=1 } else if !a { width=2 } else { width=3 } height=4 />",
        "let f(a: boolean) = <Box>if a { <X/> } else if !a { <Y/> }</Box>",
        "let f(a: boolean) = <Box><A/> if a { <X/> } else if !a { <Y/> } else { <Z/> } <B/></Box>",
        "let f(a: boolean) = <Box onTapped={if a { <X/> } else if !a { <Y/> }} />",
        "let f(a: boolean) = <Box width={if a { 1 } else if { !a => 2 else => 3 }} />",
        // A chain that ends in a match starts with conditions.
        "let f(a: boolean, s: S): int = { if a { 1 } else if !a { 2 } else if s is { idle => 3 } }",
    ] {
        reported(source, 1, LIST);
    }
}

#[test]
fn separate_chains_are_separate_errors() {
    reported(
        "let f(a: boolean) = <Box width={if a { 1 } else if !a { 2 }} height={if a { 1 } else if !a { 2 }} />",
        2,
        LIST,
    );
    // One in a branch of another, also in a later link of the chain.
    reported(
        "let f(a: boolean): int = { if a { if a { 1 } else if !a { 2 } } else if !a { if a { 3 } else if !a { 4 } } }",
        3,
        LIST,
    );
}

#[test]
fn before_a_match_the_error_shows_braces() {
    for source in [
        "let f(done: boolean, state: S): int = { if done { 0 } else if state is { idle => 1 busy => 2 } }",
        "let f(done: boolean, state: S) = <Box if done { width=0 } else if state is { idle => width=1 } />",
        "let f(done: boolean, state: S) = <Box>if done { <A/> } else if state is { idle => <B/> }</Box>",
    ] {
        reported(source, 1, "`else { if state is { … } }`");
    }
}

#[test]
fn an_if_in_braces_after_else_and_text_are_unchanged() {
    for source in [
        "let f(a: boolean): int = { if a { 1 } else { if !a { 2 } else { 3 } } }",
        "let f(a: boolean) = <Box if a { width=1 } else { if !a { width=2 } } />",
        "let f(a: boolean) = <Box>if a { <X/> } else { if !a { <Y/> } }</Box>",
        "let a = <p>or else if you like</p>",
        "let a = <p:>else if you like</p>",
        "let a = <p>otherwise <b>or</b> or else if you like</p>",
    ] {
        assert_eq!(errors(source), [], "`{source}`");
    }
}
