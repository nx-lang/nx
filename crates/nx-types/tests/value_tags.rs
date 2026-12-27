//! Type checking of element tags that are values: `<template … />`, `<theme.button … />` and
//! `<env.buttonTemplate … />`.
//!
//! One case per type-checking scenario that `function-values` has for them. What they draw is
//! checked by the runtimes' conformance program `function-values`.

use nx_types::check_str;

const TYPES: &str = "external component <Text content label?: string />
type Template = <function label: string />: Text
type Theme = { name: string  button: Template  icon?: Template  many?: Template+  any?: <function ... />: Text  make: <function />: Text }
type Look = { theme: Theme }
let <Plain label: string />: Text = <Text label={label} />
let <Empty />: Text = <Text label=\"none\" />
environment buttonTemplate: Template = {Plain}
";

/// Each diagnostic of `source` as its code, its message and the text it points at.
fn diagnostics(source: &str) -> Vec<(String, String, String)> {
    check_str(source, "test.nx")
        .all_diagnostics()
        .iter()
        .map(|diagnostic| {
            let at = diagnostic
                .labels()
                .first()
                .and_then(|label| source.get(std::ops::Range::<usize>::from(label.range)))
                .unwrap_or_default()
                .to_string();
            (
                diagnostic.code().unwrap_or_default().to_string(),
                diagnostic.message().to_string(),
                at,
            )
        })
        .collect()
}

#[track_caller]
fn accepted(source: &str) {
    let found = diagnostics(&format!("{TYPES}{source}"));
    assert!(found.is_empty(), "`{source}`: {found:#?}");
}

/// Checks that `source` has one diagnostic, with `code`, pointing at `at` and saying each of
/// `parts`.
#[track_caller]
fn reported(source: &str, code: &str, at: &str, parts: &[&str]) {
    let found = diagnostics(&format!("{TYPES}{source}"));
    assert_eq!(found.len(), 1, "`{source}`: {found:#?}");
    let (found_code, message, found_at) = &found[0];
    assert_eq!(
        (found_code.as_str(), found_at.as_str()),
        (code, at),
        "`{source}`: {message}"
    );
    for part in parts {
        assert!(message.contains(part), "`{source}`: {message}");
    }
}

#[test]
fn a_function_in_a_field_is_called_by_its_path() {
    accepted("let draw(theme: Theme): Text = <theme.button label=\"Save\" />");
    accepted("let draw(look: Look): Text = <look.theme.button label=\"Save\" />");
    accepted("component <Save theme: Theme /> = { <theme.button label=\"Save\" /> }");
    accepted("component <Save theme: Theme /> = { state { at: Theme = {theme} } <at.make /> }");
    accepted("let draw(themes: Theme+): Text+ = { for theme in themes { <theme.button label=\"Save\" /> } }");
    accepted("let draw(theme: Theme): Text = <theme.button if true { label=\"a\" } else { label=\"b\" } />");
    reported(
        "let draw(theme: Theme): Text = <theme.button />",
        "missing-property",
        "<theme.button />",
        &["'theme.button'", "'label'"],
    );
    reported(
        "let draw(theme: Theme): Text = <theme.button label=\"Save\" wide=true />",
        "unknown-property",
        "wide=true",
        &["wide"],
    );
    // The call has the function's result type.
    reported(
        "let draw(theme: Theme): string = <theme.button label=\"Save\" />",
        "return-type-mismatch",
        "let draw(theme: Theme): string = <theme.button label=\"Save\" />",
        &["expects string, found Text"],
    );
}

#[test]
fn a_function_in_the_environment_is_called_by_its_name() {
    accepted("component <Save label: string /> = { <env.buttonTemplate ...props /> }");
    accepted(
        "let a = { provide env.buttonTemplate={Plain} { <env.buttonTemplate label=\"a\" /> } }",
    );
    accepted("environment theme: Theme = <Theme name=\"a\" button={Plain} make={Empty} />\nlet a() = <env.theme.button label=\"a\" />");
    reported(
        "let a() = <env.buttonTemplat label=\"a\" />",
        "unknown-environment-value",
        "env.buttonTemplat",
        &["buttonTemplat"],
    );
    accepted("let a = <env.Update buttonTemplate={Plain} />");
}

#[test]
fn a_value_that_is_declared_later_is_called() {
    accepted(
        "let save() = <look.button label=\"Save\" />
let look = <Theme name=\"a\" button={Plain} make={Empty} />",
    );
    accepted(
        "let save = <look.theme.button label=\"Save\" />
let look = { theme }
let theme = <Look theme=<Theme name=\"a\" button={Plain} make={Empty} /> />",
    );
}

#[test]
fn a_function_that_may_be_empty_needs_a_test() {
    accepted(
        "component <Save template?: Template /> = { if template? { <template label=\"Save\" /> } }",
    );
    accepted(
        "let draw(theme: Theme): Text? = { if theme.icon? { <theme.icon label=\"Save\" /> } }",
    );
    accepted("let icon(theme: Theme): Text = { if !theme.icon? { <Empty /> } else { <theme.icon label=\"Save\" /> } }");
    reported(
        "component <Save template?: Template /> = { <template label=\"Save\" /> }",
        "tag-may-be-empty",
        "template",
        &[
            "`template` may be empty",
            "if template? { <template ... /> }",
        ],
    );
    reported(
        "let draw(theme: Theme): Text = <theme.icon label=\"Save\" />",
        "tag-may-be-empty",
        "theme.icon",
        &["if theme.icon? { <theme.icon ... /> }"],
    );
    // A declaration of the name doesn't stand in for the value, as it doesn't for one that is
    // always there.
    reported(
        "let <template label: string />: Text = <Text />\n\
         component <Save template?: Template /> = { <template label=\"Save\" /> }",
        "tag-may-be-empty",
        "template",
        &[],
    );
    reported(
        "let draw(theme: Theme): Text = <theme.many label=\"Save\" />",
        "tag-may-be-empty",
        "theme.many",
        &["several functions", "for item in theme.many"],
    );
    reported(
        "let draw(theme: Theme): Text = <theme.any label=\"Save\" />",
        "function-reference-not-callable",
        "<theme.any label=\"Save\" />",
        &["'theme.any'"],
    );
}

#[test]
fn a_dotted_tag_that_starts_with_a_value_is_never_an_element() {
    reported(
        "let draw(theme: Theme) = <theme.name />",
        "tag-not-a-function",
        "theme.name",
        &["`theme.name` is a value of type string"],
    );
    reported(
        "let draw(theme: Theme) = <theme.nope label=\"a\" />",
        "unknown-record-field",
        "theme.nope",
        &[],
    );
    // What a rejected element holds is still checked.
    let source = format!(
        "{TYPES}let draw(theme: Theme) = <theme.name a={{1 + true}}><b c={{nope}} /></theme.name>"
    );
    assert_eq!(diagnostics(&source).len(), 3, "{:#?}", diagnostics(&source));
    accepted("let draw(label: string) = <label />");
    accepted("let draw() = <svg.path d=\"M0\" />");
}

#[test]
fn a_declaration_that_a_dotted_tag_names_is_used() {
    accepted("type S = idle | failed { message: string }\nlet a = <S.failed message=\"a\" />");
    // Also where a value has the name before the dot.
    accepted(
        "type S = idle | failed { message: string }\nlet a(S: Theme) = <S.failed message=\"a\" />",
    );
    accepted("type R = { a: int }\nlet a = <R.Update a=1 />");
    accepted("component <C /> = { state { a: int = 1 } <Text label=\"{a}\" /> }\nlet a = <C.State a=1 />");
}

#[test]
fn a_function_typed_value_is_never_called_by_position() {
    for (call, form) in [
        ("theme.button(\"Save\")", "<theme.button label=... />"),
        ("theme.make()", "<theme.make />"),
        (
            "env.buttonTemplate(\"Save\")",
            "<env.buttonTemplate label=... />",
        ),
        (
            "(theme.icon ?? theme.button)(\"Save\")",
            "a function that has a parameter of its type",
        ),
    ] {
        reported(
            &format!("let draw(theme: Theme) = {{ {call} }}"),
            "positional-call-of-function-value",
            call,
            &[form],
        );
    }
    accepted("let double(n: int): int = {n * 2}\nlet a = { double(4) }");
}
