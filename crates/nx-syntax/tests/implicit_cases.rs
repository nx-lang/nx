use nx_syntax::{parse_str, SyntaxNode};

/// The name of each union case in `source`, and whether it is marked `implicit`.
fn cases(source: &str) -> Vec<(String, bool)> {
    fn collect(node: &SyntaxNode<'_>, out: &mut Vec<(String, bool)>) {
        if node.kind() == nx_syntax::SyntaxKind::UNION_CASE {
            let name = node.child_by_field("name").expect("a case has a name");
            out.push((
                name.text().to_string(),
                node.child_by_field("implicit").is_some(),
            ));
        }
        for child in node.children() {
            collect(&child, out);
        }
    }
    let parsed = parse_str(source, "implicit.nx");
    assert!(parsed.errors.is_empty(), "{source}: {:?}", parsed.errors);
    let mut out = Vec::new();
    collect(&parsed.tree.unwrap().root(), &mut out);
    out
}

#[test]
fn a_case_takes_the_modifier_before_its_name() {
    for (source, expected) in [
        ("type L = | auto | implicit px { value: float64 }", vec![("auto", false), ("px", true)]),
        ("type L = implicit px { value: float64 } | auto", vec![("px", true), ("auto", false)]),
        ("type L = | implicit px { value: float64 }", vec![("px", true)]),
        (
            "type L =\n  | implicit px { value: float64 } units { px  in=96 }\n  | percent { value: float64 } units { % }\n\nlet a = 1",
            vec![("px", true), ("percent", false)],
        ),
        // A case that holds only inherited fields.
        ("type L extends Base = | implicit px units { px } | auto", vec![("px", true), ("auto", false)]),
        ("type L extends Base = | implicit px | auto", vec![("px", true), ("auto", false)]),
        // Words that start a `units` clause.
        ("type L = | implicit optional { value: float64 } | auto", vec![("optional", true), ("auto", false)]),
        ("type L = | implicit units { value: float64 } | auto", vec![("units", true), ("auto", false)]),
        ("type L = implicit units { value: float64 } units { px } | auto", vec![("units", true), ("auto", false)]),
        ("type L = | implicit optional(value: float64) | implicit units(value: float64)", vec![("optional", true), ("units", true)]),
    ] {
        let expected: Vec<_> = expected.into_iter().map(|(n, i)| (n.to_string(), i)).collect();
        assert_eq!(cases(source), expected, "{source}");
    }
}

#[test]
fn implicit_stays_usable_as_a_name() {
    for (source, expected) in [
        ("type Kind = implicit | explicit", vec![("implicit", false), ("explicit", false)]),
        ("type Kind = | explicit | implicit", vec![("explicit", false), ("implicit", false)]),
        ("type Kind = | implicit { value: int } | none", vec![("implicit", false), ("none", false)]),
        ("type L extends Base = | implicit units { px  in=96 } | none", vec![("implicit", false), ("none", false)]),
        ("type Kind = | implicit implicit { value: int } | none", vec![("implicit", true), ("none", false)]),
        ("type A = { implicit: bool }\n\nlet implicit = 1\n\nlet f(implicit:int): int = { implicit }", vec![]),
        ("type A = implicit\n\nlet a: implicit = 1\n\nlet b: implicit.Update = { a }", vec![]),
        ("let a = {implicit + 1}\n\nlet b = {implicit.value}\n\nlet c = {implicit(1)}", vec![]),
        ("let f(x:Kind) = { if x is { implicit => 1 Kind.implicit => 2 else => 3 } }", vec![]),
        ("let a = implicit\n\nlet b = <Box kind=implicit implicit=1>{implicit}</Box>", vec![]),
        ("let a = <implicit.Row implicit={implicit} />\n\nlet b = <implicit/>", vec![]),
        ("import { implicit } from \"./a\"\n\nlet implicit(a:implicit) = { a }", vec![]),
    ] {
        let expected: Vec<_> = expected.into_iter().map(|(n, i)| (n.to_string(), i)).collect();
        assert_eq!(cases(source), expected, "{source}");
    }
}
