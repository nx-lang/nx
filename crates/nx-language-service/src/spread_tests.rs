//! Hover and completion for spreads and `props`.
use super::*;
use std::path::PathBuf;

const CURSOR: &str = "⟨cursor⟩";
const APP_URI: &str = "nx://tenant/app.nx";
const NAMES: &str = "\
abstract external component <UIElement opacity: float64 = 1 grow: float64 = 0 />
external component <Pressable extends UIElement
  enabled: boolean = true
  emits { Pressed { at: int } }
  content child?: UIElement
/>
/// How it looks when pressed.
let pressLook = <Pressable.Props.Update enabled=false />
let title = \"Hi\"
type Row = { id: string  opacity: float64  note?: string }
let rows: Row+ = <Row id=\"a\" opacity=1 />
";

fn position_for(source: &str) -> (String, TextPosition) {
    let offset = source.find(CURSOR).expect("fixture has a cursor marker");
    let prefix = &source[..offset];
    let line = prefix.matches('\n').count() as u32;
    let line_start = prefix.rfind('\n').map(|index| index + 1).unwrap_or(0);
    let character = prefix[line_start..].encode_utf16().count() as u32;
    (
        format!("{prefix}{}", &source[offset + CURSOR.len()..]),
        TextPosition::new(line, character),
    )
}

fn snapshot(source: &str) -> WorkspaceSnapshot {
    WorkspaceSnapshot::from_documents(
        Option::<PathBuf>::None,
        vec![DocumentInput::new(APP_URI, source).with_version(1)],
    )
    .expect("snapshot")
}

fn hover(marked: &str) -> String {
    let (source, position) = position_for(&format!("{NAMES}{marked}"));
    snapshot(&source)
        .hover(&DocumentUri::from(APP_URI), position)
        .expect("hover")
        .map(|hover| hover.contents)
        .unwrap_or_default()
}

fn completions(marked: &str) -> Vec<String> {
    let (source, position) = position_for(&format!("{NAMES}{marked}"));
    snapshot(&source)
        .completions(&DocumentUri::from(APP_URI), position)
        .expect("completions")
        .items
        .into_iter()
        .map(|item| item.label)
        .collect()
}

/// Spec: "Hover".
#[test]
fn hover_on_a_spread_shows_what_it_sets() {
    let contents = hover(
        "component <Tag extends UIElement label: string /> = \
         { <Pressable ...pr⟨cursor⟩ops opacity=0.5 /> }",
    );
    assert_eq!(
        contents,
        "```nx\n(spread) ...props: Tag.Props\n  grow: float64\n```\n\n\
         Overridden later: `opacity`.\n\n\
         Not passed, since the element has no such property: `label`."
    );
    let contents = hover("let button() = <Pressable .⟨cursor⟩..pressLook />");
    assert_eq!(
        contents,
        "```nx\n(spread) ...pressLook: Pressable.Props.Update\n  opacity: float64\n  \
         grow: float64\n  enabled: boolean\n  child: UIElement?\n```\n\n\
         Sets only the ones that the update record holds.\n\n\
         How it looks when pressed."
    );
}

#[test]
fn hover_inside_a_braced_operand_is_the_expressions() {
    let maybe = "let look(on: boolean): UIElement.Props? = { if on { none() } }\n\
                 let none(): UIElement.Props? = {}\n";
    let on_name = hover(&format!(
        "{maybe}let button(on: boolean) = <Pressable ...{{look(o⟨cursor⟩n)}} />"
    ));
    assert_eq!(on_name, "```nx\nboolean\n```");
    let on_dots = hover(&format!(
        "{maybe}let button(on: boolean) = <Pressable ..⟨cursor⟩.{{look(on)}} />"
    ));
    assert!(on_dots.starts_with("```nx\n(spread) ...{look(on)}: UIElement.Props\n"));
    assert!(
        on_dots.contains("Sets nothing when the value is empty."),
        "{on_dots}"
    );
}

#[test]
fn hover_on_props_shows_its_type_and_a_member_its_own() {
    let tag = |body: &str| {
        hover(&format!(
            "component <Tag extends UIElement label: string /> = {{ <Pressable ...props>{body}</Pressable> }}\n\
             let same(p: Tag.Props) = {{ p }}"
        ))
    };
    assert_eq!(
        tag("<Pressable grow={props.gr⟨cursor⟩ow} />"),
        "```nx\n(property) grow: float64\n```"
    );
    assert_eq!(
        tag("<Pressable grow={pro⟨cursor⟩ps.grow} />"),
        "```nx\nTag.Props\n```"
    );
    assert_eq!(
        tag("<Pressable extra={same(pro⟨cursor⟩ps)} />"),
        "```nx\nTag.Props\n```"
    );
}

/// Spec: "Completion after the dots".
#[test]
fn completion_after_the_dots_offers_what_the_element_can_take() {
    let in_tag = |entries: &str| {
        completions(&format!(
            "component <Tag extends UIElement label: string look: UIElement.Props /> = \
             {{ state {{ held?: UIElement.Props  count: int = 0 }} <Pressable {entries} /> }}"
        ))
    };
    let all = ["props", "held", "look", "pressLook"];
    assert_eq!(in_tag("...⟨cursor⟩"), all);
    assert_eq!(in_tag("...⟨cursor⟩ enabled=true"), all);
    assert_eq!(in_tag("enabled=true ...pr⟨cursor⟩"), all);
    assert_eq!(in_tag("enabled=true\n  ...⟨cursor⟩\n"), all);
    assert_eq!(in_tag("if count > 1 { ...⟨cursor⟩ }"), all);
    assert_eq!(
        completions(
            "component <Tag extends UIElement label: string look: UIElement.Props /> = \
             { <Pressable ...⟨cursor⟩\n}"
        ),
        ["props", "look", "pressLook"]
    );
}

#[test]
fn completion_after_the_dots_offers_a_loops_item() {
    let items = completions(
        "external component <Line id: string opacity: float64 note?: string />\n\
         let lines() = { for row in rows { <Line ...⟨cursor⟩ /> } }",
    );
    assert_eq!(items, ["row"], "a list, `rows`, is not one record");
    // An element with no declaration takes any record.
    let items = completions("let one(row: Row) = <line ...⟨cursor⟩ />");
    assert_eq!(items, ["row", "pressLook"]);
}

#[test]
fn a_function_types_dots_are_not_a_spread() {
    let items = completions("type View = <function ...⟨cursor⟩ />: object");
    assert!(!items.contains(&"pressLook".to_string()) || items.contains(&"let".to_string()));
}

#[test]
fn property_completion_knows_what_a_spread_sets() {
    let tag = |entries: &str| {
        completions(&format!(
            "component <Tag extends UIElement label: string /> = {{ <Pressable {entries} /> }}"
        ))
    };
    let after = tag("...props ⟨cursor⟩");
    assert!(after.contains(&"opacity".to_string()), "{after:?}");
    assert!(!after.contains(&"...props".to_string()), "{after:?}");
    let before = tag("⟨cursor⟩ ...props");
    assert!(!before.contains(&"opacity".to_string()), "{before:?}");
    assert!(before.contains(&"enabled".to_string()), "{before:?}");
    // Nothing passes the inherited props on yet.
    let first = tag("⟨cursor⟩");
    assert_eq!(first[0], "...props");
    assert!(first.contains(&"opacity".to_string()), "{first:?}");
    // An update record may hold a property or not.
    let maybe = completions("let button() = <Pressable ⟨cursor⟩ ...pressLook />");
    assert!(maybe.contains(&"enabled".to_string()), "{maybe:?}");
}

/// A value without a type is offered wherever it is declared, but not in itself.
#[test]
fn completion_offers_values_without_a_type() {
    let later = "let later = <Pressable.Props.Update enabled=true />";
    let value = completions(&format!("let button = <Pressable ...⟨cursor⟩ />\n{later}"));
    assert_eq!(value, ["later", "pressLook"]);
    let function = completions(&format!(
        "let button() = <Pressable ...⟨cursor⟩ />\n{later}"
    ));
    assert_eq!(function, ["later", "pressLook"]);
    // What reads the value or function being written can't be spread in it.
    for written in [
        "let through() = button\nlet reader = through()\nlet copy = button\nlet button",
        "let reader = <Pressable.Props.Update ...button />\nlet button",
        "let reader = <Pressable.Props.Update ...{button()} />\nlet button()",
        "let reader = <Button />\nlet <Button />",
    ] {
        for value in [
            "<Pressable.Props.Update ...⟨cursor⟩ />",
            "<Pressable.Props.Update ...⟨cursor⟩",
            "{ <Pressable.Props.Update ...⟨cursor⟩ }",
            "<Pressable.Props.Update ...⟨cursor⟩>",
        ] {
            let items = completions(&format!("{later}\n{written} = {value}"));
            assert_eq!(items, ["later", "pressLook"], "{written} = {value}");
        }
    }
    let typed =
        completions("let button: Pressable.Props.Update = <Pressable.Props.Update ...⟨cursor⟩ />");
    assert_eq!(typed, ["pressLook"]);
    // The loop's number hides the parameter.
    let hidden = completions(
        "let f(row: Row): object = <list>{for row in 1..=3 { <line ...⟨cursor⟩ /> }}</list>",
    );
    assert_eq!(hidden, ["pressLook"]);
    let hidden = completions(
        "let f(at: Row): object = <list>{for row, at in rows { <line ...⟨cursor⟩ /> }}</list>",
    );
    assert_eq!(hidden, ["row", "pressLook"]);
}

#[test]
fn completion_leaves_prose_alone_and_reads_the_environment() {
    for prose in [
        "let button() = <Pressable /> // todo...⟨cursor⟩",
        "let button() = <Text text=\"wait...⟨cursor⟩\" />",
        "let button() = <box>Loading...⟨cursor⟩</box>",
    ] {
        let items = completions(prose);
        assert_ne!(items, ["pressLook"], "{prose}");
    }
    let nested = completions("let button() = <box>Loading <Pressable ...⟨cursor⟩ /></box>");
    assert_eq!(nested, ["pressLook"]);
    let environment = "environment look: Pressable.Props.Update = <Pressable.Props.Update />\n";
    for entries in ["...env.⟨cursor⟩", "...env.lo⟨cursor⟩"] {
        let source = format!("{environment}let button() = <Pressable {entries} />");
        assert_eq!(completions(&source), ["look"], "{entries}");
    }
}

#[test]
fn a_spread_of_another_modules_value_is_shown_as_written() {
    let library = "export external component <Box note?: string />\n\
                   export let typed: Box.Props.Update = <Box.Props.Update note=\"a\" />\n\
                   export let untyped = <Box.Props.Update note=\"a\" />";
    let at = |entries: &str| {
        let main = format!("import \"./ui.nx\"\nlet box(): object = <Box {entries} />");
        let (source, position) = position_for(&main);
        let snapshot = WorkspaceSnapshot::from_documents(
            Option::<PathBuf>::None,
            vec![
                DocumentInput::new(APP_URI, source).with_version(1),
                DocumentInput::new("nx://tenant/ui.nx", library).with_version(1),
            ],
        )
        .expect("snapshot");
        (snapshot, position)
    };
    let uri = DocumentUri::from(APP_URI);
    let hover = |entries: &str| {
        let (snapshot, position) = at(entries);
        let hover = snapshot.hover(&uri, position).expect("hover");
        hover.map(|hover| hover.contents).unwrap_or_default()
    };
    let typed = hover("...ty⟨cursor⟩ped");
    assert!(
        typed.starts_with("```nx\n(spread) ...typed: Box.Props.Update\n"),
        "{typed}"
    );
    let untyped = hover("...unty⟨cursor⟩ped");
    assert!(
        untyped.starts_with("```nx\n(spread) ...untyped: Box.Props.Update\n"),
        "{untyped}"
    );
    let (snapshot, position) = at("...⟨cursor⟩");
    let items = snapshot.completions(&uri, position).expect("completions");
    let details = (items.items.iter()).map(|item| (item.label.as_str(), item.detail.as_deref()));
    let written = Some("Box.Props.Update");
    assert_eq!(
        details.collect::<Vec<_>>(),
        [("typed", written), ("untyped", written)]
    );
}

#[test]
fn completion_in_an_unfinished_file_leaves_out_only_the_readers() {
    // The cursor is in a type's default, not in the `let` above it.
    let source = "let ok = <Pressable.Props.Update enabled=true />\n\
                  let reader = <Pressable.Props.Update ...ok />\n\
                  type Holder = {\n  look: Pressable.Props.Update = <Pressable.Props.Update ...⟨cursor⟩ />\n}";
    assert_eq!(completions(source), ["ok", "pressLook", "reader"]);
    let values = "let ok = <Pressable.Props.Update enabled=true />\n\
                  let reader = <Pressable.Props.Update ...ok />\n\
                  let third = <Pressable.Props.Update ...reader />";
    for root in ["<box>\n  <Pressable ...⟨cursor⟩", "<Pressable ...⟨cursor⟩"] {
        let items = completions(&format!("{values}\n{root}"));
        assert_eq!(items, ["ok", "pressLook", "reader", "third"], "{root}");
    }
    let below = completions(
        "let ok = <Pressable.Props.Update enabled=true />\n\
         let reader = <Pressable.Props.Update ...button />\n\
         let button =\n<Pressable.Props.Update ...⟨cursor⟩",
    );
    assert_eq!(below, ["ok", "pressLook"]);

    let other = "import \"./app.nx\"\nexport let far = <Look.Update ...button />";
    for end in ["", " />"] {
        let (source, position) = position_for(&format!(
            "import \"./other.nx\"\nexport type Look = {{ padding: int = 0 }}\n\
             export let ok = <Look.Update padding=1 />\n\
             export let button = <Look.Update ...⟨cursor⟩{end}"
        ));
        let snapshot = WorkspaceSnapshot::from_documents(
            Option::<PathBuf>::None,
            vec![
                DocumentInput::new(APP_URI, source).with_version(1),
                DocumentInput::new("nx://tenant/other.nx", other).with_version(1),
            ],
        )
        .expect("snapshot");
        let items = snapshot
            .completions(&DocumentUri::from(APP_URI), position)
            .expect("completions");
        let labels = items.items.iter().map(|item| item.label.as_str());
        assert_eq!(labels.collect::<Vec<_>>(), ["ok"], "{end:?}");
    }
}
