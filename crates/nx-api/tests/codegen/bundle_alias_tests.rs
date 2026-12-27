//! A field of a bundle takes the update record of the environment value's record, however this file
//! spells it, and no other record's.

use crate::same_program::{assert_same_program, errors};

const LIBRARY: &str = r#"
export type Radius = { md: int = 6 lg: int = 8 }
export type Theme = { radius: Radius = <Radius /> name: string = "light" }
export environment radius: Radius = <Radius />
export environment theme: Theme = <Theme />
export let show(): int* = { env.radius.md env.radius.lg env.theme.radius.md }
"#;

/// The bundles that set the radius to `update`: built, patched and written in the `provide`.
fn uses(update: &str, import: &str, prefix: &str) -> Vec<String> {
    let show = format!("{prefix}show()");
    [
        format!("let root() = {{ provide env with <env.Update radius=<{update} md=5 /> /> {{ {show} }} }}"),
        format!("let root() = {{ provide env with {{ radius=<{update} md=5 /> }} {{ {show} }} }}"),
        format!(
            "let brand = <env.Update theme=<{prefix}Theme name=\"a\" /> />\n\
             let root() = {{ provide env with brand with {{ radius=<{update} md=5 /> }} {{ {show} }} }}"
        ),
        format!(
            "let root() = {{ provide env with {{ theme.radius=<{update} md=5 /> }} {{ {show} }} }}"
        ),
    ]
    .into_iter()
    .map(|body| format!("import {import}\n{body}"))
    .collect()
}

#[test]
fn a_bundle_field_takes_the_update_record_by_any_name_for_it() {
    let plain = uses("Radius.Update", "\"./lib/ui.nx\"", "");
    let aliased = uses("ui.Radius.Update", "\"./lib/ui.nx\" as ui", "ui.");
    for (plain, aliased) in plain.iter().zip(&aliased) {
        assert_same_program(LIBRARY, plain, aliased);
    }
    // A selective import has no environment values, so this file declares one.
    let own = |import: &str, record: &str| {
        format!(
            "import {import}\nenvironment own: {record} = <{record} />\n\
             let root() = {{ provide env with {{ own=<{record}.Update md=5 /> }} {{ env.own.md }} }}"
        )
    };
    assert_same_program(
        LIBRARY,
        &own("\"./lib/ui.nx\"", "Radius"),
        &own("{ Radius as Ui.Radius } from \"./lib/ui.nx\"", "Ui.Radius"),
    );
}

#[test]
fn a_bundle_field_refuses_another_records_update() {
    let own = uses("Radius.Update", "\"./lib/ui.nx\" as ui", "ui.");
    for program in own {
        let found = errors(
            LIBRARY,
            &format!("{program}\ntype Radius = {{ md: int = 1 }}"),
        );
        assert_eq!(found.len(), 1, "{program}: {found:?}");
        assert!(found[0].contains("ui.nx"), "{program}: {found:?}");
        assert!(found[0].contains("main.nx"), "{program}: {found:?}");
    }
}
