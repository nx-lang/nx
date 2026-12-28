use nx_syntax::{parse_str, SyntaxKind, SyntaxNode};

fn find_all<'t>(node: &SyntaxNode<'t>, kind: SyntaxKind, out: &mut Vec<SyntaxNode<'t>>) {
    if node.kind() == kind {
        out.push(*node);
    }
    for child in node.children() {
        find_all(&child, kind, out);
    }
}

fn parses(source: &str) -> nx_syntax::SyntaxTree {
    let parsed = parse_str(source, "units.nx");
    assert!(parsed.errors.is_empty(), "{source}: {:?}", parsed.errors);
    parsed.tree.unwrap()
}

fn texts(source: &str, kind: SyntaxKind) -> Vec<String> {
    let tree = parses(source);
    let mut nodes = Vec::new();
    find_all(&tree.root(), kind, &mut nodes);
    nodes.iter().map(|node| node.text().to_string()).collect()
}

fn suffixed(source: &str) -> Vec<String> {
    texts(source, SyntaxKind::SUFFIXED_LITERAL)
}

/// The one diagnostic a source has, as its code and message.
fn error(source: &str) -> (String, String) {
    let parsed = parse_str(source, "units.nx");
    let errors: Vec<_> = parsed
        .errors
        .iter()
        .map(|e| {
            (
                e.code().unwrap_or_default().to_string(),
                e.message().to_string(),
            )
        })
        .collect();
    assert_eq!(errors.len(), 1, "{source}: {errors:?}");
    errors.into_iter().next().unwrap()
}

#[test]
fn a_number_and_its_suffix_are_one_literal() {
    for (source, expected) in [
        ("<Box width=50% />", vec!["50%"]),
        ("<Box width={50%} />", vec!["50%"]),
        ("<Box width=50%/>", vec!["50%"]),
        ("let gap = 1.5s", vec!["1.5s"]),
        ("let turn = -90deg", vec!["90deg"]),
        ("let long = 1.5e3ms", vec!["1.5e3ms"]),
        ("let small = 1.5e-3ms", vec!["1.5e-3ms"]),
        ("let columns = {1fr 2fr}", vec!["1fr", "2fr"]),
        ("let spread = {0s..1.5s}", vec!["0s", "1.5s"]),
        ("let full = {0%..100%}", vec!["0%", "100%"]),
        ("let half = {space * 50%}", vec!["50%"]),
        ("let rest = {(50%)}", vec!["50%"]),
        ("let size = 1in", vec!["1in"]),
        (
            "type Box = { width: float64 = 50%  height: float64 = 2 }",
            vec!["50%"],
        ),
        ("let c = {rgb(100%, 50%, 0%)}", vec!["100%", "50%", "0%"]),
    ] {
        assert_eq!(suffixed(source), expected, "{source}");
    }
}

#[test]
fn numbers_and_operators_without_a_suffix_are_unchanged() {
    for source in [
        "let r = {10 % 3}",
        "let r = {i%2}",
        "let r = {10 %3}",
        "let r = {f(1)%2}",
        "let r = {0..10}",
        "let r = {0x1F}",
        "let r = 1.5e3",
        "let r = 1.5E-3",
        "let r = {1..=10}",
    ] {
        assert_eq!(suffixed(source), Vec::<String>::new(), "{source}");
    }
    assert_eq!(texts("let r = 0x1F", SyntaxKind::HEX_LITERAL), ["0x1F"]);
    assert_eq!(texts("let r = 1.5e3", SyntaxKind::REAL_LITERAL), ["1.5e3"]);
}

#[test]
fn element_text_keeps_a_percentage_as_text() {
    let source = "<p>Save 50% today, 10%3 and 1e3</p>";
    assert_eq!(suffixed(source), Vec::<String>::new());
    assert_eq!(
        texts(source, SyntaxKind::TEXT_RUN),
        ["Save 50% today, 10%3 and 1e3"]
    );
}

#[test]
fn a_remainder_glued_to_its_operands_suggests_spaces() {
    for (source, suggestion) in [
        ("let r = {10%3}", "10 % 3"),
        ("let r = {10%n}", "10 % n"),
        ("let r = {10%(n)}", "10 % (n)"),
        ("let r = {10%(n + (2))}", "10 % (n + (2))"),
        ("let r = {1 == 10%3}", "10 % 3"),
        ("let r = {10%3 + 1}", "10 % 3"),
        ("let r = {10%a.b}", "10 % a.b"),
        ("let r = 10%3", "10 % 3"),
    ] {
        let (code, message) = error(source);
        assert_eq!(code, "invalid-number-suffix", "{source}");
        assert!(
            message.contains(&format!("`{suggestion}`")),
            "{source}: {message}"
        );
    }
}

#[test]
fn a_minus_glued_to_a_percent_sign_asks_which_operator_is_meant() {
    for (source, remainder, difference) in [
        ("let r = {10%-n}", "10 % -n", "10% - n"),
        ("let r = {10%-3 + 1}", "10 % -3", "10% - 3"),
        ("let r = {10%-(n)}", "10 % -(n)", "10% - (n)"),
        ("let r = {10%-2.5}", "10 % -2.5", "10% - 2.5"),
        ("let r = {10%-0x1F}", "10 % -0x1F", "10% - 0x1F"),
        ("let r = {10%-1.0e1}", "10 % -1.0e1", "10% - 1.0e1"),
        ("let r = {10%-1.0e-1}", "10 % -1.0e-1", "10% - 1.0e-1"),
    ] {
        let (code, message) = error(source);
        assert_eq!(code, "invalid-number-suffix", "{source}");
        for suggestion in [remainder, difference] {
            assert!(
                message.contains(&format!("`{suggestion}`")),
                "{source}: {message}"
            );
        }
    }
    // A number with a unit was never a remainder's operand.
    assert_eq!(suffixed("let r = {50%-10%}"), ["50%", "10%"]);
    assert_eq!(suffixed("let r = {50%-2.5%}"), ["50%", "2.5%"]);
    assert_eq!(suffixed("let r = {100%-2px}"), ["100%", "2px"]);
    assert_eq!(suffixed("let r = {50%-1.0e1%}"), ["50%", "1.0e1%"]);
    assert_eq!(suffixed("let r = {50%-1.5e-3ms}"), ["50%", "1.5e-3ms"]);
    assert_eq!(suffixed("let r = {100%-0x}"), ["100%", "0x"]);
    assert_eq!(suffixed("let r = {10% - n}"), ["10%"]);
}

#[test]
fn an_exponent_without_a_fraction_suggests_one() {
    for (source, suggestion) in [
        ("let r = 1e3", "1.0e3"),
        ("let r = {2E10}", "2.0E10"),
        ("let r = {1e-3}", "1.0e-3"),
    ] {
        let (code, message) = error(source);
        assert_eq!(code, "invalid-number-suffix", "{source}");
        assert!(
            message.contains(&format!("`{suggestion}`")),
            "{source}: {message}"
        );
    }
}

#[test]
fn a_suffix_no_type_could_take_is_reported() {
    for (source, expected) in [
        ("let r = 0x1Fpx", "hexadecimal"),
        ("let r = 2m2", "`m2` is not a unit"),
        ("let r = 2_px", "`_px` is not a unit"),
        (
            "let f(n:int): int = {if n is { 50% => {1} else => {2} }}",
            "A match pattern",
        ),
        (
            "let f(n:int): int = {if n is { -5px => {1} else => {2} }}",
            "A match pattern",
        ),
        (
            "let f(n:float64): int = {if n is { in 0%..=100% => {1} else => {2} }}",
            "A match pattern",
        ),
        ("type A = float64 where <= 100%", "A `where` clause"),
        ("type A = float64 where >= -5px", "A `where` clause"),
        ("type A = float64 units { s=1000ms }", "A unit's factor"),
    ] {
        let parsed = parse_str(source, "units.nx");
        assert!(!parsed.errors.is_empty(), "{source}");
        for diagnostic in &parsed.errors {
            assert_eq!(diagnostic.code(), Some("invalid-number-suffix"), "{source}");
            assert!(
                diagnostic.message().contains(expected),
                "{source}: {}",
                diagnostic.message()
            );
        }
    }
}

#[test]
fn a_units_clause_follows_a_type_or_a_case() {
    for (source, expected) in [
        ("type Duration = float64 where finite && >= 0.0 units { ms  s=1000 }", vec!["ms", "s=1000"]),
        ("type Duration = float64 units { ms  s = 1000 }", vec!["ms", "s = 1000"]),
        ("type Channel = float64 units { %=2.55 }", vec!["%=2.55"]),
        ("type Channel = float64 units { px  %=1 }", vec!["px", "%=1"]),
        ("type Other = Duration units { min=60000 }", vec!["min=60000"]),
        ("type A = B units { x }\n\ntype C = float64", vec!["x"]),
        ("type Opacity = float64 where in 0.0..=1.0 optional units { %=0.01 }", vec!["%=0.01"]),
        ("type Loose = Duration optional units { ms }", vec!["ms"]),
        (
            "type Length = | auto | px { value: float64 } units { px  in=96 } | percent { value: float64 } units { % }",
            vec!["px", "in=96", "%"],
        ),
        ("type Length = px { value: float64 } units { px } | auto", vec!["px"]),
        // A case may hold only inherited fields.
        ("type Length extends Base = | px units { px } | auto", vec!["px"]),
        ("type Length extends Base = px units { px } | auto units { a }", vec!["px", "a"]),
        ("type Mask = int units { b  kb=0x400 }", vec!["b", "kb=0x400"]),
        // Words that are keywords elsewhere.
        ("type A = float64 units { in  if=2  type=3  units=4 }", vec!["in", "if=2", "type=3", "units=4"]),
    ] {
        assert_eq!(texts(source, SyntaxKind::UNIT_DEFINITION), expected, "{source}");
    }
}

#[test]
fn units_stays_usable_as_a_name() {
    for source in [
        "type Gradient = { units: GradientUnits  from: float64 }",
        "type Paint = | linear { units: GradientUnits } | none",
        "let units = 3",
        "let f(units:int): int = { units }",
        "<Gradient units=box />",
        "type units = float64 units { units }",
        "type optional = float64",
        "type Field = { optional: boolean  units: int }",
        "type Rate = optional optional units { %=0.01 }",
        "type A = | optional | units { units: int }",
        "type A = | optional { value: int } | none",
        "let optional = 3\n\nlet f(optional:int): int = { optional }",
        "type A = B\n\nlet optional = 2",
        "type A = B\n\nlet units = 2",
    ] {
        parses(source);
    }
}

/// On a union case `implicit` says whether a plain number is accepted.
#[test]
fn optional_units_belong_on_a_numeric_alias() {
    for (source, advice) in [
        (
            "type L = | px { value: float64 } optional units { px } | auto",
            "write `implicit px`",
        ),
        (
            "type L extends B = | px optional units { px } | auto",
            "write `implicit px`",
        ),
        (
            "type L = px { value: float64 } optional units { px } | auto",
            "write `implicit px`",
        ),
        (
            "type L = | px(value: float64) optional units { px } | auto",
            "write `implicit px`",
        ),
        (
            "type L = | implicit px { value: float64 } optional units { px }",
            "leave `optional` out",
        ),
    ] {
        let (code, message) = error(source);
        assert_eq!(code, "invalid-units", "{source}");
        assert!(message.contains(advice), "{source}: {message}");
    }
}

#[test]
fn a_malformed_units_clause_is_reported() {
    for (source, expected) in [
        ("type A = float64 units {}", "at least one unit"),
        ("type A = float64 units { ms ms=2 }", "`ms` is listed twice"),
        ("type A = float64 units { %=1  %=2 }", "`%` is listed twice"),
        ("type A = float64 units { px  % }", "`%=0.01`"),
        ("type A = float64 units { m2 }", "`m2` cannot name a unit"),
        ("type A = float64 units { ms=0 }", "positive"),
        ("type A = float64 units { ms=0.0e5 }", "positive"),
        ("type A = float64 units { ms=-1 }", "positive"),
    ] {
        let (code, message) = error(source);
        assert_eq!(code, "invalid-units", "{source}");
        assert!(message.contains(expected), "{source}: {message}");
    }
}

#[test]
fn units_on_a_type_written_in_place_ask_for_an_alias() {
    for source in [
        "export let d: float64 units { s=1000 } = 5",
        "type A = {\n  d: float64 units { s=1000 }\n  e: int\n}",
        "type A = {\n  d: float64 optional units { s=1000 }\n  e: int\n}",
        "export let d: float64 optional units { s=1000 } = 5",
        "type A = {\n  d: float64 where >= 0.0 units { ms s=1000 } = 5s\n}",
        "let f(d: float64 units { s=1 }) = { d }",
        "component <A d: float64 units { s=1 } /> = { <p/> }",
    ] {
        let (code, message) = error(source);
        assert_eq!(code, "invalid-units", "{source}");
        assert!(message.contains("type alias"), "{source}: {message}");
    }
}
