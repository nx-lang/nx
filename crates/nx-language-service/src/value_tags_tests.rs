//! Hover and completion for tags that are values.
use super::*;
use std::path::PathBuf;

const CURSOR: &str = "⟨cursor⟩";
const APP_URI: &str = "nx://tenant/app.nx";
const NAMES: &str = "\
external component <Text label: string />
type Template = <function label: string wide?: boolean />: Text
type Theme = {
  /// Draws a button.
  button: Template
}
let <Plain label: string />: Text = <Text label={label} />
environment theme: Theme = <Theme button={Plain} />
/// The look of the app.
let look = <Theme button={Plain} />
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

fn snapshot(marked: &str) -> (WorkspaceSnapshot, TextPosition) {
    let (source, position) = position_for(&format!("{NAMES}{marked}"));
    let documents = vec![DocumentInput::new(APP_URI, source).with_version(1)];
    let snapshot = WorkspaceSnapshot::from_documents(Option::<PathBuf>::None, documents);
    (snapshot.expect("snapshot"), position)
}

fn hover(marked: &str) -> String {
    let (snapshot, position) = snapshot(marked);
    snapshot
        .hover(&DocumentUri::from(APP_URI), position)
        .expect("hover")
        .map(|hover| hover.contents)
        .unwrap_or_default()
}

fn completions(marked: &str) -> Vec<CompletionItem> {
    let (snapshot, position) = snapshot(marked);
    snapshot
        .completions(&DocumentUri::from(APP_URI), position)
        .expect("completions")
        .items
}

/// Spec: "A template in a field".
#[test]
fn hover_on_a_tag_that_is_a_value_is_the_values() {
    let field =
        "```nx\n(property) Theme.button: <function label:string wide?:boolean />: Text\n```\n\n\
                 Draws a button.";
    assert_eq!(
        hover("let draw(theme: Theme) = <theme.but⟨cursor⟩ton label=\"a\" />"),
        field
    );
    assert_eq!(
        hover("let draw(theme: Theme) = { theme.but⟨cursor⟩ton }"),
        field
    );
    assert_eq!(
        hover("let draw() = <env.theme.but⟨cursor⟩ton label=\"a\" />"),
        field
    );
    assert_eq!(
        hover("let draw() = <lo⟨cursor⟩ok.button label=\"a\" />"),
        hover("let draw() = { lo⟨cursor⟩ok.button }")
    );
    assert_eq!(
        hover("let draw() = <env.the⟨cursor⟩me.button label=\"a\" />"),
        hover("let draw() = { env.the⟨cursor⟩me.button }")
    );
    assert_eq!(
        hover("let draw(template: Template) = <temp⟨cursor⟩late label=\"a\" />"),
        hover("let draw(template: Template) = { temp⟨cursor⟩late }")
    );
}

#[test]
fn a_property_of_a_tag_that_is_a_value_is_the_functions_parameter() {
    for tag in ["theme.button", "env.theme.button", "template"] {
        let element =
            format!("let draw(theme: Theme, template: Template) = <{tag} label=\"a\" ⟨cursor⟩ />");
        let items = completions(&element);
        let found: Vec<_> = items
            .iter()
            .map(|item| (item.label.as_str(), item.detail.as_deref()))
            .collect();
        assert_eq!(found, [("wide", Some("wide?: boolean"))], "{tag}");
    }
    let nothing_written = completions("let draw(theme: Theme) = <theme.button ⟨cursor⟩ />");
    assert_eq!(nothing_written.len(), 2, "{nothing_written:?}");
    assert_eq!(
        hover("let draw(theme: Theme) = <theme.button lab⟨cursor⟩el=\"a\" />"),
        "```nx\n(property) theme.button.label: string\n```"
    );
}
