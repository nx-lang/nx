use nx_syntax::{parse_str, SyntaxKind, SyntaxNode};

fn find_all<'t>(node: &SyntaxNode<'t>, kind: SyntaxKind, out: &mut Vec<SyntaxNode<'t>>) {
    if node.kind() == kind {
        out.push(*node);
    }
    for child in node.children() {
        find_all(&child, kind, out);
    }
}

fn spreads(source: &str) -> Vec<String> {
    let parsed = parse_str(source, "spread.nx");
    assert!(parsed.errors.is_empty(), "{source}: {:?}", parsed.errors);
    let tree = parsed.tree.unwrap();
    let mut nodes = Vec::new();
    find_all(&tree.root(), SyntaxKind::PROPERTY_SPREAD, &mut nodes);
    nodes.iter().map(|node| node.text().to_string()).collect()
}

/// The one diagnostic a source has, as its code and message.
fn error(source: &str) -> (String, String) {
    let parsed = parse_str(source, "spread.nx");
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
fn a_spread_is_an_entry_of_every_property_list() {
    for (source, expected) in [
        ("<Box ...look />", vec!["...look"]),
        ("<Box ...look/>", vec!["...look"]),
        ("<Box ...look>{1}</Box>", vec!["...look"]),
        ("<Box ...look padding=24 />", vec!["...look"]),
        ("<Box padding=8 ...look x=1 />", vec!["...look"]),
        ("<Box ...theme.card />", vec!["...theme.card"]),
        (
            "<Box ...env.card ...props />",
            vec!["...env.card", "...props"],
        ),
        ("<Box ...{lookFor(size)} a=1 />", vec!["...{lookFor(size)}"]),
        ("<Box\n  ...look // the look\n  a=1\n/>", vec!["...look"]),
        (
            "<p: ...look>hi <b ...bold>there</b></p>",
            vec!["...look", "...bold"],
        ),
        (
            "<Box if raised { ...look } else { padding=0 } />",
            vec!["...look"],
        ),
        (
            "<Box if x is { a.b => ...look.x b, c => q=1 else => ...{y} } />",
            vec!["...look.x", "...{y}"],
        ),
        (
            "<Box if { a => ...look b? => ...other p=1 else => ...last } />",
            vec!["...look", "...other", "...last"],
        ),
    ] {
        assert_eq!(spreads(source), expected, "{source}");
    }
}

#[test]
fn the_function_type_with_unspecified_parameters_is_unchanged() {
    assert!(spreads("type View = <function ... />: object").is_empty());
}

#[test]
fn an_operand_that_needs_braces_is_shown_in_them() {
    for (operand, braced) in [
        ("...lookFor(size)", "...{lookFor(size)}"),
        ("...lookFor(a b) y=1", "...{lookFor(a b)}"),
        ("...<Look />", "...{<Look />}"),
        ("...<Look /> y=1", "...{<Look />}"),
        ("...look?", "...{look?}"),
        ("...a ?? b y=1", "...{a ?? b}"),
        ("...look with { a=1 }", "...{look with { a=1 }}"),
        ("...(look)", "...{(look)}"),
        ("...12", "...{12}"),
    ] {
        let (code, message) = error(&format!("let x = <Box {operand} />"));
        assert_eq!(code, "invalid-spread", "{operand}: {message}");
        assert!(
            message.contains(&format!("`{braced}`")),
            "{operand}: {message}"
        );
    }
}

#[test]
fn a_spread_of_nothing_is_reported() {
    for source in ["<Box ... />", "<Box ...>{1}</Box>", "<Box ... padding=1 />"] {
        let (code, message) = error(source);
        assert_eq!(code, "invalid-spread", "{source}: {message}");
        assert!(message.contains("needs a value"), "{source}: {message}");
    }
}
