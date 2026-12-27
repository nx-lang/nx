//! Dotted tags and calls that begin with an import alias.

use crate::same_program::{assert_same_program, build, errors, images};

const LIBRARY: &str = r#"
export abstract external component <Node />
export external component <Button extends Node label: string />
export type ButtonTemplate = <function label: string />: Node
export type Theme = { name: string button: ButtonTemplate }
export let <Plain label: string />: Node = <Button label={"plain " + label} />
export let theme: Theme = <Theme name="light" button={Plain} />
export let sub(a: int, b: int): int = { a - b }
"#;

fn aliased(body: &str) -> String {
    format!("import \"./lib/ui.nx\" as ui\n{body}")
}

fn plain(body: &str) -> String {
    format!("import \"./lib/ui.nx\"\n{body}")
}

/// Specs: "An import alias", "A value behind an import alias", "A field called by position".
#[test]
fn an_alias_leads_to_what_the_module_declares() {
    for (with_alias, without) in [
        (
            "let root() = <ui.Button label=\"a\" />",
            "let root() = <Button label=\"a\" />",
        ),
        (
            "let root() = { ui.sub(5, 2) }",
            "let root() = { sub(5, 2) }",
        ),
    ] {
        assert_same_program(LIBRARY, &plain(without), &aliased(with_alias));
    }
    // Generated code doesn't call function values yet.
    let image = |main: String| images(&build(LIBRARY, &main));
    assert!(
        image(aliased("let root() = <ui.theme.button label=\"a\" />"))
            == image(plain("let root() = <theme.button label=\"a\" />"))
    );
}

/// Spec: "A value with the name of an alias".
#[test]
fn a_prop_with_the_name_of_an_alias_leaves_the_component() {
    let page = |prop: &str, tag: &str| {
        format!(
            "type Look = {{ name: string }}\n\
             component <Page {prop}: Look /> = {{ <{tag} label={{{prop}.name}} /> }}\n\
             let root() = <Page {prop}=<Look name=\"a\" /> />"
        )
    };
    let found = errors(LIBRARY, &aliased(&page("ui", "ui.Button")));
    assert_eq!(found, Vec::<String>::new());
    let found = errors(LIBRARY, &aliased(&page("ui", "ui.nope")));
    assert_eq!(found.len(), 1, "{found:?}");
}

/// Spec: "A value behind an import alias".
#[test]
fn a_value_behind_an_alias_is_an_error_as_a_tag() {
    let of = |tag: &str| errors(LIBRARY, &aliased(&format!("let root() = <{tag} />")));
    let name = of("ui.theme.name");
    assert_eq!(name.len(), 1, "{name:?}");
    assert!(
        name[0].starts_with("`ui.theme.name` is a value of type string"),
        "{name:?}"
    );
    let nope = of("ui.theme.nope");
    assert_eq!(nope.len(), 1, "{nope:?}");
    assert!(nope[0].contains("nope"), "{nope:?}");
}
