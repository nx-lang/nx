//! Checking spreads, `<Box ...look />`, and `props`: which fields set which properties, what is
//! reported, and the warning for inherited props that go nowhere, from the `add-property-spread`
//! change.

use nx_diagnostics::Severity;
use nx_types::{check_str, ModuleArtifact};

fn found(result: &ModuleArtifact, severity: Severity) -> Vec<(String, String)> {
    result
        .all_diagnostics()
        .iter()
        .filter(|diagnostic| diagnostic.severity() == severity)
        .map(|diagnostic| {
            (
                diagnostic.code().unwrap_or("").to_string(),
                diagnostic.message().to_string(),
            )
        })
        .collect()
}

fn source(body: &str) -> String {
    format!("{DECLARATIONS}{body}")
}

/// Checks without errors, whatever warnings there are.
fn assert_clean(body: &str) {
    let errors = found(&check_str(&source(body), "test.nx"), Severity::Error);
    assert!(errors.is_empty(), "expected no errors, got: {errors:?}");
}

/// The message of the only error, which has `code` and is at `at`.
fn only_error(body: &str, code: &str, at: &str) -> String {
    let text = source(body);
    let result = check_str(&text, "test.nx");
    let errors = found(&result, Severity::Error);
    let [(found, message)] = errors.as_slice() else {
        panic!("expected one {code}, got: {errors:?}");
    };
    assert_eq!(found, code, "{message}");
    let range = result.errors()[0].labels()[0].range;
    assert_eq!(
        &text[usize::from(range.start())..usize::from(range.end())],
        at,
        "{message}"
    );
    message.clone()
}

fn warnings(body: &str) -> Vec<(String, String)> {
    let result = check_str(&source(body), "test.nx");
    let errors = found(&result, Severity::Error);
    assert!(errors.is_empty(), "expected no errors, got: {errors:?}");
    found(&result, Severity::Warning)
}

const DECLARATIONS: &str = "\
abstract external component <UIElement opacity: float64 = 1 grow: float64 = 0 />
external component <Text extends UIElement text: string size: float64 = 14 />
external component <Box extends UIElement padding: int = 0 note?: string content child?: UIElement />
external component <Pressable extends UIElement enabled: boolean = true content child?: UIElement />
external component <Divider />
type Look = { padding: int }
type Person = { name: string age: int }
type Email = { name: string age: int email: string }
";

#[test]
fn a_component_passes_its_props_on() {
    let body = "component <Tag extends UIElement label: string /> = \
                { <Box ...props><Text text={label} /></Box> }\n\
                let root() = <Tag label=\"New\" grow=2 />";
    assert_clean(body);
    assert_eq!(warnings(body), []);
}

#[test]
fn a_prop_of_another_type_is_reported_at_the_spread() {
    let types = "type CardSize = small | large\n";
    let card = |text: &str| {
        format!("{types}component <Card size: CardSize /> = {{ <Text ...props {text} /> }}")
    };
    let message = only_error(&card("text=\"Hi\""), "property-type-mismatch", "...props");
    assert_eq!(
        message,
        "Property 'size' on 'Text', which `...props` sets, expects float64, found CardSize"
    );
    assert_clean(&card("text=\"Hi\" size=20"));
}

#[test]
fn props_that_pass_nothing_are_reported() {
    let message = only_error(
        "component <Rule label: string /> = { <Divider ...props /> }",
        "spread-passes-nothing",
        "...props",
    );
    assert_eq!(
        message,
        "`...props` passes nothing to 'Divider', which has no property with the name of a prop of \
         'Rule'"
    );
}

#[test]
fn props_in_braces_are_reported() {
    let message = only_error(
        "component <Tag extends UIElement /> = { <Box ...{props} /> }",
        "braced-props-spread",
        "...{props}",
    );
    assert!(message.contains("`...props`"), "{message}");
    assert_clean("component <Tag extends UIElement /> = { <Box ...{props with { grow=1 }} /> }");
}

#[test]
fn a_record_supplies_required_properties() {
    let row = "component <PersonRow name: string age: int selected: boolean = false /> = \
               { <Text text={name} /> }\n";
    assert_clean(&format!(
        "{row}let rows(people: Person+) = {{ for person in people {{ <PersonRow ...person /> }} }}"
    ));
    assert_clean(
        "type User = { name: string }\ntype Admin = { name: string level: int }\n\
         let promote(user: User): Admin = { <Admin ...user level=3 /> }",
    );
}

#[test]
fn fields_without_a_property_are_reported_together() {
    let row = "component <PersonRow name: string /> = { <Text text={name} /> }\n";
    let message = only_error(
        &format!("{row}let row(person: Email) = <PersonRow ...person />"),
        "unknown-spread-field",
        "...person",
    );
    assert_eq!(
        message,
        "`...person` holds `age` and `email`, but 'PersonRow' has no such properties"
    );
}

#[test]
fn a_field_with_a_handlers_name_is_reported() {
    let message = only_error(
        "external component <Editor text: string emits { Saved { value: string } } />\n\
         type Hooks = { text: string onSaved: string }\n\
         let editor(hooks: Hooks) = <Editor ...hooks />",
        "unknown-spread-field",
        "...hooks",
    );
    assert_eq!(
        message,
        "`...hooks` holds `onSaved`, but 'Editor' has no such property; `onSaved` is a handler, \
         which a spread can't set"
    );
}

#[test]
fn an_operand_that_is_not_a_record_is_reported_with_its_type() {
    let message = only_error(
        "let box(title: string) = <Box ...title />",
        "spread-needs-a-record",
        "...title",
    );
    assert!(message.contains("`...title` is `string`"), "{message}");
    only_error(
        "let box(looks: Look+) = <Box ...looks />",
        "spread-needs-a-record",
        "...looks",
    );
}

#[test]
fn an_update_record_supplies_no_required_property() {
    let editor = "external component <TextEditor label: string rows: int = 1 />\n";
    let message = only_error(
        &format!("{editor}let field(input: TextEditor.Props.Update) = <TextEditor ...input />"),
        "missing-property",
        "<TextEditor ...input />",
    );
    assert!(message.contains("'label'"), "{message}");
    assert_clean(&format!(
        "{editor}let field(input: TextEditor.Props.Update) = \
         <TextEditor label=\"Search\" ...input />"
    ));
}

#[test]
fn a_field_that_can_be_cleared_needs_a_property_that_can_be_empty() {
    let message = only_error(
        "external component <A note?: string />\nexternal component <B note: string = \"d\" />\n\
         let b(changes: A.Props.Update) = <B ...changes />",
        "property-type-mismatch",
        "...changes",
    );
    assert!(message.contains("'note'"), "{message}");
    assert!(message.contains("may be empty"), "{message}");
}

#[test]
fn an_optional_operand_supplies_nothing_for_certain() {
    assert_clean("let box(look?: Look) = <Box padding=8 ...look />");
    only_error(
        "type Admin = { padding: int }\nlet admin(look?: Look) = <Admin ...look />",
        "missing-property",
        "<Admin ...look />",
    );
    assert_clean(
        "type Admin = { padding: int }\n\
         let admin(look?: Look) = { if look? { <Admin ...look /> } }",
    );
}

#[test]
fn a_property_that_a_spread_always_replaces_is_reported() {
    let message = only_error(
        "component <Tag extends UIElement /> = { <Pressable opacity=0.5 ...props /> }",
        "replaced-property",
        "opacity=0.5",
    );
    assert_eq!(
        message,
        "Property 'opacity' on 'Pressable' never counts, since `...props` comes later and always \
         sets it; write the property after the spread to change it"
    );
    // In both branches, one of them, and a record that sets it only sometimes.
    only_error(
        "let box(wide: boolean, look: Look) = \
         <Box padding=8 if wide { ...look } else { ...look grow=1 } />",
        "replaced-property",
        "padding=8",
    );
    assert_clean("let box(wide: boolean, look: Look) = <Box padding=8 if wide { ...look } />");
    assert_clean("let box(changes: Box.Props.Update) = <Box padding=8 ...changes />");
    assert_clean("let box(wide: boolean, look: Look) = <Box ...look if wide { padding=24 } />");
}

#[test]
fn a_property_written_twice_is_still_a_duplicate() {
    only_error(
        "let box(look: Look) = <Box grow=1 ...look grow=2 />",
        "duplicate-property",
        "grow=2",
    );
}

#[test]
fn a_required_property_needs_every_path() {
    let row = "type Row = { padding: int }\n";
    only_error(
        &format!(
            "{row}let row(wide: boolean, look: Look): Row = {{ <Row if wide {{ ...look }} /> }}"
        ),
        "missing-property",
        "<Row if wide { ...look } />",
    );
    assert_clean(&format!(
        "{row}let row(wide: boolean, look: Look): Row = \
         {{ <Row if wide {{ ...look }} else {{ padding=1 }} /> }}"
    ));
}

#[test]
fn a_body_wins_over_a_spread_of_its_property() {
    assert_clean("let box(saved: Box.Props) = <Box ...saved><Text text=\"New\" /></Box>");
}

#[test]
fn an_element_without_a_declaration_takes_every_field() {
    assert_clean("let p(person: Email) = <personRow ...person />");
}

#[test]
fn an_operand_of_an_unknown_name_is_reported_once() {
    let errors = found(
        &check_str(&source("let box() = <Box ...looks />"), "test.nx"),
        Severity::Error,
    );
    assert_eq!(errors.len(), 1, "{errors:?}");
}

#[test]
fn an_unspecified_type_argument_is_named_at_the_spread() {
    let message = only_error(
        "external component <List T: type items?: T+ />\ntype Rows = { items: string+ }\n\
         let list(rows: Rows) = <List ...rows />",
        "type-parameter-not-specified",
        "...rows",
    );
    assert!(message.contains("T=<type>"), "{message}");
}

#[test]
fn props_are_a_value_of_the_props_record() {
    assert_clean(
        "component <Tag label: string /> = { <Text text={titleOf(props)} size={16} /> }\n\
         let titleOf(p: Tag.Props): string = { p.label }",
    );
    assert_clean(
        "let <Badge label: string tone: string = \"neutral\" /> = <Text text={props.tone} />",
    );
    assert_clean(
        "external component <Rows T: type items: T+ />\n\
         component <List TItem: type items: TItem+ /> = \
         { <Rows T=TItem items={props.items} /> }",
    );
    only_error(
        "component <Tag label: string /> = { <Text text={props.lable} /> }",
        "unknown-record-field",
        "props.lable",
    );
}

#[test]
fn a_test_of_a_prop_narrows_what_is_passed() {
    assert_clean(
        "external component <Note note: string />\n\
         component <Card note?: string /> = \
         { if note? { <Note ...props /> } else { <Divider /> } }",
    );
}

#[test]
fn an_inherited_prop_that_goes_nowhere_is_a_warning() {
    let base = "abstract component <Base opacity: float64 = 1 grow: float64 = 0 key?: string />\n";
    let unused = |body: &str| warnings(&format!("{base}component <Tag extends Base {body}"));
    assert_eq!(
        unused("/> = { <Box grow={grow} /> }"),
        [(
            "unused-inherited-prop".to_string(),
            "'Tag' accepts `opacity` and `key` from 'Base', but the values go nowhere: pass them \
             on with `...props` on an element that takes them, or read them"
                .to_string()
        )]
    );
    // The box has no `key`.
    let skipped = unused("/> = { <Box ...props /> }");
    assert!(
        skipped[0].1.starts_with("'Tag' accepts `key` from 'Base'"),
        "{skipped:?}"
    );
    // Reads that count, and one that doesn't: the loop's own `grow`.
    assert_eq!(
        unused("/> = { <Box opacity={props.opacity} note={key} grow={grow} /> }"),
        []
    );
    assert_eq!(
        unused(
            "/> = { <Text text={titleOf(props)} /> }\nlet titleOf(p: Tag.Props): string = { \"\" }"
        ),
        []
    );
    let hidden = unused(
        "/> = { for grow in levels() { <Text text={key ?? \"\"} opacity={opacity} size={grow} /> } }\n\
         let levels(): float64+ = { 1.0 2.0 }",
    );
    assert!(hidden[0].1.contains("`grow`"), "{hidden:?}");
    let state = unused("/> = { state { grow: float64 = 3 }\n<Text text={key ?? \"\"} opacity={opacity} grow={grow} /> }");
    assert!(state[0].1.contains("`grow`"), "{state:?}");
    // Replaced on purpose, after `...props`.
    assert_eq!(unused("/> = { <Box ...props opacity=1 note={key} /> }"), []);
}

#[test]
fn an_inherited_content_prop_that_the_body_replaces_is_a_warning() {
    let declarations = "abstract external component <Holder content child?: string />\n\
                        external component <Frame extends Holder />\n";
    let framed = |body: &str| {
        warnings(&format!(
            "{declarations}component <Tag extends Holder /> = {{ {body} }}"
        ))
    };
    assert_eq!(framed("<Frame ...props />"), []);
    let dropped = framed("<Frame ...props>Title</Frame>");
    assert!(
        dropped[0]
            .1
            .ends_with("the content of `<Frame>` replaces it; put `{child}` in that content"),
        "{dropped:?}"
    );
    assert_eq!(framed("<Frame ...props>{child ?? \"Title\"}</Frame>"), []);
    // Beside a prop that no element takes.
    let both = warnings(
        "abstract external component <Holder tip?: string content child?: string />\n\
         external component <Plain content child?: string />\n\
         component <Tag extends Holder /> = { <Plain ...props>Title</Plain> }",
    );
    assert!(
        both[0].1.starts_with("'Tag' accepts `tip` and `child`")
            && both[0]
                .1
                .ends_with("; the content of `<Plain>` replaces `child`"),
        "{both:?}"
    );
}

#[test]
fn only_a_component_with_a_body_gets_the_warning() {
    let base = "abstract component <Base key?: string />\n";
    for rest in [
        "abstract component <Mid extends Base />",
        "external component <Leaf extends Base />",
        "component <Own unused: string /> = { <Divider /> }",
    ] {
        assert_eq!(warnings(&format!("{base}{rest}")), [], "{rest}");
    }
}

#[test]
fn a_state_fields_default_is_checked_though_a_prop_has_its_name() {
    let message = only_error(
        "component <Tag size: int = 1 /> = { state { size: int = \"no\" } <p>{size}</p> }",
        "component-default-type-mismatch",
        "size: int = \"no\"",
    );
    assert!(message.contains("'Tag.size'"), "{message}");
}

#[test]
fn an_operand_can_be_declared_below_without_a_type() {
    assert_clean("let card = <Box ...later note=\"top\" />\nlet later = <Look padding=5 />");
    assert_clean("let card = <Box ...{made()} />\nlet made() = <Look padding=5 />");
    let message = only_error(
        "let card = <Divider ...later />\nlet later = <Look padding=5 />",
        "unknown-spread-field",
        "...later",
    );
    assert!(message.contains("`padding`"), "{message}");
}

#[test]
fn a_type_is_not_an_operand() {
    for (body, operand, named) in [
        ("let root() = <Box ...Look />", "Look", "Look"),
        ("let root() = <Text ...Email />", "Email", "Email"),
        (
            "let root() = <Text ...Email.Update />",
            "Email.Update",
            "Email.Update",
        ),
        (
            "let root() = <Text ...Text.Props />",
            "Text.Props",
            "Text.Props",
        ),
        (
            "component <Tag /> = { state { look: Look = <Look padding=1 /> } <Box ...State.look /> }",
            "State.look",
            "Tag.State",
        ),
    ] {
        let message = only_error(body, "spread-without-type", operand);
        assert_eq!(
            message,
            format!("A spread needs a value, and `{named}` is a type")
        );
    }
}
