//! Hover and completion for records and cases written by position.
use super::*;
use std::path::PathBuf;

const CURSOR: &str = "⟨cursor⟩";
const URI: &str = "nx://tenant/app.nx";
const TYPES: &str = "\
/// Which way.
type Align = start | end
/// A place.
type Point = (
  /// From the left.
  x: float64,
  y: float64
)
type State = | idle | busy
type Step = (state: State, align: Align = start, at?: Point)
type Transform =
  | none
  /// Turned.
  | rotate(degrees: float64, about?: Point)
  | grow { by: float64 }
external component <Box points?: Point+ step?: Step transform?: Transform+ />
let gap = 4
";

fn at_cursor(marked: &str) -> (WorkspaceSnapshot, TextPosition) {
    let marked = format!("{TYPES}{marked}");
    let offset = marked.find(CURSOR).expect("a cursor");
    let before = &marked[..offset];
    let line = before.matches('\n').count() as u32;
    let start = before.rfind('\n').map_or(0, |index| index + 1);
    let position = TextPosition::new(line, before[start..].encode_utf16().count() as u32);
    let source = marked.replace(CURSOR, "");
    let documents = vec![DocumentInput::new(URI, source).with_version(1)];
    let snapshot = WorkspaceSnapshot::from_documents(Option::<PathBuf>::None, documents);
    (snapshot.expect("snapshot"), position)
}

fn hover(marked: &str) -> String {
    let (snapshot, position) = at_cursor(marked);
    let hover = snapshot.hover(&DocumentUri::from(URI), position);
    hover
        .expect("hover")
        .map(|hover| hover.contents)
        .unwrap_or_default()
}

fn completions(marked: &str) -> Vec<CompletionItem> {
    let (snapshot, position) = at_cursor(marked);
    let completions = snapshot.completions(&DocumentUri::from(URI), position);
    completions.expect("completions").items
}

fn labels(marked: &str) -> Vec<String> {
    let items = completions(marked);
    items.into_iter().map(|item| item.label).collect()
}

#[test]
fn hover_on_a_value_names_its_field() {
    let shown = hover("let b = <Box points={(25, ⟨cursor⟩45)} />");
    assert!(shown.contains("(property) Point.y: float64"), "{shown}");
    let shown = hover("let b = <Box points=(⟨cursor⟩25, 45) />");
    assert!(shown.contains("(property) Point.x: float64"), "{shown}");
    assert!(shown.contains("From the left."), "{shown}");

    // Beside what the value says by itself, and in the innermost construction.
    let shown = hover("let b = <Box step=(⟨cursor⟩idle, end) />");
    assert!(shown.contains("(case) State.idle"), "{shown}");
    assert!(shown.contains("(property) Step.state: State"), "{shown}");
    let shown = hover("let p = {Point(⟨cursor⟩gap, 1)}");
    assert!(shown.contains("Point.x: float64"), "{shown}");
    let shown = hover("let b = <Box transform={rotate(1, (2, ⟨cursor⟩3))} />");
    assert!(
        shown.contains("Point.y") && !shown.contains("about"),
        "{shown}"
    );
    let shown = hover("let b = <Box transform={rotate(⟨cursor⟩1)} />");
    assert!(
        shown.contains("Transform.rotate.degrees: float64"),
        "{shown}"
    );
}

#[test]
fn hover_on_what_is_constructed_shows_its_declaration() {
    let declaration = "type Point = (x: float64, y: float64)";
    for marked in [
        "let b = <Box points=⟨cursor⟩(25, 45) />",
        "let p = {Po⟨cursor⟩int(25, 45)}",
        "let q: Po⟨cursor⟩int = (1, 2)",
        "type Po⟨cursor⟩int2 = (x: float64, y: float64)",
    ] {
        let shown = hover(marked).replace("Point2", "Point");
        assert!(shown.contains(declaration), "{marked}: {shown}");
        assert_eq!(
            shown.contains("A place."),
            !marked.starts_with("type"),
            "{marked}"
        );
    }
    for marked in [
        "let b = <Box transform=ro⟨cursor⟩tate(45) />",
        "let b = <Box transform={ro⟨cursor⟩tate(45)} />",
        "let b = { Transform.ro⟨cursor⟩tate(45) }",
    ] {
        let shown = hover(marked);
        let case = "(case) Transform.rotate(degrees: float64, about?: Point)";
        assert!(shown.contains(case), "{marked}: {shown}");
        assert!(shown.contains("Turned."), "{marked}: {shown}");
    }
    let shown = hover("let t: Trans⟨cursor⟩form = none");
    assert!(
        shown.contains("  | rotate(degrees: float64, about?: Point)\n"),
        "{shown}"
    );
}

#[test]
fn completion_of_a_value_is_that_of_its_field() {
    for marked in [
        "let b = <Box step=(idle, ⟨cursor⟩) />",
        "let b = <Box step=(idle, st⟨cursor⟩) />",
        "let b = <Box step=(idle, st⟨cursor⟩art, (1, 2)) />",
        "let s: Step = (idle, ⟨cursor⟩)",
    ] {
        assert_eq!(labels(marked), ["start", "end"], "{marked}");
    }
    // The first value, before there is another.
    for marked in [
        "let b = <Box step=(⟨cursor⟩) />",
        "let b = <Box step=(id⟨cursor⟩) />",
        "let b = <Box step=(⟨cursor⟩, start) />",
        "let s: Step = (⟨cursor⟩)",
        "external component <Two steps?: Pair />\ntype Pair = (left: Align, right: Step)\nlet b = <Two steps=(start, (⟨cursor⟩)) />",
        "external component <Two pair?: Pair />\ntype Pair = (left: Step, right: Align)\nlet b = <Two pair=((⟨cursor⟩)) />",
    ] {
        assert_eq!(labels(marked), ["idle", "busy"], "{marked}");
    }
    let found = labels("let b = <Box step={(idle, ⟨cursor⟩)} />");
    for name in ["start", "end", "gap", "Point()"] {
        assert!(found.contains(&name.to_string()), "{name}: {found:?}");
    }
    assert!(!found.contains(&"idle".to_string()), "{found:?}");
    // With more values to come, too.
    let found = labels("let b = <Box step={Step(⟨cursor⟩)} />");
    assert!(found.contains(&"busy".to_string()), "{found:?}");
    // A number's place has no case of the construction's own union.
    let found = labels("let b = <Box transform=rotate(⟨cursor⟩) />");
    assert!(!found.contains(&"none".to_string()), "{found:?}");
}

#[test]
fn completion_offers_cases_and_records_with_parentheses() {
    assert_eq!(
        labels("let b = <Box transform=⟨cursor⟩ />"),
        ["none", "rotate()"]
    );
    let item = completions("let b = <Box transform=⟨cursor⟩ />").remove(1);
    let detail = "rotate(degrees: float64, about?: Point)";
    assert_eq!(item.detail.as_deref(), Some(detail));
    assert_eq!(item.documentation.as_deref(), Some("Turned."));

    let found = |marked: &str, name: &str| labels(marked).contains(&name.to_string());
    let braced = "let b = <Box transform={⟨cursor⟩} />";
    assert!(found(braced, "rotate()") && found(braced, "Step()"));
    // A function has the name first.
    let hidden = format!("let rotate(x: int) = x\n{braced}");
    assert!(!found(&hidden, "rotate()"));
    assert!(found(&hidden, "Transform.rotate()"));
    let value = format!("let rotate = 4\n{braced}");
    assert!(found(&value, "rotate()"));
}
