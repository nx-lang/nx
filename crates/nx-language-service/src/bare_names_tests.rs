//! Completion and hover for cases written as bare names in braces.
use super::*;
use std::path::PathBuf;

const CURSOR: &str = "⟨cursor⟩";
const APP_URI: &str = "nx://tenant/app.nx";
const NAMES: &str = "\
/// Where an item goes.
type Align =
  /// At the start.
  | start
  | end
  | at { offset: float64 }
type Track = auto | min | fr { value: float64 } units { fr }
external component <Box align?: Align columns?: Track+ />
let gap = 4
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

fn hover(marked: &str) -> String {
    let (source, position) = position_for(&format!("{NAMES}{marked}"));
    snapshot(&[(APP_URI, &source)])
        .hover(&DocumentUri::from(APP_URI), position)
        .expect("hover")
        .map(|hover| hover.contents)
        .unwrap_or_default()
}

fn snapshot(documents: &[(&str, &str)]) -> WorkspaceSnapshot {
    let documents = documents
        .iter()
        .map(|(uri, source)| DocumentInput::new(*uri, *source).with_version(1))
        .collect();
    WorkspaceSnapshot::from_documents(Option::<PathBuf>::None, documents).expect("snapshot")
}

fn completions_with(others: &[(&str, &str)], marked: &str) -> Vec<CompletionItem> {
    let (source, position) = position_for(marked);
    let mut documents = vec![(APP_URI, source.as_str())];
    documents.extend(others);
    snapshot(&documents)
        .completions(&DocumentUri::from(APP_URI), position)
        .expect("completions")
        .items
}

fn labels(items: Vec<CompletionItem>) -> Vec<String> {
    items.into_iter().map(|item| item.label).collect()
}

/// Checks that the completions at `marked` have each of `wanted` once and none of `unwanted`.
#[track_caller]
fn offers(marked: &str, wanted: &[&str], unwanted: &[&str]) {
    let found = labels(completions_with(&[], &format!("{NAMES}{marked}")));
    for name in wanted {
        let count = found.iter().filter(|label| label == name).count();
        assert_eq!(count, 1, "`{marked}`, {name}: {found:?}");
    }
    for name in unwanted {
        assert!(
            !found.iter().any(|label| label == name),
            "`{marked}`, {name}: {found:?}"
        );
    }
}

/// Spec: "Completion in a branch and in a list".
#[test]
fn completion_in_braces_offers_the_cases_and_the_values() {
    let cases = ["start", "end"];
    for value in [
        "{if on { ⟨cursor⟩ }}",
        "{if on { s⟨cursor⟩ }}",
        "{if on { ga⟨cursor⟩p }}",
        "{if on { start⟨cursor⟩ } else { end }}",
        "{if { on => ⟨cursor⟩end }}",
        "{⟨cursor⟩}",
    ] {
        let source = format!("let box(on: boolean) = <Box align={value} />");
        offers(
            &source,
            &[&cases[..], &["on", "gap"]].concat(),
            &["at", "auto", "nx__completion"],
        );
    }
    let list = "let box(on: boolean) = <Box columns={auto ⟨cursor⟩} />";
    offers(list, &["auto", "min", "on", "gap"], &["fr", "start"]);
    offers(
        "let same(a: Align): boolean = { a == ⟨cursor⟩ }",
        &["start", "end", "a"],
        &["at"],
    );
}

/// Spec: "A value has the name".
#[test]
fn a_case_with_the_name_of_a_value_is_offered_qualified() {
    let hidden = "let box(on: boolean, end: int) = <Box align={if on { ⟨cursor⟩ }} />";
    offers(hidden, &["end", "Align.end", "start"], &["Align.start"]);
    offers(
        "let min = 1\nlet box = <Box columns={auto ⟨cursor⟩} />",
        &["min", "Track.min", "auto"],
        &["Track.auto"],
    );
    // This file has no name for the union.
    let box_module =
        "export type Align = start | end\nexport component <Box align: Align /> = { <p/> }";
    let app = "import { Box } from \"./box.nx\"\nlet box(end: int) = <Box align={⟨cursor⟩} />";
    let found = labels(completions_with(&[("nx://tenant/box.nx", box_module)], app));
    assert!(found.contains(&"start".to_string()), "{found:?}");
    assert!(
        !found.iter().any(|label| label.ends_with(".end")),
        "{found:?}"
    );
}

#[test]
fn completion_without_an_expected_union_offers_values_only() {
    offers(
        "let twice(n: int): int = { n + ⟨cursor⟩ }",
        &["n", "gap"],
        &["start", "auto"],
    );
    offers("let look(a: Align) = { a.⟨cursor⟩ }", &["gap"], &["start"]);
    let documented = completions_with(&[], &format!("{NAMES}let box = <Box align={{⟨cursor⟩}} />"));
    let start = documented.iter().find(|item| item.label == "start");
    assert_eq!(
        start.and_then(|item| item.documentation.as_deref()),
        Some("At the start.")
    );
}

/// Spec: "Hover".
#[test]
fn hover_on_a_bare_case_is_that_of_the_unbraced_one() {
    let unbraced = hover("let box = <Box align=st⟨cursor⟩art />");
    assert!(unbraced.contains("(case) Align.start"), "{unbraced}");
    for braced in [
        "let box(on: boolean) = <Box align={if on { st⟨cursor⟩art } else { end }} />",
        "let box(a?: Align) = <Box align={a ?? st⟨cursor⟩art} />",
        "let same(a: Align) = { a == st⟨cursor⟩art }",
    ] {
        assert_eq!(hover(braced), unbraced, "{braced}");
    }
    assert!(hover("let box = <Box columns={aut⟨cursor⟩o 1fr} />").contains("(case) Track.auto"));
    let value = hover("let start = 1\nlet same(a: int) = { a == st⟨cursor⟩art }");
    assert!(!value.contains("case"), "{value}");
}

/// Only braces that are code count.
#[test]
fn braces_in_strings_comments_and_text_open_and_close_nothing() {
    let all = &["start", "end", "on"];
    let place = "let a(on: boolean) = <Box align={⟨cursor⟩} />";
    for before in ["let s = \"}\"", "// }", "/* } */", "let t = <b>\\}</b>"] {
        offers(&format!("{before}\n{place}"), all, &[]);
    }
    for before in ["let s = \"{\"", "// {"] {
        let unbraced = "let a(on: boolean) = <Box align=⟨cursor⟩ />";
        offers(&format!("{before}\n{unbraced}"), &["start"], &["on"]);
    }
}
