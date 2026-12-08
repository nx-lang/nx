//! Realized items against ordinary evaluation: what a session builds for one item of a templated
//! list is what calling the template with that item gives. A list inside a `provide` block is
//! the exception, since its items read the overrides around the list, and is checked against a
//! value written here.

mod common;

use common::{canonical_eq, json, link, load_corpus, prepare_all};
use nx_ir_runtime::{Environment, Program, RealizeItem, RuntimeOptions, Session, SessionOptions};
use nx_value::NxValue;
use nx_value_stream::HostMirror;
use std::collections::BTreeMap;

fn program() -> Program {
    let corpus = load_corpus();
    let program = corpus
        .iter()
        .find(|program| program.name == "realized-items")
        .expect("the realized-items program");
    link(&prepare_all(&program.images), "main.nx")
}

/// The first record of `value`, in document order, that has an `ItemTemplate` field.
fn list(value: &NxValue) -> Option<&BTreeMap<String, NxValue>> {
    match value {
        NxValue::Record { properties, .. } => {
            if properties.contains_key("ItemTemplate") {
                return Some(properties);
            }
            properties.values().find_map(list)
        }
        NxValue::Array(items) => items.iter().find_map(list),
        _ => None,
    }
}

/// Starts `root`, realizes every item of its first list, and returns the session's mirror with
/// the item ids in list order.
fn realized(program: &Program, root: &str, index_param: Option<&str>) -> (HostMirror, Vec<u32>) {
    let (mut session, first) = Session::start(
        program,
        root,
        &BTreeMap::new(),
        Environment::default(),
        &SessionOptions::default(),
    )
    .unwrap_or_else(|error| panic!("{root}: {error}"));
    let mut mirror = HostMirror::new();
    mirror.apply(&first).expect("the first batch");
    let node = mirror.nodes_with_field("ItemTemplate")[0];
    let value = mirror.read_value();
    let count = match list(&value).and_then(|fields| fields.get("ItemsSource")) {
        Some(NxValue::Array(items)) => items.len(),
        other => panic!("{root}: the list holds no items: {other:?}"),
    };
    let items = (0..count as u32)
        .map(|index| {
            session
                .realize_item(RealizeItem {
                    node,
                    template: "ItemTemplate",
                    items: "ItemsSource",
                    index,
                    item: "Item",
                    index_param,
                })
                .unwrap_or_else(|error| panic!("{root} item {index}: {error}"))
        })
        .collect();
    let batch = session
        .flush()
        .unwrap_or_else(|failure| panic!("{root}: {}", failure.error))
        .expect("a batch for the items");
    mirror.apply(&batch).expect("the batch");
    (mirror, items)
}

#[test]
fn a_realized_item_is_what_calling_its_template_gives() {
    let program = program();
    let mut checked = 0;
    for (root, index_param) in [
        ("Notes", Some("Index")),
        ("Things", Some("Index")),
        ("Scaled", Some("Index")),
        ("Scraps", None),
    ] {
        let (mirror, items) = realized(&program, root, index_param);
        let value = mirror.read_value();
        let fields = list(&value).expect("the list");
        let (Some(template), Some(NxValue::Array(sources))) =
            (fields.get("ItemTemplate"), fields.get("ItemsSource"))
        else {
            panic!("{root}: the list holds no template or no items");
        };
        for (index, (item, source)) in items.iter().zip(sources).enumerate() {
            let mut arguments = BTreeMap::from([("Item".to_string(), source.clone())]);
            if index_param.is_some() {
                arguments.insert("Index".to_string(), NxValue::Int(index as i64));
            }
            let called = program
                .call_function(template, &arguments, &RuntimeOptions::default())
                .unwrap_or_else(|error| panic!("{root} item {index}: {error}"));
            let content = mirror.read_item_value(*item).expect("the item is realized");
            assert!(
                canonical_eq(&content, &called),
                "{root} item {index}: the session built {} and the call gives {}",
                json(&content),
                json(&called)
            );
            checked += 1;
        }
    }
    assert!(checked >= 10, "{checked} items checked");
}

/// `Roster` places its list under `provide env.mode="dark"`, and `ContactRow` reads `env.mode`:
/// a realized item reads the override around its list, where a call of the template from the
/// host reads the root's `"light"`.
#[test]
fn a_realized_item_reads_the_overrides_around_its_list() {
    let program = program();
    let (mirror, items) = realized(&program, "Roster", Some("Index"));
    let content = mirror.read_item_value(items[1]).expect("the item");
    let NxValue::Record {
        type_name,
        properties,
    } = &content
    else {
        panic!("the item is no record: {}", json(&content));
    };
    assert_eq!(type_name.as_deref(), Some("Panel"));
    assert_eq!(
        properties.get("title"),
        Some(&NxValue::String("kai #1".into()))
    );
    let Some(NxValue::Array(children)) = properties.get("children") else {
        panic!("the row has no children: {}", json(&content));
    };
    let text = |child: &NxValue, field: &str| match child {
        NxValue::Record { properties, .. } => properties.get(field).cloned(),
        _ => None,
    };
    // The counter the row holds is rendered, the label reads the override, and the button is
    // the row's own.
    assert_eq!(
        text(&children[0], "title"),
        Some(NxValue::String("count 1".into()))
    );
    assert_eq!(
        text(&children[1], "text"),
        Some(NxValue::String("dark".into()))
    );
    assert_eq!(
        text(&children[2], "label"),
        Some(NxValue::String("Log".into()))
    );
    assert_eq!(children.len(), 3);
}
