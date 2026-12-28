use super::*;
use crate::source_edit::{
    attribute_element, element_properties, is_numeric_literal, is_whole_value, spell_value,
};
use std::path::{Path, PathBuf};

const URI: &str = "nx://tenant/edit.nx";

const DRINKS: &str = r#"type Size = small | medium | large
type Drink = {
  code:string
  name:string
  size:Size = medium
  iced:boolean = false
  padding?:float64
  title?:string
}
type Label = { content text:string }
let primes:int+ = { 2 3 5 7 }
let total = 4
let root(): Drink+ = {
  <Drink code="LAT" name="Latte" />
  <Drink code="CBR" name="Cold brew" size=large iced={true} padding=8 />
  <Drink
    code="X"
    title="Hi"
    name={"a" + "b"}
  />
}
let label = <Label>Hello</Label>
let count = <Drink code="C" name="n" padding={total + 1} />
"#;

fn snapshot_for(source: &str) -> WorkspaceSnapshot {
    WorkspaceSnapshot::from_documents(
        Option::<PathBuf>::None,
        vec![DocumentInput::new(URI, source).with_version(1)],
    )
    .expect("snapshot")
}

fn edit(source: &str, key: &str, edit: SourceEdit) -> SourceEditAnswer {
    snapshot_for(source)
        .source_edit(&DocumentUri::from(URI), key, &edit)
        .expect("source edit")
}

/// Applies an answer's edits to `source`: every range is in `source` as sent, and none overlap.
fn apply(source: &str, answer: &SourceEditAnswer) -> String {
    let mut text = source.to_string();
    for edit in answer.edits.iter().rev() {
        let start = edit.range.start_byte as usize;
        let end = edit.range.end_byte as usize;
        text.replace_range(start..end, &edit.new_text);
    }
    text
}

/// The document after `edit`, which must be made.
fn edited(source: &str, key: &str, change: SourceEdit) -> String {
    let answer = edit(source, key, change);
    assert_eq!(answer.refused, None, "{key} was refused");
    apply(source, &answer)
}

fn string(value: &str) -> SourceEdit {
    SourceEdit::SetValue {
        value: SourceEditValue::String {
            value: value.to_string(),
        },
    }
}

fn number(text: &str) -> SourceEdit {
    SourceEdit::SetValue {
        value: SourceEditValue::Number {
            text: text.to_string(),
        },
    }
}

fn case(name: &str) -> SourceEdit {
    SourceEdit::SetValue {
        value: SourceEditValue::Case {
            name: name.to_string(),
        },
    }
}

fn boolean(value: bool) -> SourceEdit {
    SourceEdit::SetValue {
        value: SourceEditValue::Boolean { value },
    }
}

fn text(text: &str) -> SourceEdit {
    SourceEdit::SetText {
        text: text.to_string(),
    }
}

#[test]
fn applying_the_answer_changes_only_the_target() {
    let after = edited(DRINKS, "root.body[0].name.value", string("Flat white"));
    assert_eq!(
        after,
        DRINKS.replace(r#"name="Latte""#, r#"name="Flat white""#)
    );
}

#[test]
fn the_edit_carries_protocol_ranges() {
    let answer = edit(DRINKS, "root.body[0].name.value", string("Flat white"));
    let range = answer.edits[0].range;
    let line = DRINKS.lines().nth(range.start.line as usize).unwrap();
    assert_eq!(
        &line[range.start.character as usize..range.end.character as usize],
        "\"Latte\""
    );
}

#[test]
fn no_change_answers_no_edits() {
    let answer = edit(DRINKS, "root.body[1].size.value", case("large"));
    assert_eq!(
        answer,
        SourceEditAnswer {
            edits: Vec::new(),
            refused: None
        }
    );
}

#[test]
fn a_string_with_a_quote_and_a_backslash() {
    let after = edited(
        DRINKS,
        "root.body[2].title.value",
        string(r#"Say "hi" \o/"#),
    );
    assert!(after.contains(r#"title="Say \"hi\" \\o/""#), "{after}");
}

#[test]
fn a_braced_boolean_keeps_its_braces() {
    let after = edited(DRINKS, "root.body[1].iced.value", boolean(false));
    assert!(after.contains("iced={false}"), "{after}");
}

#[test]
fn a_case() {
    let after = edited(DRINKS, "root.body[1].size.value", case("small"));
    assert!(after.contains("size=small iced"), "{after}");
}

#[test]
fn a_qualified_case_keeps_its_qualifier() {
    let source = "type Size = small | large\nlet s: Size = { Size.small }\n";
    let after = edited(source, "s.value", case("large"));
    assert_eq!(
        after,
        "type Size = small | large\nlet s: Size = { Size.large }\n"
    );
}

#[test]
fn a_number_kept_as_typed() {
    let after = edited(DRINKS, "root.body[1].padding.value", number("12.5"));
    assert!(after.contains("padding=12.5 />"), "{after}");
    let after = edited(DRINKS, "root.body[1].padding.value", number("-3"));
    assert!(after.contains("padding=-3 />"), "{after}");
}

#[test]
fn an_item_of_a_sequence_and_a_let_value() {
    let after = edited(DRINKS, "primes.value[1]", number("4"));
    assert!(after.contains("let primes:int+ = { 2 4 5 7 }"), "{after}");
    let after = edited(DRINKS, "total.value", number("5"));
    assert!(after.contains("let total = 5"), "{after}");
}

#[test]
fn text_is_written_as_it_is() {
    let after = edited(DRINKS, "label.value.text[0]", text("Fish & chips > all"));
    assert!(
        after.contains("<Label>Fish & chips > all</Label>"),
        "{after}"
    );
}

#[test]
fn text_that_would_not_read_back_is_refused() {
    for typed in [
        "a < b",
        "use {name}",
        "if only",
        "for you",
        "else what",
        "  padded",
    ] {
        let answer = edit(DRINKS, "label.value.text[0]", text(typed));
        assert_eq!(
            answer.refused,
            Some(SourceEditRefusal::InvalidValue),
            "{typed}"
        );
    }
}

#[test]
fn removing_on_one_line() {
    let after = edited(DRINKS, "root.body[1].size", SourceEdit::Remove);
    assert!(
        after.contains(r#"<Drink code="CBR" name="Cold brew" iced={true} padding=8 />"#),
        "{after}"
    );
    let after = edited(DRINKS, "root.body[1].padding", SourceEdit::Remove);
    assert!(after.contains("iced={true} />"), "{after}");
}

#[test]
fn removing_on_its_own_line() {
    let after = edited(DRINKS, "root.body[2].title", SourceEdit::Remove);
    assert_eq!(after, DRINKS.replace("    title=\"Hi\"\n", ""));
}

#[test]
fn removing_the_first_on_a_shared_line() {
    let source = "type T = { a?:int b?:int }\nlet v = <T\n  a=1 b=2\n/>\n";
    let after = edited(source, "v.value.a", SourceEdit::Remove);
    assert_eq!(after, "type T = { a?:int b?:int }\nlet v = <T\n  b=2\n/>\n");
}

#[test]
fn an_operand_is_not_editable() {
    let answer = edit(DRINKS, "count.value.padding.value.right", number("2"));
    assert_eq!(answer.refused, Some(SourceEditRefusal::NotEditable));
    assert!(answer.edits.is_empty());
}

#[test]
fn a_default_is_not_editable() {
    let answer = edit(DRINKS, "Drink.size.default", case("large"));
    assert_eq!(answer.refused, Some(SourceEditRefusal::NotEditable));
}

#[test]
fn an_unknown_key() {
    let answer = edit(DRINKS, "nowhere.value", number("1"));
    assert_eq!(answer.refused, Some(SourceEditRefusal::UnknownNode));
}

#[test]
fn values_that_cannot_be_spelled() {
    for (key, change) in [
        ("root.body[1].padding.value", number("12px2")),
        ("root.body[1].padding.value", number("1e5")),
        ("root.body[1].padding.value", number("")),
        ("root.body[1].size.value", case("very large")),
        ("root.body[1].size.value", case("true")),
        ("label.value.text[0]", text("")),
        ("label.value.text[0]", text("two\nlines")),
    ] {
        let answer = edit(DRINKS, key, change.clone());
        assert_eq!(
            answer.refused,
            Some(SourceEditRefusal::InvalidValue),
            "{change:?}"
        );
    }
}

#[test]
fn numeric_literals() {
    for good in [
        "0", "12", "-3", "1.5", "-0.25", "1.5e3", "2.0E-4", "0xFF", "-0x1a", "50%", "-90deg",
        "1.5e3ms", "0xpt",
    ] {
        assert!(
            spell_value(&SourceEditValue::Number { text: good.into() }).is_ok(),
            "{good}"
        );
    }
    for bad in [
        "", "-", "1.", ".5", "1e3", "0xfpt", "1_000", "+1", "12 px", "12px2", "px", "%", "5%%",
        "--1",
    ] {
        assert!(
            spell_value(&SourceEditValue::Number { text: bad.into() }).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn the_wrong_edit_for_the_node() {
    // A value given to remove, an attribute given a value, a content property removed.
    for (key, change) in [
        ("root.body[0].name.value", SourceEdit::Remove),
        ("root.body[0].name", string("x")),
        ("label.value.text", SourceEdit::Remove),
        ("root.body[0].name.value", text("x")),
    ] {
        let answer = edit(DRINKS, key, change.clone());
        assert_eq!(
            answer.refused,
            Some(SourceEditRefusal::NotEditable),
            "{key} {change:?}"
        );
    }
}

#[test]
fn text_over_several_lines_and_typed_text_are_not_editable() {
    let source = "type Label = { content text:string }\nlet a = <Label>\n  one\n  two\n</Label>\n";
    let answer = edit(source, "a.value.text[0]", text("x"));
    assert_eq!(answer.refused, Some(SourceEditRefusal::NotEditable));
}

#[test]
fn the_answer_round_trips_through_json() {
    let answer = edit(DRINKS, "root.body[1].size", SourceEdit::Remove);
    let json = serde_json::to_string(&answer).unwrap();
    assert!(json.contains("\"newText\""), "{json}");
    let back: SourceEditAnswer = serde_json::from_str(&json).unwrap();
    assert_eq!(back, answer);
    let refused = serde_json::to_string(&edit(DRINKS, "x", SourceEdit::Remove)).unwrap();
    assert_eq!(refused, r#"{"edits":[],"refused":"unknownNode"}"#);
    let request: SourceEdit =
        serde_json::from_str(r#"{"kind":"setValue","value":{"kind":"case","name":"large"}}"#)
            .unwrap();
    assert_eq!(request, case("large"));
}

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn nx_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if path.is_dir() {
            if name.starts_with('.') || name == "node_modules" || name == "target" || name == "dist"
            {
                continue;
            }
            nx_files(&path, out);
        } else if name.ends_with(".nx") {
            out.push(path);
        }
    }
}

#[test]
fn a_negative_number_only_where_the_grammar_takes_one() {
    // An unbraced attribute value or a `let` value may be signed.
    let after = edited(DRINKS, "total.value", number("-4"));
    assert!(after.contains("let total = -4"), "{after}");
    // A sequence item may not, nor a braced value, where `-` reads as an operator.
    let answer = edit(DRINKS, "primes.value[1]", number("-4"));
    assert_eq!(answer.refused, Some(SourceEditRefusal::InvalidValue));
    let source = "type T = { p:int }\nlet v = <T p={8} />\n";
    let answer = edit(source, "v.value.p.value", number("-3"));
    assert_eq!(answer.refused, Some(SourceEditRefusal::InvalidValue));
    let after = edited(source, "v.value.p.value", number("3"));
    assert!(after.contains("p={3}"), "{after}");
}

#[test]
fn a_number_with_a_unit() {
    let source =
        "type Opacity = float64 units { %=0.01 }\ntype T = { opacity: Opacity  width: float64 }\nlet v = <T opacity=50% width=12 />\n\
                  let turns = { 0deg 90deg }\n";
    let after = edited(source, "v.value.opacity.value", number("60%"));
    assert!(after.contains("opacity=60% width"), "{after}");
    let after = edited(source, "v.value.opacity.value", number("-0.5"));
    assert!(after.contains("opacity=-0.5 width"), "{after}");
    let after = edited(source, "v.value.width.value", number("20px"));
    assert!(after.contains("width=20px />"), "{after}");
    let after = edited(source, "turns.value[1]", number("45deg"));
    assert!(after.contains("{ 0deg 45deg }"), "{after}");
    let answer = edit(source, "turns.value[1]", number("-90deg"));
    assert_eq!(answer.refused, Some(SourceEditRefusal::InvalidValue));
}

#[test]
fn a_bare_case_only_where_it_resolves() {
    // A braced literal set to a case would read as an undefined name.
    let source = "type Size = small | large\nlet s:string = {\"a\"}\n";
    let answer = edit(source, "s.value", case("large"));
    assert_eq!(answer.refused, Some(SourceEditRefusal::InvalidValue));
    let source = "type Size = small | large\nlet s:string+ = { \"a\" \"b\" }\n";
    let answer = edit(source, "s.value[0]", case("large"));
    assert_eq!(answer.refused, Some(SourceEditRefusal::InvalidValue));
}

#[test]
fn a_run_keeps_the_space_before_what_follows() {
    let source = "type L = { content text:string }\nlet l = <L>Hello {1} world</L>\n";
    let after = edited(source, "l.value.text[0]", text("Hi"));
    assert!(after.contains("<L>Hi {1} world</L>"), "{after}");
}

#[test]
fn removing_takes_a_trailing_comment_with_it() {
    let source = "type T = { a?:int b?:int }\nlet v = <T\n  a=1 // note\n  b=2\n/>\n";
    let after = edited(source, "v.value.a", SourceEdit::Remove);
    assert_eq!(after, "type T = { a?:int b?:int }\nlet v = <T\n  b=2\n/>\n");
    let source = "type T = { a?:int b?:int }\nlet v = <T a=1 // note\n  b=2 />\n";
    let after = edited(source, "v.value.a", SourceEdit::Remove);
    assert_eq!(after, "type T = { a?:int b?:int }\nlet v = <T\n  b=2 />\n");
}

#[test]
fn removing_keeps_a_comment_line_above() {
    let source = "type T = { a?:int b?:int }\nlet v = <T\n  // about a\n  a=1\n  b=2\n/>\n";
    let after = edited(source, "v.value.a", SourceEdit::Remove);
    assert_eq!(
        after,
        "type T = { a?:int b?:int }\nlet v = <T\n  // about a\n  b=2\n/>\n"
    );
}

/// The number of parse errors in `source`.
fn parse_errors(source: &str) -> usize {
    nx_syntax::parse_str(source, "edited.nx").errors.len()
}

/// Over every `.nx` file in the repository: each editable literal set to itself answers no edits,
/// and set to another value of its kind yields a document with the same keys and no new parse errors.
#[test]
fn round_trips_over_the_repository() {
    let mut files = Vec::new();
    nx_files(&repository(), &mut files);
    files.sort();
    assert!(files.len() > 20, "found {} files", files.len());
    let mut checked = 0;
    for file in files {
        let source = std::fs::read_to_string(&file).expect("source");
        let snapshot = snapshot_for(&source);
        let uri = DocumentUri::from(URI);
        let tree = snapshot.source_tree(&uri).expect("tree");
        let keys: Vec<&str> = tree.nodes.iter().map(|node| node.key.as_str()).collect();
        let errors = parse_errors(&source);
        // A few values per file keep the test quick; every file still takes part.
        let mut per_file = 0;
        for (at, node) in tree.nodes.iter().enumerate() {
            if per_file == 8 {
                break;
            }
            if !matches!(node.role, SourceRole::Literal | SourceRole::Case)
                || !is_whole_value(&tree, at)
            {
                continue;
            }
            let written = node
                .value
                .clone()
                .or_else(|| node.name.clone())
                .unwrap_or_default();
            let (same, other) = match node.role {
                SourceRole::Case => {
                    // Another case of the same union, when it has one with no properties.
                    let cases = node
                        .declaration
                        .and_then(|entry| tree.declarations.get(entry as usize))
                        .map(|entry| entry.cases.clone())
                        .unwrap_or_default();
                    let Some(other) = cases.iter().find(|candidate| {
                        candidate.name != written && candidate.properties.is_empty()
                    }) else {
                        continue;
                    };
                    (case(&written), case(&other.name))
                }
                _ if written == "true" || written == "false" => {
                    (boolean(written == "true"), boolean(written != "true"))
                }
                _ if written.starts_with('"') => {
                    // Only strings with no escapes are compared to themselves.
                    if written.contains('\\') {
                        continue;
                    }
                    (string(&written[1..written.len() - 1]), string("other"))
                }
                _ if is_numeric_literal(&written) => (number(&written), number("42")),
                _ => continue,
            };
            let answer = snapshot.source_edit(&uri, &node.key, &same).expect("edit");
            assert_eq!(
                answer,
                SourceEditAnswer {
                    edits: Vec::new(),
                    refused: None
                },
                "{} {}",
                file.display(),
                node.key
            );
            // A negative number is written where the grammar takes one, and refused elsewhere.
            let mut others = vec![other];
            if matches!(node.role, SourceRole::Literal) && is_numeric_literal(&written) {
                others.push(number("-42"));
            }
            for other in others {
                let answer = snapshot.source_edit(&uri, &node.key, &other).expect("edit");
                if answer.refused == Some(SourceEditRefusal::InvalidValue) && other == number("-42")
                {
                    continue;
                }
                assert_eq!(answer.refused, None, "{} {}", file.display(), node.key);
                let after = apply(&source, &answer);
                assert!(
                    parse_errors(&after) <= errors,
                    "{} {}: {after}",
                    file.display(),
                    node.key
                );
                let after_tree = snapshot_for(&after).source_tree(&uri).expect("tree");
                let after_keys: Vec<&str> = after_tree
                    .nodes
                    .iter()
                    .map(|node| node.key.as_str())
                    .collect();
                assert_eq!(after_keys, keys, "{} {}", file.display(), node.key);
            }
            checked += 1;
            per_file += 1;
        }
    }
    assert!(checked > 100, "checked {checked}");
}

/// Over every `.nx` file in the repository: adding an unwritten property of an element, with its
/// default, yields a document with no new parse errors whose keys are the old ones and the new
/// attribute's.
#[test]
fn adding_defaults_over_the_repository() {
    let mut files = Vec::new();
    nx_files(&repository(), &mut files);
    files.sort();
    let mut checked = 0;
    for file in files {
        let source = std::fs::read_to_string(&file).expect("source");
        let snapshot = snapshot_for(&source);
        let uri = DocumentUri::from(URI);
        let tree = snapshot.source_tree(&uri).expect("tree");
        let errors = parse_errors(&source);
        let mut per_file = 0;
        for (at, node) in tree.nodes.iter().enumerate() {
            if per_file == 6 {
                break;
            }
            if node.role != SourceRole::Element {
                continue;
            }
            let Some(properties) = element_properties(&tree, node) else {
                continue;
            };
            // What the element writes, under a property-list condition too.
            let written = tree
                .nodes
                .iter()
                .filter(|child| {
                    child.role == SourceRole::Attribute
                        && attribute_element(&tree, child) == Some(at)
                })
                .filter_map(|child| child.name.clone())
                .collect::<Vec<_>>();
            let Some((property, value)) = properties.into_iter().find_map(|property| {
                if written.contains(&property.name) || property.flags.contains(&SourceFlag::Content)
                {
                    return None;
                }
                // A construction by position takes the property with the next position only.
                if node.flags.contains(&SourceFlag::Positional)
                    && property.position != Some(written.len() as u32)
                {
                    return None;
                }
                let default = property.default.as_deref()?;
                let value = if default == "true" || default == "false" {
                    SourceEditValue::Boolean {
                        value: default == "true",
                    }
                } else if default.starts_with('"')
                    && default.ends_with('"')
                    && !default.contains('\\')
                    && default.len() >= 2
                {
                    SourceEditValue::String {
                        value: default[1..default.len() - 1].to_string(),
                    }
                } else if is_numeric_literal(default) {
                    SourceEditValue::Number {
                        text: default.to_string(),
                    }
                } else if is_case_name(default) {
                    SourceEditValue::Case {
                        name: default.to_string(),
                    }
                } else {
                    return None;
                };
                Some((property.name.clone(), value))
            }) else {
                continue;
            };
            let answer = snapshot
                .source_edit(&uri, &node.key, &add(&property, value))
                .expect("edit");
            assert_eq!(
                answer.refused,
                None,
                "{} {} {property}",
                file.display(),
                node.key
            );
            let after = apply(&source, &answer);
            assert!(
                parse_errors(&after) <= errors,
                "{} {} {property}: {after}",
                file.display(),
                node.key
            );
            let after_tree = snapshot_for(&after).source_tree(&uri).expect("tree");
            let added = format!("{}.{property}", node.key);
            let after_keys = after_tree
                .nodes
                .iter()
                .map(|node| node.key.as_str())
                .filter(|key| *key != added && !key.starts_with(&format!("{added}.")))
                .collect::<Vec<_>>();
            let keys = tree
                .nodes
                .iter()
                .map(|node| node.key.as_str())
                .collect::<Vec<_>>();
            assert_eq!(
                after_keys,
                keys,
                "{} {} {property}: {after}",
                file.display(),
                node.key
            );
            assert!(
                after_tree.nodes.iter().any(|node| node.key == added),
                "{} {added}: {after}",
                file.display()
            );
            checked += 1;
            per_file += 1;
        }
    }
    assert!(checked > 20, "checked {checked}");
}

// --- Adding a property --------------------------------------------------------------------------

fn add(name: &str, value: SourceEditValue) -> SourceEdit {
    SourceEdit::AddProperty {
        name: name.to_string(),
        value,
    }
}

/// Whether a default is written as a bare case name, such as `medium`.
fn is_case_name(text: &str) -> bool {
    text.starts_with(|first: char| first.is_ascii_alphabetic() || first == '_')
        && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !matches!(text, "true" | "false" | "null")
}

const ADDING: &str = r##"type Color = string
type Drink = {
  code:string
  name:string
  iced:boolean = false
  price?:float64
  color?:Color
}
type Label = { tone?:string content text:string }
let accent:Color = "#c8a27a"
let theme = <Drink code="T" name="Theme" color="#5a3a22" />
let one = <Drink code="LAT" name="Latte" />
let lines = <Drink
    code="CBR"
    name="Cold brew" // the name
  />
let closing = <Drink
    code="CBR"
    name="Cold brew" />
let bare = <Label>Hi</Label>
"##;

#[test]
fn adding_on_one_line() {
    assert!(edited(
        ADDING,
        "one.value",
        add("iced", SourceEditValue::Boolean { value: true })
    )
    .contains(r#"let one = <Drink code="LAT" name="Latte" iced=true />"#));
}

#[test]
fn adding_a_property_per_line() {
    let after = edited(
        ADDING,
        "lines.value",
        add(
            "price",
            SourceEditValue::Number {
                text: "5.25".to_string(),
            },
        ),
    );
    assert!(
        after.contains("    name=\"Cold brew\" // the name\n    price=5.25\n  />"),
        "{after}"
    );
    let after = edited(
        ADDING,
        "closing.value",
        add(
            "price",
            SourceEditValue::Number {
                text: "-1".to_string(),
            },
        ),
    );
    assert!(
        after.contains("    name=\"Cold brew\"\n    price=-1 />"),
        "{after}"
    );
}

#[test]
fn adding_to_an_element_with_no_attributes() {
    let after = edited(
        ADDING,
        "bare.value",
        add(
            "tone",
            SourceEditValue::String {
                value: "warm".to_string(),
            },
        ),
    );
    assert!(
        after.contains(r#"let bare = <Label tone="warm">Hi</Label>"#),
        "{after}"
    );
}

#[test]
fn adding_what_cannot_be_added_is_refused() {
    for (key, name) in [
        ("one.value", "name"),
        ("one.value", "nope"),
        ("bare.value", "text"),
    ] {
        let answer = edit(
            ADDING,
            key,
            add(name, SourceEditValue::Boolean { value: true }),
        );
        assert_eq!(
            answer.refused,
            Some(SourceEditRefusal::InvalidValue),
            "{key} {name}"
        );
        assert!(answer.edits.is_empty());
    }
    let answer = edit(
        ADDING,
        "one.value.code.value",
        add("iced", SourceEditValue::Boolean { value: true }),
    );
    assert_eq!(answer.refused, Some(SourceEditRefusal::NotEditable));
}

#[test]
fn adding_after_a_value_over_several_lines() {
    let source = "type Drink = { code:string name:string iced:boolean = false }\nlet tag = <Drink code=\"M\" name=\"a\nb\" />\nlet rows = <Drink\n    code=\"M\"\n    name=\"a\nb\"\n  />\n";
    let after = edited(
        source,
        "tag.value",
        add("iced", SourceEditValue::Boolean { value: true }),
    );
    assert!(after.contains("name=\"a\nb\" iced=true />"), "{after}");
    let after = edited(
        source,
        "rows.value",
        add("iced", SourceEditValue::Boolean { value: true }),
    );
    assert!(
        after.contains("    name=\"a\nb\"\n    iced=true\n  />"),
        "{after}"
    );
}

#[test]
fn a_property_written_under_a_condition_is_not_added_again() {
    let source = "type Drink = { code:string iced:boolean = false price?:float64 }\nlet flag = true\nlet d = <Drink code=\"A\" if flag { iced=true } />\n";
    let answer = edit(
        source,
        "d.value",
        add("iced", SourceEditValue::Boolean { value: false }),
    );
    assert_eq!(answer.refused, Some(SourceEditRefusal::InvalidValue));
    // Another property goes after the element's own attributes.
    let after = edited(
        source,
        "d.value",
        add(
            "price",
            SourceEditValue::Number {
                text: "2".to_string(),
            },
        ),
    );
    assert!(
        after.contains(r#"<Drink code="A" price=2 if flag { iced=true } />"#),
        "{after}"
    );
}

#[test]
fn adding_to_a_union_cases_element() {
    let source = "type Extra = none | syrup { flavor:string pumps:int = 1 }\nlet promo = <Extra.syrup flavor=\"mocha\" />\n";
    let after = edited(
        source,
        "promo.value",
        add(
            "pumps",
            SourceEditValue::Number {
                text: "2".to_string(),
            },
        ),
    );
    assert!(
        after.contains(r#"<Extra.syrup flavor="mocha" pumps=2 />"#),
        "{after}"
    );
    let answer = edit(
        source,
        "promo.value",
        add(
            "flavor",
            SourceEditValue::String {
                value: "x".to_string(),
            },
        ),
    );
    assert_eq!(answer.refused, Some(SourceEditRefusal::InvalidValue));
}

// --- References ---------------------------------------------------------------------------------

#[test]
fn a_literal_replaces_a_reference_and_drops_its_braces() {
    let source = ADDING.replace(r##"color="#5a3a22""##, "color={accent}");
    let snapshot = snapshot_for(&source);
    let uri = DocumentUri::from(URI);
    let tree = snapshot.source_tree(&uri).expect("tree");
    let reference = tree
        .nodes
        .iter()
        .find(|node| node.key.starts_with("theme.value.color.value"))
        .expect("the reference's node");
    let after = edited(&source, &reference.key, string("#5a3a22"));
    assert_eq!(after, ADDING);
}

const FLOW: &str = r#"type Step = { id:string label?:string }
type Choice = { value:string }
type QuestionFlow = { content steps:Step* }
type Select = { choices:Choice+ }
let wide = true
let flow = <QuestionFlow>
  <Step id="A" />
  <Step
    id="B"
    label="Bee"
  />
  // Ask this first
  <Step id="C" /> // see C
</QuestionFlow>
let spaced = <QuestionFlow>
  <Step id="A" />

  <Step id="B" />

  <Step id="C" />
</QuestionFlow>
let branches = <QuestionFlow>
  <Step id="A" />
  if wide {
    <Step id="B" />
  }
  <Step id="C" />
</QuestionFlow>
let inline = <Select choices={ <Choice value="a" /> <Choice value="b" /> } />
let listed = <Select choices={
  <Choice value="a" />
  /// The second
  <Choice value="b" />
  <Choice value="c" />
} />
let mixed = <Select choices={ <Choice value="a" />
  <Choice value="b" /> } />
"#;

fn move_to(to: usize) -> SourceEdit {
    SourceEdit::Move { to }
}

/// The text between `from` and `to` in `source`, the first of each.
fn between<'s>(source: &'s str, from: &str, to: &str) -> &'s str {
    let start = source.find(from).expect("from") + from.len();
    let end = start + source[start..].find(to).expect("to");
    &source[start..end]
}

#[test]
fn a_step_moves_down() {
    let after = edited(FLOW, "flow.value.steps[0]", move_to(1));
    assert_eq!(
        between(&after, "let flow = <QuestionFlow>\n", "</QuestionFlow>"),
        "  <Step\n    id=\"B\"\n    label=\"Bee\"\n  />\n  <Step id=\"A\" />\n  // Ask this first\n  <Step id=\"C\" /> // see C\n"
    );
    // Nothing outside the list changes.
    assert_eq!(after.len(), FLOW.len());
    assert_eq!(
        between(&after, "let spaced", "let inline"),
        between(FLOW, "let spaced", "let inline")
    );
}

#[test]
fn its_comment_goes_with_it() {
    let after = edited(FLOW, "flow.value.steps[2]", move_to(0));
    assert_eq!(
        between(&after, "let flow = <QuestionFlow>\n", "</QuestionFlow>"),
        "  // Ask this first\n  <Step id=\"C\" /> // see C\n  <Step id=\"A\" />\n  <Step\n    id=\"B\"\n    label=\"Bee\"\n  />\n"
    );
}

#[test]
fn a_doc_comment_goes_with_it() {
    let after = edited(FLOW, "listed.value.choices.value[1]", move_to(2));
    assert_eq!(
        between(&after, "let listed = <Select choices={\n", "} />"),
        "  <Choice value=\"a\" />\n  <Choice value=\"c\" />\n  /// The second\n  <Choice value=\"b\" />\n"
    );
}

#[test]
fn moving_on_one_line() {
    let after = edited(FLOW, "inline.value.choices.value[0]", move_to(1));
    assert!(after.contains(
        "let inline = <Select choices={ <Choice value=\"b\" /> <Choice value=\"a\" /> } />"
    ));
    let after = edited(FLOW, "inline.value.choices.value[1]", move_to(0));
    assert!(after.contains(
        "let inline = <Select choices={ <Choice value=\"b\" /> <Choice value=\"a\" /> } />"
    ));
}

#[test]
fn moving_past_a_condition() {
    let after = edited(FLOW, "branches.value.steps[2]", move_to(1));
    assert_eq!(
        between(&after, "let branches = <QuestionFlow>\n", "</QuestionFlow>"),
        "  <Step id=\"A\" />\n  <Step id=\"C\" />\n  if wide {\n    <Step id=\"B\" />\n  }\n"
    );
}

#[test]
fn blank_lines_between_items_stay() {
    let body = |source: &str| {
        between(source, "let spaced = <QuestionFlow>\n", "</QuestionFlow>").to_string()
    };
    let down = edited(FLOW, "spaced.value.steps[0]", move_to(1));
    assert_eq!(
        body(&down),
        "  <Step id=\"B\" />\n\n  <Step id=\"A\" />\n\n  <Step id=\"C\" />\n"
    );
    let to_end = edited(FLOW, "spaced.value.steps[0]", move_to(2));
    assert_eq!(
        body(&to_end),
        "  <Step id=\"B\" />\n\n  <Step id=\"C\" />\n\n  <Step id=\"A\" />\n"
    );
    let up = edited(FLOW, "spaced.value.steps[2]", move_to(0));
    assert_eq!(
        body(&up),
        "  <Step id=\"C\" />\n\n  <Step id=\"A\" />\n\n  <Step id=\"B\" />\n"
    );
}

#[test]
fn moving_to_where_it_is() {
    let answer = edit(FLOW, "flow.value.steps[1]", move_to(1));
    assert_eq!(answer.refused, None);
    assert!(answer.edits.is_empty());
}

#[test]
fn moving_what_cannot_move_is_refused() {
    let refused = |key: &str, to: usize| edit(FLOW, key, move_to(to)).refused;
    // An item an `if` makes.
    assert_eq!(
        refused("branches.value.steps[1].then[0]", 0),
        Some(SourceEditRefusal::NotEditable)
    );
    // Not an element, though an item.
    assert_eq!(
        refused("branches.value.steps[1]", 0),
        Some(SourceEditRefusal::NotEditable)
    );
    // Not an item.
    assert_eq!(
        refused("flow.value", 0),
        Some(SourceEditRefusal::NotEditable)
    );
    assert_eq!(
        refused("flow.value.steps[0].id", 0),
        Some(SourceEditRefusal::NotEditable)
    );
    // Past the end.
    assert_eq!(
        refused("flow.value.steps[0]", 3),
        Some(SourceEditRefusal::InvalidValue)
    );
    // Neither an item to a line nor on one line.
    assert_eq!(
        refused("mixed.value.choices.value[0]", 1),
        Some(SourceEditRefusal::NotEditable)
    );
    // A list that holds text.
    let text = "type T = { content items:string* }\ntype I = {}\nlet t = <T>Hi <I /> <I /></T>\n";
    let answer = edit(text, "t.value.items[1]", move_to(2));
    assert_eq!(answer.refused, Some(SourceEditRefusal::NotEditable));
}

#[test]
fn removing_a_step_and_its_comment() {
    let after = edited(FLOW, "flow.value.steps[2]", SourceEdit::Remove);
    assert_eq!(
        between(&after, "let flow = <QuestionFlow>\n", "</QuestionFlow>"),
        "  <Step id=\"A\" />\n  <Step\n    id=\"B\"\n    label=\"Bee\"\n  />\n"
    );
    let after = edited(FLOW, "flow.value.steps[1]", SourceEdit::Remove);
    assert_eq!(
        between(&after, "let flow = <QuestionFlow>\n", "</QuestionFlow>"),
        "  <Step id=\"A\" />\n  // Ask this first\n  <Step id=\"C\" /> // see C\n"
    );
}

#[test]
fn removing_leaves_no_doubled_blank_line() {
    let body = |source: &str| {
        between(source, "let spaced = <QuestionFlow>\n", "</QuestionFlow>").to_string()
    };
    let first = edited(FLOW, "spaced.value.steps[0]", SourceEdit::Remove);
    assert_eq!(body(&first), "  <Step id=\"B\" />\n\n  <Step id=\"C\" />\n");
    let middle = edited(FLOW, "spaced.value.steps[1]", SourceEdit::Remove);
    assert_eq!(
        body(&middle),
        "  <Step id=\"A\" />\n\n  <Step id=\"C\" />\n"
    );
    let last = edited(FLOW, "spaced.value.steps[2]", SourceEdit::Remove);
    assert_eq!(body(&last), "  <Step id=\"A\" />\n\n  <Step id=\"B\" />\n");
}

#[test]
fn removing_an_item_on_one_line() {
    let after = edited(FLOW, "inline.value.choices.value[0]", SourceEdit::Remove);
    assert!(after.contains("let inline = <Select choices={ <Choice value=\"b\" /> } />"));
    let after = edited(FLOW, "inline.value.choices.value[1]", SourceEdit::Remove);
    assert!(after.contains("let inline = <Select choices={ <Choice value=\"a\" /> } />"));
}

#[test]
fn removing_a_middle_item_on_one_line_takes_the_space_before_it() {
    let source = "type C = { value:string }\ntype S = { choices:C* }\nlet s = <S choices={ <C value=\"a\" />  <C value=\"b\" /> <C value=\"c\" /> } />\n";
    let after = edited(source, "s.value.choices.value[1]", SourceEdit::Remove);
    assert!(
        after.contains("{ <C value=\"a\" /> <C value=\"c\" /> }"),
        "{after}"
    );
}

#[test]
fn moving_past_an_item_just_like_it_changes_nothing() {
    let source = "type D = {}\ntype F = { content items:D* }\nlet f = <F>\n  <D />\n  <D />\n</F>\nlet g = <F> <D /> <D /> </F>\n";
    for (key, to) in [
        ("f.value.items[0]", 1),
        ("f.value.items[1]", 0),
        ("g.value.items[0]", 1),
    ] {
        let answer = edit(source, key, move_to(to));
        assert_eq!(answer.refused, None, "{key}");
        assert!(answer.edits.is_empty(), "{key}");
    }
}

/// Items set apart by a blank line and a comment that belongs to neither.
const NOTED: &str = r#"type Step = { id:string }
type Flow = { content steps:Step* }
let flow = <Flow>
  <Step id="A" />

  // Later steps

  <Step id="B" />
  <Step id="C" />
</Flow>
"#;

#[test]
fn removing_beside_a_comment_set_apart_by_blank_lines() {
    let body = |source: &str| between(source, "let flow = <Flow>\n", "</Flow>").to_string();
    // Of the blank lines that would stand together, one goes; the comment stays.
    let first = edited(NOTED, "flow.value.steps[0]", SourceEdit::Remove);
    assert_eq!(
        body(&first),
        "\n  // Later steps\n\n  <Step id=\"B\" />\n  <Step id=\"C\" />\n"
    );
    let second = edited(NOTED, "flow.value.steps[1]", SourceEdit::Remove);
    assert_eq!(
        body(&second),
        "  <Step id=\"A\" />\n\n  // Later steps\n\n  <Step id=\"C\" />\n"
    );
}

#[test]
fn moving_beside_a_comment_set_apart_by_blank_lines() {
    let body = |source: &str| between(source, "let flow = <Flow>\n", "</Flow>").to_string();
    let down = edited(NOTED, "flow.value.steps[0]", move_to(2));
    assert_eq!(
        body(&down),
        "\n  // Later steps\n\n  <Step id=\"B\" />\n  <Step id=\"C\" />\n  <Step id=\"A\" />\n"
    );
    let up = edited(NOTED, "flow.value.steps[2]", move_to(0));
    assert_eq!(
        body(&up),
        "  <Step id=\"C\" />\n  <Step id=\"A\" />\n\n  // Later steps\n\n  <Step id=\"B\" />\n"
    );
}

#[test]
fn removing_an_item_with_crlf_line_breaks() {
    let source = FLOW.replace('\n', "\r\n");
    let after = edited(&source, "flow.value.steps[2]", SourceEdit::Remove);
    assert!(after.contains("  />\r\n</QuestionFlow>"));
    let after = edited(&source, "flow.value.steps[2]", move_to(0));
    assert!(after.contains(
        "<QuestionFlow>\r\n  // Ask this first\r\n  <Step id=\"C\" /> // see C\r\n  <Step id=\"A\" />"
    ));
}

#[test]
fn moving_the_only_item() {
    let source = "type S = {}\ntype F = { content steps:S* }\nlet f = <F>\n  <S />\n</F>\n";
    assert!(edit(source, "f.value.steps[0]", move_to(0))
        .edits
        .is_empty());
    assert_eq!(
        edit(source, "f.value.steps[0]", move_to(1)).refused,
        Some(SourceEditRefusal::InvalidValue)
    );
    assert_eq!(
        edited(source, "f.value.steps[0]", SourceEdit::Remove),
        "type S = {}\ntype F = { content steps:S* }\nlet f = <F>\n</F>\n"
    );
}

/// The keys of a tree outside the list keyed `list`, without comments, which are keyed by what
/// follows them.
fn keys_outside(tree: &crate::SourceTree, list: &str) -> Vec<String> {
    tree.nodes
        .iter()
        .filter(|node| !matches!(node.role, SourceRole::Comment | SourceRole::DocComment))
        .map(|node| node.key.clone())
        .filter(|key| {
            key != list
                && !key.starts_with(&format!("{list}["))
                && !key.starts_with(&format!("{list}."))
        })
        .collect()
}

/// The text of each item of the list keyed `list`, in order.
fn item_texts(source: &str, tree: &crate::SourceTree, list: &str) -> Vec<String> {
    let mut items = tree
        .nodes
        .iter()
        .filter_map(|node| {
            let position = node
                .key
                .strip_prefix(list)?
                .strip_prefix('[')?
                .strip_suffix(']')?
                .parse::<usize>()
                .ok()?;
            Some((position, node))
        })
        .collect::<Vec<_>>();
    items.sort_by_key(|(position, _)| *position);
    items
        .into_iter()
        .map(|(_, node)| {
            source[node.range.start_byte as usize..node.range.end_byte as usize].to_string()
        })
        .collect()
}

/// Over every `.nx` file in the repository: every item that moves, moved to each position, yields a
/// document with no new parse errors, its list's items in the new order and every key outside the
/// list unchanged; removing it yields one without it.
#[test]
fn moving_and_removing_items_over_the_repository() {
    let mut files = Vec::new();
    nx_files(&repository(), &mut files);
    files.sort();
    let uri = DocumentUri::from(URI);
    let mut moved = 0;
    let mut removed = 0;
    for file in files {
        let source = std::fs::read_to_string(&file).expect("source");
        let snapshot = snapshot_for(&source);
        let tree = snapshot.source_tree(&uri).expect("tree");
        let errors = parse_errors(&source);
        // A few lists per file keep the test quick.
        let mut lists: Vec<String> = Vec::new();
        for node in &tree.nodes {
            if node.role != SourceRole::Element {
                continue;
            }
            let Some(owner) = node.parent.map(|owner| &tree.nodes[owner as usize]) else {
                continue;
            };
            if lists.contains(&owner.key) {
                continue;
            }
            let answer = snapshot
                .source_edit(&uri, &node.key, &move_to(0))
                .expect("edit");
            if answer.refused.is_some() {
                assert_eq!(
                    answer.refused,
                    Some(SourceEditRefusal::NotEditable),
                    "{} {}",
                    file.display(),
                    node.key
                );
                continue;
            }
            if lists.len() == 2 {
                break;
            }
            lists.push(owner.key.clone());
        }
        for list in lists {
            let items = item_texts(&source, &tree, &list);
            let count = items.len();
            let outside = keys_outside(&tree, &list);
            for from in 0..count.min(4) {
                let key = format!("{list}[{from}]");
                if tree
                    .nodes
                    .iter()
                    .all(|node| node.key != key || node.role != SourceRole::Element)
                {
                    continue;
                }
                // To each end and a step either way.
                let mut targets = vec![
                    0,
                    count - 1,
                    from.saturating_sub(1),
                    (from + 1).min(count - 1),
                ];
                targets.sort_unstable();
                targets.dedup();
                for to in targets {
                    let answer = snapshot
                        .source_edit(&uri, &key, &move_to(to))
                        .expect("edit");
                    assert_eq!(answer.refused, None, "{} {key} to {to}", file.display());
                    let after = apply(&source, &answer);
                    assert!(
                        parse_errors(&after) <= errors,
                        "{} {key} to {to}: {after}",
                        file.display()
                    );
                    let after_tree = snapshot_for(&after).source_tree(&uri).expect("tree");
                    let mut expected = items.clone();
                    let item = expected.remove(from);
                    expected.insert(to, item);
                    assert_eq!(
                        item_texts(&after, &after_tree, &list),
                        expected,
                        "{} {key} to {to}: {after}",
                        file.display()
                    );
                    assert_eq!(
                        keys_outside(&after_tree, &list),
                        outside,
                        "{} {key} to {to}",
                        file.display()
                    );
                    moved += 1;
                }
                let answer = snapshot
                    .source_edit(&uri, &key, &SourceEdit::Remove)
                    .expect("edit");
                assert_eq!(answer.refused, None, "{} {key}", file.display());
                let after = apply(&source, &answer);
                assert!(
                    parse_errors(&after) <= errors,
                    "{} {key}: {after}",
                    file.display()
                );
                let after_tree = snapshot_for(&after).source_tree(&uri).expect("tree");
                assert_eq!(
                    keys_outside(&after_tree, &list),
                    outside,
                    "{} {key} removed",
                    file.display()
                );
                if count > 2 {
                    let mut expected = items.clone();
                    expected.remove(from);
                    assert_eq!(
                        item_texts(&after, &after_tree, &list),
                        expected,
                        "{} {key}: {after}",
                        file.display()
                    );
                }
                removed += 1;
            }
        }
    }
    assert!(
        moved > 100 && removed > 20,
        "moved {moved}, removed {removed}"
    );
}

#[test]
fn color_edits_expand_shorthand_and_reject_malformed_values() {
    assert_eq!(
        spell_value(&SourceEditValue::Color {
            text: "#F008".into()
        })
        .unwrap(),
        "#ff000088"
    );
    for text in ["red", "#12", "#ff0000oops", "#gg0000"] {
        assert!(spell_value(&SourceEditValue::Color { text: text.into() }).is_err());
    }
}

#[test]
fn native_color_edit_changes_only_the_token() {
    let source = "let accent = #f008 // keep this comment\n";
    let tree = snapshot_for(source)
        .source_tree(&DocumentUri::from(URI))
        .unwrap();
    let color = tree
        .nodes
        .iter()
        .find(|node| node.role == SourceRole::Literal && node.value.as_deref() == Some("#f008"))
        .unwrap();
    let result = edited(
        source,
        &color.key,
        SourceEdit::SetValue {
            value: SourceEditValue::Color {
                text: "#12345688".into(),
            },
        },
    );
    assert_eq!(result, "let accent = #12345688 // keep this comment\n");
}

#[test]
fn canonical_color_constructors_get_metadata_without_name_heuristics() {
    let source = r#"import "@nx/color" as c
let accent = { c.srgb(0.123456789, 0.4, 0.8, 0.5) }
"#;
    let tree = snapshot_for(source)
        .source_tree(&DocumentUri::from(URI))
        .unwrap();
    let color = tree
        .nodes
        .iter()
        .find(|node| node.role == SourceRole::Call && node.color.is_some())
        .unwrap_or_else(|| panic!("canonical call has swatch: {tree:#?}"));
    let result = edited(
        source,
        &color.key,
        SourceEdit::SetValue {
            value: SourceEditValue::Color {
                text: "#ff66cc80".into(),
            },
        },
    );
    assert!(
        result.contains("0.4, 0.8, 0.5"),
        "untouched channels retain source precision: {result}"
    );
}

#[test]
fn color_diagnostics_distinguish_parse_from_try_parse() {
    let source = r##"import "@nx/color" as c
let invalid = { c.parse("#xyz") }
let handled = { c.tryParse("#xyz") }
"##;
    let diagnostics = snapshot_for(source).diagnostics().unwrap();
    let errors: Vec<_> = diagnostics
        .iter()
        .flat_map(|document| &document.diagnostics)
        .filter(|diagnostic| diagnostic.code.as_deref() == Some("color-invalid-text"))
        .collect();
    assert_eq!(errors.len(), 1);
}

#[test]
fn canonical_color_records_are_editable_and_decoys_are_not() {
    let source = r#"import "@nx/color" as c
let accent = <c.Color.srgb r=0.125 g=0.5 b=1 />
type Color = { r:float32 g:float32 b:float32 a:float32 = 1 }
let decoy = <Color r=0 g=0 b=0 />
"#;
    let tree = snapshot_for(source)
        .source_tree(&DocumentUri::from(URI))
        .unwrap();
    let colors: Vec<_> = tree
        .nodes
        .iter()
        .filter(|node| node.color.is_some())
        .collect();
    assert_eq!(colors.len(), 1);
    let result = edited(
        source,
        &colors[0].key,
        SourceEdit::SetValue {
            value: SourceEditValue::Color {
                text: "#ff80ff80".into(),
            },
        },
    );
    assert!(result.contains("r=1 g=0.5 b=1"));
    assert!(result.contains("alpha="));
}

#[test]
fn color_channel_edits_use_short_source_numbers_and_preserve_comments() {
    for (expression, expected) in [
        ("c.rgb(0, 0, 0)", "c.rgb(91, 110, 245)"),
        ("c.rgba(0, 0, 0, 0.5)", "c.rgba(91, 110, 245, 0.5)"),
        (
            "c.srgb(0, /* keep */ 0, 0)",
            "c.srgb(0.35686275, /* keep */ 0.43137255, 0.9607843, 0.5019608)",
        ),
    ] {
        let source = format!("import \"@nx/color\" as c\nlet accent = {{ {expression} }}\n");
        let tree = snapshot_for(&source)
            .source_tree(&DocumentUri::from(URI))
            .unwrap();
        let color = tree
            .nodes
            .iter()
            .find(|node| node.role == SourceRole::Call && node.color.is_some())
            .unwrap();
        let chosen = if expression.starts_with("c.rgb(") {
            "#5b6ef5"
        } else {
            "#5b6ef580"
        };
        let after = edited(
            &source,
            &color.key,
            SourceEdit::SetValue {
                value: SourceEditValue::Color {
                    text: chosen.into(),
                },
            },
        );
        assert!(after.contains(expected), "{after}");
    }
    let source = "import \"@nx/color\" as c\nlet accent = <c.Color.srgb r=0 g=0 b=0/>\n";
    let tree = snapshot_for(source)
        .source_tree(&DocumentUri::from(URI))
        .unwrap();
    let color = tree.nodes.iter().find(|node| node.color.is_some()).unwrap();
    let after = edited(
        source,
        &color.key,
        SourceEdit::SetValue {
            value: SourceEditValue::Color {
                text: "#5b6ef580".into(),
            },
        },
    );
    assert!(
        after.contains("r=0.35686275 g=0.43137255 b=0.9607843"),
        "{after}"
    );
    assert_eq!(after, "import \"@nx/color\" as c\nlet accent = <c.Color.srgb r=0.35686275 g=0.43137255 b=0.9607843 alpha=0.5019608/>\n");
}

#[test]
fn color_edits_keep_percentage_channels() {
    for (written, chosen, expected) in [
        (
            "<c.Color.srgb r=100% g=50% b=0% />",
            "#ff4000",
            "<c.Color.srgb r=100% g=25% b=0% />",
        ),
        (
            "<c.Color.srgb r=100% g=0.5 b=0% alpha=100% />",
            "#ff402680",
            "<c.Color.srgb r=100% g=0.2509804 b=15% alpha=50% />",
        ),
        ("{c.rgb(100%, 50%, 0)}", "#ff8007", "{c.rgb(100%, 50%, 7)}"),
        (
            "{c.rgba(100%, 128, 0%, 50%)}",
            "#fe8000ff",
            "{c.rgba(99.6%, 128, 0%, 100%)}",
        ),
        (
            "{c.srgb(100%, 50%, 0%)}",
            "#ff800080",
            "{c.srgb(100%, 50%, 0%, 0.5019608)}",
        ),
    ] {
        let source = format!("import \"@nx/color\" as c\nlet accent: c.Color = {written}\n");
        let tree = snapshot_for(&source)
            .source_tree(&DocumentUri::from(URI))
            .unwrap();
        let color = tree.nodes.iter().find(|node| node.color.is_some());
        let color = color.unwrap_or_else(|| panic!("`{written}` has a swatch"));
        let after = edited(
            &source,
            &color.key,
            SourceEdit::SetValue {
                value: SourceEditValue::Color {
                    text: chosen.into(),
                },
            },
        );
        assert_eq!(after, source.replace(written, expected));
    }
}

#[test]
fn color_edits_refuse_wrong_kinds_removed_nodes_and_noneditable_expressions() {
    for (source, change) in [
        (
            "let value = \"#fff\"",
            SourceEditValue::Color {
                text: "#f00".into(),
            },
        ),
        (
            "let value = 123",
            SourceEditValue::Color {
                text: "#f00".into(),
            },
        ),
        (
            "let value = #fff",
            SourceEditValue::String {
                value: "red".into(),
            },
        ),
    ] {
        let tree = snapshot_for(source)
            .source_tree(&DocumentUri::from(URI))
            .unwrap();
        let literal = tree
            .nodes
            .iter()
            .find(|node| node.role == SourceRole::Literal)
            .unwrap();
        assert_eq!(
            edit(source, &literal.key, SourceEdit::SetValue { value: change }).refused,
            Some(SourceEditRefusal::InvalidValue)
        );
    }
    let source = "import \"@nx/color\" as c\nlet rgb = { c.rgb(0,0,0) }\nlet computed = { c.withAlpha(#fff,0.5) }\nlet handled = { c.tryParse(\"red\") }";
    let tree = snapshot_for(source)
        .source_tree(&DocumentUri::from(URI))
        .unwrap();
    for node in tree
        .nodes
        .iter()
        .filter(|node| node.role == SourceRole::Call)
    {
        let answer = edit(
            source,
            &node.key,
            SourceEdit::SetValue {
                value: SourceEditValue::Color {
                    text: "#f008".into(),
                },
            },
        );
        assert_eq!(
            answer.refused,
            Some(SourceEditRefusal::NotEditable),
            "{}",
            node.key
        );
    }
    // A color element whose channels are computed or out of range is still a color: a `color`
    // value is refused there, not written over the element as a hex literal.
    let source = "import \"@nx/color\" as c\nlet x = 0.5\nlet computed: c.Color = <c.Color.srgb r={x} g=0 b=0 />\nlet invalid: c.Color = <c.Color.srgb r=2 g=0 b=0 />";
    let tree = snapshot_for(source)
        .source_tree(&DocumentUri::from(URI))
        .unwrap();
    for key in ["computed.value", "invalid.value"] {
        assert!(tree.nodes.iter().any(|node| node.key == key), "{key}");
        let answer = edit(
            source,
            key,
            SourceEdit::SetValue {
                value: SourceEditValue::Color {
                    text: "#ff0000".into(),
                },
            },
        );
        assert!(answer.edits.is_empty(), "{key}: {:?}", answer.edits);
        assert_eq!(
            answer.refused,
            Some(SourceEditRefusal::NotEditable),
            "{key}"
        );
    }
    let old = snapshot_for("let accent = #fff")
        .source_tree(&DocumentUri::from(URI))
        .unwrap();
    let key = &old
        .nodes
        .iter()
        .find(|node| node.role == SourceRole::Literal)
        .unwrap()
        .key;
    assert_eq!(
        edit(
            "let changed = #000",
            key,
            SourceEdit::SetValue {
                value: SourceEditValue::Color {
                    text: "#f00".into()
                }
            }
        )
        .refused,
        Some(SourceEditRefusal::UnknownNode)
    );
}

#[test]
fn color_diagnostics_locate_the_invalid_channel_and_literal() {
    for (source, code, token) in [
        (
            "import \"@nx/color\" as c\nlet value = { c.rgb(1,2,300) }",
            "color-invalid-channel",
            "300",
        ),
        (
            "import \"@nx/color\" as c\nlet value = <c.Color.srgb r=2 g=0 b=0/>",
            "color-invalid-channel",
            "2",
        ),
        ("let value = #12", "color-literal", "#12"),
    ] {
        let diagnostics = snapshot_for(source).diagnostics().unwrap();
        let found = diagnostics
            .iter()
            .flat_map(|document| &document.diagnostics)
            .find(|diagnostic| diagnostic.code.as_deref() == Some(code))
            .unwrap_or_else(|| panic!("{diagnostics:?}"));
        let span = &found.range;
        assert_eq!(
            &source[span.start_byte as usize..span.end_byte as usize],
            token,
            "{found:?}"
        );
    }
}

#[test]
fn parsed_color_picker_preserves_unmodified_alpha_and_precision() {
    let source="import \"@nx/color\" as c\nlet value = { c.parse(\"rgba(31.481481716036797, 102.00000151991844, 204.00000303983688, 0.5)\") }";
    let tree = snapshot_for(source)
        .source_tree(&DocumentUri::from(URI))
        .unwrap();
    let node = tree
        .nodes
        .iter()
        .find(|node| node.role == SourceRole::Call && node.color.is_some())
        .unwrap();
    let after = edited(
        source,
        &node.key,
        SourceEdit::SetValue {
            value: SourceEditValue::Color {
                text: "#ff66cc80".into(),
            },
        },
    );
    assert!(
        after.contains("102.00000151991844 204.00000303983688 / 0.5"),
        "{after}"
    );
}

#[test]
fn graphics_color_reexports_keep_canonical_editing() {
    let source = "import \"@nx/graphics\" as g\nlet accent = <g.Color.srgb r=0 g=0 b=0/>";
    let tree = snapshot_for(source)
        .source_tree(&DocumentUri::from(URI))
        .unwrap();
    let color = tree
        .nodes
        .iter()
        .find(|node| node.color.is_some())
        .unwrap_or_else(|| panic!("{tree:#?}"));
    let after = edited(
        source,
        &color.key,
        SourceEdit::SetValue {
            value: SourceEditValue::Color {
                text: "#5b6ef5".into(),
            },
        },
    );
    assert!(after.contains("r=0.35686275"), "{after}");
}

#[test]
fn parsed_byte_colors_keep_compact_hex_spelling() {
    for (before, chosen, expected) in [
        ("#123456", "#5b6ef5", "#5b6ef5"),
        ("#33669980", "#11223380", "#11223380"),
        ("red", "#5b6ef5", "#5b6ef5"),
        ("#ffffffFF", "#5b6ef5", "#5b6ef5ff"),
    ] {
        let source =
            format!("import \"@nx/color\" as c\nlet value = {{ c.parse(\"{before}\") }}\n");
        let tree = snapshot_for(&source)
            .source_tree(&DocumentUri::from(URI))
            .unwrap();
        let node = tree
            .nodes
            .iter()
            .find(|node| node.role == SourceRole::Call && node.color.is_some())
            .unwrap();
        let after = edited(
            &source,
            &node.key,
            SourceEdit::SetValue {
                value: SourceEditValue::Color {
                    text: chosen.into(),
                },
            },
        );
        assert_eq!(
            after,
            format!("import \"@nx/color\" as c\nlet value = {{ c.parse(\"{expected}\") }}\n")
        );
    }
}

#[test]
fn wide_colors_get_css_swatches_with_an_outside_srgb_mark_and_are_read_only() {
    let source = r#"import "@nx/color" as c
let p3 = { c.displayP3(1, 0, 0) }
let lch = { c.oklch(0.7, 0.1, 200) }
let vivid = <c.Color.oklch l=0.7 c=0.3 h=145 />
let parsed = { c.parse("color(display-p3 0.5 0.5 0.5)") }
let plain = <c.Color.srgb r=1 g=0 b=0 />
"#;
    let tree = snapshot_for(source)
        .source_tree(&DocumentUri::from(URI))
        .unwrap();
    let swatches: Vec<_> = tree
        .nodes
        .iter()
        .filter_map(|node| {
            node.color
                .as_deref()
                .map(|color| (color, node.color_outside_srgb, node.key.clone()))
        })
        .collect();
    let colors: Vec<_> = swatches
        .iter()
        .map(|(color, outside, _)| (*color, *outside))
        .collect();
    assert_eq!(
        colors,
        [
            ("color(display-p3 1 0 0 / 1)", true),
            (
                "oklch(0.699999988079071 0.10000000149011612 200 / 1)",
                false
            ),
            ("oklch(0.699999988079071 0.30000001192092896 145 / 1)", true),
            ("color(display-p3 0.5 0.5 0.5 / 1)", false),
            ("#ff0000ff", false),
        ],
        "{swatches:?}"
    );
    for (_, _, key) in &swatches[..4] {
        let answer = edit(
            source,
            key,
            SourceEdit::SetValue {
                value: SourceEditValue::Color {
                    text: "#5b6ef5".into(),
                },
            },
        );
        assert!(answer.refused.is_some(), "{key}");
    }
}

// -----------------------------------------------------------------------------------------------
// Names
// -----------------------------------------------------------------------------------------------

const TOKENS: &str = r#"import "@nx/design"
import "@nx/color" as c

type Paint = | color { color: Color }
let blue: Color = #2563eb
let total = 4
let limit = 8
component <Box padding: Spacing = 0 fill: Color = #ffffff background: Color = #ffffff tint: Color = #ffffff paint: Paint? count: int = 0 /> = { <div /> }
let a() = <Box padding=8px />
let b() = <Box fill={env.color.accent} />
let d() = <Box padding={env.space.md} />
let e() = <Box paint=<Paint.color color=#2563eb /> />
let gaps: Spacing+ = { 4px 8px }
let gap: Spacing = 4px
let accent: Color = #2563eb
let tight: Spacing = {env.space.sm}
let f() = <Box background=#ffffff />
let g() = <Box background={env.color.surface} />
let h() = <Box fill={c.oklch(0.6, 0.2, 250)} />
let i() = <Box tint=<c.Color.srgb r=0.2 g=0.4 b=0.8 /> />
let j() = <Box count={total + 1} />
"#;

fn name(name: &str) -> SourceEdit {
    SourceEdit::SetValue {
        value: SourceEditValue::Name {
            name: name.to_string(),
        },
    }
}

fn color_value(text: &str) -> SourceEdit {
    SourceEdit::SetValue {
        value: SourceEditValue::Color {
            text: text.to_string(),
        },
    }
}

/// `TOKENS` after `change` at `key`, with only the line holding the change returned.
fn token_line(key: &str, change: SourceEdit, line_start: &str) -> String {
    let after = edited(TOKENS, key, change);
    after
        .lines()
        .find(|line| line.starts_with(line_start))
        .unwrap_or_else(|| panic!("{line_start} in\n{after}"))
        .to_string()
}

#[test]
fn a_name_at_an_attribute_is_braced() {
    assert_eq!(
        token_line("a.body.padding.value", name("env.space.md"), "let a()"),
        "let a() = <Box padding={env.space.md} />"
    );
}

#[test]
fn a_name_replaces_a_name() {
    assert_eq!(
        token_line(
            "b.body.fill.value",
            name("standardPalette.red600"),
            "let b()"
        ),
        "let b() = <Box fill={standardPalette.red600} />"
    );
}

#[test]
fn a_literal_replaces_a_name_and_drops_its_braces() {
    assert_eq!(
        token_line("d.body.padding.value", number("12"), "let d()"),
        "let d() = <Box padding=12 />"
    );
    assert_eq!(
        token_line("tight.value", number("4"), "let tight"),
        "let tight: Spacing = 4"
    );
}

#[test]
fn a_name_replaces_an_element() {
    assert_eq!(
        token_line("e.body.paint.value", name("blue"), "let e()"),
        "let e() = <Box paint={blue} />"
    );
}

#[test]
fn a_name_in_a_sequence_and_at_a_let() {
    assert_eq!(
        token_line("gaps.value[1]", name("env.space.md"), "let gaps"),
        "let gaps: Spacing+ = { 4px env.space.md }"
    );
    assert_eq!(
        token_line("gap.value", name("env.space.sm"), "let gap:"),
        "let gap: Spacing = {env.space.sm}"
    );
    assert_eq!(
        token_line("accent.value", name("blue"), "let accent"),
        "let accent: Color = {blue}"
    );
}

#[test]
fn a_hex_color_is_bound_to_a_token_and_back() {
    assert_eq!(
        token_line(
            "f.body.background.value",
            name("env.color.surface"),
            "let f()"
        ),
        "let f() = <Box background={env.color.surface} />"
    );
    assert_eq!(
        token_line("g.body.background.value", color_value("#fafafa"), "let g()"),
        "let g() = <Box background=#fafafa />"
    );
}

#[test]
fn a_color_constructor_is_bound_to_a_token() {
    assert_eq!(
        token_line("h.body.fill.value", name("env.color.accent"), "let h()"),
        "let h() = <Box fill={env.color.accent} />"
    );
}

#[test]
fn a_color_on_a_color_element_keeps_the_element() {
    let line = token_line("i.body.tint.value", color_value("#336699"), "let i()");
    assert!(
        line.starts_with("let i() = <Box tint=<c.Color.srgb "),
        "{line}"
    );
    assert_ne!(
        line,
        "let i() = <Box tint=<c.Color.srgb r=0.2 g=0.4 b=0.8 /> />"
    );
}

#[test]
fn a_color_on_a_number_is_refused() {
    let answer = edit(TOKENS, "a.body.padding.value", color_value("#ffffff"));
    assert_eq!(answer.refused, Some(SourceEditRefusal::InvalidValue));
}

#[test]
fn names_that_cannot_be_written_are_refused() {
    for bad in ["env.space.2xl", "env", "if.x", "a..b", "true", ""] {
        let answer = edit(TOKENS, "a.body.padding.value", name(bad));
        assert_eq!(
            answer.refused,
            Some(SourceEditRefusal::InvalidValue),
            "{bad}"
        );
        assert!(answer.edits.is_empty());
    }
}

#[test]
fn an_expression_is_still_refused() {
    let answer = edit(TOKENS, "j.body.count.value", name("limit"));
    assert_eq!(answer.refused, Some(SourceEditRefusal::NotEditable));
}

#[test]
fn a_name_is_added_as_a_property_in_braces() {
    let after = edited(
        TOKENS,
        "a.body",
        SourceEdit::AddProperty {
            name: "fill".to_string(),
            value: SourceEditValue::Name {
                name: "env.color.accent".to_string(),
            },
        },
    );
    assert!(
        after.contains("let a() = <Box padding=8px fill={env.color.accent} />"),
        "{after}"
    );
}

/// `key` is a keyword only where a key clause or a loop key may start, so it stays out of
/// `KEYWORDS` and a value named `key`, or a member named `key`, can still be written.
#[test]
fn an_edit_can_spell_a_value_named_key() {
    assert_eq!(
        token_line("a.body.padding.value", name("key"), "let a()"),
        "let a() = <Box padding={key} />"
    );
    assert_eq!(
        token_line("a.body.padding.value", name("env.space.key"), "let a()"),
        "let a() = <Box padding={env.space.key} />"
    );
}

// --- Property spreads ---------------------------------------------------------------------------

const SPREADS: &str = r#"type Look = { padding: int  radius: int }
external component <Box color?: string padding?: int radius?: int />
let look = <Look padding=1 radius=2 />
let plain = <Box ...look color="red" />
let last = <Box color="red" ...look />
let only = <Box ...look />
let within = <Box color="red" if true { ...look } />
let lines = <Box
  color="red"
  ...look // how it looks
/>
"#;

/// Spec: "Adding a property beside a spread".
#[test]
fn a_property_added_to_an_element_with_a_spread_goes_last() {
    let radius = || {
        add(
            "radius",
            SourceEditValue::Number {
                text: "0".to_string(),
            },
        )
    };
    for (key, before, after) in [
        (
            "plain.value",
            "color=\"red\" />",
            "color=\"red\" radius=0 />",
        ),
        (
            "last.value",
            "\"red\" ...look />",
            "\"red\" ...look radius=0 />",
        ),
        ("only.value", "<Box ...look />", "<Box ...look radius=0 />"),
        (
            "within.value",
            "if true { ...look } />",
            "if true { ...look } radius=0 />",
        ),
        (
            "lines.value",
            "  ...look // how it looks\n",
            "  ...look // how it looks\n  radius=0\n",
        ),
    ] {
        assert_eq!(
            edited(SPREADS, key, radius()),
            SPREADS.replacen(before, after, 1),
            "{key}"
        );
    }
}

/// Spec: "Removing a spread".
#[test]
fn a_spread_is_removed_as_a_property_is() {
    for (key, before, after) in [
        ("plain.value.$spread[0]", "<Box ...look color", "<Box color"),
        ("last.value.$spread[0]", "\"red\" ...look />", "\"red\" />"),
        ("only.value.$spread[0]", "<Box ...look />", "<Box />"),
    ] {
        assert_eq!(
            edited(SPREADS, key, SourceEdit::Remove),
            SPREADS.replacen(before, after, 1),
            "{key}"
        );
    }
}

/// Spec: "A bare case in a list".
#[test]
fn a_bare_case_in_braces_is_replaced_where_it_stands() {
    let types = "type Track = auto | min | fr { value: float64 } units { fr }\n\
                 external component <Grid columns?: Track+ first?: Track />\n";
    let list = format!("{types}let root() = <Grid columns={{auto 1fr}} first={{auto}} />");
    let (item, single) = ("root.body.columns.value[0]", "root.body.first.value");
    let to_min = |source: &str, key: &str| edited(source, key, case("min"));
    assert_eq!(to_min(&list, item), list.replace("{auto 1fr", "{min 1fr"));
    assert_eq!(to_min(&list, single), list.replace("{auto}", "{min}"));
    assert_eq!(edit(&list, item, case("auto")).edits, []);
    assert_eq!(
        edited(&list, item, number("2")),
        list.replace("{auto 1fr", "{2 1fr")
    );

    // A value with the case's name hides it there.
    let hidden = [
        format!("let min = 4\n{list}"),
        list.replace("root()", "root(min: int)"),
    ];
    for source in hidden {
        let qualified = source.replace("{auto 1fr", "{Track.min 1fr");
        assert_eq!(to_min(&source, item), qualified);
    }

    // This file has no name for the union.
    let library =
        "export type Track = auto | min\nexport external component <Grid columns: Track+ />";
    let app =
        "import { Grid } from \"./grid.nx\"\nlet root(min: int) = <Grid columns={auto auto} />";
    let documents = [(URI, app), ("nx://tenant/grid.nx", library)];
    let documents = documents.map(|(uri, source)| DocumentInput::new(uri, source).with_version(1));
    let snapshot =
        WorkspaceSnapshot::from_documents(Option::<PathBuf>::None, documents.to_vec()).unwrap();
    let answer = snapshot
        .source_edit(&DocumentUri::from(URI), item, &case("min"))
        .expect("source edit");
    assert_eq!(answer.refused, Some(SourceEditRefusal::InvalidValue));
    assert_eq!(answer.edits, []);
}

const STEPS: &str = r#"type State = idle | busy
type Base = { note?: string }
type Step extends Base = (seconds: float64, state: State = idle, label?: string)
type Point = (x: float64, y: float64)
type Move = | none | to(at: Point, turn: float64 = 0) | rotate(degrees: float64 = 0)
type Track = { steps?: Step+  first?: Step  at?: Point  moves?: Move+ }
let named = <Track steps={(0, busy, "a") (1, idle)} first=(2, idle) at=(10, 20) moves={rotate(45) to((1, 2))} />
let origin = { Point(1, 2) }
"#;

/// `STEPS` with one edit made.
fn step(key: &str, change: SourceEdit) -> String {
    edited(STEPS, &format!("named.value.{key}"), change)
}

fn no_step(key: &str, change: SourceEdit) -> Option<SourceEditRefusal> {
    edit(STEPS, &format!("named.value.{key}"), change).refused
}

fn string_value(value: &str) -> SourceEditValue {
    SourceEditValue::String {
        value: value.to_string(),
    }
}

fn number_value(text: &str) -> SourceEditValue {
    SourceEditValue::Number {
        text: text.to_string(),
    }
}

#[test]
fn a_value_written_by_position_is_set_in_place() {
    let is = |from: &str, to: &str| STEPS.replacen(from, to, 1);
    let set = step("at.value.x.value", number("-5"));
    assert_eq!(set, is("at=(10, 20)", "at=(-5, 20)"));
    let set = edited(STEPS, "origin.value.x.value", number("-5"));
    assert_eq!(set, is("{ Point(1, 2) }", "{ Point(-5, 2) }"));
    let set = step("steps.value[0].seconds.value", number("-1"));
    assert_eq!(set, is("(0, busy", "(-1, busy"));
    let set = edited(
        &set,
        "named.value.steps.value[0].seconds.value",
        number("-2.5"),
    );
    assert_eq!(set, is("(0, busy", "(-2.5, busy"));
    let set = step("moves.value[1].at.value.y.value", number("7"));
    assert_eq!(set, is("to((1, 2))", "to((1, 7))"));

    // A case and a name as each place writes them.
    let set = step("first.value.state.value", case("busy"));
    assert_eq!(set, is("first=(2, idle)", "first=(2, busy)"));
    let set = step("steps.value[1].state.value", case("busy"));
    assert_eq!(set, is("(1, idle)}", "(1, busy)}"));
    let name = || SourceEdit::SetValue {
        value: SourceEditValue::Name {
            name: "origin.x".to_string(),
        },
    };
    let set = step("at.value.x.value", name());
    assert_eq!(set, is("at=(10, 20)", "at=({origin.x}, 20)"));
    assert_eq!(
        edited(&set, "named.value.at.value.x.value", number("3")),
        is("at=(10, 20)", "at=(3, 20)")
    );
    let set = step("steps.value[1].seconds.value", name());
    assert_eq!(set, is("(1, idle)}", "(origin.x, idle)}"));
    assert_eq!(
        edited(
            &set,
            "named.value.steps.value[1].seconds.value",
            number("-3")
        ),
        is("(1, idle)}", "(-3, idle)}")
    );
}

#[test]
fn a_construction_by_position_takes_the_next_value() {
    let is = |from: &str, to: &str| STEPS.replacen(from, to, 1);
    let label = || add("label", string_value("b"));
    let set = step("first.value", label());
    assert_eq!(set, is("first=(2, idle)", "first=(2, idle, \"b\")"));
    let set = step("steps.value[1]", label());
    assert_eq!(set, is("(1, idle)}", "(1, idle, \"b\")}"));
    let set = step("moves.value[1]", add("turn", number_value("-9")));
    assert_eq!(set, is("to((1, 2))", "to((1, 2), -9)"));

    // The next property only, and none that a base declares or that is written already.
    let invalid = Some(SourceEditRefusal::InvalidValue);
    let short = STEPS.replace("first=(2, idle)", "first={Step(2)}");
    let refused = |property| {
        edit(
            &short,
            "named.value.first.value",
            add(property, string_value("b")),
        )
        .refused
    };
    assert_eq!(refused("label"), invalid);
    assert_eq!(refused("note"), invalid);
    assert_eq!(refused("seconds"), invalid);

    // A case is written as its place needs it.
    let busy = || {
        add(
            "state",
            SourceEditValue::Case {
                name: "busy".to_string(),
            },
        )
    };
    let added = |source: &str| edited(source, "named.value.first.value", busy());
    assert_eq!(added(&short), short.replace("{Step(2)}", "{Step(2, busy)}"));
    let hidden = format!("let busy = 1\n{short}");
    assert_eq!(
        added(&hidden),
        hidden.replace("{Step(2)}", "{Step(2, State.busy)}")
    );

    // The first value of a name's empty parentheses.
    let empty = STEPS.replace("rotate(45)", "rotate()");
    let key = "named.value.moves.value[0]";
    assert_eq!(
        edited(&empty, key, add("degrees", number_value("45"))),
        STEPS
    );
}

#[test]
fn the_last_value_of_a_construction_by_position_is_removed() {
    let is = |from: &str, to: &str| STEPS.replacen(from, to, 1);
    let not_editable = Some(SourceEditRefusal::NotEditable);
    let set = step("steps.value[0].label", SourceEdit::Remove);
    assert_eq!(set, is("(0, busy, \"a\")", "(0, busy)"));
    assert_eq!(
        no_step("steps.value[0].state", SourceEdit::Remove),
        not_editable
    );
    let set = step("moves.value[0].degrees", SourceEdit::Remove);
    assert_eq!(set, is("rotate(45)", "rotate()"));

    // One value in parentheses would only be grouped.
    assert_eq!(
        no_step("first.value.state", SourceEdit::Remove),
        not_editable
    );
    let named = STEPS.replace("first=(2, idle)", "first={Step(2, idle)}");
    assert_eq!(
        edited(&named, "named.value.first.value.state", SourceEdit::Remove),
        named.replace("(2, idle)", "(2)")
    );

    // The comma that is removed isn't one in a comment.
    let lines = STEPS.replace(
        "first=(2, idle)",
        "first={Step(\n    2 // two, or so\n    , idle\n  )}",
    );
    assert_eq!(
        edited(&lines, "named.value.first.value.state", SourceEdit::Remove),
        lines.replace("    , idle\n", "    \n")
    );
    // A comment on another line than the removed value stays, and what follows stays out of it.
    for (value, left) in [
        ("(\n    2, // two\n    idle\n  )", "(\n    2 // two\n  )"),
        ("(2, // two\n    idle)", "(2 // two\n    )"),
        ("(2, /* state */ idle)", "(2)"),
    ] {
        let source = STEPS.replace("first=(2, idle)", &format!("first={{Step{value}}}"));
        assert_eq!(
            edited(&source, "named.value.first.value.state", SourceEdit::Remove),
            source.replace(value, left)
        );
    }
}

#[test]
fn a_construction_by_position_moves_and_is_removed_as_an_item() {
    let is = |from: &str, to: &str| STEPS.replacen(from, to, 1);
    let set = step("steps.value[0]", SourceEdit::Move { to: 1 });
    assert_eq!(
        set,
        is(
            "{(0, busy, \"a\") (1, idle)}",
            "{(1, idle) (0, busy, \"a\")}"
        )
    );
    let set = step("moves.value[1]", SourceEdit::Remove);
    assert_eq!(set, is(" to((1, 2))}", "}"));
}
