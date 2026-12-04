//! Hover and completion for keys: a record's key clause and the `key` of a `for` loop.
use super::*;
use std::path::PathBuf;

const CURSOR: &str = "⟨cursor⟩";
const APP_URI: &str = "nx://tenant/app.nx";
const ENTITY: &str = "type Entity = { id: string }\n";

/// The source with the cursor marker removed, and the marker's position.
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

fn hover(marked: &str) -> Option<String> {
    let (source, position) = position_for(marked);
    snapshot(&source)
        .hover(&DocumentUri::from(APP_URI), position)
        .expect("hover")
        .map(|hover| hover.contents)
}

fn completions(marked: &str) -> Vec<CompletionItem> {
    let (source, position) = position_for(marked);
    snapshot(&source)
        .completions(&DocumentUri::from(APP_URI), position)
        .expect("completions")
        .items
}

fn labels(items: &[CompletionItem]) -> Vec<&str> {
    items.iter().map(|item| item.label.as_str()).collect()
}

/// Spec: "Hover shows the key clause".
#[test]
fn hover_on_a_record_shows_its_key_clause_first() {
    let contents = hover(
        "type Mem⟨cursor⟩ber = { key { workspace email } email: string workspace: string }\n",
    )
    .expect("hover");
    assert!(
        contents.contains(
            "type Member = {\n  key { workspace email }\n  email: string\n  workspace: string\n}"
        ),
        "{contents}"
    );
}

#[test]
fn hover_on_a_record_spells_a_single_field_key_without_braces() {
    let contents =
        hover("type Mem⟨cursor⟩ber = {\n  key email\n\n  email: string\n}\n").expect("hover");
    assert!(
        contents.contains("type Member = {\n  key email\n  email: string\n}"),
        "{contents}"
    );
}

/// A record or union that inherits its key can't write one, so hover names the key and the base
/// that declares it below the signature.
#[test]
fn hover_on_a_record_that_inherits_its_key_shows_the_key() {
    let base = "abstract type Entity = { key id id: string }\n";
    for marked in [
        format!("{base}type Mem⟨cursor⟩ber extends Entity = {{ name: string }}\n"),
        format!("{base}type Sha⟨cursor⟩pe extends Entity = circle {{ r: int }} | square {{ side: int }}\n"),
    ] {
        let contents = hover(&marked).expect("hover");
        assert!(
            contents.ends_with("\n\nKeyed by `Entity`:\n\n```nx\nkey id\n```"),
            "{contents}"
        );
    }
    let own = hover("type Mem⟨cursor⟩ber = { key email email: string }\n").expect("hover");
    assert!(!own.contains("Keyed by"), "{own}");
}

/// Spec: "Hover on a key field".
#[test]
fn hover_on_an_inherited_key_field_reports_the_base_field() {
    let contents = hover(&format!(
        "{ENTITY}type Member extends Entity = {{ key i⟨cursor⟩d name: string }}\n"
    ))
    .expect("hover");
    assert!(contents.contains("Entity.id: string"), "{contents}");
}

#[test]
fn hover_on_an_own_key_field_reports_the_field() {
    let contents = hover(
        "type Member = { key { workspace em⟨cursor⟩ail } email: string workspace: string }\n",
    )
    .expect("hover");
    assert!(contents.contains("Member.email: string"), "{contents}");
}

#[test]
fn hover_on_a_key_field_named_key_reports_the_field() {
    let contents =
        hover("type Pair = { key ke⟨cursor⟩y key: string value: int }\n").expect("hover");
    assert!(contents.contains("Pair.key: string"), "{contents}");
}

/// Spec: "Completion inside a key clause".
#[test]
fn completion_in_a_key_clause_offers_only_the_fields_not_yet_named() {
    let items = completions(&format!(
        "{ENTITY}type Member extends Entity = {{ key {{ workspace⟨cursor⟩ }} email: string workspace: string }}\n"
    ));
    let mut offered = labels(&items);
    offered.sort_unstable();
    assert_eq!(offered, ["email", "id"]);
    assert!(items
        .iter()
        .all(|item| item.kind == CompletionItemKind::Property));
}

#[test]
fn completion_at_an_empty_slot_in_a_key_clause_offers_the_remaining_fields() {
    let items =
        completions("type Member = { key { email ⟨cursor⟩} email: string workspace: string }\n");
    assert_eq!(labels(&items), ["workspace"]);
}

/// A bare `key ` being typed takes the next field as its own; that field is still offered, and the
/// field the parser invented to recover is not.
#[test]
fn completion_after_a_bare_key_offers_every_field() {
    for marked in [
        "type Member = { key ⟨cursor⟩ email: string workspace: string }\n",
        "type Member = {\n  key ⟨cursor⟩\n\n  email: string\n  workspace: string\n}\n",
        "type Member = { key {⟨cursor⟩ email: string workspace: string }\n",
        "type Member = {\n  key { ⟨cursor⟩\n\n  email: string\n  workspace: string\n}\n",
        "type Member = {\n  key { workspace ⟨cursor⟩\n\n  email: string\n  workspace: string\n}\n",
    ] {
        let items = completions(marked);
        let mut offered = labels(&items);
        offered.sort_unstable();
        let expected: &[&str] = if marked.contains("{ workspace ") {
            &["email"]
        } else {
            &["email", "workspace"]
        };
        assert_eq!(offered, expected, "{marked}");
    }
}

/// Spec: "After a `for` loop's iterable, completion SHALL offer `key` among its keywords".
#[test]
fn completion_after_a_loops_iterable_offers_key() {
    for marked in [
        "let f(ms: int+) = { for m in ms ⟨cursor⟩ { m } }\n",
        "let f(ms: int+) = { for m in ms k⟨cursor⟩ }\n",
        "let f(ms: int+) = { for m, i in ms ⟨cursor⟩ }\n",
        "let f(ms: int+) = { for m in f(ms) ⟨cursor⟩ }\n",
        "let <P ms: int+ /> = <p>@{ for m in ms ⟨cursor⟩ }</p>\n",
    ] {
        let items = completions(marked);
        let key = items.iter().find(|item| item.label == "key");
        assert!(
            key.is_some_and(|item| item.kind == CompletionItemKind::Keyword),
            "{marked}: {:?}",
            labels(&items)
        );
        assert!(
            labels(&items).contains(&"let"),
            "{marked}: the other keywords"
        );
    }
}

#[test]
fn completion_offers_key_nowhere_else() {
    for marked in [
        "let f(ms: int+) = { ⟨cursor⟩ }\n",
        "let f(ms: int+) = { for m in ⟨cursor⟩ }\n",
        "let f(ms: int+) = { for m in ms key m ⟨cursor⟩ }\n",
        "let f(ms: int+) = { for m in ms.⟨cursor⟩ }\n",
        "let f(ms: int+) = { for m in ms { m ⟨cursor⟩ } }\n",
        "let f(ms: int+) = { forx m in ms ⟨cursor⟩ }\n",
        "let <P /> = <p>wait for me in here ⟨cursor⟩</p>\n",
        "let s = \"for me in here ⟨cursor⟩\"\n",
    ] {
        let items = completions(marked);
        assert!(
            !labels(&items).contains(&"key"),
            "{marked}: {:?}",
            labels(&items)
        );
    }
}
