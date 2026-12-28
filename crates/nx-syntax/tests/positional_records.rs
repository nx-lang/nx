//! Types declared with parentheses, and values written with them: what the grammar takes, and what
//! an author is told where it is something else.

use nx_syntax::{parse_str, SyntaxKind, SyntaxNode};

/// Each diagnostic of `source`: its code, the text it points at, and its message.
fn errors(source: &str) -> Vec<(String, String, String)> {
    parse_str(source, "positional.nx")
        .errors
        .iter()
        .map(|diagnostic| {
            let range = std::ops::Range::<usize>::from(diagnostic.labels()[0].range);
            (
                diagnostic.code().unwrap_or_default().to_string(),
                source[range].to_string(),
                diagnostic.message().to_string(),
            )
        })
        .collect()
}

#[track_caller]
fn accepted(source: &str) {
    assert_eq!(errors(source), [], "`{source}`");
}

/// Checks that `source` has one error, at `at`, whose message holds `form`.
#[track_caller]
fn rejected(source: &str, code: &str, at: &str, form: &str) {
    let found = errors(source);
    assert_eq!(found.len(), 1, "`{source}`: {found:?}");
    assert_eq!(
        (found[0].0.as_str(), found[0].1.as_str()),
        (code, at),
        "`{source}`: {found:?}"
    );
    assert!(found[0].2.contains(form), "`{source}`: {}", found[0].2);
}

/// The kinds of the nodes in `source` among `wanted`, in order.
fn kinds(source: &str, wanted: &[SyntaxKind]) -> Vec<SyntaxKind> {
    fn walk(node: SyntaxNode, wanted: &[SyntaxKind], found: &mut Vec<SyntaxKind>) {
        if wanted.contains(&node.kind()) {
            found.push(node.kind());
        }
        for child in node.children() {
            walk(child, wanted, found);
        }
    }
    let result = parse_str(source, "positional.nx");
    assert!(result.errors.is_empty(), "`{source}`: {:?}", result.errors);
    let mut found = Vec::new();
    walk(result.tree.expect("a tree").root(), wanted, &mut found);
    found
}

const DECLARATION: &str = "invalid-positional-declaration";
const CONSTRUCTION: &str = "invalid-construction";

#[test]
fn a_type_is_declared_with_parentheses() {
    for source in [
        "type Point = (x: float64, y: float64)",
        "export type Id = (value: string)",
        "type Option = (\n  /// What is sent.\n  value: string,\n  label: string, /// What is shown.\n  enabled: boolean = true,\n  hint?: string\n)",
        "type Stop = (offset: float64 where in 0.0..=1.0, content color: Color)",
        "type Tag extends Base = (label: string)",
        "type Transform = translate(x: float64 = 0, y: float64 = 0) | rotate(degrees: float64)",
        "type Transform = translate(x: float64) | matrix { a: float64 } | none",
        "type Length = auto | implicit px(value: float64) units { px in=96 }",
        "type Id = | id(value: string)",
        "type U = | implicit(value: string)",
    ] {
        accepted(source);
    }
}

#[test]
fn a_type_in_parentheses_stays_an_alias() {
    let wanted = [SyntaxKind::TYPE_DEFINITION, SyntaxKind::RECORD_DEFINITION];
    for source in [
        "type Name = (string)",
        "type Name = (other.Name)?",
        "type Name = (content)",
        "type Pick = (<function a: int />: string)?",
    ] {
        assert_eq!(
            kinds(source, &wanted),
            [SyntaxKind::TYPE_DEFINITION],
            "`{source}`"
        );
    }
    assert_eq!(
        kinds("type Name = (value: string)", &wanted),
        [SyntaxKind::RECORD_DEFINITION]
    );
}

#[test]
fn a_construction_is_written_where_a_value_is() {
    for source in [
        "let p: Point = (10, 20)",
        "let origin(): Point = (0, 0)",
        "let f(p: Point = (0, 0)): Point = { p }",
        "type Box = { at: Point = (0, 0)  turn: Transform = rotate(0) }",
        "environment center: Point = (0.5, 0.5)",
        "component <Dot at: Point = (0, 0) /> = { state { from: Point = (1, 2) } <Mark at={from} /> }",
        "let v = <Line from=(0, -20) to=({x + 1}, 20) end=<Mark /> by=rotate() stops=((0, #f00), (100%, idle)) />",
        "let v = { (x + 1, 20) }",
        "let v = { shift((1, 2), {(3, 4)}) }",
        "let v = <Line points={(0, a + b) origin (1, 2) f(3)} />",
        "let v = { p == (0, 0) }",
    ] {
        accepted(source);
    }
}

#[test]
fn a_parenthesis_that_does_not_touch_the_name_starts_another_item() {
    let wanted = [
        SyntaxKind::CALL_EXPRESSION,
        SyntaxKind::CONSTRUCTION_EXPRESSION,
        SyntaxKind::PARENTHESIZED_EXPRESSION,
        SyntaxKind::IDENTIFIER_EXPRESSION,
    ];
    let items = |source: &str| {
        let result = parse_str(source, "positional.nx");
        assert!(result.errors.is_empty(), "`{source}`: {:?}", result.errors);
        kinds(source, &wanted)
    };
    assert_eq!(
        items("let v = { Point (1, 2) }"),
        [
            SyntaxKind::IDENTIFIER_EXPRESSION,
            SyntaxKind::CONSTRUCTION_EXPRESSION
        ]
    );
    assert_eq!(
        items("let v = { Point(1, 2) }")[0],
        SyntaxKind::CALL_EXPRESSION
    );
    assert_eq!(
        items("let v = { (a + b) (1, 2) }"),
        [
            SyntaxKind::PARENTHESIZED_EXPRESSION,
            SyntaxKind::IDENTIFIER_EXPRESSION,
            SyntaxKind::IDENTIFIER_EXPRESSION,
            SyntaxKind::CONSTRUCTION_EXPRESSION
        ]
    );
    assert_eq!(
        items("let v = { (5) }"),
        [SyntaxKind::PARENTHESIZED_EXPRESSION]
    );
}

#[test]
fn what_a_caller_may_omit_comes_last() {
    rejected(
        "type P = (x: float64 = 0, y: float64)",
        "required-field-after-omissible",
        "y: float64",
        "Required field 'y' follows 'x'",
    );
    rejected(
        "type T = move(x?: float64, y: float64) | none",
        "required-field-after-omissible",
        "y: float64",
        "Required field 'y' follows 'x'",
    );
    accepted("type P = { x: float64 = 0  y: float64 }");
}

#[test]
fn a_name_is_declared_once() {
    rejected(
        "let f(a: int, a: int) = { a }",
        "duplicate-parameter",
        "a: int",
        "'a'",
    );
    rejected(
        "type T = move(x: float64, x: float64) | none",
        "duplicate-field",
        "x: float64",
        "'x'",
    );
    rejected(
        "type T = move { x: float64 x: float64 } | none",
        "duplicate-field",
        "x: float64",
        "'x'",
    );
}

#[test]
fn what_needs_braces_says_so() {
    let pair = errors("type Pair = (T: type, first: T)");
    assert_eq!(pair.len(), 1, "{pair:?}");
    assert_eq!(pair[0].1, "T: type");
    assert!(
        pair[0].2.contains("declare the type with `{ }`"),
        "{pair:?}"
    );

    rejected(
        "type Member = (key email, email: string)",
        DECLARATION,
        "key email",
        "declare it with `{ }`",
    );
    rejected(
        "abstract type Named = (name: string)",
        DECLARATION,
        "abstract",
        "declare it with `{ }`",
    );
    rejected(
        "action Moved = (x: float64)",
        DECLARATION,
        "(x: float64)",
        "`Moved = { field: Type }`",
    );
    rejected(
        "component <A emits { Moved(x: float64) } /> = { <B /> }",
        DECLARATION,
        "(x: float64)",
        "`Moved { field: Type }`",
    );
}

#[test]
fn a_list_has_named_fields() {
    rejected(
        "type P = (int, int)",
        DECLARATION,
        "(int, int)",
        "Each field needs a name, as in `(a: int, b: int)`",
    );
    rejected("type P = ()", DECLARATION, "type P = ()", "`type P = { }`");
    rejected("type P = a() | b", DECLARATION, "a()", "write `a`");
}

#[test]
fn a_union_of_one_case_shows_its_bar() {
    rejected(
        "type Id = id(value: string)",
        DECLARATION,
        "id(value: string)",
        "`type Id = | id(value: string)`",
    );
}

#[test]
fn one_value_takes_no_parentheses() {
    rejected(
        "let v = <A width=(5) />",
        CONSTRUCTION,
        "(5)",
        "write `width=5`",
    );
    rejected("let v: int = (5)", CONSTRUCTION, "(5)", "write `5`");
    rejected(
        "let v = <A n=(f(1)) />",
        CONSTRUCTION,
        "(f(1))",
        "write `n={f(1)}`",
    );
    accepted("let v = <A at=id(5) />");
}

#[test]
fn a_pattern_is_not_a_construction() {
    for pattern in ["(0, 0)", "point(0, 0)", "(0)"] {
        rejected(
            &format!(
                "let f(p: Point): string = {{ if p is {{ {pattern} => \"start\" else => \"\" }} }}"
            ),
            CONSTRUCTION,
            pattern,
            "A pattern can't be a construction",
        );
    }
}

#[test]
fn an_expression_without_braces_shows_them() {
    let both = "write `at=({x + 1}, 20)` or `at={(x + 1, 20)}`";
    rejected("let v = <A at=(x + 1, 20) />", CONSTRUCTION, "x + 1", both);
    rejected(
        "let v = <A b=1\n  at=(x + 1, 20) c=\"(\" />",
        CONSTRUCTION,
        "x + 1",
        both,
    );
    rejected(
        "let p: Point = (0, p.x)",
        CONSTRUCTION,
        "p.x",
        "write `(0, {p.x})` or `{(0, p.x)}`",
    );
    rejected(
        "let v = <A turn=rotate(n * 2) />",
        CONSTRUCTION,
        "n * 2",
        "write `turn=rotate({n * 2})` or `turn={rotate(n * 2)}`",
    );
    rejected(
        "let v = <A line=((0, 0), (a + 1, \"),(\")) />",
        CONSTRUCTION,
        "a + 1",
        "write `line=((0, 0), ({a + 1}, \"),(\"))`",
    );
    rejected(
        "let v = <A width=(a + 1) />",
        CONSTRUCTION,
        "a + 1",
        "write `width={a + 1}`",
    );
}

#[test]
fn a_qualified_name_without_braces_shows_the_case() {
    rejected(
        "let v = <A transform=Transform.rotate(45) />",
        CONSTRUCTION,
        "Transform.rotate(45)",
        "write `transform=rotate(45)` for a union's case, or `transform={Transform.rotate(45)}`",
    );
    rejected(
        "let t: Transform = Transform.rotate(45)",
        CONSTRUCTION,
        "Transform.rotate(45)",
        "write `rotate(45)` for a union's case, or `{Transform.rotate(45)}`",
    );
}

/// An error somewhere else in the file doesn't make a good construction or a declaration wrong.
#[test]
fn a_file_with_another_error_reports_only_that() {
    let good = "type P = (x: int = 1, y?: int)\nlet a = <A at=(0, -20.5) b=(idle, <B c=(1, 2) />, {x + 1}) c=rotate() /> // d=(x + 1, 2)\nlet b = \"c=(x + 1, 2)\"\n";
    for (code, _, message) in errors(&format!("{good}let c = <A d=1 + />\n")) {
        assert_ne!(code, CONSTRUCTION, "{message}");
    }
}

/// Parentheses that the parser could only read in part say nothing about how many values they hold.
#[test]
fn broken_parentheses_are_not_around_one_value() {
    for value in ["(x + 1, {x})", "(1 2)", "()", "(1,)", "(-x, 1)"] {
        let found = errors(&format!("let v = <A at={value} />"));
        assert_eq!(found.len(), 1, "{value}: {found:?}");
        assert!(!found[0].2.contains("One value"), "{value}: {found:?}");
    }
}

#[test]
fn every_expression_without_braces_is_reported() {
    let source = "let a = <A at=(1, x + 1) />\n\
                  // c=(x + 2, 1)\n\
                  let b = <B n=(x + 3) /> /* d=(x + 4, 1) */\n\
                  let c = <p>e=(x + 5, 1) and \"</p>\n\
                  let d: P = (x + 6, \"f=(x + 7, 1)\")\n";
    let found = errors(source);
    let places: Vec<_> = found
        .iter()
        .map(|(code, at, _)| (code.as_str(), at.as_str()))
        .collect();
    assert_eq!(
        places,
        ["x + 1", "x + 3", "x + 6"].map(|at| (CONSTRUCTION, at)),
        "{found:?}"
    );
}
