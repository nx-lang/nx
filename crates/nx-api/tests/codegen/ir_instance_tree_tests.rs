//! The instance tree against NX source: each test compiles a small program, links it, and drives
//! an `InstanceTree` the way a host does: visit the root's descriptor, visit each authored
//! descriptor in what a node rendered under that node, and dispatch the tokens the rendered
//! output carries.
//!
//! <para>There is one test for each scenario of the `component-instance-tree` capability, named
//! after it, and the cases of the DrawnUI fiddle's TypeScript tree (`nx/test/instances.test.ts`
//! in the DrawnUi.FiddleEngine repository) the scenarios do not already state. The records a
//! host would interpret itself are external components declared in the test source, in place of a
//! catalog.</para>

use crate::ir_runtime_tests::{json, program};
use nx_ir_runtime::{ComponentInit, HostEffect, InstanceTree, NxIrRuntimeError, RuntimeOptions};
use nx_value::NxValue;
use std::collections::BTreeMap;
use std::sync::Arc;

/// The controls every program here renders: what a host's catalog would declare.
const CONTROLS: &str = "
abstract external component <Node />
external component <Label extends Node Text?:string />
external component <Num extends Node Value?:float64 />
external component <Button extends Node Text?:string emits { Tapped { } } />
external component <Stack extends Node content Children?:Node+ />
";

fn options() -> RuntimeOptions {
    RuntimeOptions::default()
}

fn linked(source: &str) -> InstanceTree {
    InstanceTree::new(program(&format!("{CONTROLS}{source}")))
}

/// What a function of the program evaluates to: a descriptor nothing has instantiated yet.
fn evaluated(tree: &InstanceTree, function: &str) -> NxValue {
    tree.program()
        .evaluate_function(function, &[], &options())
        .unwrap_or_else(|error| panic!("{function}: {error}"))
}

/// Compiles a program and returns the tree over it, in a pass that has visited the node of what
/// `root()` renders at the key `root`.
fn open(source: &str) -> InstanceTree {
    let mut tree = linked(source);
    let root = evaluated(&tree, "root");
    tree.begin();
    tree.visit("root", &root, None, &options())
        .unwrap_or_else(|error| panic!("root: {error}"));
    tree
}

fn rendered(tree: &InstanceTree, key: &str) -> Arc<NxValue> {
    Arc::clone(
        tree.rendered(key)
            .unwrap_or_else(|| panic!("no node at {key}")),
    )
}

/// Visits, at `key` under `parent`, the first descriptor of `component` in what `parent`
/// rendered.
fn visit_child(tree: &mut InstanceTree, key: &str, component: &str, parent: &str) -> Arc<NxValue> {
    let output = rendered(tree, parent);
    let descriptor = find(&output, component, None)
        .unwrap_or_else(|| panic!("{parent} rendered no {component}: {output:?}"));
    tree.visit(key, descriptor, Some(parent), &options())
        .unwrap_or_else(|error| panic!("{key}: {error}"))
}

fn type_of(value: &NxValue) -> Option<&str> {
    match value {
        NxValue::Record { type_name, .. } => type_name.as_deref(),
        _ => None,
    }
}

fn field<'a>(value: &'a NxValue, name: &str) -> Option<&'a NxValue> {
    match value {
        NxValue::Record { properties, .. } => properties.get(name),
        _ => None,
    }
}

/// The first record of type `type_name` in a rendered value, depth first, whose `Text` is `text`
/// when one is asked for.
fn find<'a>(value: &'a NxValue, type_name: &str, text: Option<&str>) -> Option<&'a NxValue> {
    match value {
        NxValue::Array(items) => items.iter().find_map(|item| find(item, type_name, text)),
        NxValue::Record { properties, .. } => {
            let is_it = type_of(value) == Some(type_name)
                && text.is_none_or(|text| {
                    field(value, "Text") == Some(&NxValue::String(text.to_string()))
                });
            if is_it {
                return Some(value);
            }
            properties
                .values()
                .find_map(|entry| find(entry, type_name, text))
        }
        _ => None,
    }
}

/// The first record of type `type_name` in a rendered value, depth first, after `after`.
fn find_after<'a>(value: &'a NxValue, type_name: &str, after: &NxValue) -> Option<&'a NxValue> {
    let mut all = Vec::new();
    collect(value, type_name, &mut all);
    all.into_iter()
        .skip_while(|found| !std::ptr::eq(*found, after))
        .nth(1)
}

fn collect<'a>(value: &'a NxValue, type_name: &str, found: &mut Vec<&'a NxValue>) {
    match value {
        NxValue::Array(items) => items
            .iter()
            .for_each(|item| collect(item, type_name, found)),
        NxValue::Record { properties, .. } => {
            if type_of(value) == Some(type_name) {
                found.push(value);
            }
            properties
                .values()
                .for_each(|entry| collect(entry, type_name, found));
        }
        _ => {}
    }
}

fn renders(tree: &InstanceTree, key: &str, type_name: &str, text: &str) -> bool {
    find(&rendered(tree, key), type_name, Some(text)).is_some()
}

/// The token of the `onTapped` handler of a button in the output of the node at `key`.
fn token(tree: &InstanceTree, key: &str, text: &str) -> String {
    let output = rendered(tree, key);
    let button = find(&output, "Button", Some(text))
        .unwrap_or_else(|| panic!("{key} renders no button '{text}': {output:?}"));
    match field(button, "onTapped").and_then(|handler| field(handler, "token")) {
        Some(NxValue::String(token)) => token.clone(),
        other => panic!("the button '{text}' of {key} carries no token: {other:?}"),
    }
}

fn tapped() -> NxValue {
    json(r#"{ "$type": "Button.Tapped" }"#)
}

/// Taps the button `text` in the output of the node at `key`.
fn tap(
    tree: &mut InstanceTree,
    key: &str,
    text: &str,
) -> Result<Vec<HostEffect>, NxIrRuntimeError> {
    let token = token(tree, key, text);
    tree.dispatch(key, &token, tapped(), &options())
}

fn state(tree: &InstanceTree, key: &str) -> NxValue {
    NxValue::Record {
        type_name: None,
        properties: tree
            .state(key)
            .unwrap_or_else(|| panic!("no node at {key}"))
            .clone(),
    }
}

fn generation(tree: &InstanceTree, key: &str) -> u64 {
    tree.instance(key)
        .unwrap_or_else(|| panic!("no node at {key}"))
        .generation()
}

const COUNTER: &str = "
component <Counter /> = {
  state { count:int = 0 }
  <Stack>
    <Label Text={if count > 0 { \"tapped\" } else { \"untapped\" }} />
    <Button Text=\"Tap\" onTapped=<State.Update count={count + 1} /> />
  </Stack>
}
component <Timer /> = {
  state { ticks:int = 7 }
  <Label Text={\"\" + ticks} />
}
let root() = { <Counter /> }
let timer() = { <Timer /> }
";

/// `Card` emits `Logged`, and `Page` binds a handler for it that patches `Page`.
const CARD: &str = "
component <Card extends Node emits { Logged { text:string } } /> = {
  <Button Text=\"Log\" onTapped=<Card.Logged text=\"hi\" /> />
}
component <Page /> = {
  state { last:string = \"\" }
  <Stack>
    <Label Text={last} />
    <Card onLogged=<State.Update last={action.text} /> />
  </Stack>
}
let root() = { <Page /> }
";

/// `Box` renders its content and keeps state of its own; `Page` puts a button of its own inside.
const CONTENT: &str = "
component <Box extends Node content Children:Node+ /> = {
  state { opened:int = 0 }
  <Stack>
    <Label Text={\"opened \" + opened} />
    <Button Text=\"Open\" onTapped=<State.Update opened={opened + 1} /> />
    {Children}
  </Stack>
}
component <Page /> = {
  state { count:int = 0 }
  <Box>
    <Label Text={if count > 0 { \"counted\" } else { \"zero\" }} />
    <Button Text=\"More\" onTapped=<State.Update count={count + 1} /> />
  </Box>
}
let root() = { <Page /> }
";

/// `Child` patches itself and emits `A`, and the handler `Page` bound for `A` divides by zero.
const FAILING_PARENT: &str = "
component <Child extends Node emits { A { } } /> = {
  state { c:int = 0 }
  <Button Text=\"Go\" onTapped={<State.Update c={c + 1} /> <Child.A />} />
}
component <Page /> = {
  state { n:int = 1 }
  <Child onA=<State.Update n={n / 0} /> />
}
let root() = { <Page /> }
";

// ------------------------------------------------------------------------------------------------
// The Rust runtime exports an instance tree over a linked program
// ------------------------------------------------------------------------------------------------

#[test]
fn a_node_holds_what_the_lifecycle_renders() {
    let tree = open(COUNTER);
    let initialized = tree
        .program()
        .initialize_component(
            "Counter",
            &BTreeMap::new(),
            &ComponentInit::default(),
            &options(),
        )
        .unwrap();
    assert_eq!(*rendered(&tree, "root"), initialized.rendered);
    assert_eq!(tree.state("root"), Some(&initialized.state));
    assert_eq!(token(&tree, "root", "Tap"), "h1-1");
    assert_eq!(generation(&tree, "root"), initialized.instance.generation());
}

#[test]
fn an_authored_component_is_told_from_an_external_one() {
    let tree = linked("component <Card extends Node /> = { <Label /> }\nlet root() = { <Card /> }");
    assert!(tree.can_instantiate("Card"));
    assert!(!tree.can_instantiate("Label"));
    assert!(!tree.can_instantiate("Node"));
    assert!(!tree.can_instantiate("Missing"));
    assert!(!tree.can_instantiate("root"));
}

#[test]
fn a_limit_reached_inside_a_tree_operation_is_the_runtimes_diagnostic() {
    let mut tree = open(
        "
let total(n:int): int = { if n <= 0 { 0 } else { n + total(n - 1) } }
component <Counter /> = {
  state { count:int = 0 }
  <Button Text=\"Tap\" onTapped=<State.Update count={count + total(50)} /> />
}
let root() = { <Counter /> }",
    );
    let before = rendered(&tree, "root");
    let limited = RuntimeOptions {
        max_operations: Some(40),
        ..options()
    };
    let error = tree
        .dispatch("root", "h1-1", tapped(), &limited)
        .unwrap_err();
    assert_eq!(error.code(), "nx-ir-resource-limit");
    let limit = error.diagnostics[0].limit.expect("a limit");
    assert_eq!((limit.name, limit.value), ("maxOperations", Some(40)));

    // The tree is as it was: the same output, the same state, and a token that still dispatches.
    assert!(Arc::ptr_eq(&before, &rendered(&tree, "root")));
    assert_eq!(state(&tree, "root"), json(r#"{ "count": 0 }"#));
    assert!(tree
        .dispatch("root", "h1-1", tapped(), &options())
        .unwrap()
        .is_empty());
    assert_eq!(state(&tree, "root"), json(r#"{ "count": 1275 }"#));

    // A visit is under the options it is given as well.
    let mut tree = linked(COUNTER);
    let root = evaluated(&tree, "root");
    let starved = RuntimeOptions {
        max_operations: Some(1),
        ..options()
    };
    let error = tree.visit("root", &root, None, &starved).unwrap_err();
    assert_eq!(error.code(), "nx-ir-resource-limit");
    assert!(tree.rendered("root").is_none());
}

/// Visits the `component` each node renders under that node, from what `root()` renders down,
/// at the keys `1`, `2` and so on, until a node renders none or a visit fails. Returns how many
/// nodes it visited and the failure that stopped it.
fn descend(
    tree: &mut InstanceTree,
    component: &str,
    options: &RuntimeOptions,
) -> (usize, Option<NxIrRuntimeError>) {
    let mut descriptor = evaluated(tree, "root");
    let mut parent: Option<String> = None;
    let mut visited = 0;
    loop {
        let key = (visited + 1).to_string();
        let output = match tree.visit(&key, &descriptor, parent.as_deref(), options) {
            Ok(output) => output,
            Err(error) => return (visited, Some(error)),
        };
        visited += 1;
        match find(&output, component, None) {
            Some(next) => descriptor = next.clone(),
            None => return (visited, None),
        }
        parent = Some(key);
    }
}

#[test]
fn a_component_that_renders_itself_ends_at_the_component_depth() {
    let mut tree = linked(
        "
component <Loop extends Node /> = { <Stack><Loop /></Stack> }
let root() = { <Loop /> }",
    );
    tree.begin();
    let (visited, error) = descend(&mut tree, "Loop", &options());
    let error = error.expect("a tree without end is refused");
    assert_eq!(visited, 100);
    assert_eq!(error.code(), "nx-ir-resource-limit");
    let limit = error.diagnostics[0].limit.expect("a limit");
    assert_eq!((limit.name, limit.value), ("maxComponentDepth", Some(100)));
    assert!(
        error.diagnostics[0].message.contains("'Loop' component"),
        "{error}"
    );

    // The visit that was refused changed nothing: the hundred nodes above it stand, and a host
    // that runs its pass as one change has the tree it began with.
    assert!(tree.rendered("100").is_some());
    assert!(tree.rendered("101").is_none());
    let mut tree = InstanceTree::new(tree.program().clone());
    let failed = tree.atomically(|tree| {
        tree.begin();
        match descend(tree, "Loop", &options()) {
            (_, Some(error)) => Err(error),
            (visited, None) => Ok(visited),
        }
    });
    assert_eq!(failed.unwrap_err().code(), "nx-ir-resource-limit");
    assert!(tree.rendered("1").is_none());
}

#[test]
fn a_host_sets_the_component_depth() {
    let mut tree = linked(
        "
component <Level extends Node left:int /> = {
  <Stack>
    <Label Text={\"\" + left} />
    {if left > 0 { <Level left={left - 1} /> }}
  </Stack>
}
let root() = { <Level left={149} /> }",
    );
    let depth = |max_component_depth: u32| RuntimeOptions {
        max_component_depth,
        ..options()
    };

    // A hundred and fifty levels of data are past the default and within a limit the host raised.
    tree.begin();
    let (visited, error) = descend(&mut tree, "Level", &options());
    assert_eq!(visited, 100);
    assert_eq!(error.unwrap().code(), "nx-ir-resource-limit");
    let (visited, error) = descend(&mut tree, "Level", &depth(150));
    assert_eq!((visited, error), (150, None));
    assert!(renders(&tree, "150", "Label", "0"));

    // A lowered limit is the one in force, for a node the tree holds already as for a new one.
    let before = rendered(&tree, "4");
    let (visited, error) = descend(&mut tree, "Level", &depth(3));
    assert_eq!(visited, 3);
    let limit = error.unwrap().diagnostics[0].limit.expect("a limit");
    assert_eq!((limit.name, limit.value), ("maxComponentDepth", Some(3)));
    assert!(Arc::ptr_eq(&before, &rendered(&tree, "4")));
}

// ------------------------------------------------------------------------------------------------
// A node is one use of an authored component at one place in the output
// ------------------------------------------------------------------------------------------------

#[test]
fn the_first_visit_initializes_from_the_initial_state() {
    let tree = open(COUNTER);
    assert_eq!(state(&tree, "root"), json(r#"{ "count": 0 }"#));
    assert!(renders(&tree, "root", "Label", "untapped"));
    assert_eq!(token(&tree, "root", "Tap"), "h1-1");
    assert_eq!(tree.instance("root").unwrap().component(), "Counter");
}

#[test]
fn a_child_receives_the_handler_its_parent_bound() {
    let mut tree = open(CARD);
    let page = rendered(&tree, "root");
    let descriptor = find(&page, "Card", None).expect("a Card descriptor");
    let Some(NxValue::String(bound)) =
        field(descriptor, "onLogged").and_then(|handler| field(handler, "token"))
    else {
        panic!("the parent's descriptor carries no handler token: {descriptor:?}");
    };
    visit_child(&mut tree, "root/card", "Card", "root");
    let (card, page) = (
        tree.instance("root/card").unwrap(),
        tree.instance("root").unwrap(),
    );
    assert!(card.bound_handler_is("onLogged", page, bound));
}

#[test]
fn another_component_at_the_same_place_starts_again() {
    let mut tree = open(COUNTER);
    for _ in 0..3 {
        tap(&mut tree, "root", "Tap").unwrap();
    }
    assert_eq!(state(&tree, "root"), json(r#"{ "count": 3 }"#));

    let timer = evaluated(&tree, "timer");
    tree.visit("root", &timer, None, &options()).unwrap();
    assert_eq!(tree.instance("root").unwrap().component(), "Timer");
    assert_eq!(state(&tree, "root"), json(r#"{ "ticks": 7 }"#));
    assert_eq!(generation(&tree, "root"), 1);

    // And a Counter back at that place is a new one.
    let counter = evaluated(&tree, "root");
    tree.visit("root", &counter, None, &options()).unwrap();
    assert_eq!(state(&tree, "root"), json(r#"{ "count": 0 }"#));
}

#[test]
fn a_node_under_another_parent_starts_again_and_takes_what_was_under_it() {
    let source = format!(
        "{CONTENT}component <Timer /> = {{ <Label Text=\"tick\" /> }}\nlet timer() = {{ <Timer /> }}"
    );
    // Two Pages, and a Box visited at one key under the first.
    let mut tree = open(&source);
    let root = evaluated(&tree, "root");
    tree.visit("other", &root, None, &options()).unwrap();
    visit_child(&mut tree, "box", "Box", "root");
    tap(&mut tree, "box", "Open").unwrap();
    assert_eq!(state(&tree, "box"), json(r#"{ "opened": 1 }"#));

    // A Box at the same key under the other Page is at another place in the output.
    visit_child(&mut tree, "box", "Box", "other");
    assert_eq!(state(&tree, "box"), json(r#"{ "opened": 0 }"#));
    // Its handlers are the ones its new parent bound: the Page's button patches that Page.
    tap(&mut tree, "box", "More").unwrap();
    assert_eq!(state(&tree, "other"), json(r#"{ "count": 1 }"#));
    assert_eq!(state(&tree, "root"), json(r#"{ "count": 0 }"#));

    // A node that is replaced takes the nodes under it with it: they belonged to output
    // its place no longer has.
    let timer = evaluated(&tree, "timer");
    tree.visit("other", &timer, None, &options()).unwrap();
    assert_eq!(tree.instance("other").unwrap().component(), "Timer");
    assert!(tree.rendered("box").is_none());
    assert!(tree.rendered("root").is_some());
}

#[test]
fn a_value_that_is_not_a_descriptor_and_a_key_that_names_no_node_are_refused() {
    let mut tree = open(COUNTER);
    let root = evaluated(&tree, "root");
    for value in [NxValue::Int(1), json(r#"{ "count": 1 }"#), json("[]")] {
        let error = tree.visit("other", &value, None, &options()).unwrap_err();
        assert_eq!(error.code(), "nx-ir-boundary-type", "{value:?}");
    }
    let error = tree
        .visit("child", &root, Some("missing"), &options())
        .unwrap_err();
    assert_eq!(error.code(), "nx-ir-instance-key");
    let error = tree
        .dispatch("missing", "h1-1", tapped(), &options())
        .unwrap_err();
    assert_eq!(error.code(), "nx-ir-instance-key");
    // A node is not visited under itself.
    let error = tree
        .visit("root", &root, Some("root"), &options())
        .unwrap_err();
    assert_eq!(error.code(), "nx-ir-instance-key");
    // An external component is the host's to interpret, and the lifecycle says so.
    let label = json(r#"{ "$type": "Label" }"#);
    let error = tree.visit("label", &label, None, &options()).unwrap_err();
    assert_eq!(error.code(), "nx-ir-component");
    assert_eq!(state(&tree, "root"), json(r#"{ "count": 0 }"#));

    // A refused visit is not a visit of the pass: a pass that reached the root only by one
    // leaves no node there, and none at the keys the refused visits named.
    tree.begin();
    let error = tree
        .visit("root", &NxValue::Int(1), None, &options())
        .unwrap_err();
    assert_eq!(error.code(), "nx-ir-boundary-type");
    assert!(tree.rendered("root").is_some());
    tree.finish();
    assert!(tree.rendered("root").is_none());
    for key in ["other", "child", "label"] {
        assert!(tree.rendered(key).is_none(), "{key}");
    }
}

// ------------------------------------------------------------------------------------------------
// Props flow down and state stays with the node
// ------------------------------------------------------------------------------------------------

#[test]
fn a_parent_that_renders_again_re_initializes_the_child_with_the_state_it_held() {
    let mut tree = open(CONTENT);
    visit_child(&mut tree, "root/box", "Box", "root");
    tap(&mut tree, "root/box", "Open").unwrap();
    tap(&mut tree, "root/box", "Open").unwrap();
    tap(&mut tree, "root/box", "More").unwrap();
    assert!(renders(&tree, "root/box", "Label", "zero"));

    // The Page rendered again: its output holds another descriptor at the same place.
    let root = evaluated(&tree, "root");
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    visit_child(&mut tree, "root/box", "Box", "root");
    tree.finish();

    assert_eq!(state(&tree, "root/box"), json(r#"{ "opened": 2 }"#));
    assert!(renders(&tree, "root/box", "Label", "counted"));
    // Initialized again, not dispatched: the tokens are those of a first render.
    assert_eq!(generation(&tree, "root/box"), 1);
    assert_eq!(state(&tree, "root"), json(r#"{ "count": 1 }"#));
}

#[test]
fn a_render_reaches_only_the_children_whose_descriptors_changed() {
    // Two Pages side by side under no node, each with two Cards that emit to it and a Box. The
    // first Card shows what the last log said; the second shows a fixed title.
    let mut tree = linked(
        "
component <Card extends Node title:string emits { Logged { text:string } } /> = {
  state { logs:int = 0 }
  <Stack>
    <Label Text={title} />
    <Label Text={\"logs \" + logs} />
    <Button Text=\"Log\" onTapped={<State.Update logs={logs + 1} /> <Card.Logged text=\"hi\" />} />
  </Stack>
}
component <Box extends Node /> = {
  state { opened:int = 0 }
  <Button Text=\"Open\" onTapped=<State.Update opened={opened + 1} /> />
}
component <Page /> = {
  state { last:string = \"\" }
  <Stack>
    <Card title={last} onLogged=<State.Update last={action.text} /> />
    <Card title=\"fixed\" onLogged=<State.Update last={action.text} /> />
    <Box />
  </Stack>
}
let root() = { <Page /> }",
    );
    let root = evaluated(&tree, "root");
    let children = ["first", "second", "box"];
    let pass = |tree: &mut InstanceTree| {
        tree.begin();
        for page in ["one", "two"] {
            tree.visit(page, &root, None, &options()).unwrap();
            let output = rendered(tree, page);
            let items = [
                find(&output, "Card", None),
                find(&output, "Card", None).and_then(|first| find_after(&output, "Card", first)),
                find(&output, "Box", None),
            ];
            for (name, item) in children.iter().zip(items) {
                let item = item.expect("a descriptor");
                tree.visit(&format!("{page}/{name}"), item, Some(page), &options())
                    .unwrap();
            }
        }
        tree.finish();
    };
    pass(&mut tree);
    tap(&mut tree, "one/box", "Open").unwrap();
    pass(&mut tree);
    let before: Vec<_> = [
        "one/second",
        "one/box",
        "two",
        "two/first",
        "two/second",
        "two/box",
    ]
    .iter()
    .map(|key| rendered(&tree, key))
    .collect();

    // The second Card's emit patches the first Page, which renders again.
    tap(&mut tree, "one/second", "Log").unwrap();
    let after_tap = rendered(&tree, "one/second");
    pass(&mut tree);
    assert_eq!(state(&tree, "one"), json(r#"{ "last": "hi" }"#));
    // The first Card was handed another title, so it was initialized again with the state it held.
    assert_eq!(generation(&tree, "one/first"), 1);
    assert!(renders(&tree, "one/first", "Label", "hi"));
    // The second Card and the Box were handed what they held, but for the handler the Page bound
    // for the Card's emit: neither rendered, and both are settled.
    assert_eq!(generation(&tree, "one/second"), 2);
    assert_eq!(state(&tree, "one/second"), json(r#"{ "logs": 1 }"#));
    assert!(Arc::ptr_eq(&after_tap, &rendered(&tree, "one/second")));
    assert!(!Arc::ptr_eq(&before[0], &after_tap));
    assert_eq!(state(&tree, "one/box"), json(r#"{ "opened": 1 }"#));
    assert!(Arc::ptr_eq(&before[1], &rendered(&tree, "one/box")));
    for key in ["one/second", "one/box"] {
        assert!(tree.is_settled(key), "{key}");
    }
    // The kept Card's emit reaches the Page's current instance.
    tap(&mut tree, "one/second", "Log").unwrap();
    assert_eq!(state(&tree, "one/second"), json(r#"{ "logs": 2 }"#));
    pass(&mut tree);
    // The Page beside it, and what is under that one, did not render.
    for (held, key) in before[2..]
        .iter()
        .zip(["two", "two/first", "two/second", "two/box"])
    {
        assert!(Arc::ptr_eq(held, &rendered(&tree, key)), "{key}");
    }
}

#[test]
fn the_same_descriptor_leaves_the_node_alone() {
    let mut tree = open(COUNTER);
    tap(&mut tree, "root", "Tap").unwrap();
    let before = rendered(&tree, "root");
    let root = evaluated(&tree, "root");
    let again = tree.visit("root", &root, None, &options()).unwrap();
    assert!(Arc::ptr_eq(&before, &again));
    assert_eq!(token(&tree, "root", "Tap"), "h2-1");
    assert_eq!(state(&tree, "root"), json(r#"{ "count": 1 }"#));
}

#[test]
fn an_equal_descriptor_from_a_parent_initialized_again_keeps_the_child() {
    let mut tree = linked(
        "
component <Card extends Node emits { Logged { text:string } } /> = {
  state { logs:int = 0 }
  <Stack>
    <Label Text={\"logs \" + logs} />
    <Button Text=\"Log\" onTapped={<State.Update logs={logs + 1} /> <Card.Logged text=\"hi\" />} />
  </Stack>
}
component <Page tag:string /> = {
  state { last:string = \"\" }
  <Card onLogged=<State.Update last={tag + action.text} /> />
}
let first() = { <Page tag=\"a\" /> }
let second() = { <Page tag=\"b\" /> }",
    );
    let (first, second) = (evaluated(&tree, "first"), evaluated(&tree, "second"));
    tree.visit("root", &first, None, &options()).unwrap();
    let card_of = |tree: &InstanceTree| {
        find(&rendered(tree, "root"), "Card", None)
            .cloned()
            .expect("a Card descriptor")
    };
    let before = card_of(&tree);
    visit_child(&mut tree, "root/card", "Card", "root");
    tap(&mut tree, "root/card", "Log").unwrap();
    assert_eq!(state(&tree, "root"), json(r#"{ "last": "ahi" }"#));
    let held = rendered(&tree, "root/card");

    // The Page is given other props and initialized again. What it renders for the Card reads
    // as it did the first time, since a render numbers its tokens from one.
    tree.visit("root", &second, None, &options()).unwrap();
    assert_eq!(generation(&tree, "root"), 1);
    assert_eq!(card_of(&tree), before);

    let again = tree
        .visit("root/card", &card_of(&tree), Some("root"), &options())
        .unwrap();
    // Kept, not initialized again: the Card's body sees nothing that changed. It holds the state
    // and the very output it held, and the handler the Page's new instance holds at that place.
    assert!(Arc::ptr_eq(&held, &again));
    assert_eq!(generation(&tree, "root/card"), 2);
    assert_eq!(state(&tree, "root/card"), json(r#"{ "logs": 1 }"#));
    let (card, page) = (
        tree.instance("root/card").unwrap(),
        tree.instance("root").unwrap(),
    );
    assert!(card.bound_handler_is("onLogged", page, "h1-1"));
    tap(&mut tree, "root/card", "Log").unwrap();
    assert_eq!(state(&tree, "root"), json(r#"{ "last": "bhi" }"#));
}

#[test]
fn a_visible_handler_with_another_capture_is_a_changed_descriptor() {
    let mut tree = open(CONTENT);
    visit_child(&mut tree, "root/box", "Box", "root");
    tree.finish();
    let before = rendered(&tree, "root/box");
    // The Page's own button, in the Box's content, patches the Page.
    tap(&mut tree, "root/box", "More").unwrap();
    let root = evaluated(&tree, "root");
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    visit_child(&mut tree, "root/box", "Box", "root");
    tree.finish();
    // The handler in the Box's content now captures another `count`, which the Box's body could
    // tell by comparing it, so the Box was initialized again.
    assert!(!Arc::ptr_eq(&before, &rendered(&tree, "root/box")));
    assert!(renders(&tree, "root/box", "Label", "counted"));
}

// ------------------------------------------------------------------------------------------------
// A kept child is rebound to its parent's new handlers
// ------------------------------------------------------------------------------------------------

/// `Page` puts a button of its own in a `Panel`'s content and binds a handler for the `Panel`'s
/// emit; the `Panel` binds one for its `Card`'s emit, which captures the `Panel`'s content. The
/// Page's `Same` button renders it again with nothing changed that the Panel is handed.
const PANEL: &str = "
component <Card extends Node emits { Logged { text:string } } /> = {
  state { logs:int = 0 }
  <Stack>
    <Label Text={\"logs \" + logs} />
    <Button Text=\"Log\" onTapped={<State.Update logs={logs + 1} /> <Card.Logged text=\"hi\" />} />
  </Stack>
}
component <Panel extends Node content Children:Node+ emits { Noted { text:string } } /> = {
  state { notes:int = 0 }
  <Stack>
    <Label Text={\"notes \" + notes} />
    {Children}
    <Card onLogged={<State.Update notes={notes + 1} /> <Panel.Noted text={action.text} />} />
  </Stack>
}
component <Page /> = {
  state { mode:string = \"a\" taps:int = 0 last:string = \"\" same:int = 0 }
  <Stack>
    <Label Text={\"same \" + same} />
    <Button Text=\"Same\" onTapped=<State.Update same={same + 1} /> />
    <Panel onNoted=<State.Update last={action.text} />>
      <Button Text=\"More\" onTapped=<State.Update taps={taps + 1} /> />
    </Panel>
  </Stack>
}
let root() = { <Page /> }
";

/// A pass over the Page, its Panel and the Panel's Card.
fn panel_pass(tree: &mut InstanceTree) {
    let root = evaluated(tree, "root");
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    visit_child(tree, "root/panel", "Panel", "root");
    visit_child(tree, "root/panel/card", "Card", "root/panel");
    tree.finish();
}

#[test]
fn a_kept_child_and_the_node_under_it_are_rebound_and_their_tokens_stay_valid() {
    let mut tree = linked(PANEL);
    panel_pass(&mut tree);
    let (panel, card) = (
        rendered(&tree, "root/panel"),
        rendered(&tree, "root/panel/card"),
    );
    let log = token(&tree, "root/panel/card", "Log");

    // The Page renders again with nothing changed: the Panel and the Card are kept, with the
    // very output they held, and are settled.
    tap(&mut tree, "root", "Same").unwrap();
    assert_eq!(generation(&tree, "root"), 2);
    panel_pass(&mut tree);
    assert!(Arc::ptr_eq(&panel, &rendered(&tree, "root/panel")));
    assert!(Arc::ptr_eq(&card, &rendered(&tree, "root/panel/card")));
    assert_eq!(generation(&tree, "root/panel"), 1);
    assert_eq!(generation(&tree, "root/panel/card"), 1);
    for key in ["root", "root/panel", "root/panel/card"] {
        assert!(tree.is_settled(key), "{key}");
    }

    // The token the host read before the Page rendered again still names the Card's handler, and
    // the chain of emits reaches the Panel and then the Page's current instance.
    let effects = tree
        .dispatch("root/panel/card", &log, tapped(), &options())
        .unwrap();
    assert!(effects.is_empty());
    assert_eq!(state(&tree, "root/panel/card"), json(r#"{ "logs": 1 }"#));
    assert_eq!(state(&tree, "root/panel"), json(r#"{ "notes": 1 }"#));
    assert_eq!(
        state(&tree, "root"),
        json(r#"{ "mode": "a", "taps": 0, "last": "hi", "same": 1 }"#)
    );
}

#[test]
fn a_handler_handed_through_a_kept_child_runs_against_its_owner() {
    let mut tree = linked(PANEL);
    panel_pass(&mut tree);
    tap(&mut tree, "root", "Same").unwrap();
    panel_pass(&mut tree);
    let panel = rendered(&tree, "root/panel");
    // The Page's button in the Panel's content patches the Page, not the Panel.
    tap(&mut tree, "root/panel", "More").unwrap();
    assert_eq!(
        state(&tree, "root"),
        json(r#"{ "mode": "a", "taps": 1, "last": "", "same": 1 }"#)
    );
    assert_eq!(state(&tree, "root/panel"), json(r#"{ "notes": 0 }"#));
    assert!(Arc::ptr_eq(&panel, &rendered(&tree, "root/panel")));
}

#[test]
fn a_component_nested_under_itself_is_still_told_from_its_ancestor_after_a_skip() {
    let mut tree = linked(
        "
component <Rec extends Node emits { Pinged { } } /> = {
  state { open:boolean = false }
  <Stack>
    <Button Text=\"Toggle\" onTapped=<State.Update open={!open} /> />
    { if open { <Rec onPinged=<State.Update open={open} /> /> } else { <Label Text=\"closed\" /> } }
  </Stack>
}
component <Host /> = {
  state { n:int = 0 }
  <Stack>
    <Button Text=\"Same\" onTapped=<State.Update n={n} /> />
    <Rec onPinged=<State.Update n={n} /> />
  </Stack>
}
let root() = { <Host /> }",
    );
    let pass = |tree: &mut InstanceTree, inner: bool| {
        let root = evaluated(tree, "root");
        tree.begin();
        tree.visit("root", &root, None, &options()).unwrap();
        visit_child(tree, "root/rec", "Rec", "root");
        if inner {
            visit_child(tree, "root/rec/rec", "Rec", "root/rec");
        }
        tree.finish();
    };
    pass(&mut tree, false);
    // Open the outer one and the inner one it now renders.
    tap(&mut tree, "root/rec", "Toggle").unwrap();
    pass(&mut tree, true);
    tap(&mut tree, "root/rec/rec", "Toggle").unwrap();
    pass(&mut tree, true);
    // The Host renders again with nothing changed: both are kept and rebound.
    let outer = rendered(&tree, "root/rec");
    tap(&mut tree, "root", "Same").unwrap();
    pass(&mut tree, true);
    assert!(Arc::ptr_eq(&outer, &rendered(&tree, "root/rec")));
    assert_eq!(state(&tree, "root/rec"), json(r#"{ "open": true }"#));
    assert_eq!(state(&tree, "root/rec/rec"), json(r#"{ "open": true }"#));

    // Both hold equal props and state, so their own handlers are equal; a tap on the inner one's
    // button still closes the inner one.
    tap(&mut tree, "root/rec/rec", "Toggle").unwrap();
    assert_eq!(state(&tree, "root/rec/rec"), json(r#"{ "open": false }"#));
    assert_eq!(state(&tree, "root/rec"), json(r#"{ "open": true }"#));
}

#[test]
fn a_pass_that_fails_after_a_rebinding_leaves_the_tree_as_it_was() {
    let mut tree = linked(PANEL);
    panel_pass(&mut tree);
    tap(&mut tree, "root", "Same").unwrap();
    let root = evaluated(&tree, "root");
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    let instance = tree.instance("root/panel").unwrap().clone();
    let failed = tree.atomically(|tree| {
        // The Panel is kept and rebound to the Page's new handlers, then the pass fails.
        visit_child(tree, "root/panel", "Panel", "root");
        tree.visit("root/other", &NxValue::Int(1), Some("root"), &options())
    });
    assert_eq!(failed.unwrap_err().code(), "nx-ir-boundary-type");
    // The Panel holds the instance it held before the failed change, so the Page's new
    // handlers do not reach it until a pass visits it again.
    let held = tree.instance("root/panel").unwrap();
    assert_eq!(held.generation(), instance.generation());
    assert!(tree
        .atomically(|tree| tap(tree, "root/panel", "More").map(|_| ()))
        .is_err());
    tree.finish();
    panel_pass(&mut tree);
    tap(&mut tree, "root/panel", "More").unwrap();
    assert_eq!(
        state(&tree, "root"),
        json(r#"{ "mode": "a", "taps": 1, "last": "", "same": 1 }"#)
    );
}

#[test]
fn an_emit_handler_bound_in_one_render_and_not_the_next_is_a_changed_descriptor() {
    let mut tree = linked(
        "
component <Card extends Node emits { Logged { text:string } } /> = {
  state { logs:int = 0 }
  <Button Text=\"Log\" onTapped={<State.Update logs={logs + 1} /> <Card.Logged text=\"hi\" />} />
}
component <Page /> = {
  state { bound:boolean = true last:string = \"\" }
  <Stack>
    <Button Text=\"Unbind\" onTapped=<State.Update bound=false /> />
    <Card if bound { onLogged=<State.Update last={action.text} /> } />
  </Stack>
}
let root() = { <Page /> }",
    );
    let pass = |tree: &mut InstanceTree| {
        let root = evaluated(tree, "root");
        tree.begin();
        tree.visit("root", &root, None, &options()).unwrap();
        visit_child(tree, "root/card", "Card", "root");
        tree.finish();
    };
    pass(&mut tree);
    tap(&mut tree, "root/card", "Log").unwrap();
    pass(&mut tree);
    let before = rendered(&tree, "root/card");
    tap(&mut tree, "root", "Unbind").unwrap();
    pass(&mut tree);
    // The Card's descriptor lost its handler, so it was initialized again with the state it held,
    // and its emit is now the host's.
    assert!(!Arc::ptr_eq(&before, &rendered(&tree, "root/card")));
    assert_eq!(generation(&tree, "root/card"), 1);
    assert_eq!(state(&tree, "root/card"), json(r#"{ "logs": 1 }"#));
    let effects = tap(&mut tree, "root/card", "Log").unwrap();
    assert_eq!(effects.len(), 1);
    assert_eq!(
        state(&tree, "root"),
        json(r#"{ "bound": false, "last": "hi" }"#)
    );
}

#[test]
fn a_kept_child_dispatched_against_before_its_parent_rendered_is_rebound_with_what_is_under_it() {
    // The Page's handler for the Panel's emit patches only what the Page shows, so the Page
    // renders again with nothing changed that the Panel is handed.
    let mut tree = linked(&PANEL.replace("last={action.text}", "same={same + 1}"));
    panel_pass(&mut tree);
    // The Card's emit reaches the Panel, whose own emit reaches the Page: all three render, and
    // the Card was initialized through the instance the Panel held before.
    tap(&mut tree, "root/panel/card", "Log").unwrap();
    assert_eq!(generation(&tree, "root/panel"), 2);
    let panel = rendered(&tree, "root/panel");
    panel_pass(&mut tree);
    // The Panel is kept, with the output its dispatch rendered, and so is the Card under it.
    assert!(Arc::ptr_eq(&panel, &rendered(&tree, "root/panel")));
    assert_eq!(generation(&tree, "root/panel"), 2);
    assert_eq!(generation(&tree, "root/panel/card"), 2);
    assert_eq!(state(&tree, "root/panel"), json(r#"{ "notes": 1 }"#));
    assert_eq!(state(&tree, "root/panel/card"), json(r#"{ "logs": 1 }"#));
    for key in ["root", "root/panel", "root/panel/card"] {
        assert!(tree.is_settled(key), "{key}");
    }
    // The chain still runs against the current instances.
    tap(&mut tree, "root/panel/card", "Log").unwrap();
    assert_eq!(state(&tree, "root/panel"), json(r#"{ "notes": 2 }"#));
    assert_eq!(state(&tree, "root/panel/card"), json(r#"{ "logs": 2 }"#));
}

#[test]
fn a_node_visited_before_its_ancestor_is_rebound_counts_as_visited() {
    let mut tree = linked(PANEL);
    panel_pass(&mut tree);
    // A pass visits all three, the Page renders again with nothing changed while it is under
    // way, and the pass visits the Page and the Panel again, but not the Card.
    let root = evaluated(&tree, "root");
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    visit_child(&mut tree, "root/panel", "Panel", "root");
    visit_child(&mut tree, "root/panel/card", "Card", "root/panel");
    tap(&mut tree, "root", "Same").unwrap();
    let root = evaluated(&tree, "root");
    tree.visit("root", &root, None, &options()).unwrap();
    visit_child(&mut tree, "root/panel", "Panel", "root");
    tree.finish();
    // The Card was rebound with the Panel and its visit still counts.
    assert!(tree.rendered("root/panel/card").is_some());
    for key in ["root", "root/panel", "root/panel/card"] {
        assert!(tree.is_settled(key), "{key}");
    }
    tap(&mut tree, "root/panel/card", "Log").unwrap();
    assert_eq!(
        state(&tree, "root"),
        json(r#"{ "mode": "a", "taps": 0, "last": "hi", "same": 1 }"#)
    );
}

#[test]
fn rebinding_a_kept_child_is_charged_to_the_operation_budget() {
    let mut tree = linked(PANEL);
    panel_pass(&mut tree);
    tap(&mut tree, "root", "Same").unwrap();
    let root = evaluated(&tree, "root");
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    let output = rendered(&tree, "root");
    let descriptor = find(&output, "Panel", None).unwrap().clone();
    let tight = RuntimeOptions {
        max_operations: Some(1),
        ..options()
    };
    let refused = tree.visit("root/panel", &descriptor, Some("root"), &tight);
    assert_eq!(refused.unwrap_err().code(), "nx-ir-resource-limit");
    // Nothing changed, and with the default budget the Panel is kept.
    let panel = rendered(&tree, "root/panel");
    let kept = tree
        .visit("root/panel", &descriptor, Some("root"), &options())
        .unwrap();
    assert!(Arc::ptr_eq(&panel, &kept));
}

#[test]
fn keeping_a_child_leaves_the_usage_report_as_the_last_call_wrote_it() {
    let mut tree = linked(PANEL);
    panel_pass(&mut tree);
    tap(&mut tree, "root", "Same").unwrap();
    let root = evaluated(&tree, "root");
    tree.begin();
    let usage = Arc::new(nx_ir_runtime::Usage::new());
    let reported = RuntimeOptions {
        max_operations: Some(1_000_000),
        usage: Some(Arc::clone(&usage)),
        ..options()
    };
    tree.visit("root", &root, None, &reported).unwrap();
    let output = rendered(&tree, "root");
    let descriptor = find(&output, "Panel", None).unwrap().clone();
    // The Page's visit made no lifecycle call either; initialize a node to write the report.
    let page = tree
        .program()
        .evaluate_function("root", &[], &reported)
        .unwrap();
    assert_eq!(page, root);
    let written = usage.operations();
    assert!(written.is_some());
    let panel = rendered(&tree, "root/panel");
    let kept = tree
        .visit("root/panel", &descriptor, Some("root"), &reported)
        .unwrap();
    assert!(Arc::ptr_eq(&panel, &kept));
    assert_eq!(usage.operations(), written);
}

// ------------------------------------------------------------------------------------------------
// A pass drops the nodes whose places left the output
// ------------------------------------------------------------------------------------------------

/// A `Page` that renders a `Counter` only while `shown` is true.
const SHOWN: &str = "
component <Counter extends Node /> = {
  state { count:int = 0 }
  <Button Text=\"Add\" onTapped=<State.Update count={count + 1} /> />
}
component <Page /> = {
  state { shown:boolean = true }
  <Stack>
    <Button Text=\"Toggle\" onTapped=<State.Update shown={!shown} /> />
    { if shown { <Counter /> } else { <Label Text=\"hidden\" /> } }
  </Stack>
}
let root() = { <Page /> }
";

#[test]
fn a_use_that_left_the_output_loses_its_state() {
    let mut tree = open(SHOWN);
    visit_child(&mut tree, "root/counter", "Counter", "root");
    tree.finish();
    for _ in 0..5 {
        tap(&mut tree, "root/counter", "Add").unwrap();
    }
    assert_eq!(state(&tree, "root/counter"), json(r#"{ "count": 5 }"#));

    // The Page renders again without the Counter. The pass visits the Page, finds no Counter in
    // what it rendered, and so visits none: the Counter's place is gone and the node with it.
    tap(&mut tree, "root", "Toggle").unwrap();
    let root = evaluated(&tree, "root");
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    assert!(find(&rendered(&tree, "root"), "Counter", None).is_none());
    tree.finish();
    assert!(tree.rendered("root/counter").is_none());

    // The place comes back, and what is at it is a new Counter.
    tap(&mut tree, "root", "Toggle").unwrap();
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    visit_child(&mut tree, "root/counter", "Counter", "root");
    tree.finish();
    assert_eq!(state(&tree, "root/counter"), json(r#"{ "count": 0 }"#));
}

#[test]
fn an_unchanged_node_keeps_the_nodes_under_it_without_a_visit() {
    let mut tree = open(CONTENT);
    visit_child(&mut tree, "root/box", "Box", "root");
    tree.finish();
    for _ in 0..5 {
        tap(&mut tree, "root/box", "Open").unwrap();
    }
    // The Box rendered and nothing is under it, so a pass has only the Box to walk.
    let root = evaluated(&tree, "root");
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    visit_child(&mut tree, "root/box", "Box", "root");
    tree.finish();
    let held = rendered(&tree, "root/box");

    // Nothing has rendered since. A pass that visits the Page alone keeps the Box: the Page's
    // output is what it was, so the Box's place is still in it.
    for _ in 0..2 {
        tree.begin();
        let again = tree.visit("root", &root, None, &options()).unwrap();
        assert!(Arc::ptr_eq(&again, &rendered(&tree, "root")));
        assert!(tree.is_settled("root"));
        tree.finish();
        assert_eq!(state(&tree, "root/box"), json(r#"{ "opened": 5 }"#));
        assert!(Arc::ptr_eq(&held, &rendered(&tree, "root/box")));
    }
    // And the Box, not visited, still dispatches.
    tap(&mut tree, "root/box", "Open").unwrap();
    assert_eq!(state(&tree, "root/box"), json(r#"{ "opened": 6 }"#));

    // Once the Page has rendered again, a pass that visits it has walked new output: the Box it
    // did not visit there is one that output has no place for.
    tap(&mut tree, "root/box", "More").unwrap();
    assert!(!tree.is_settled("root"));
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    tree.finish();
    assert!(tree.rendered("root/box").is_none());
    assert!(tree.is_settled("root"));
}

#[test]
fn a_node_dispatched_against_after_its_visit_is_not_taken_for_walked() {
    let mut tree = open(CONTENT);
    visit_child(&mut tree, "root/box", "Box", "root");
    tree.finish();
    tap(&mut tree, "root/box", "Open").unwrap();
    let root = evaluated(&tree, "root");
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    visit_child(&mut tree, "root/box", "Box", "root");
    tree.finish();
    assert!(tree.is_settled("root"));

    // A pass visits the Page, which is settled, and so leaves the Box alone; then the Page is
    // dispatched against before the pass ends. The pass walked none of what the Page now
    // holds, so it drops nothing under the Page, and the Page still has output to walk.
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    tap(&mut tree, "root/box", "More").unwrap();
    tree.finish();
    assert_eq!(state(&tree, "root/box"), json(r#"{ "opened": 1 }"#));
    assert!(!tree.is_settled("root"));

    // The pass that follows walks it.
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    visit_child(&mut tree, "root/box", "Box", "root");
    tree.finish();
    assert!(tree.is_settled("root"));
    assert!(renders(&tree, "root/box", "Label", "counted"));
    assert_eq!(state(&tree, "root/box"), json(r#"{ "opened": 1 }"#));
}

#[test]
fn a_node_visited_before_its_parent_rendered_again_does_not_count_as_visited() {
    // A pass walks the Page and the Counter under it; an event then hides the Counter; the host
    // walks again from the root, in the same pass, and finds no Counter in the Page's new output.
    let mut tree = open(SHOWN);
    visit_child(&mut tree, "root/counter", "Counter", "root");
    tree.finish();
    for _ in 0..6 {
        tap(&mut tree, "root/counter", "Add").unwrap();
    }
    let root = evaluated(&tree, "root");
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    visit_child(&mut tree, "root/counter", "Counter", "root");
    assert_eq!(state(&tree, "root/counter"), json(r#"{ "count": 6 }"#));
    tap(&mut tree, "root", "Toggle").unwrap();
    assert!(!tree.is_settled("root"));
    tree.visit("root", &root, None, &options()).unwrap();
    assert!(find(&rendered(&tree, "root"), "Counter", None).is_none());
    tree.finish();
    // The Counter was visited, from output the Page no longer holds: its place is gone.
    assert!(tree.rendered("root/counter").is_none());
    assert!(tree.is_settled("root"));
    tap(&mut tree, "root", "Toggle").unwrap();
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    visit_child(&mut tree, "root/counter", "Counter", "root");
    tree.finish();
    assert_eq!(state(&tree, "root/counter"), json(r#"{ "count": 0 }"#));

    // The same for a node whose place the new output still has, when the host visits the
    // parent again and does not walk what it rendered: the node goes. Kept, it would sit under
    // a node called settled with a handler of the instance its parent no longer holds, and no
    // pass that stops at a settled node would ever reach it.
    let mut tree = open(CONTENT);
    visit_child(&mut tree, "root/box", "Box", "root");
    tree.finish();
    let root = evaluated(&tree, "root");
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    visit_child(&mut tree, "root/box", "Box", "root");
    tap(&mut tree, "root/box", "More").unwrap();
    tree.visit("root", &root, None, &options()).unwrap();
    tree.finish();
    assert!(tree.rendered("root/box").is_none());
    assert!(tree.is_settled("root"));
    // A pass that walks what the Page rendered finds the Box's place and fills it.
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    visit_child(&mut tree, "root/box", "Box", "root");
    tree.finish();
    assert!(renders(&tree, "root/box", "Label", "counted"));
    tap(&mut tree, "root/box", "More").unwrap();
    assert_eq!(state(&tree, "root"), json(r#"{ "count": 2 }"#));
}

/// `Top` holds a `Middle`, which holds a `Leaf` that keeps a count of its own, and a `Side`
/// beside the `Middle`.
const SETTLED: &str = "
component <Leaf extends Node /> = {
  state { taps:int = 0 }
  <Stack>
    <Label Text={\"\" + taps} />
    <Button Text=\"Leaf\" onTapped=<State.Update taps={taps + 1} /> />
  </Stack>
}
component <Middle extends Node /> = { <Stack><Label Text=\"middle\" /><Leaf /></Stack> }
component <Side extends Node /> = {
  state { taps:int = 0 }
  <Stack>
    <Label Text={\"\" + taps} />
    <Button Text=\"Side\" onTapped=<State.Update taps={taps + 1} /> />
  </Stack>
}
component <Top /> = { <Stack><Middle /><Side /></Stack> }
let root() = { <Top /> }
";

#[test]
fn a_settled_node_says_so_until_something_under_it_renders() {
    let mut tree = open(SETTLED);
    visit_child(&mut tree, "top/middle", "Middle", "root");
    visit_child(&mut tree, "top/middle/leaf", "Leaf", "top/middle");
    visit_child(&mut tree, "top/side", "Side", "root");
    let all = ["root", "top/middle", "top/middle/leaf", "top/side"];
    // Created and not yet through the end of a pass: each holds output no pass has walked.
    assert!(all.iter().all(|key| !tree.is_settled(key)));
    tree.finish();
    assert!(all.iter().all(|key| tree.is_settled(key)));
    assert!(!tree.is_settled("missing"));
    tap(&mut tree, "top/side", "Side").unwrap();
    tree.begin();
    let root = evaluated(&tree, "root");
    tree.visit("root", &root, None, &options()).unwrap();
    visit_child(&mut tree, "top/side", "Side", "root");
    tree.finish();
    let side = rendered(&tree, "top/side");

    // A dispatch against the Leaf alone: it and what is above it have something to walk, and
    // the Side beside them does not.
    tap(&mut tree, "top/middle/leaf", "Leaf").unwrap();
    for key in ["root", "top/middle", "top/middle/leaf"] {
        assert!(!tree.is_settled(key), "{key}");
    }
    assert!(tree.is_settled("top/side"));

    // A pass that follows the changes: from the root to the Leaf, and not into the Side.
    tree.begin();
    let top = tree.visit("root", &root, None, &options()).unwrap();
    let middle = visit_child(&mut tree, "top/middle", "Middle", "root");
    visit_child(&mut tree, "top/middle/leaf", "Leaf", "top/middle");
    tree.finish();
    assert!(all.iter().all(|key| tree.is_settled(key)));
    // The Top and the Middle did not render: what they hand out is what they handed out.
    assert!(Arc::ptr_eq(&top, &rendered(&tree, "root")));
    assert!(Arc::ptr_eq(&middle, &rendered(&tree, "top/middle")));
    assert_eq!(generation(&tree, "top/middle"), 1);
    assert_eq!(state(&tree, "top/middle/leaf"), json(r#"{ "taps": 1 }"#));
    assert_eq!(state(&tree, "top/side"), json(r#"{ "taps": 1 }"#));
    assert!(Arc::ptr_eq(&side, &rendered(&tree, "top/side")));
}

#[test]
fn a_node_is_removed_by_key_with_the_nodes_under_it() {
    let mut tree = open(SETTLED);
    visit_child(&mut tree, "top/middle", "Middle", "root");
    visit_child(&mut tree, "top/middle/leaf", "Leaf", "top/middle");
    visit_child(&mut tree, "top/side", "Side", "root");
    tree.finish();
    tap(&mut tree, "top/middle/leaf", "Leaf").unwrap();
    let root = evaluated(&tree, "root");
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    visit_child(&mut tree, "top/middle", "Middle", "root");
    visit_child(&mut tree, "top/middle/leaf", "Leaf", "top/middle");
    tree.finish();
    assert_eq!(state(&tree, "top/middle/leaf"), json(r#"{ "taps": 1 }"#));

    assert!(tree.remove("top/middle"));
    assert!(!tree.remove("top/middle"));
    assert!(tree.rendered("top/middle").is_none());
    assert!(tree.rendered("top/middle/leaf").is_none());
    // The Top has not rendered, so its output still has the Middle's place; a pass that
    // visits the Top alone leaves the place empty and the Side as it was.
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    tree.finish();
    assert!(tree.rendered("top/middle").is_none());
    assert!(tree.rendered("top/side").is_some());

    // A visit at the key is a first visit.
    visit_child(&mut tree, "top/middle", "Middle", "root");
    visit_child(&mut tree, "top/middle/leaf", "Leaf", "top/middle");
    assert_eq!(state(&tree, "top/middle/leaf"), json(r#"{ "taps": 0 }"#));
}

#[test]
fn a_visited_node_survives_the_pass() {
    let mut tree = open(CONTENT);
    visit_child(&mut tree, "root/box", "Box", "root");
    for _ in 0..5 {
        tap(&mut tree, "root/box", "Open").unwrap();
    }
    let root = evaluated(&tree, "root");
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    visit_child(&mut tree, "root/box", "Box", "root");
    tree.finish();
    assert_eq!(state(&tree, "root/box"), json(r#"{ "opened": 5 }"#));
}

#[test]
fn a_node_whose_parent_left_the_output_leaves_with_it() {
    let mut tree = open(CONTENT);
    visit_child(&mut tree, "root/box", "Box", "root");
    // A pass that visits the child and not the node it was found under.
    tree.begin();
    visit_child(&mut tree, "root/box", "Box", "root");
    tree.finish();
    assert!(tree.rendered("root").is_none());
    assert!(tree.rendered("root/box").is_none());
}

// ------------------------------------------------------------------------------------------------
// A handler runs against the instance whose body bound it
// ------------------------------------------------------------------------------------------------

#[test]
fn a_tap_patches_the_instance_that_bound_the_handler() {
    let mut tree = open(COUNTER);
    assert!(renders(&tree, "root", "Label", "untapped"));
    let effects = tap(&mut tree, "root", "Tap").unwrap();
    assert!(effects.is_empty());
    assert_eq!(state(&tree, "root"), json(r#"{ "count": 1 }"#));
    assert!(renders(&tree, "root", "Label", "tapped"));
    // The new render handed out new tokens; the second tap reads the current one, and the state the
    // first left.
    assert_eq!(token(&tree, "root", "Tap"), "h2-1");
    tap(&mut tree, "root", "Tap").unwrap();
    assert_eq!(state(&tree, "root"), json(r#"{ "count": 2 }"#));
}

#[test]
fn a_handler_in_a_content_child_patches_its_owner() {
    let mut tree = open(CONTENT);
    visit_child(&mut tree, "root/box", "Box", "root");
    // The Box's own button first, so it holds state of its own to keep.
    tap(&mut tree, "root/box", "Open").unwrap();
    assert_eq!(state(&tree, "root/box"), json(r#"{ "opened": 1 }"#));
    // The Page's button is in the Box's output, under the Box's token.
    let effects = tap(&mut tree, "root/box", "More").unwrap();
    assert!(effects.is_empty());
    assert_eq!(state(&tree, "root"), json(r#"{ "count": 1 }"#));
    assert_eq!(state(&tree, "root/box"), json(r#"{ "opened": 1 }"#));
    assert_eq!(generation(&tree, "root/box"), 2);
}

#[test]
fn a_retired_token_is_refused() {
    let mut tree = open(COUNTER);
    tree.dispatch("root", "h1-1", tapped(), &options()).unwrap();
    let error = tree
        .dispatch("root", "h1-1", tapped(), &options())
        .unwrap_err();
    assert_eq!(error.code(), "nx-ir-handler-token");
    assert_eq!(state(&tree, "root"), json(r#"{ "count": 1 }"#));
}

#[test]
fn a_component_nested_under_itself_is_told_from_its_ancestor() {
    let mut tree = open(
        "
component <Rec extends Node /> = {
  state { open:boolean = false }
  <Stack>
    <Button Text=\"Toggle\" onTapped=<State.Update open={!open} /> />
    { if open { <Rec /> } else { <Label Text=\"closed\" /> } }
  </Stack>
}
let root() = { <Rec /> }",
    );
    // Open the outer one, visit the inner one it now renders, and open that too.
    tap(&mut tree, "root", "Toggle").unwrap();
    visit_child(&mut tree, "root/rec", "Rec", "root");
    tap(&mut tree, "root/rec", "Toggle").unwrap();
    assert_eq!(state(&tree, "root"), json(r#"{ "open": true }"#));
    assert_eq!(state(&tree, "root/rec"), json(r#"{ "open": true }"#));

    // Both now hold the same props and state, so the handlers their bodies bound are equal:
    // the same node with the same capture. They are still two handlers. A tap on the inner
    // one's button closes the inner one.
    tap(&mut tree, "root/rec", "Toggle").unwrap();
    assert_eq!(state(&tree, "root/rec"), json(r#"{ "open": false }"#));
    assert_eq!(state(&tree, "root"), json(r#"{ "open": true }"#));
    assert_eq!(generation(&tree, "root"), 2);
}

#[test]
fn an_event_from_output_a_dispatch_replaced_is_refused() {
    let mut tree = open(CONTENT);
    visit_child(&mut tree, "root/box", "Box", "root");
    tap(&mut tree, "root/box", "Open").unwrap();
    // The Page's button is in the Box's output. The first tap patches the Page, which
    // renders again; no pass has visited the Box yet, and it still holds the handler of the Page's
    // earlier render under the same token.
    let token = token(&tree, "root/box", "More");
    tree.dispatch("root/box", &token, tapped(), &options())
        .unwrap();
    assert_eq!(state(&tree, "root"), json(r#"{ "count": 1 }"#));

    let (page, held) = (rendered(&tree, "root"), rendered(&tree, "root/box"));
    let error = tree
        .dispatch("root/box", &token, tapped(), &options())
        .unwrap_err();
    assert_eq!(error.code(), "nx-ir-handler-token");
    // Nothing ran: not against the Page, and not against the Box that was only handed the handler.
    assert!(Arc::ptr_eq(&page, &rendered(&tree, "root")));
    assert!(Arc::ptr_eq(&held, &rendered(&tree, "root/box")));
    assert_eq!(state(&tree, "root"), json(r#"{ "count": 1 }"#));
    assert_eq!(state(&tree, "root/box"), json(r#"{ "opened": 1 }"#));
    // The Box's own handler is the Box's still: its output is current for what its body bound.
    tap(&mut tree, "root/box", "Open").unwrap();
    assert_eq!(state(&tree, "root/box"), json(r#"{ "opened": 2 }"#));

    // After a pass the Box holds the Page's current handler, and the tap reaches the Page.
    let root = evaluated(&tree, "root");
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    visit_child(&mut tree, "root/box", "Box", "root");
    tree.finish();
    tap(&mut tree, "root/box", "More").unwrap();
    assert_eq!(state(&tree, "root"), json(r#"{ "count": 2 }"#));
    assert_eq!(state(&tree, "root/box"), json(r#"{ "opened": 2 }"#));
}

#[test]
fn a_readout_joins_the_states_number_boolean_and_float_to_its_words_and_follows_a_tap() {
    let mut tree = open(
        "
component <Page /> = {
  state { taps:int = 0 open:boolean = false speed:float64 = 1 }
  <Stack>
    <Label Text={\"Tapped \" + taps + \"× · IsOpen: \" + open + \" · \" + speed + \"x\"} />
    <Button Text=\"Tap\" onTapped=<State.Update taps={taps + 1} open={!open} speed={speed / 2} /> />
  </Stack>
}
let root() = { <Page /> }",
    );
    assert!(renders(
        &tree,
        "root",
        "Label",
        "Tapped 0× · IsOpen: false · 1x"
    ));
    tap(&mut tree, "root", "Tap").unwrap();
    assert!(renders(
        &tree,
        "root",
        "Label",
        "Tapped 1× · IsOpen: true · 0.5x"
    ));
}

// ------------------------------------------------------------------------------------------------
// An emitted action is carried to the handler the parent bound
// ------------------------------------------------------------------------------------------------

#[test]
fn a_childs_emit_patches_the_parent() {
    let mut tree = open(CARD);
    visit_child(&mut tree, "root/card", "Card", "root");
    let effects = tap(&mut tree, "root/card", "Log").unwrap();
    assert!(effects.is_empty());
    assert_eq!(state(&tree, "root"), json(r#"{ "last": "hi" }"#));
    assert!(renders(&tree, "root", "Label", "hi"));
}

#[test]
fn two_emitted_actions_reach_the_parent_in_one_batch() {
    let mut tree = open(
        "
component <Child extends Node emits { A { } B { } } /> = {
  <Button Text=\"Both\" onTapped={<Child.A /> <Child.B />} />
}
component <Page /> = {
  state { a:int = 0 b:int = 0 }
  <Stack>
    <Label Text={\"\" + a + \",\" + b} />
    <Child onA=<State.Update a={a + 1} /> onB=<State.Update b={b + a} /> />
  </Stack>
}
let root() = { <Page /> }",
    );
    visit_child(&mut tree, "root/child", "Child", "root");
    let effects = tap(&mut tree, "root/child", "Both").unwrap();
    assert!(effects.is_empty());
    // One batch against the parent, so the second handler reads what the first left.
    assert_eq!(state(&tree, "root"), json(r#"{ "a": 1, "b": 1 }"#));
    // And the parent rendered once.
    assert_eq!(generation(&tree, "root"), 2);
}

#[test]
fn an_emit_whose_handler_belongs_to_a_replaced_render_is_refused() {
    let source = "
component <Card extends Node emits { Logged { text:string } } /> = {
  state { logs:int = 0 }
  <Button Text=\"Log\" onTapped={<State.Update logs={logs + 1} /> <Card.Logged text=\"hi\" />} />
}
component <Page /> = {
  state { last:string = \"\" taps:int = 0 }
  <Stack>
    <Label Text={last + \" \" + taps} />
    <Button Text=\"Tap\" onTapped=<State.Update taps={taps + 1} /> />
    <Card onLogged=<State.Update last={last + action.text} /> />
  </Stack>
}
let root() = { <Page /> }";
    let pass = |tree: &mut InstanceTree| {
        let root = evaluated(tree, "root");
        tree.begin();
        tree.visit("root", &root, None, &options()).unwrap();
        visit_child(tree, "root/card", "Card", "root");
        tree.finish();
    };

    // The Card's handler twice with no pass between: the first emit patched the Page, whose
    // new render bound another handler for the emit than the one the Card still holds.
    let mut tree = open(source);
    visit_child(&mut tree, "root/card", "Card", "root");
    assert!(tap(&mut tree, "root/card", "Log").unwrap().is_empty());
    assert_eq!(state(&tree, "root"), json(r#"{ "last": "hi", "taps": 0 }"#));
    let (page, card) = (rendered(&tree, "root"), rendered(&tree, "root/card"));
    let error = tap(&mut tree, "root/card", "Log").unwrap_err();
    assert_eq!(error.code(), "nx-ir-handler-token");
    // The Card's own patch is undone with the emit that could not be carried, and the action
    // was not handed to the host as though nobody had bound a handler for it.
    assert!(Arc::ptr_eq(&page, &rendered(&tree, "root")));
    assert!(Arc::ptr_eq(&card, &rendered(&tree, "root/card")));
    assert_eq!(state(&tree, "root/card"), json(r#"{ "logs": 1 }"#));
    pass(&mut tree);
    assert!(tap(&mut tree, "root/card", "Log").unwrap().is_empty());
    assert_eq!(state(&tree, "root/card"), json(r#"{ "logs": 2 }"#));
    assert_eq!(
        state(&tree, "root"),
        json(r#"{ "last": "hihi", "taps": 0 }"#)
    );

    // The Page's own handler first, then the Card's: the same, from the other side.
    let mut tree = open(source);
    visit_child(&mut tree, "root/card", "Card", "root");
    tap(&mut tree, "root", "Tap").unwrap();
    let error = tap(&mut tree, "root/card", "Log").unwrap_err();
    assert_eq!(error.code(), "nx-ir-handler-token");
    assert_eq!(state(&tree, "root/card"), json(r#"{ "logs": 0 }"#));
    assert_eq!(state(&tree, "root"), json(r#"{ "last": "", "taps": 1 }"#));
    pass(&mut tree);
    assert!(tap(&mut tree, "root/card", "Log").unwrap().is_empty());
    assert_eq!(state(&tree, "root"), json(r#"{ "last": "hi", "taps": 1 }"#));
}

#[test]
fn an_emit_nobody_bound_is_a_host_effect() {
    let mut tree = open(
        "
action Saved = { }
component <Child extends Node emits { Saved } /> = {
  <Button Text=\"Save\" onTapped=<Saved /> />
}
component <Page /> = { <Child /> }
let root() = { <Page /> }",
    );
    visit_child(&mut tree, "root/child", "Child", "root");
    let effects = tap(&mut tree, "root/child", "Save").unwrap();
    assert_eq!(
        effects,
        [HostEffect {
            key: "root/child".to_string(),
            component: "Child".to_string(),
            action: json(r#"{ "$type": "Saved" }"#),
        }]
    );
}

#[test]
fn an_action_emitted_at_the_bottom_of_three_components_is_handled_at_the_top() {
    let mut tree = open(
        "
action Noted = { text:string }
component <Leaf extends Node emits { Picked { name:string } Noted } /> = {
  <Button Text=\"Pick\" onTapped={<Leaf.Picked name=\"deep\" /> <Noted text=\"from the leaf\" />} />
}
component <Middle extends Node emits { Chosen { name:string } } /> = {
  state { passed:int = 0 }
  <Stack>
    <Label Text={\"passed \" + passed} />
    <Leaf onPicked={<State.Update passed={passed + 1} /> <Middle.Chosen name={action.name + \"er\"} />} />
  </Stack>
}
component <Top /> = {
  state { picked:string = \"\" }
  <Stack>
    <Label Text={\"picked \" + picked} />
    <Middle onChosen=<State.Update picked={action.name} /> />
  </Stack>
}
let root() = { <Top /> }",
    );
    visit_child(&mut tree, "root/middle", "Middle", "root");
    visit_child(&mut tree, "root/middle/leaf", "Leaf", "root/middle");

    let effects = tap(&mut tree, "root/middle/leaf", "Pick").unwrap();

    // The leaf's emit ran the handler the middle bound, against the middle, whose own emit ran
    // the handler the top bound, against the top.
    assert_eq!(state(&tree, "root/middle"), json(r#"{ "passed": 1 }"#));
    assert_eq!(state(&tree, "root"), json(r#"{ "picked": "deeper" }"#));
    assert!(renders(&tree, "root", "Label", "picked deeper"));
    assert!(renders(&tree, "root/middle", "Label", "passed 1"));
    // Each of the three was dispatched against once. The leaf's handler patched nothing it
    // read, so it kept its render; the other two rendered again.
    for key in ["root", "root/middle"] {
        assert_eq!(generation(&tree, key), 2, "{key}");
    }
    assert_eq!(generation(&tree, "root/middle/leaf"), 1);
    // What no component handled is the host's, named after the component that produced it.
    assert_eq!(
        effects,
        [HostEffect {
            key: "root/middle/leaf".to_string(),
            component: "Leaf".to_string(),
            action: json(r#"{ "$type": "Noted", "text": "from the leaf" }"#),
        }]
    );

    // The top rendered again, so the next pass hands the middle a descriptor read from the top's
    // new instance. It differs only in the handler the top bound for the middle's emit, which the
    // middle's body never sees, so the middle is kept and rebound rather than rendered again, and
    // the leaf under it with it: neither renders, both keep their state, and the chain still
    // reaches the top's current instance.
    let middle = rendered(&tree, "root/middle");
    let root = evaluated(&tree, "root");
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    visit_child(&mut tree, "root/middle", "Middle", "root");
    visit_child(&mut tree, "root/middle/leaf", "Leaf", "root/middle");
    tree.finish();
    assert_eq!(state(&tree, "root/middle"), json(r#"{ "passed": 1 }"#));
    assert!(Arc::ptr_eq(&middle, &rendered(&tree, "root/middle")));
    assert_eq!(generation(&tree, "root/middle"), 2);
    assert_eq!(generation(&tree, "root/middle/leaf"), 1);
    let effects = tap(&mut tree, "root/middle/leaf", "Pick").unwrap();
    assert_eq!(effects.len(), 1);
    assert_eq!(state(&tree, "root/middle"), json(r#"{ "passed": 2 }"#));
    assert_eq!(state(&tree, "root"), json(r#"{ "picked": "deeper" }"#));
}

// ------------------------------------------------------------------------------------------------
// A change to the tree is all or nothing
// ------------------------------------------------------------------------------------------------

#[test]
fn a_chain_that_fails_part_way_restores_every_node() {
    let mut tree = open(FAILING_PARENT);
    visit_child(&mut tree, "root/child", "Child", "root");
    let token = token(&tree, "root/child", "Go");
    let before = rendered(&tree, "root/child");

    let error = tree
        .dispatch("root/child", &token, tapped(), &options())
        .unwrap_err();
    assert_eq!(error.code(), "nx-ir-division-by-zero");
    // The child's dispatch is undone with the parent's failure.
    assert!(Arc::ptr_eq(&before, &rendered(&tree, "root/child")));
    assert_eq!(state(&tree, "root/child"), json(r#"{ "c": 0 }"#));
    assert_eq!(generation(&tree, "root/child"), 1);
    assert_eq!(state(&tree, "root"), json(r#"{ "n": 1 }"#));
    // The token read from the standing output still names a handler.
    let error = tree
        .dispatch("root/child", &token, tapped(), &options())
        .unwrap_err();
    assert_eq!(error.code(), "nx-ir-division-by-zero");
}

#[test]
fn a_failed_dispatch_leaves_the_instance_it_named_as_it_was() {
    let mut tree = open(
        "
component <Counter /> = {
  state { count:int = 0 }
  <Button Text=\"Tap\" onTapped=<State.Update count={count / 0} /> />
}
let root() = { <Counter /> }",
    );
    let before = rendered(&tree, "root");
    for _ in 0..2 {
        // The same token dispatches both times, since nothing about the instance changed.
        let error = tree
            .dispatch("root", "h1-1", tapped(), &options())
            .unwrap_err();
        assert_eq!(error.code(), "nx-ir-division-by-zero");
        assert!(Arc::ptr_eq(&before, &rendered(&tree, "root")));
    }
}

#[test]
fn a_pass_that_fails_leaves_the_tree_as_it_was() {
    let mut tree = open(CONTENT);
    visit_child(&mut tree, "root/box", "Box", "root");
    tap(&mut tree, "root/box", "More").unwrap();
    let root = evaluated(&tree, "root");
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    // The Page rendered again and this pass has not reached the Box: it holds what it held before.
    let (before, instance) = (rendered(&tree, "root/box"), generation(&tree, "root/box"));
    assert!(renders(&tree, "root/box", "Label", "zero"));

    let failed = tree.atomically(|tree| {
        // The pass re-initializes the Box from the Page's new descriptor, then fails elsewhere.
        visit_child(tree, "root/box", "Box", "root");
        assert!(renders(tree, "root/box", "Label", "counted"));
        tree.visit("root/other", &NxValue::Int(1), Some("root"), &options())
    });
    assert_eq!(failed.unwrap_err().code(), "nx-ir-boundary-type");

    assert!(Arc::ptr_eq(&before, &rendered(&tree, "root/box")));
    assert_eq!(generation(&tree, "root/box"), instance);
    assert!(renders(&tree, "root/box", "Label", "zero"));
    // What the pass had visited before the change is as it was too: ending the pass here drops
    // the Box, which only the failed change reached.
    tree.finish();
    assert!(tree.rendered("root").is_some());
    assert!(tree.rendered("root/box").is_none());
}

#[test]
fn a_host_failure_inside_one_change_undoes_a_dispatch_and_a_pass() {
    let mut tree = open(COUNTER);
    let root = evaluated(&tree, "root");
    let before = rendered(&tree, "root");
    let failed: Result<(), String> = tree.atomically(|tree| {
        tap(tree, "root", "Tap").map_err(|error| error.to_string())?;
        tree.begin();
        tree.visit("root", &root, None, &options())
            .map_err(|error| error.to_string())?;
        Err("the host failed".to_string())
    });
    assert_eq!(failed.unwrap_err(), "the host failed");
    assert!(Arc::ptr_eq(&before, &rendered(&tree, "root")));
    assert_eq!(state(&tree, "root"), json(r#"{ "count": 0 }"#));

    // A change that succeeds stays.
    let done: Result<(), NxIrRuntimeError> =
        tree.atomically(|tree| tap(tree, "root", "Tap").map(|_| ()));
    done.unwrap();
    assert_eq!(state(&tree, "root"), json(r#"{ "count": 1 }"#));
}

// ------------------------------------------------------------------------------------------------
// A handler bound outside any component is reported as inert
// ------------------------------------------------------------------------------------------------

/// `Card` emits `Logged`; `root` binds a handler for it outside any component, and `Page`'s body
/// binds the same one inside a component.
const INERT: &str = "
action Noted = { }
component <Card extends Node emits { Logged { } } /> = {
  <Button Text=\"Log\" onTapped=<Card.Logged /> />
}
component <Page emits { Noted } /> = { <Card onLogged=<Noted /> /> }
let root() = { <Card onLogged=<Noted /> /> }
let page() = { <Page /> }
";

#[test]
fn a_handler_on_the_top_level_element_is_stripped_and_named() {
    let mut tree = linked(INERT);
    let root = evaluated(&tree, "root");
    // Pure evaluation rendered the handler, so it carries no token.
    let handler = field(&root, "onLogged").expect("a handler record");
    assert_eq!(type_of(handler), Some("ActionHandler"));
    assert_eq!(field(handler, "token"), None);

    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    assert_eq!(tree.inert(), ["Card.onLogged"]);
    // The node was initialized without it: its emit is the host's.
    let effects = tap(&mut tree, "root", "Log").unwrap();
    assert_eq!(effects.len(), 1);
    assert_eq!(type_of(&effects[0].action), Some("Card.Logged"));

    // Each pass reports for itself, whether or not the node is initialized again.
    tree.begin();
    assert!(tree.inert().is_empty());
    tree.visit("root", &root, None, &options()).unwrap();
    assert_eq!(tree.inert(), ["Card.onLogged"]);
}

#[test]
fn a_handler_bound_outside_any_component_is_stripped_at_any_depth() {
    let mut tree = open(
        "
action Log = { }
component <Page extends Node content Children:Node+ /> = { <Stack>{Children}</Stack> }
let root() = { <Page><Stack><Button Text=\"Log\" onTapped=<Log /> /></Stack></Page> }",
    );
    assert_eq!(tree.inert(), ["Button.onTapped"]);
    // The instance renders the button with no handler.
    let output = rendered(&tree, "root");
    let button = find(&output, "Button", Some("Log")).expect("the button");
    assert_eq!(field(button, "onTapped"), None);
    tree.begin();
    assert!(tree.inert().is_empty());
}

#[test]
fn a_handler_bound_inside_a_component_is_kept() {
    let mut tree = linked(INERT);
    let page = evaluated(&tree, "page");
    tree.begin();
    tree.visit("root", &page, None, &options()).unwrap();
    visit_child(&mut tree, "root/card", "Card", "root");
    assert!(tree.inert().is_empty());

    // The child holds the handler: its emit runs it, and what the handler returns is the
    // effect of the component that bound it.
    let effects = tap(&mut tree, "root/card", "Log").unwrap();
    assert_eq!(
        effects,
        [HostEffect {
            key: "root".to_string(),
            component: "Page".to_string(),
            action: json(r#"{ "$type": "Noted" }"#),
        }]
    );
}

// ------------------------------------------------------------------------------------------------
// The stack budget
// ------------------------------------------------------------------------------------------------

#[test]
fn a_descriptor_that_nests_too_deeply_is_refused_within_the_stack_budget() {
    let mut tree = open(CONTENT);
    let mut nested = json(r#"{ "$type": "Label" }"#);
    for _ in 0..200 {
        nested = NxValue::Array(vec![nested]);
    }
    let descriptor = NxValue::Record {
        type_name: Some("Box".to_string()),
        properties: BTreeMap::from([("Children".to_string(), nested)]),
    };
    let tiny = RuntimeOptions {
        max_stack_bytes: 1 << 10,
        ..options()
    };
    let error = tree
        .visit("root/box", &descriptor, Some("root"), &tiny)
        .unwrap_err();
    assert_eq!(error.code(), "nx-ir-resource-limit");
    let limit = error.diagnostics[0].limit.expect("a limit");
    assert_eq!((limit.name, limit.value), ("maxStackBytes", Some(1024)));
    assert!(tree.rendered("root/box").is_none());
}

// ---------------------------------------------------------------- nodes held outside a pass

/// A list whose cells a host binds one at a time, as a layout engine realizes them: the template
/// is a function value, and what it returns for an item is a component with state of its own.
const CELLS: &str = "
component <Row extends Node n:int /> = {
  state { picks:int = 0 }
  <Button Text={\"Row \" + n} onTapped=<State.Update picks={picks + 1} /> />
}
let <Cell Item:int Index:int />: Node = <Row n={Item} />
let template() = { Cell }
component <Top /> = { <Label Text=\"a list\" /> }
let root() = { <Top /> }
";

/// What the template returns for one item: a descriptor no component rendered.
fn cell(tree: &InstanceTree, item: i64) -> NxValue {
    let template = evaluated(tree, "template");
    let args = BTreeMap::from([
        ("Item".to_owned(), NxValue::Int(item)),
        ("Index".to_owned(), NxValue::Int(item - 1)),
    ]);
    tree.program()
        .call_function(&template, &args, &options())
        .unwrap_or_else(|error| panic!("Cell({item}): {error}"))
}

/// A host that draws a virtualized list visits a cell's component when its layout binds the
/// cell, not while it walks the output, so no pass of the drawing's tree would see it. It keeps
/// those nodes in a second tree over the same program and ends no pass there: a node then lives
/// until the host removes it, a dispatch against it changes it alone, and neither tree knows of
/// the other.
#[test]
fn nodes_a_host_holds_outside_a_pass_stay_until_it_removes_them() {
    let mut drawing = open(CELLS);
    drawing.finish();
    let mut cells = InstanceTree::new(drawing.program().clone());

    // No pass is ever ended here. Each cell is visited under no node, at a key of the host's
    // choosing, after a `begin` that drops nothing: it empties what the last bind recorded.
    for item in 1..=3 {
        let descriptor = cell(&cells, item);
        cells.begin();
        cells
            .visit(&format!("cell/{item}"), &descriptor, None, &options())
            .unwrap();
    }
    tap(&mut cells, "cell/2", "Row 2").unwrap();
    tap(&mut cells, "cell/2", "Row 2").unwrap();
    assert_eq!(state(&cells, "cell/1"), json(r#"{ "picks": 0 }"#));
    assert_eq!(state(&cells, "cell/2"), json(r#"{ "picks": 2 }"#));

    // The cell is bound again, to the same item: the same descriptor leaves the node alone.
    let again = cell(&cells, 2);
    let before = generation(&cells, "cell/2");
    cells.visit("cell/2", &again, None, &options()).unwrap();
    assert_eq!(generation(&cells, "cell/2"), before);
    assert_eq!(state(&cells, "cell/2"), json(r#"{ "picks": 2 }"#));

    // Passes over the drawing's tree come and go; the cells are not its nodes.
    let root = evaluated(&drawing, "root");
    drawing.begin();
    drawing.visit("root", &root, None, &options()).unwrap();
    drawing.finish();
    assert!(drawing.rendered("cell/2").is_none());
    assert_eq!(state(&cells, "cell/2"), json(r#"{ "picks": 2 }"#));

    // The list's collection changed: the host drops the nodes it kept for it, by key.
    assert!(cells.remove("cell/2"));
    assert!(cells.rendered("cell/2").is_none());
    assert_eq!(state(&cells, "cell/1"), json(r#"{ "picks": 0 }"#));
    let fresh = cell(&cells, 2);
    cells.visit("cell/2", &fresh, None, &options()).unwrap();
    assert_eq!(state(&cells, "cell/2"), json(r#"{ "picks": 0 }"#));
}

// ------------------------------------------------------------------------------------------------
// Each node renders in its environment
// ------------------------------------------------------------------------------------------------

/// `Reader` shows `env.mode`, `Plain` reads nothing, and `Shout` reads `env.loud`, whose default
/// reads `env.mode`. `Page` keeps a `dark` flag and provides `mode` around one `Reader` from it,
/// and a fixed `mode` around another.
const ENVIRONMENT: &str = "
environment mode: string = \"light\"
environment loud: string = { env.mode + \"!\" }
component <Reader extends Node /> = {
  <Label Text={env.mode} />
}
component <Plain extends Node /> = {
  state { taps:int = 0 }
  <Button Text=\"Plain\" onTapped=<State.Update taps={taps + 1} /> />
}
component <Shout extends Node /> = {
  <Label Text={env.loud} />
}
component <Cascade extends Node /> = {
  <Stack>{ provide env.mode=\"dark\" { <Label Text={env.loud} /> } }</Stack>
}
component <Page /> = {
  state { dark:boolean = false }
  <Stack>
    <Reader />
    <Reader env.mode={if dark { \"dark\" } else { \"dim\" }} />
    <Reader env.mode=\"fixed\" />
    <Stack env.mode=\"hosted\"><Reader /></Stack>
    <Plain env.mode={if dark { \"dark\" } else { \"dim\" }} />
    <Shout />
    <Cascade />
    <Button Text=\"Dark\" onTapped=<State.Update dark={!dark} /> />
  </Stack>
}
let root() = { <Page /> }
";

const ENVIRONMENT_CHILDREN: [(&str, &str); 7] = [
    ("root/reader", "Reader"),
    ("root/provided", "Reader"),
    ("root/fixed", "Reader"),
    ("root/hosted", "Reader"),
    ("root/plain", "Plain"),
    ("root/shout", "Shout"),
    ("root/cascade", "Cascade"),
];

/// A pass over the Page at `root` and each of its children, in the order the Page renders them.
fn environment_pass(tree: &mut InstanceTree) {
    let root = evaluated(tree, "root");
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    let output = rendered(tree, "root");
    let mut readers = Vec::new();
    collect(&output, "Reader", &mut readers);
    let items = [
        readers[0],
        readers[1],
        readers[2],
        readers[3],
        find(&output, "Plain", None).expect("a Plain"),
        find(&output, "Shout", None).expect("a Shout"),
        find(&output, "Cascade", None).expect("a Cascade"),
    ];
    for ((key, _), item) in ENVIRONMENT_CHILDREN.iter().zip(items) {
        tree.visit(key, item, Some("root"), &options()).unwrap();
    }
    tree.finish();
}

fn environment_tree(roots: &[(&str, &str)]) -> InstanceTree {
    let program = program(&format!("{CONTROLS}{ENVIRONMENT}"));
    let roots = nx_ir_runtime::Environment::root(
        roots
            .iter()
            .map(|(name, value)| (*name, NxValue::String((*value).to_string()))),
    );
    let mut tree = InstanceTree::with_environment(program, roots);
    environment_pass(&mut tree);
    tree
}

fn roots(values: &[(&str, &str)]) -> nx_ir_runtime::Environment {
    nx_ir_runtime::Environment::root(
        values
            .iter()
            .map(|(name, value)| (*name, NxValue::String((*value).to_string()))),
    )
}

#[test]
fn each_node_renders_in_the_environment_its_place_gives_it() {
    let tree = environment_tree(&[]);
    assert!(renders(&tree, "root/reader", "Label", "light"));
    assert!(renders(&tree, "root/provided", "Label", "dim"));
    assert!(renders(&tree, "root/fixed", "Label", "fixed"));
    assert!(renders(&tree, "root/shout", "Label", "light!"));
    assert!(renders(&tree, "root/cascade", "Label", "dark!"));
    // The override is not a prop: the Reader's descriptor carries it to the tree, not its props.
    assert_eq!(
        tree.environment_value("root/provided", "mode", &options())
            .unwrap(),
        NxValue::String("dim".to_string())
    );
    assert_eq!(
        tree.environment_value("root", "mode", &options()).unwrap(),
        NxValue::String("light".to_string())
    );
}

/// Review RF1: an override on an external component reaches the authored components in its
/// content, and the external component's own output carries no `$env`.
#[test]
fn an_override_on_a_host_component_reaches_the_components_inside_it() {
    let tree = environment_tree(&[]);
    assert!(renders(&tree, "root/hosted", "Label", "hosted"));
    let output = rendered(&tree, "root");
    let mut stacks = Vec::new();
    collect(&output, "Stack", &mut stacks);
    for stack in stacks {
        let NxValue::Record { properties, .. } = stack else {
            panic!("a Stack is a record");
        };
        assert!(!properties.contains_key("$env"), "{stack:?}");
    }
}

/// Review RF2: a body whose own override cascades through a default is left alone on a visit
/// with the same descriptor, and when a root value it does not depend on changes.
#[test]
fn a_body_that_cascades_its_own_override_is_left_alone_by_an_equal_visit() {
    let mut tree = environment_tree(&[]);
    let cascade = rendered(&tree, "root/cascade");
    environment_pass(&mut tree);
    assert!(Arc::ptr_eq(&cascade, &rendered(&tree, "root/cascade")));
    tree.set_environment(
        nx_ir_runtime::Environment::root([("mode", NxValue::String("night".to_string()))]),
        &options(),
    )
    .unwrap();
    // The body overrides `mode` itself, so the root's `mode` reaches none of what it read.
    assert!(Arc::ptr_eq(&cascade, &rendered(&tree, "root/cascade")));
    assert!(renders(&tree, "root/reader", "Label", "night"));
}

/// A read whose default fails beneath the body's own override still renders. The record holds
/// what the default read under the override, so an equal visit keeps the render.
#[test]
fn a_read_that_fails_beneath_the_bodys_override_still_renders() {
    let mut tree = open(
        "
environment divisor: int = 0
environment ratio: int = { 10 / env.divisor }
component <Card /> = {
  <Stack>{ provide env.divisor=2 { <Label Text={\"\" + env.ratio} /> } }</Stack>
}
let root() = { <Card /> }
",
    );
    assert!(renders(&tree, "root", "Label", "5"));
    let card = rendered(&tree, "root");
    let root = evaluated(&tree, "root");
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    assert!(Arc::ptr_eq(&card, &rendered(&tree, "root")));
    // The body overrides `divisor` itself, so the root's `divisor` reaches nothing it read.
    tree.set_environment(
        nx_ir_runtime::Environment::root([("divisor", NxValue::Int(5))]),
        &options(),
    )
    .unwrap();
    assert!(Arc::ptr_eq(&card, &rendered(&tree, "root")));
}

#[test]
fn the_tree_starts_from_the_root_values_a_host_gives() {
    let tree = environment_tree(&[("mode", "night")]);
    assert!(renders(&tree, "root/reader", "Label", "night"));
    assert!(renders(&tree, "root/provided", "Label", "dim"));
    assert!(renders(&tree, "root/shout", "Label", "night!"));
}

#[test]
fn a_child_whose_override_changed_renders_again_only_if_it_reads_the_value() {
    let mut tree = environment_tree(&[]);
    tap(&mut tree, "root/plain", "Plain").unwrap();
    let plain = rendered(&tree, "root/plain");
    let reader = rendered(&tree, "root/reader");
    tap(&mut tree, "root", "Dark").unwrap();
    environment_pass(&mut tree);
    // The provided Reader's descriptor changed only in the override around it, which it reads.
    assert!(renders(&tree, "root/provided", "Label", "dark"));
    // The Plain was handed the same props under another override it never reads: it is kept.
    assert!(Arc::ptr_eq(&plain, &rendered(&tree, "root/plain")));
    assert_eq!(state(&tree, "root/plain"), json(r#"{ "taps": 1 }"#));
    assert!(Arc::ptr_eq(&reader, &rendered(&tree, "root/reader")));
}

#[test]
fn new_root_values_render_again_only_the_nodes_that_read_them() {
    let mut tree = environment_tree(&[]);
    tap(&mut tree, "root/plain", "Plain").unwrap();
    environment_pass(&mut tree);
    let held: BTreeMap<&str, Arc<NxValue>> = ENVIRONMENT_CHILDREN
        .iter()
        .map(|(key, _)| (*key, rendered(&tree, key)))
        .chain([("root", rendered(&tree, "root"))])
        .collect();

    tree.set_environment(roots(&[("mode", "night")]), &options())
        .unwrap();

    assert!(renders(&tree, "root/reader", "Label", "night"));
    // Through a default: `loud` reads `mode`.
    assert!(renders(&tree, "root/shout", "Label", "night!"));
    // Hidden by an override around them, and reading nothing.
    for key in ["root", "root/provided", "root/fixed", "root/plain"] {
        assert!(Arc::ptr_eq(&held[key], &rendered(&tree, key)), "{key}");
    }
    assert_eq!(state(&tree, "root/plain"), json(r#"{ "taps": 1 }"#));
    assert!(!tree.is_settled("root/reader"));

    // The same values again change nothing.
    let reader = rendered(&tree, "root/reader");
    tree.set_environment(roots(&[("mode", "night")]), &options())
        .unwrap();
    assert!(Arc::ptr_eq(&reader, &rendered(&tree, "root/reader")));
    // A later pass renders with the new roots too.
    environment_pass(&mut tree);
    assert!(renders(&tree, "root/reader", "Label", "night"));
}

#[test]
fn a_refused_root_value_leaves_the_tree_as_it_was() {
    let mut tree = environment_tree(&[]);
    let reader = rendered(&tree, "root/reader");
    let wrong = nx_ir_runtime::Environment::root([("mode", NxValue::Int(5))]);
    let error = tree.set_environment(wrong, &options()).unwrap_err();
    assert_eq!(error.code(), "nx-ir-boundary-type", "{error}");
    let unknown = roots(&[("colour", "red")]);
    let error = tree.set_environment(unknown, &options()).unwrap_err();
    assert_eq!(error.code(), "nx-ir-environment-name", "{error}");
    assert!(Arc::ptr_eq(&reader, &rendered(&tree, "root/reader")));
    assert_eq!(
        tree.environment_value("root/reader", "mode", &options())
            .unwrap(),
        NxValue::String("light".to_string())
    );
}

const FORMULAS: &str = "
environment space: int = 4
environment gap: int = 0
component <Reader extends Node /> = { <Label Text={\"\" + env.gap} /> }
component <Card extends Node /> = { <Stack><Reader /></Stack> }
let root() = { <Card env.gap={env.space * 2} /> }
let readGap() = { env.gap }
";

/// A formula is computed where the value is read, so a node that reads through one renders again
/// when a value the formula reads changes.
#[test]
fn a_read_through_a_formula_follows_the_values_the_formula_reads() {
    let mut tree = open(FORMULAS);
    visit_child(&mut tree, "root/reader", "Reader", "root");
    tree.finish();
    assert!(renders(&tree, "root/reader", "Label", "8"));
    tree.set_environment(
        nx_ir_runtime::Environment::root([("space", NxValue::Int(5))]),
        &options(),
    )
    .unwrap();
    assert!(renders(&tree, "root/reader", "Label", "10"));
}

/// A formula in a descriptor's `$env` is checked only for its shape when it is entered; one made
/// by another build of its module is refused at the read that evaluates it.
#[test]
fn a_formula_of_another_build_is_refused_at_the_read() {
    let tree = linked(FORMULAS);
    let card = evaluated(&tree, "root");
    let NxValue::Record {
        type_name,
        mut properties,
    } = card
    else {
        panic!("a Card descriptor");
    };
    let Some(NxValue::Array(entries)) = properties.get_mut("$env") else {
        panic!("the Card carries $env: {properties:?}");
    };
    let NxValue::Record {
        properties: entry, ..
    } = &mut entries[0]
    else {
        panic!("an entry");
    };
    let Some(NxValue::Record {
        properties: formula,
        ..
    }) = entry.get_mut("formula")
    else {
        panic!("a formula entry: {entry:?}");
    };
    formula.insert("fingerprint".into(), NxValue::String("1".to_string()));
    let stale = NxValue::Record {
        type_name,
        properties,
    };
    let environment = nx_ir_runtime::Environment::default()
        .enter(&stale)
        .expect("only the shape is checked on entry");
    let error = tree
        .program()
        .evaluate_function(
            "readGap",
            &[],
            &RuntimeOptions {
                environment,
                ..options()
            },
        )
        .unwrap_err();
    assert_eq!(error.code(), "nx-ir-boundary-type", "{error}");
    assert!(error.to_string().contains("another build"), "{error}");
}

// ------------------------------------------------------------------------------------------------
// Results reused within a render
// ------------------------------------------------------------------------------------------------

/// `Footer` evaluates `accent` for its state's default, before the render records its reads, and
/// the body reuses it: the reads `accent` made are replayed into the render's record.
const REUSED_READER: &str = "
type Mode = light | dark
environment colorMode: Mode = light
let accent: string = { if env.colorMode is { light => \"blue\" dark => \"navy\" } }
component <Footer /> = {
  state { seen:string = {accent} }
  <Label Text={accent} />
}
let root() = <Footer />
";

#[test]
fn a_reader_through_a_reused_result_renders_again_when_what_it_read_changes() {
    let mut tree = open(REUSED_READER);
    assert!(renders(&tree, "root", "Label", "blue"));
    tree.set_environment(roots(&[("colorMode", "dark")]), &options())
        .unwrap();
    assert!(renders(&tree, "root", "Label", "navy"));
    assert!(!tree.is_settled("root"));
}

// ------------------------------------------------------------------------------------------------
// The tree keeps derived results across renders
// ------------------------------------------------------------------------------------------------

/// A budget no evaluation here reaches, set so that calls count their operations.
const AMPLE: u64 = 1 << 40;

/// What `run` gives and the operations its last lifecycle call reported, or zero when it made
/// none.
fn measured<T>(run: impl FnOnce(&RuntimeOptions) -> T) -> (T, u64) {
    let usage = Arc::new(nx_ir_runtime::Usage::new());
    let reported = RuntimeOptions {
        max_operations: Some(AMPLE),
        usage: Some(Arc::clone(&usage)),
        ..options()
    };
    let value = run(&reported);
    (value, usage.operations().unwrap_or(0))
}

/// How many derived results a call that used `operations` evaluated: each one here calls
/// `weight`, which costs thousands of operations while the rest of a render costs a few dozen.
fn weighed(tree: &InstanceTree, operations: u64) -> u64 {
    let (_, weight) = measured(|options| {
        tree.program()
            .evaluate_function("weighOnce", &[], options)
            .unwrap()
    });
    (operations + weight / 2) / weight
}

/// Dispatches a tap on the button `text` of the node at `key`, and how many derived results the
/// call evaluated.
fn weighed_tap(tree: &mut InstanceTree, key: &str, text: &str) -> u64 {
    let token = token(tree, key, text);
    let (result, operations) = measured(|options| tree.dispatch(key, &token, tapped(), options));
    result.unwrap_or_else(|error| panic!("{key}: {error}"));
    weighed(tree, operations)
}

/// `color` and `standardPalette` each weigh one `weight()`. `color` reads `colorMode` and uses
/// `standardPalette`, and `button` uses `color`.
const THEME: &str = "
type Mode = light | dark
type Colors = { accent:string }
let count(xs?:int+): int = { 1 }
let weight(): int = { count(for i in 0..2000 { i }) }
let weighOnce(): int = { weight() }
environment colorMode: Mode = light
environment divisor: int = 1
let standardPalette: string = { if weight() == 1 { \"std\" } else { \"\" } }
environment color: Colors = {
  if weight() == 1 {
    if env.colorMode is {
      light => <Colors accent={standardPalette + \" blue\"} />
      dark => <Colors accent={standardPalette + \" navy\"} />
    }
  } else { <Colors accent=\"\" /> }
}
environment button: Colors = { <Colors accent={\"button \" + env.color.accent} /> }
component <Card extends Node /> = {
  state { taps:int = 0 }
  <Stack>
    <Label Text={env.color.accent + \" \" + taps} />
    <Button Text=\"Tap\" onTapped=<State.Update taps={taps + 1} /> />
  </Stack>
}
component <Divided extends Node /> = {
  <Label Text={env.color.accent + \" \" + (10 / env.divisor)} />
}
component <Plain extends Node /> = { <Label Text={env.button.accent} /> }
component <Dark extends Node /> = {
  <Stack>{ provide env.colorMode=dark { <Label Text={env.button.accent} /> } }</Stack>
}
component <Sections /> = {
  <Stack>
    <Card />
    <Stack env.colorMode=light><Card /></Stack>
    <Stack env.colorMode=dark><Card /></Stack>
  </Stack>
}
component <Buttons /> = { <Stack><Plain /><Dark /></Stack> }
let root() = { <Card /> }
let divided() = { <Divided /> }
let sections() = { <Sections /> }
let buttons() = { <Buttons /> }
";

#[test]
fn a_render_after_a_dispatch_reuses_the_palette() {
    let mut tree = open(THEME);
    let instance = tree.instance("root").unwrap().clone();
    let held = token(&tree, "root", "Tap");
    assert_eq!(weighed_tap(&mut tree, "root", "Tap"), 0);
    assert!(renders(&tree, "root", "Label", "std blue 1"));
    // The same render through the bare lifecycle evaluates `color` and `standardPalette` afresh.
    let invocation = json(&format!(
        r#"{{ "$type": "ActionHandlerInvocation", "token": "{held}", "action": {{ "$type": "Button.Tapped" }} }}"#
    ));
    let (bare, operations) = measured(|options| {
        tree.program()
            .dispatch_component_actions(&instance, &[invocation], options)
    });
    assert!(find(&bare.unwrap().rendered, "Label", Some("std blue 1")).is_some());
    assert_eq!(weighed(&tree, operations), 2);
}

#[test]
fn a_kept_result_survives_passes_that_render_nothing() {
    let mut tree = open(THEME);
    tree.finish();
    assert_eq!(weighed_tap(&mut tree, "root", "Tap"), 0);
    let root = evaluated(&tree, "root");
    tree.begin();
    let output = rendered(&tree, "root");
    tree.visit("root", &root, None, &options()).unwrap();
    tree.finish();
    assert!(Arc::ptr_eq(&output, &rendered(&tree, "root")));
    assert_eq!(weighed_tap(&mut tree, "root", "Tap"), 0);
    assert!(renders(&tree, "root", "Label", "std blue 2"));
}

#[test]
fn a_root_change_makes_kept_results_that_read_it_stale() {
    let mut tree = open(THEME);
    tree.finish();
    let (_, weight) = measured(|options| {
        tree.program()
            .evaluate_function("weighOnce", &[], options)
            .unwrap()
    });
    let dark = roots(&[("colorMode", "dark")]);
    // `color` is evaluated afresh, and must be: half a weight is not enough for any call.
    let short = RuntimeOptions {
        max_operations: Some(weight / 2),
        ..options()
    };
    let error = tree.set_environment(dark.clone(), &short).unwrap_err();
    assert_eq!(error.code(), "nx-ir-resource-limit", "{error}");
    assert!(renders(&tree, "root", "Label", "std blue 0"));
    // `standardPalette` read nothing that changed, so one weight and a half is enough.
    let enough = RuntimeOptions {
        max_operations: Some(weight * 3 / 2),
        ..options()
    };
    tree.set_environment(dark, &enough).unwrap();
    assert!(renders(&tree, "root", "Label", "std navy 0"));
    assert_eq!(weighed_tap(&mut tree, "root", "Tap"), 0);
    assert!(renders(&tree, "root", "Label", "std navy 1"));
}

/// The visits of a pass over the `Sections` at `root`: its three cards, in order.
fn sections_pass(tree: &mut InstanceTree) -> [u64; 3] {
    let root = evaluated(tree, "sections");
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    let output = rendered(tree, "root");
    let mut cards = Vec::new();
    collect(&output, "Card", &mut cards);
    let mut evaluated = [0; 3];
    for (index, card) in cards.into_iter().enumerate() {
        let key = format!("root/{index}");
        let (_, operations) =
            measured(|options| tree.visit(&key, card, Some("root"), options).unwrap());
        evaluated[index] = weighed(tree, operations);
    }
    tree.finish();
    evaluated
}

#[test]
fn a_result_kept_where_nothing_overrides_is_not_used_under_an_override() {
    let mut tree = linked(THEME);
    // The first card evaluates `color` and the palette; the light section's evaluates `color`
    // again, since `colorMode` is supplied by an override there, and so does the dark section's.
    assert_eq!(sections_pass(&mut tree), [2, 1, 1]);
    assert!(renders(&tree, "root/0", "Label", "std blue 0"));
    assert!(renders(&tree, "root/1", "Label", "std blue 0"));
    assert!(renders(&tree, "root/2", "Label", "std navy 0"));
}

#[test]
fn light_and_dark_sections_keep_a_variant_each() {
    let mut tree = linked(THEME);
    sections_pass(&mut tree);
    for key in ["root/0", "root/1", "root/2"] {
        assert_eq!(weighed_tap(&mut tree, key, "Tap"), 0, "{key}");
    }
    assert!(renders(&tree, "root/1", "Label", "std blue 1"));
    assert!(renders(&tree, "root/2", "Label", "std navy 1"));
}

#[test]
fn a_render_that_overrides_a_value_a_kept_result_read_below_an_edge_evaluates_it_again() {
    let mut tree = linked(THEME);
    let root = evaluated(&tree, "buttons");
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    visit_child(&mut tree, "root/plain", "Plain", "root");
    assert!(renders(&tree, "root/plain", "Label", "button std blue"));
    let output = rendered(&tree, "root");
    let dark = find(&output, "Dark", None).unwrap().clone();
    let (_, operations) = measured(|options| {
        tree.visit("root/dark", &dark, Some("root"), options)
            .unwrap()
    });
    // `button` and `color` are evaluated again under the body's own `colorMode`; the palette is
    // reused.
    assert_eq!(weighed(&tree, operations), 1);
    assert!(renders(&tree, "root/dark", "Label", "button std navy"));
}

#[test]
fn a_failed_change_leaves_the_kept_results_as_they_were() {
    let mut tree = linked(THEME);
    let root = evaluated(&tree, "divided");
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    tree.finish();
    tree.take_changes();
    let output = rendered(&tree, "root");
    // The record checks `color` first, so the change evaluates it again in the dark mode, and
    // then the render divides by zero.
    let failing = nx_ir_runtime::Environment::root([
        ("colorMode", NxValue::String("dark".to_string())),
        ("divisor", NxValue::Int(0)),
    ]);
    assert!(tree.set_environment(failing, &options()).is_err());
    assert!(Arc::ptr_eq(&output, &rendered(&tree, "root")));
    assert!(tree.take_changes().is_empty());
    assert!(tree.is_settled("root"));
    // The light variant is still the one the node used, at the revision it had.
    let (_, operations) = measured(|options| {
        tree.set_environment(
            nx_ir_runtime::Environment::root([("divisor", NxValue::Int(2))]),
            options,
        )
        .unwrap()
    });
    assert_eq!(weighed(&tree, operations), 0);
    assert!(renders(&tree, "root", "Label", "std blue 5"));
    // New roots replace the old ones, so `divisor` is back to its default.
    tree.set_environment(roots(&[("colorMode", "dark")]), &options())
        .unwrap();
    assert!(renders(&tree, "root", "Label", "std navy 10"));
}

// ------------------------------------------------------------------------------------------------
// A change notifies only the computations that read it
// ------------------------------------------------------------------------------------------------

/// `direction` reads `locale`, `summary` reads `detail` only while `flag` is true, and `amount` is
/// `1` or `1.0` by `exact`.
const KEPT: &str = "
external component <Field extends Node Value?:object />
environment locale: string = \"en-US\"
environment colorMode: string = \"light\"
environment flag: boolean = true
environment divisor: int = 1
environment exact: boolean = true
environment detail: int = { 10 / env.divisor }
let direction: string = { if env.locale == \"ar\" { \"rtl\" } else { \"ltr\" } }
let summary: string = { if env.flag { \"on \" + env.detail } else { \"off\" } }
let held(value:object): object = { value }
let amount: object = { if env.exact { held(1) } else { held(1.0) } }
component <Direction extends Node /> = { <Label Text={direction} /> }
component <Mode extends Node /> = { <Label Text={env.colorMode} /> }
component <Summary extends Node /> = { <Label Text={summary} /> }
component <Amount extends Node /> = { <Field Value={amount} /> }
component <Page /> = { <Stack><Direction /><Mode /><Summary /><Amount /></Stack> }
let root() = { <Page /> }
";

const KEPT_CHILDREN: [&str; 4] = ["Direction", "Mode", "Summary", "Amount"];

fn kept_tree() -> InstanceTree {
    let mut tree = open(KEPT);
    for component in KEPT_CHILDREN {
        visit_child(&mut tree, &format!("root/{component}"), component, "root");
    }
    tree.finish();
    tree.take_changes();
    tree
}

#[test]
fn a_used_result_is_evaluated_again_before_its_edge_is_judged() {
    let mut tree = kept_tree();
    let output = rendered(&tree, "root/Direction");
    tree.set_environment(roots(&[("locale", "en-GB")]), &options())
        .unwrap();
    // `direction` was evaluated again to `ltr`, so the node that used it is left alone.
    assert!(Arc::ptr_eq(&output, &rendered(&tree, "root/Direction")));
    assert!(tree.is_settled("root/Direction"));
    assert!(tree.take_changes().is_empty());
    tree.set_environment(roots(&[("locale", "ar")]), &options())
        .unwrap();
    assert!(renders(&tree, "root/Direction", "Label", "rtl"));
    assert_eq!(tree.take_changes().rendered, ["root/Direction"]);
}

#[test]
fn an_input_only_a_branch_no_longer_taken_read_is_not_checked() {
    let mut tree = kept_tree();
    assert!(renders(&tree, "root/Summary", "Label", "on 10"));
    // `detail` would divide by zero now, but `summary` reads it no longer.
    let change = nx_ir_runtime::Environment::root([
        ("flag", NxValue::Bool(false)),
        ("divisor", NxValue::Int(0)),
    ]);
    tree.set_environment(change, &options()).unwrap();
    assert!(renders(&tree, "root/Summary", "Label", "off"));
}

#[test]
fn a_result_evaluated_again_to_a_value_written_otherwise_is_a_change() {
    let mut tree = kept_tree();
    let output = rendered(&tree, "root/Amount");
    assert_eq!(
        field(find(&output, "Field", None).unwrap(), "Value"),
        Some(&NxValue::Int(1))
    );
    let change = nx_ir_runtime::Environment::root([("exact", NxValue::Bool(false))]);
    tree.set_environment(change, &options()).unwrap();
    let output = rendered(&tree, "root/Amount");
    assert_eq!(
        field(find(&output, "Field", None).unwrap(), "Value"),
        Some(&NxValue::Float(1.0))
    );
    assert_eq!(tree.take_changes().rendered, ["root/Amount"]);
}

/// What tells the results that read only `locale` were not checked is weak from outside: they
/// are not evaluated either way, so the test holds the nodes that use them to their output.
#[test]
fn unrelated_kept_results_are_not_checked() {
    let mut tree = kept_tree();
    let held: BTreeMap<&str, Arc<NxValue>> = KEPT_CHILDREN
        .iter()
        .map(|component| (*component, rendered(&tree, &format!("root/{component}"))))
        .collect();
    tree.set_environment(roots(&[("colorMode", "dark")]), &options())
        .unwrap();
    assert!(renders(&tree, "root/Mode", "Label", "dark"));
    for component in ["Direction", "Summary", "Amount"] {
        let key = format!("root/{component}");
        assert!(
            Arc::ptr_eq(&held[component], &rendered(&tree, &key)),
            "{key}"
        );
        assert!(tree.is_settled(&key), "{key}");
    }
    assert_eq!(tree.take_changes().rendered, ["root/Mode"]);
}

// ------------------------------------------------------------------------------------------------
// A dispatch renders again only when a state field the render read changed
// ------------------------------------------------------------------------------------------------

const TOGGLE: &str = "
environment space: int = 4
environment gap: int = 0
component <Toggle /> = {
  state { on:boolean = false pressedAt:int = 0 seen:int = 0 }
  <Stack>
    <Label Text={if on { \"on\" } else { \"off\" }} />
    <Button Text=\"Press\" onTapped=<State.Update pressedAt={pressedAt + 1} /> />
    <Button Text=\"Seen\" onTapped=<State.Update seen={pressedAt} /> />
    <Button Text=\"Flip\" onTapped=<State.Update on={!on} /> />
    <Button Text=\"Same\" onTapped=<State.Update on={on} /> />
  </Stack>
}
component <Gap extends Node /> = { <Label Text={\"\" + env.gap} /> }
component <Scaled /> = {
  state { scale:int = 2 }
  <Stack env.gap={env.space * scale}>
    <Gap />
    <Button Text=\"Grow\" onTapped=<State.Update scale={scale + 1} /> />
  </Stack>
}
let root() = { <Toggle /> }
let scaled() = { <Scaled /> }
";

#[test]
fn a_field_only_handlers_read_causes_no_render() {
    let mut tree = open(TOGGLE);
    tree.finish();
    tree.take_changes();
    let output = rendered(&tree, "root");
    let press = token(&tree, "root", "Press");
    tap(&mut tree, "root", "Press").unwrap();
    assert!(Arc::ptr_eq(&output, &rendered(&tree, "root")));
    assert_eq!(generation(&tree, "root"), 1);
    assert!(tree.is_settled("root"));
    assert!(tree.take_changes().is_empty());
    // The token read before the dispatch still dispatches, and a handler sees the new field.
    tree.dispatch("root", &press, tapped(), &options()).unwrap();
    tap(&mut tree, "root", "Seen").unwrap();
    assert_eq!(
        state(&tree, "root"),
        json(r#"{ "on": false, "pressedAt": 2, "seen": 2 }"#)
    );
    assert!(Arc::ptr_eq(&output, &rendered(&tree, "root")));
}

#[test]
fn a_field_the_body_read_causes_a_render() {
    let mut tree = open(TOGGLE);
    tree.finish();
    tree.take_changes();
    let flip = token(&tree, "root", "Flip");
    tap(&mut tree, "root", "Flip").unwrap();
    assert!(renders(&tree, "root", "Label", "on"));
    assert_eq!(generation(&tree, "root"), 2);
    assert_ne!(flip, token(&tree, "root", "Flip"));
    assert!(!tree.is_settled("root"));
    assert_eq!(
        tree.take_changes(),
        nx_ir_runtime::TreeChanges {
            rendered: vec!["root".to_string()],
            ..Default::default()
        }
    );
}

#[test]
fn a_field_patched_to_the_value_it_had_causes_no_render() {
    let mut tree = open(TOGGLE);
    let output = rendered(&tree, "root");
    tap(&mut tree, "root", "Same").unwrap();
    assert!(Arc::ptr_eq(&output, &rendered(&tree, "root")));
    assert_eq!(generation(&tree, "root"), 1);
}

#[test]
fn a_field_captured_by_an_override_formula_causes_a_render() {
    let mut tree = linked(TOGGLE);
    let root = evaluated(&tree, "scaled");
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    visit_child(&mut tree, "root/gap", "Gap", "root");
    tree.finish();
    assert!(renders(&tree, "root/gap", "Label", "8"));
    tap(&mut tree, "root", "Grow").unwrap();
    assert_eq!(generation(&tree, "root"), 2);
    visit_child(&mut tree, "root/gap", "Gap", "root");
    assert!(renders(&tree, "root/gap", "Label", "12"));
}

#[test]
fn the_bare_lifecycle_renders_on_every_dispatch() {
    let tree = linked(TOGGLE);
    let program = tree.program();
    let initialized = program
        .initialize_component(
            "Toggle",
            &BTreeMap::new(),
            &ComponentInit::default(),
            &options(),
        )
        .unwrap();
    let press = {
        let button = find(&initialized.rendered, "Button", Some("Press")).unwrap();
        match field(button, "onTapped").and_then(|handler| field(handler, "token")) {
            Some(NxValue::String(token)) => token.clone(),
            other => panic!("no token: {other:?}"),
        }
    };
    let invocation = json(&format!(
        r#"{{ "$type": "ActionHandlerInvocation", "token": "{press}", "action": {{ "$type": "Button.Tapped" }} }}"#
    ));
    let dispatched = program
        .dispatch_component_actions(&initialized.instance, &[invocation], &options())
        .unwrap();
    assert_eq!(dispatched.instance.generation(), 2);
    assert_ne!(dispatched.rendered, initialized.rendered);
}

// ------------------------------------------------------------------------------------------------
// A node handed a new descriptor renders again only when a prop it read changed
// ------------------------------------------------------------------------------------------------

/// `Page` hands `tip` to a prop `Badge` ignores, one `Hinted`'s handler reads, the `label` that
/// `Titled`'s `title` defaults to, and the `scale` of `Row`'s formula; `Note` hands `note` to a
/// `Holder` that ignores it and holds a button patching `Page`.
const PROPS: &str = "
environment space: int = 4
environment gap: int = 0
component <Badge extends Node label:string tooltip:string = \"\" /> = {
  state { taps:int = 0 }
  <Stack>
    <Label Text={label + \" \" + taps} />
    <Button Text=\"Tap\" onTapped=<State.Update taps={taps + 1} /> />
  </Stack>
}
component <Hinted extends Node label:string tooltip:string = \"\" /> = {
  state { last:string = \"\" }
  <Stack>
    <Label Text={label + \" \" + last} />
    <Button Text=\"Hint\" onTapped=<State.Update last={tooltip} /> />
  </Stack>
}
component <Titled extends Node label:string title:string = {label} /> = { <Label Text={title} /> }
component <Cell extends Node /> = { <Label Text={\"\" + env.gap} /> }
component <Row extends Node scale:int /> = { <Stack env.gap={env.space * scale}><Cell /></Stack> }
component <Holder extends Node note:string = \"\" content Children:Node+ /> = {
  <Stack>{Children}</Stack>
}
component <Page /> = {
  state { tip:string = \"a\" size:int = 2 note:string = \"x\" taps:int = 0 }
  <Stack>
    <Label Text={\"taps \" + taps} />
    <Badge label=\"B\" tooltip={tip} />
    <Hinted label=\"H\" tooltip={tip} />
    <Titled label={tip} />
    <Row scale={size} />
    <Holder note={note}><Button Text=\"More\" onTapped=<State.Update taps={taps + 1} /> /></Holder>
    <Button Text=\"Tip\" onTapped=<State.Update tip={tip + \"a\"} size={size + 1} /> />
    <Button Text=\"Note\" onTapped=<State.Update note={note + \"x\"} /> />
  </Stack>
}
let root() = { <Page /> }
";

const PROPS_CHILDREN: [&str; 5] = ["Badge", "Hinted", "Titled", "Row", "Holder"];

/// A pass over the Page at `root`, each of its children and the Row's Cell.
fn props_pass(tree: &mut InstanceTree) {
    let root = evaluated(tree, "root");
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    for component in PROPS_CHILDREN {
        visit_child(tree, &format!("root/{component}"), component, "root");
    }
    visit_child(tree, "root/Row/cell", "Cell", "root/Row");
    tree.finish();
}

fn props_tree() -> (InstanceTree, BTreeMap<&'static str, Arc<NxValue>>) {
    let mut tree = linked(PROPS);
    props_pass(&mut tree);
    tree.take_changes();
    let held = PROPS_CHILDREN
        .iter()
        .map(|component| (*component, rendered(&tree, &format!("root/{component}"))))
        .collect();
    (tree, held)
}

#[test]
fn a_prop_the_body_ignores_does_not_render() {
    let (mut tree, held) = props_tree();
    tap(&mut tree, "root", "Tip").unwrap();
    props_pass(&mut tree);
    assert!(Arc::ptr_eq(&held["Badge"], &rendered(&tree, "root/Badge")));
    assert_eq!(generation(&tree, "root/Badge"), 1);
    assert!(tree.is_settled("root/Badge"));
    // The instance holds the new `tooltip`, which a later render is given.
    let instance = serde_json::to_string(tree.instance("root/Badge").unwrap()).unwrap();
    assert!(instance.contains("\"aa\""), "{instance}");
    tap(&mut tree, "root/Badge", "Tap").unwrap();
    assert!(renders(&tree, "root/Badge", "Label", "B 1"));
    let instance = serde_json::to_string(tree.instance("root/Badge").unwrap()).unwrap();
    assert!(instance.contains("\"aa\""), "{instance}");
}

#[test]
fn a_prop_a_handler_reads_renders() {
    let (mut tree, held) = props_tree();
    tap(&mut tree, "root", "Tip").unwrap();
    props_pass(&mut tree);
    assert!(!Arc::ptr_eq(
        &held["Hinted"],
        &rendered(&tree, "root/Hinted")
    ));
    tap(&mut tree, "root/Hinted", "Hint").unwrap();
    assert!(renders(&tree, "root/Hinted", "Label", "H aa"));
}

#[test]
fn a_prop_an_override_formula_captures_renders() {
    let (mut tree, held) = props_tree();
    assert!(renders(&tree, "root/Row/cell", "Label", "8"));
    tap(&mut tree, "root", "Tip").unwrap();
    props_pass(&mut tree);
    assert!(!Arc::ptr_eq(&held["Row"], &rendered(&tree, "root/Row")));
    assert!(renders(&tree, "root/Row/cell", "Label", "12"));
}

#[test]
fn a_prop_whose_default_reads_a_changed_prop_renders() {
    let (mut tree, _) = props_tree();
    assert!(renders(&tree, "root/Titled", "Label", "a"));
    tap(&mut tree, "root", "Tip").unwrap();
    props_pass(&mut tree);
    assert!(renders(&tree, "root/Titled", "Label", "aa"));
}

#[test]
fn a_kept_render_under_a_new_parent_instance_is_rebound() {
    let (mut tree, held) = props_tree();
    tap(&mut tree, "root", "Note").unwrap();
    props_pass(&mut tree);
    let holder = rendered(&tree, "root/Holder");
    assert_eq!(
        field(&holder, "Children"),
        field(&held["Holder"], "Children")
    );
    assert_eq!(generation(&tree, "root/Holder"), 1);
    assert!(tree.is_settled("root/Holder"));
    tap(&mut tree, "root/Holder", "More").unwrap();
    assert_eq!(
        state(&tree, "root"),
        json(r#"{ "tip": "a", "size": 2, "note": "xx", "taps": 1 }"#)
    );
}

// ------------------------------------------------------------------------------------------------
// The tree reports a change set to the host
// ------------------------------------------------------------------------------------------------

fn changes(rendered: &[&str], added: &[&str], removed: &[&str]) -> nx_ir_runtime::TreeChanges {
    let owned = |keys: &[&str]| keys.iter().map(|key| key.to_string()).collect();
    nx_ir_runtime::TreeChanges {
        rendered: owned(rendered),
        added: owned(added),
        removed: owned(removed),
    }
}

#[test]
fn a_dispatch_reports_the_node_it_rendered() {
    let mut tree = open(COUNTER);
    assert_eq!(tree.take_changes(), changes(&[], &["root"], &[]));
    tap(&mut tree, "root", "Tap").unwrap();
    tap(&mut tree, "root", "Tap").unwrap();
    assert_eq!(tree.take_changes(), changes(&["root"], &[], &[]));
    assert!(tree.take_changes().is_empty());
}

#[test]
fn a_pass_reports_what_it_created_and_dropped() {
    let mut tree = open(SHOWN);
    visit_child(&mut tree, "root/counter", "Counter", "root");
    tree.finish();
    tree.take_changes();
    tap(&mut tree, "root", "Toggle").unwrap();
    let root = evaluated(&tree, "root");
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    tree.finish();
    assert_eq!(
        tree.take_changes(),
        changes(&["root"], &[], &["root/counter"])
    );
    tap(&mut tree, "root", "Toggle").unwrap();
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    visit_child(&mut tree, "root/counter", "Counter", "root");
    tree.finish();
    assert_eq!(
        tree.take_changes(),
        changes(&["root"], &["root/counter"], &[])
    );
}

#[test]
fn a_dispatch_that_renders_nothing_reports_nothing() {
    let mut tree = open(TOGGLE);
    tree.take_changes();
    tap(&mut tree, "root", "Press").unwrap();
    assert!(tree.take_changes().is_empty());
}

#[test]
fn a_node_replaced_at_its_key_is_removed_and_added() {
    let mut tree = open(COUNTER);
    tree.finish();
    tree.take_changes();
    let timer = evaluated(&tree, "timer");
    tree.begin();
    tree.visit("root", &timer, None, &options()).unwrap();
    tree.finish();
    assert_eq!(tree.take_changes(), changes(&[], &["root"], &["root"]));
    // A node added and removed before the host takes the set is in no list.
    tree.begin();
    tree.visit("root", &timer, None, &options()).unwrap();
    tree.visit("root/extra", &timer, None, &options()).unwrap();
    assert!(tree.remove("root/extra"));
    tree.finish();
    assert!(tree.take_changes().is_empty());
}

#[test]
fn a_dropped_subtree_lists_every_node_in_it() {
    let mut tree = linked(PANEL);
    panel_pass(&mut tree);
    tree.take_changes();
    // The Page renders again, and a pass that walks it no longer finds the Panel.
    tap(&mut tree, "root", "Same").unwrap();
    let root = evaluated(&tree, "root");
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    tree.finish();
    assert_eq!(
        tree.take_changes(),
        changes(&["root"], &[], &["root/panel", "root/panel/card"])
    );
    // Removing a node by key lists it too.
    assert!(tree.remove("root"));
    assert_eq!(tree.take_changes(), changes(&[], &[], &["root"]));
}

#[test]
fn a_rebound_node_is_reported_as_rendered() {
    let mut tree = linked(PANEL);
    panel_pass(&mut tree);
    tree.take_changes();
    tap(&mut tree, "root", "Same").unwrap();
    panel_pass(&mut tree);
    let reported = tree.take_changes();
    assert!(
        reported.added.is_empty() && reported.removed.is_empty(),
        "{reported:?}"
    );
    assert!(
        reported.rendered.contains(&"root".to_string()),
        "{reported:?}"
    );
    assert!(
        reported.rendered.contains(&"root/panel".to_string()),
        "{reported:?}"
    );
}

// ------------------------------------------------------------------------------------------------
// A record holds every read a fresh render would depend on
// ------------------------------------------------------------------------------------------------

/// The cards of a pass over what `function` renders at `root`, visited at `root/0`, `root/1` and
/// so on in the order the output holds them.
fn cards_pass(tree: &mut InstanceTree, function: &str, component: &str) {
    let root = evaluated(tree, function);
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    let output = rendered(tree, "root");
    let mut cards = Vec::new();
    collect(&output, component, &mut cards);
    for (index, card) in cards.into_iter().enumerate() {
        tree.visit(&format!("root/{index}"), card, Some("root"), &options())
            .unwrap();
    }
    tree.finish();
}

/// The `Value` of the first `Num` the node at `key` rendered.
fn number(tree: &InstanceTree, key: &str) -> NxValue {
    let output = rendered(tree, key);
    field(find(&output, "Num", None).expect("a Num"), "Value")
        .cloned()
        .unwrap_or(NxValue::Null)
}

const ZEROS: &str = "
type Box = { v:float64 }
environment z: float64 = 1.0
environment boxed: Box = { <Box v={env.z} /> }
component <Card extends Node /> = { <Num Value={env.boxed.v} /> }
component <Page /> = {
  <Stack>
    <Stack env.z={0.0}><Card /></Stack>
    <Stack env.z={-0.0}><Card /></Stack>
  </Stack>
}
let root() = { <Page /> }
";

#[test]
fn a_kept_result_is_not_taken_where_an_override_supplies_a_value_written_otherwise() {
    let mut tree = linked(ZEROS);
    cards_pass(&mut tree, "root", "Card");
    let NxValue::Float(first) = number(&tree, "root/0") else {
        panic!("a float");
    };
    let NxValue::Float(second) = number(&tree, "root/1") else {
        panic!("a float");
    };
    assert!(first == 0.0 && first.is_sign_positive());
    assert!(second == 0.0 && second.is_sign_negative());
}

#[test]
fn a_node_whose_place_now_supplies_a_value_written_otherwise_renders_again() {
    // The first card's place moves from `env.z={-0.0}` to `env.z={0.0}` when `neg` flips: the
    // same descriptor of the same component at the same key, under an override written otherwise.
    let source = "
type Box = { v:float64 }
environment z: float64 = 1.0
environment boxed: Box = { <Box v={env.z} /> }
component <Card extends Node /> = { <Num Value={env.boxed.v} /> }
component <Page /> = {
  state { neg:boolean = true }
  <Stack>
    { if neg { <Stack env.z={-0.0}><Card /></Stack> } else { <Stack env.z={0.0}><Card /></Stack> } }
    <Button Text=\"Flip\" onTapped=<State.Update neg={!neg} /> />
  </Stack>
}
let root() = { <Page /> }
";
    let mut tree = linked(source);
    cards_pass(&mut tree, "root", "Card");
    let NxValue::Float(before) = number(&tree, "root/0") else {
        panic!("a float");
    };
    assert!(before == 0.0 && before.is_sign_negative());
    tree.take_changes();
    tap(&mut tree, "root", "Flip").unwrap();
    cards_pass(&mut tree, "root", "Card");
    let NxValue::Float(after) = number(&tree, "root/0") else {
        panic!("a float");
    };
    assert!(after == 0.0 && after.is_sign_positive());
    assert_eq!(tree.take_changes().rendered, ["root", "root/0"]);
}

#[test]
fn a_host_descriptor_with_a_prop_written_otherwise_initializes_the_node_again() {
    let mut tree = linked("component <Card extends Node v:float64 /> = { <Num Value={v} /> }");
    let card = |v: f64| NxValue::Record {
        type_name: Some("Card".to_string()),
        properties: BTreeMap::from([("v".to_string(), NxValue::Float(v))]),
    };
    for v in [0.0, -0.0] {
        tree.begin();
        tree.visit("root", &card(v), None, &options()).unwrap();
        tree.finish();
        let NxValue::Float(shown) = number(&tree, "root") else {
            panic!("a float");
        };
        assert_eq!(shown.to_bits(), v.to_bits());
    }
}

#[test]
fn a_root_value_changed_to_one_written_otherwise_is_a_change() {
    let source = "
environment z: float64 = 1.0
component <Card extends Node /> = { <Num Value={env.z} /> }
component <Page /> = { <Stack><Card /></Stack> }
let root() = { <Page /> }
";
    let start = nx_ir_runtime::Environment::root([("z", NxValue::Float(0.0))]);
    let mut tree = InstanceTree::with_environment(program(&format!("{CONTROLS}{source}")), start);
    cards_pass(&mut tree, "root", "Card");
    tree.take_changes();
    let change = nx_ir_runtime::Environment::root([("z", NxValue::Float(-0.0))]);
    tree.set_environment(change, &options()).unwrap();
    let NxValue::Float(now) = number(&tree, "root/0") else {
        panic!("a float");
    };
    assert!(now == 0.0 && now.is_sign_negative());
    assert_eq!(tree.take_changes().rendered, ["root/0"]);
}

#[test]
fn a_read_through_a_bundle_formula_entry_follows_the_values_the_formula_reads() {
    let mut tree = linked(
        "
environment space: int = 4
environment gap: int = 0
provide env with <env.Update gap={env.space * 2} />
component <Card extends Node /> = { <Label Text={\"\" + env.gap} /> }
component <Page /> = { <Stack><Card /></Stack> }
let root() = { <Page /> }
",
    );
    cards_pass(&mut tree, "root", "Card");
    assert!(renders(&tree, "root/0", "Label", "8"));
    tree.set_environment(
        nx_ir_runtime::Environment::root([("space", NxValue::Int(10))]),
        &options(),
    )
    .unwrap();
    assert!(renders(&tree, "root/0", "Label", "20"));
}

#[test]
fn a_read_through_a_formula_the_body_provides_follows_the_values_the_formula_reads() {
    let mut tree = linked(
        "
environment space: int = 4
environment gap: int = 0
component <Card extends Node /> = {
  <Stack>{ provide env.gap={env.space * 2} { <Label Text={\"\" + env.gap} /> } }</Stack>
}
component <Page /> = { <Stack><Card /></Stack> }
let root() = { <Page /> }
",
    );
    cards_pass(&mut tree, "root", "Card");
    assert!(renders(&tree, "root/0", "Label", "8"));
    tree.set_environment(
        nx_ir_runtime::Environment::root([("space", NxValue::Int(10))]),
        &options(),
    )
    .unwrap();
    assert!(renders(&tree, "root/0", "Label", "20"));
}

#[test]
fn a_source_read_beneath_the_bodys_override_follows_the_other_values_it_reads() {
    let mut tree = linked(
        "
environment locale: string = \"en\"
environment mode: string = \"light\"
environment loud: string = { env.mode + \"!\" + env.locale }
component <Card extends Node /> = {
  <Stack>{ provide env.mode=\"dark\" { <Label Text={env.loud} /> } }</Stack>
}
component <Page /> = { <Stack><Card /></Stack> }
let root() = { <Page /> }
",
    );
    cards_pass(&mut tree, "root", "Card");
    assert!(renders(&tree, "root/0", "Label", "dark!en"));
    let card = rendered(&tree, "root/0");
    // The body overrides `mode`, so the root's `mode` reaches nothing it read.
    tree.set_environment(roots(&[("mode", "night")]), &options())
        .unwrap();
    assert!(Arc::ptr_eq(&card, &rendered(&tree, "root/0")));
    tree.set_environment(roots(&[("locale", "fr")]), &options())
        .unwrap();
    assert!(renders(&tree, "root/0", "Label", "dark!fr"));
}

/// `color` reads `locale` and then `colorMode`, so a variant kept under the dark section is
/// stale at the light card's place at its first read, and only its second tells it is not this
/// place's.
const TWO_VARIANTS: &str = "
type Mode = light | dark
type Colors = { accent:string }
environment locale: string = \"en\"
environment colorMode: Mode = light
environment color: Colors = {
  if env.locale == \"zz\" { <Colors accent=\"zz\" /> } else {
    if env.colorMode is { light => <Colors accent=\"blue\" /> dark => <Colors accent=\"navy\" /> }
  }
}
component <Card extends Node /> = { <Label Text={env.color.accent} /> }
component <DarkFirst /> = { <Stack><Stack env.colorMode=dark><Card /></Stack><Card /></Stack> }
component <LightFirst /> = { <Stack><Card /><Stack env.colorMode=dark><Card /></Stack></Stack> }
let darkFirst() = { <DarkFirst /> }
let lightFirst() = { <LightFirst /> }
";

#[test]
fn an_equal_result_stops_a_change_whichever_variant_is_checked_first() {
    for function in ["darkFirst", "lightFirst"] {
        for reversed in [false, true] {
            let mut tree = linked(TWO_VARIANTS);
            let root = evaluated(&tree, function);
            tree.begin();
            tree.visit("root", &root, None, &options()).unwrap();
            let output = rendered(&tree, "root");
            let mut cards = Vec::new();
            collect(&output, "Card", &mut cards);
            // Keys that sort against the order the cards are kept in, and with it.
            for (index, card) in cards.into_iter().enumerate() {
                let key = if reversed { 1 - index } else { index };
                tree.visit(&format!("root/{key}"), card, Some("root"), &options())
                    .unwrap();
            }
            tree.finish();
            tree.take_changes();
            let held = [rendered(&tree, "root/0"), rendered(&tree, "root/1")];
            tree.set_environment(roots(&[("locale", "fr")]), &options())
                .unwrap();
            for (index, held) in held.iter().enumerate() {
                let key = format!("root/{index}");
                assert!(
                    Arc::ptr_eq(held, &rendered(&tree, &key)),
                    "{function} {reversed} {key}"
                );
            }
            assert!(tree.take_changes().is_empty(), "{function} {reversed}");
        }
    }
}

#[test]
fn a_kept_result_evaluated_again_during_a_check_is_charged_to_the_render_that_follows() {
    let mut tree = open(THEME);
    tree.finish();
    // The check evaluates `color` again in the dark mode, and the render takes it.
    let (_, operations) = measured(|options| {
        tree.set_environment(roots(&[("colorMode", "dark")]), options)
            .unwrap()
    });
    assert_eq!(weighed(&tree, operations), 1);
    assert!(renders(&tree, "root", "Label", "std navy 0"));
    // As a fresh render of the same card does.
    let start = roots(&[("colorMode", "dark")]);
    let mut fresh = InstanceTree::with_environment(program(&format!("{CONTROLS}{THEME}")), start);
    let card = evaluated(&fresh, "root");
    let (_, fresh_operations) =
        measured(|options| fresh.visit("root", &card, None, options).unwrap());
    assert_eq!(weighed(&fresh, fresh_operations), 2);
}

#[test]
fn a_check_that_holds_is_reported_as_a_call_of_its_own() {
    let mut tree = kept_tree();
    let output = rendered(&tree, "root/Direction");
    // `direction` is evaluated again during the check and gives `ltr`, so no render follows.
    let (_, operations) = measured(|options| {
        tree.set_environment(roots(&[("locale", "en-GB")]), options)
            .unwrap()
    });
    assert!(Arc::ptr_eq(&output, &rendered(&tree, "root/Direction")));
    assert!(operations > 0);
}

/// A parent's render fills in the defaults of the descriptors it writes, so a node's own render
/// evaluates a prop default only for a descriptor a host wrote without the prop.
const DEFAULTED: &str = "
environment mode: string = \"light\"
component <Shown extends Node label:string = { env.mode } /> = {
  state { taps:int = 0 }
  <Stack>
    <Label Text={label} />
    <Button Text=\"Tap\" onTapped=<State.Update taps={taps + 1} /> />
  </Stack>
}
component <Page /> = { <Stack><Shown env.mode=\"dark\" /></Stack> }
let root() = { <Page /> }
";

/// A descriptor of `Shown` as a host writes it, with the `$env` given.
fn shown(env: Option<&NxValue>, label: Option<&str>) -> NxValue {
    let mut properties = BTreeMap::new();
    if let Some(env) = env {
        properties.insert("$env".to_string(), env.clone());
    }
    if let Some(label) = label {
        properties.insert("label".to_string(), NxValue::String(label.to_string()));
    }
    NxValue::Record {
        type_name: Some("Shown".to_string()),
        properties,
    }
}

#[test]
fn a_prop_default_that_reads_the_environment_follows_a_root_change() {
    let mut tree = linked(DEFAULTED);
    tree.visit("host", &shown(None, None), None, &options())
        .unwrap();
    assert!(renders(&tree, "host", "Label", "light"));
    tree.set_environment(roots(&[("mode", "dark")]), &options())
        .unwrap();
    assert!(renders(&tree, "host", "Label", "dark"));
    // A dispatch renders from the props the instance holds, and keeps what their defaults read.
    tap(&mut tree, "host", "Tap").unwrap();
    tree.set_environment(roots(&[("mode", "dim")]), &options())
        .unwrap();
    assert!(renders(&tree, "host", "Label", "dim"));
}

#[test]
fn a_prop_default_that_reads_the_environment_follows_a_new_place() {
    let mut tree = open(DEFAULTED);
    let output = rendered(&tree, "root");
    let env = field(find(&output, "Shown", None).unwrap(), "$env")
        .expect("an $env")
        .clone();
    tree.visit("host", &shown(None, None), None, &options())
        .unwrap();
    assert!(renders(&tree, "host", "Label", "light"));
    // The same descriptor under a new `$env`: what the default read differs there.
    tree.visit("host", &shown(Some(&env), None), None, &options())
        .unwrap();
    assert!(renders(&tree, "host", "Label", "dark"));
}

#[test]
fn a_prop_default_a_new_descriptor_falls_back_on_joins_the_record() {
    let mut tree = linked(DEFAULTED);
    tree.visit("host", &shown(None, Some("light")), None, &options())
        .unwrap();
    let held = rendered(&tree, "host");
    // The descriptor loses its `label`, whose default gives the same `light`: the node keeps its
    // render, and what the default read now counts.
    tree.visit("host", &shown(None, None), None, &options())
        .unwrap();
    assert!(Arc::ptr_eq(&held, &rendered(&tree, "host")));
    tree.set_environment(roots(&[("mode", "dark")]), &options())
        .unwrap();
    assert!(renders(&tree, "host", "Label", "dark"));
}

/// `locale` at the card's place is a formula that reads `mode`, which the body overrides, so what
/// a source the body evaluates finds for `locale` is not what a lookup at the place gives.
fn place_formula_tree(card: &str, region: &str) -> InstanceTree {
    let source = format!(
        "
environment mode: string = \"light\"
environment region: string = \"fixed\"
environment locale: string = \"x\"
environment loud: string = {{ env.mode + \"!\" + env.locale }}
component <Card extends Node /> = {{ {card} }}
component <Page /> = {{
  <Stack env.locale={{ if env.mode == \"dark\" {{ env.region }} else {{ \"fixed\" }} }}><Card /></Stack>
}}
let root() = {{ <Page /> }}
"
    );
    let start = roots(&[("region", region)]);
    let mut tree = InstanceTree::with_environment(program(&format!("{CONTROLS}{source}")), start);
    cards_pass(&mut tree, "root", "Card");
    tree
}

#[test]
fn a_place_formula_read_under_the_bodys_override_follows_what_the_formula_reads() {
    for (card, before, after) in [
        (
            "provide env.mode=\"dark\" { <Label Text={env.loud} /> }",
            "dark!fixed",
            "dark!us",
        ),
        (
            "provide env.mode=\"dark\" { <Label Text={env.locale} /> }",
            "fixed",
            "us",
        ),
    ] {
        let mut tree = place_formula_tree(card, "fixed");
        assert!(renders(&tree, "root/0", "Label", before), "{card}");
        tree.set_environment(roots(&[("region", "us")]), &options())
            .unwrap();
        cards_pass(&mut tree, "root", "Card");
        assert!(renders(&tree, "root/0", "Label", after), "{card}");
        let fresh = place_formula_tree(card, "us");
        assert_eq!(
            rendered(&tree, "root/0"),
            rendered(&fresh, "root/0"),
            "{card}"
        );
    }
}

#[test]
fn a_formula_the_body_provides_that_reads_its_own_value_follows_what_is_beneath_it() {
    let mut tree = linked(
        "
environment x: int = 1
component <Card extends Node /> = {
  <Stack>{ provide env.x={env.x + 1} { <Label Text={\"\" + env.x} /> } }</Stack>
}
component <Page /> = { <Stack><Card /><Stack env.x={5}><Card /></Stack></Stack> }
let root() = { <Page /> }
",
    );
    cards_pass(&mut tree, "root", "Card");
    assert!(renders(&tree, "root/0", "Label", "2"));
    assert!(renders(&tree, "root/1", "Label", "6"));
    tree.set_environment(
        nx_ir_runtime::Environment::root([("x", NxValue::Int(10))]),
        &options(),
    )
    .unwrap();
    assert!(renders(&tree, "root/0", "Label", "11"));
    assert!(renders(&tree, "root/1", "Label", "6"));
}

#[test]
fn a_field_the_body_provides_from_a_formula_follows_what_the_formula_reads_under_a_place_override()
{
    let mut tree = linked(
        "
type Colors = { accent:string tone:string }
environment locale: string = \"en\"
environment colors: Colors = { <Colors accent=\"a\" tone=\"t\" /> }
component <Card extends Node /> = {
  <Stack>{
    provide env.colors.accent={env.locale} { <Label Text={env.colors.accent + env.colors.tone} /> }
  }</Stack>
}
component <Page /> = { <Stack><Stack env.colors.tone=\"p\"><Card /></Stack></Stack> }
let root() = { <Page /> }
",
    );
    cards_pass(&mut tree, "root", "Card");
    assert!(renders(&tree, "root/0", "Label", "enp"));
    tree.set_environment(roots(&[("locale", "fr")]), &options())
        .unwrap();
    assert!(renders(&tree, "root/0", "Label", "frp"));
}

#[test]
fn a_place_formula_that_gives_the_same_value_stops_a_change() {
    let mut tree = linked(
        "
environment space: int = 1
environment gap: int = 0
component <Card extends Node /> = { <Label Text={\"\" + env.gap} /> }
component <Page /> = {
  <Stack><Stack env.gap={if env.space > 0 { 1 } else { 0 }}><Card /></Stack></Stack>
}
let root() = { <Page /> }
",
    );
    cards_pass(&mut tree, "root", "Card");
    tree.take_changes();
    let card = rendered(&tree, "root/0");
    assert!(renders(&tree, "root/0", "Label", "1"));
    // `gap` is still `1` at the card's place, so the override-supplied read holds.
    tree.set_environment(
        nx_ir_runtime::Environment::root([("space", NxValue::Int(5))]),
        &options(),
    )
    .unwrap();
    assert!(Arc::ptr_eq(&card, &rendered(&tree, "root/0")));
    assert!(tree.take_changes().is_empty());
    tree.set_environment(
        nx_ir_runtime::Environment::root([("space", NxValue::Int(0))]),
        &options(),
    )
    .unwrap();
    assert!(renders(&tree, "root/0", "Label", "0"));
}

#[test]
fn a_field_the_body_provides_from_a_kept_value_follows_it_under_a_place_override() {
    let mut tree = linked(
        "
type Colors = { accent:string tone:string }
environment locale: string = \"en\"
environment colors: Colors = { <Colors accent=\"a\" tone=\"t\" /> }
let accent: string = { env.locale + \"!\" }
component <Card extends Node /> = {
  <Stack>{
    provide env.colors.accent={accent} { <Label Text={env.colors.accent + env.colors.tone} /> }
  }</Stack>
}
component <Page /> = { <Stack><Stack env.colors.tone=\"p\"><Card /></Stack></Stack> }
let root() = { <Page /> }
",
    );
    cards_pass(&mut tree, "root", "Card");
    assert!(renders(&tree, "root/0", "Label", "en!p"));
    tree.set_environment(roots(&[("locale", "fr")]), &options())
        .unwrap();
    assert!(renders(&tree, "root/0", "Label", "fr!p"));
}

// ------------------------------------------------------------------------------------------------
// A handler runs in its creator's current environment with the overrides it captured
// ------------------------------------------------------------------------------------------------

/// `Box` renders its content inside an override of its own; `Page` puts a button that reads
/// `env.mode` in it, and binds a handler for `Card`'s emit on an element with `env.` attributes.
const HANDLER_PROVIDES: &str = "
environment mode: string = \"outer\"
component <Box extends Node content Children:Node+ /> = {
  <Stack>{ provide env.mode=\"box\" { Children } }</Stack>
}
component <Card extends Node emits { Logged { } } /> = {
  <Button Text=\"Log\" onTapped=<Card.Logged /> />
}
component <Page /> = {
  state { last:string = \"\" }
  <Stack>
    <Label Text={\"last \" + last} />
    { provide env.mode=\"page\" { <Box><Button Text=\"Inner\" onTapped=<State.Update last={env.mode} /> /></Box> } }
    <Card env.mode=\"card\" onLogged=<State.Update last={env.mode} /> />
  </Stack>
}
let root() = { <Page /> }
";

#[test]
fn a_handler_in_a_content_child_sees_the_provide_around_it_in_its_creator() {
    let mut tree = open(HANDLER_PROVIDES);
    visit_child(&mut tree, "root/box", "Box", "root");
    tap(&mut tree, "root/box", "Inner").unwrap();
    assert_eq!(state(&tree, "root"), json(r#"{ "last": "page" }"#));
}

#[test]
fn an_emit_reaches_the_handler_with_the_overrides_on_the_childs_element() {
    let mut tree = open(HANDLER_PROVIDES);
    visit_child(&mut tree, "root/card", "Card", "root");
    tap(&mut tree, "root/card", "Log").unwrap();
    assert_eq!(state(&tree, "root"), json(r#"{ "last": "card" }"#));
}

/// `App` places `Inner` under an override of `mode` from its state; `Inner`'s render reads no
/// environment value, and its handler, inside a provide of its own, reads `mode`.
const KEPT_PLACE: &str = "
environment mode: string = \"outer\"
environment gap: string = \"\"
component <Inner extends Node /> = {
  state { last:string = \"\" }
  <Stack>{ provide env.gap=\"g\" { <Button Text=\"Read\" onTapped=<State.Update last={env.mode + env.gap} /> /> } }</Stack>
}
component <App /> = {
  state { mode:string = \"a\" }
  <Stack>
    <Label Text={mode} />
    <Button Text=\"Switch\" onTapped=<State.Update mode=\"b\" /> />
    <Inner env.mode={mode} />
  </Stack>
}
let root() = { <App /> }
";

#[test]
fn a_kept_nodes_handlers_read_its_new_place() {
    let mut tree = open(KEPT_PLACE);
    visit_child(&mut tree, "root/inner", "Inner", "root");
    let held = rendered(&tree, "root/inner");
    let generation = generation(&tree, "root/inner");
    tap(&mut tree, "root", "Switch").unwrap();
    tree.begin();
    let root = evaluated(&tree, "root");
    tree.visit("root", &root, None, &options()).unwrap();
    visit_child(&mut tree, "root/inner", "Inner", "root");
    tree.finish();
    assert!(Arc::ptr_eq(&held, &rendered(&tree, "root/inner")));
    assert_eq!(generation, self::generation(&tree, "root/inner"));
    tap(&mut tree, "root/inner", "Read").unwrap();
    assert_eq!(state(&tree, "root/inner"), json(r#"{ "last": "bg" }"#));
}

/// `Quiet`'s render reads nothing from the environment; its handler reads a captured formula.
const QUIET_FORMULA: &str = "
environment space: int = 1
environment gap: int = 0
component <Quiet /> = {
  state { last:string = \"\" }
  <Stack>{ provide env.gap={env.space * 2} { <Button Text=\"Gap\" onTapped=<State.Update last={\"\" + env.gap} /> /> } }</Stack>
}
let root() = { <Quiet /> }
";

#[test]
fn a_root_change_reaches_a_captured_formula_without_a_render() {
    let mut tree = open(QUIET_FORMULA);
    let held = rendered(&tree, "root");
    tree.set_environment(
        nx_ir_runtime::Environment::root([("space", NxValue::Int(3))]),
        &options(),
    )
    .unwrap();
    assert!(Arc::ptr_eq(&held, &rendered(&tree, "root")));
    tap(&mut tree, "root", "Gap").unwrap();
    assert_eq!(state(&tree, "root"), json(r#"{ "last": "6" }"#));
}

/// `Frame` renders its content and reads nothing; `Page` puts two buttons in two frames inside
/// an override from its state, one whose handler reads `env.mode` and one whose handler does not.
const PROVIDED_FRAMES: &str = "
environment mode: string = \"outer\"
component <Frame extends Node content Children:Node+ /> = { <Stack>{Children}</Stack> }
component <Page /> = {
  state { mode:string = \"a\" count:int = 0 last:string = \"\" }
  <Stack>
    <Label Text={mode + \" \" + last} />
    <Button Text=\"Switch\" onTapped=<State.Update mode=\"b\" /> />
    {
      provide env.mode={mode} {
        <Frame><Button Text=\"More\" onTapped=<State.Update count={count + 1} /> /></Frame>
        <Frame><Button Text=\"Read\" onTapped=<State.Update last={env.mode} /> /></Frame>
      }
    }
  </Stack>
}
let root() = { <Page /> }
";

fn frames_pass(tree: &mut InstanceTree) {
    tree.begin();
    let root = evaluated(tree, "root");
    tree.visit("root", &root, None, &options()).unwrap();
    let output = rendered(tree, "root");
    let mut frames = Vec::new();
    collect(&output, "Frame", &mut frames);
    for (index, frame) in frames.iter().enumerate() {
        tree.visit(
            &format!("root/frame{index}"),
            frame,
            Some("root"),
            &options(),
        )
        .unwrap();
    }
    tree.finish();
}

#[test]
fn a_provide_whose_value_changes_makes_new_handlers_and_keeps_children_whose_handlers_read_nothing()
{
    let mut tree = open(PROVIDED_FRAMES);
    frames_pass(&mut tree);
    let (more, read) = (
        rendered(&tree, "root/frame0"),
        rendered(&tree, "root/frame1"),
    );
    tap(&mut tree, "root", "Switch").unwrap();
    frames_pass(&mut tree);
    // The handler that reads no environment compares equal, so its frame keeps its render; the
    // other captured the old mode, so its frame renders again with the new handler.
    assert!(Arc::ptr_eq(&more, &rendered(&tree, "root/frame0")));
    assert!(!Arc::ptr_eq(&read, &rendered(&tree, "root/frame1")));
    tap(&mut tree, "root/frame1", "Read").unwrap();
    assert!(renders(&tree, "root", "Label", "b b"));
}

// ------------------------------------------------------------------------------------------------
// Markup reads the environment of its place
// ------------------------------------------------------------------------------------------------

/// `Box` places its content inside an override of its own. The `Page` hands it a label that reads
/// `env.mode`, a label a helper function builds, a label in a record field, an icon component and
/// a button whose handler reads `env.mode`.
const PLACED: &str = "
environment mode: string = \"page\"
type Slot = { body: Node }
component <Box extends Node content children?:Node+ /> = {
  <Stack>{ provide env.mode=\"box\" { children } }</Stack>
}
component <Icon extends Node /> = { <Label Text={\"icon \" + env.mode} /> }
let made() = { <Label Text={\"made \" + env.mode} /> }
let slot() = { <Slot body=<Label Text={\"slot \" + env.mode} /> /> }
component <Page /> = {
  state { last:string = \"\" }
  <Box>
    <Label Text={env.mode} />
    {made()}
    {slot().body}
    <Icon />
    <Button Text={\"tap \" + env.mode} onTapped=<State.Update last={env.mode} /> />
    <Label Text={\"last \" + last} />
  </Box>
}
let root() = { <Page /> }
";

#[test]
fn markup_handed_to_a_component_reads_the_environment_of_its_place() {
    let mut tree = open(PLACED);
    visit_child(&mut tree, "root/box", "Box", "root");
    assert!(
        renders(&tree, "root/box", "Label", "box"),
        "{:?}",
        rendered(&tree, "root/box")
    );
    assert!(renders(&tree, "root/box", "Label", "made box"));
    assert!(renders(&tree, "root/box", "Label", "slot box"));
    assert!(renders(&tree, "root/box", "Button", "tap box"));
    // A component in that markup renders under the override too.
    visit_child(&mut tree, "root/box/icon", "Icon", "root/box");
    assert!(renders(&tree, "root/box/icon", "Label", "icon box"));
}

#[test]
fn a_handler_in_placed_markup_reads_the_environment_where_it_was_written() {
    let mut tree = open(PLACED);
    visit_child(&mut tree, "root/box", "Box", "root");
    tap(&mut tree, "root/box", "tap box").unwrap();
    assert_eq!(state(&tree, "root"), json(r#"{ "last": "page" }"#));
    // Tapped again after the page renders again and the box is visited again.
    let root = evaluated(&tree, "root");
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    visit_child(&mut tree, "root/box", "Box", "root");
    tree.finish();
    assert!(renders(&tree, "root/box", "Label", "last page"));
    tap(&mut tree, "root/box", "tap box").unwrap();
    assert_eq!(state(&tree, "root"), json(r#"{ "last": "page" }"#));
}

const PLACED_REACTIVE: &str = "
environment mode: string = \"page\"
component <Box extends Node content children?:Node+ /> = { <Stack>{children}</Stack> }
component <Page /> = {
  state { label:string = \"\" taps:int = 0 }
  <Stack>
    <Button Text=\"Set\" onTapped=<State.Update label=\"x\" /> />
    <Box>
      <Label Text={env.mode + label} />
      <Button Text={\"Tap \" + env.mode} onTapped=<State.Update taps={taps + 1} /> />
    </Box>
  </Stack>
}
let root() = { <Page /> }
";

fn placed_pass(tree: &mut InstanceTree) {
    let root = evaluated(tree, "root");
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    visit_child(tree, "root/box", "Box", "root");
    tree.finish();
}

#[test]
fn a_change_at_the_place_renders_the_placing_node_and_not_the_builder() {
    let mut tree = open(PLACED_REACTIVE);
    visit_child(&mut tree, "root/box", "Box", "root");
    assert!(renders(&tree, "root/box", "Label", "page"));
    let page = rendered(&tree, "root");
    tree.set_environment(
        nx_ir_runtime::Environment::root([("mode", NxValue::String("night".to_string()))]),
        &options(),
    )
    .unwrap();
    assert!(renders(&tree, "root/box", "Label", "night"));
    assert!(Arc::ptr_eq(&page, &rendered(&tree, "root")));
}

#[test]
fn a_captured_state_field_renders_the_builder_and_a_handler_only_one_does_not() {
    let mut tree = open(PLACED_REACTIVE);
    visit_child(&mut tree, "root/box", "Box", "root");
    // Only the handler beneath the markup reads `taps`: the page keeps its render.
    let page = rendered(&tree, "root");
    tap(&mut tree, "root/box", "Tap page").unwrap();
    assert_eq!(state(&tree, "root"), json(r#"{ "label": "", "taps": 1 }"#));
    assert!(Arc::ptr_eq(&page, &rendered(&tree, "root")));
    // The markup captures `label`: the page renders again, and so does the box it hands it to.
    tap(&mut tree, "root", "Set").unwrap();
    assert!(!Arc::ptr_eq(&page, &rendered(&tree, "root")));
    placed_pass(&mut tree);
    assert!(renders(&tree, "root/box", "Label", "pagex"));
}

const PLACED_HANDLER_ONLY: &str = "
environment mode: string = \"page\"
component <Box extends Node content children?:Node+ /> = { <Stack>{children}</Stack> }
component <Page /> = {
  state { count:int = 0 taps:int = 0 }
  <Stack>
    <Button Text={\"More \" + count} onTapped=<State.Update count={count + 1} /> />
    <Box>
      <Label Text={env.mode} />
      <Button Text={\"Tap \" + env.mode} onTapped=<State.Update taps={taps + 1} /> />
    </Box>
  </Stack>
}
let root() = { <Page /> }
";

/// Review RF34: formulas compare by computation, leaving out a state field only a handler beneath
/// the markup reads. The page renders again for `count`, and its new markup captures another
/// `taps`, yet the box keeps its render; the handler it holds still reads the current `taps`.
#[test]
fn a_formula_that_differs_only_in_a_handler_only_field_does_not_render_its_holder_again() {
    let mut tree = open(PLACED_HANDLER_ONLY);
    visit_child(&mut tree, "root/box", "Box", "root");
    tap(&mut tree, "root/box", "Tap page").unwrap();
    let page = rendered(&tree, "root");
    let boxed = rendered(&tree, "root/box");
    tap(&mut tree, "root", "More 0").unwrap();
    placed_pass(&mut tree);
    assert!(!Arc::ptr_eq(&page, &rendered(&tree, "root")));
    assert!(renders(&tree, "root", "Button", "More 1"));
    assert!(Arc::ptr_eq(&boxed, &rendered(&tree, "root/box")));
    tap(&mut tree, "root/box", "Tap page").unwrap();
    assert_eq!(state(&tree, "root"), json(r#"{ "count": 1, "taps": 2 }"#));
}

const PLACED_NESTED: &str = "
environment mode: string = \"page\"
component <Box extends Node content children?:Node+ /> = { <Stack>{children}</Stack> }
component <Sec extends Node depth:int content children?:Node+ /> = {
  state { n:int = 0 }
  <Stack>
    <Label Text={\"n \" + n} />
    {if depth > 0 {
      <Sec depth={depth - 1}><Button Text={\"Tap \" + env.mode} onTapped=<State.Update n={n + 1} /> /></Sec>
    } else {
      <Box>{children}</Box>
    }}
  </Stack>
}

let root() = { <Sec depth=1 /> }
";

/// Review RF29: a component that nests itself hands markup through its inner instance; the
/// handler in it runs against the outer instance, which built it.
#[test]
fn a_placed_handler_runs_against_the_node_that_built_it_not_one_of_its_type() {
    let mut tree = open(PLACED_NESTED);
    visit_child(&mut tree, "root/sec", "Sec", "root");
    visit_child(&mut tree, "root/sec/box", "Box", "root/sec");
    tap(&mut tree, "root/sec/box", "Tap page").unwrap();
    assert_eq!(state(&tree, "root"), json(r#"{ "n": 1 }"#));
    assert_eq!(state(&tree, "root/sec"), json(r#"{ "n": 0 }"#));
}

/// `PLACED_NESTED` with markup that shows `n`, so `n` is part of what the markup computes.
const PLACED_STALE: &str = "
environment mode: string = \"page\"
component <Box extends Node content children?:Node+ /> = { <Stack>{children}</Stack> }
component <Sec extends Node depth:int content children?:Node+ /> = {
  state { n:int = 0 }
  <Stack>
    {if depth > 0 {
      <Sec depth={depth - 1}><Button Text={\"Tap \" + env.mode + n} onTapped=<State.Update n={n + 1} /> /></Sec>
    } else {
      <Box>{children}</Box>
    }}
  </Stack>
}

let root() = { <Sec depth=1 /> }
";

/// Review RF29: a placed handler runs against the node whose render built its markup, which the
/// markup recorded, however that node's output has changed since. Two taps without a pass both
/// reach it, and so does one after a pass.
#[test]
fn a_placed_handler_runs_at_its_builder_after_the_builders_output_changes() {
    let mut tree = open(PLACED_STALE);
    visit_child(&mut tree, "root/sec", "Sec", "root");
    visit_child(&mut tree, "root/sec/box", "Box", "root/sec");
    tap(&mut tree, "root/sec/box", "Tap page0").unwrap();
    // The outer `Sec` rendered markup over `n = 1`; the inner one and the box still hold the old.
    tap(&mut tree, "root/sec/box", "Tap page0").unwrap();
    assert_eq!(state(&tree, "root"), json(r#"{ "n": 2 }"#));
    assert_eq!(state(&tree, "root/sec"), json(r#"{ "n": 0 }"#));
    let root = evaluated(&tree, "root");
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    visit_child(&mut tree, "root/sec", "Sec", "root");
    visit_child(&mut tree, "root/sec/box", "Box", "root/sec");
    tree.finish();
    tap(&mut tree, "root/sec/box", "Tap page2").unwrap();
    assert_eq!(state(&tree, "root"), json(r#"{ "n": 3 }"#));
    assert_eq!(state(&tree, "root/sec"), json(r#"{ "n": 0 }"#));
}

/// Review RF29: the builder is the node whose render captured the markup, not the farthest node
/// of its type above the holder. With three `Sec`s the middle one builds the button.
#[test]
fn a_placed_handler_runs_at_the_middle_builder_of_three() {
    let source = PLACED_NESTED.replace("<Sec depth=1 />", "<Sec depth=2 />");
    let mut tree = open(&source);
    visit_child(&mut tree, "root/sec", "Sec", "root");
    visit_child(&mut tree, "root/sec/sec", "Sec", "root/sec");
    visit_child(&mut tree, "root/sec/sec/box", "Box", "root/sec/sec");
    tap(&mut tree, "root/sec/sec/box", "Tap page").unwrap();
    assert_eq!(state(&tree, "root"), json(r#"{ "n": 0 }"#));
    assert_eq!(state(&tree, "root/sec"), json(r#"{ "n": 1 }"#));
    assert_eq!(state(&tree, "root/sec/sec"), json(r#"{ "n": 0 }"#));
}

/// `PLACED_NESTED` where each nested `Sec` hands on the children it was given beside a button of
/// its own: the `Box` holds two equal buttons, built by two different `Sec`s.
const PLACED_TWO_BUILDERS: &str = "
environment mode: string = \"page\"
component <Box extends Node content children?:Node+ /> = { <Stack>{children}</Stack> }
component <Sec extends Node depth:int content children?:Node+ /> = {
  state { n:int = 0 }
  <Stack>
    <Label Text={\"n \" + n} />
    {if depth > 0 {
      <Sec depth={depth - 1}>{children}<Button Text={\"Tap \" + env.mode} onTapped=<State.Update n={n + 1} /> /></Sec>
    } else {
      <Box>{children}</Box>
    }}
  </Stack>
}

let root() = { <Sec depth=2 /> }
";

/// The tokens of the buttons in the `Box` at `key`, in output order.
fn button_tokens(tree: &InstanceTree, key: &str) -> Vec<String> {
    fn walk(value: &NxValue, found: &mut Vec<String>) {
        match value {
            NxValue::Array(items) => items.iter().for_each(|item| walk(item, found)),
            NxValue::Record {
                type_name,
                properties,
            } => {
                if type_name.as_deref() == Some("Button") {
                    if let Some(NxValue::Record { properties, .. }) = properties.get("onTapped") {
                        if let Some(NxValue::String(token)) = properties.get("token") {
                            found.push(token.clone());
                        }
                    }
                }
                properties.values().for_each(|value| walk(value, found));
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    walk(&rendered(tree, key), &mut found);
    found
}

/// Review RF40: two equal formulas of different builders in one output each run their handlers
/// at their own builder. The first button in the `Box` is the outer `Sec`'s, the second the
/// middle one's.
#[test]
fn two_equal_placed_formulas_of_different_builders_each_run_at_their_own() {
    let mut tree = open(PLACED_TWO_BUILDERS);
    visit_child(&mut tree, "root/sec", "Sec", "root");
    visit_child(&mut tree, "root/sec/sec", "Sec", "root/sec");
    visit_child(&mut tree, "root/sec/sec/box", "Box", "root/sec/sec");
    let tokens = button_tokens(&tree, "root/sec/sec/box");
    assert_eq!(tokens.len(), 2, "{tokens:?}");
    tree.dispatch("root/sec/sec/box", &tokens[1], tapped(), &options())
        .unwrap();
    assert_eq!(state(&tree, "root"), json(r#"{ "n": 0 }"#));
    assert_eq!(state(&tree, "root/sec"), json(r#"{ "n": 1 }"#));
    tree.dispatch("root/sec/sec/box", &tokens[0], tapped(), &options())
        .unwrap();
    assert_eq!(state(&tree, "root"), json(r#"{ "n": 1 }"#));
    assert_eq!(state(&tree, "root/sec"), json(r#"{ "n": 1 }"#));
    assert_eq!(state(&tree, "root/sec/sec"), json(r#"{ "n": 0 }"#));
}

/// A `Sec` that renders a nested `Sec` holding a button of its own and, beside it, a `Box` holding
/// the children it was given: the `Box`es under the outer and the middle `Sec` hold equal buttons
/// that different `Sec`s built. `{first}` and `{second}` order the two siblings.
const PLACED_SIBLINGS: &str = "
environment mode: string = \"page\"
component <Box extends Node content children?:Node+ /> = { <Stack>{children}</Stack> }
component <Sec extends Node depth:int content children?:Node+ /> = {
  state { n:int = 0 }
  <Stack>
    {if depth > 0 {
      <Stack>{first}{second}</Stack>
    } else {
      <Box>{children}</Box>
    }}
  </Stack>
}

let root() = { <Sec depth=2 /> }
";

fn placed_siblings(box_first: bool) -> String {
    let sec = "<Sec depth={depth - 1}><Button Text={\"Tap \" + env.mode} onTapped=<State.Update n={n + 1} /> /></Sec>";
    let boxed = "<Box>{children}</Box>";
    let (first, second) = if box_first {
        (boxed, sec)
    } else {
        (sec, boxed)
    };
    PLACED_SIBLINGS
        .replace("{first}", first)
        .replace("{second}", second)
}

/// Visits the `PLACED_SIBLINGS` tree, each nested `Sec` before the `Box` beside it.
fn visit_siblings(tree: &mut InstanceTree) {
    visit_child(tree, "root/sec", "Sec", "root");
    visit_child(tree, "root/sec/sec", "Sec", "root/sec");
    visit_child(tree, "root/sec/sec/box", "Box", "root/sec/sec");
    visit_child(tree, "root/sec/box", "Box", "root/sec");
    visit_child(tree, "root/box", "Box", "root");
}

/// Review RF42: the `Box` beside the inner `Sec` holds the outer `Sec`'s button, and the inner
/// `Sec`'s `Box` the middle one's; each tap runs at its own builder, also after an environment
/// change renders the boxes again and nothing else.
#[test]
fn equal_placed_formulas_in_sibling_descriptors_keep_their_builders_after_an_environment_change() {
    let source = placed_siblings(false);
    let mut tree = open(&source);
    visit_siblings(&mut tree);
    tree.set_environment(
        nx_ir_runtime::Environment::root([("mode", NxValue::String("night".to_string()))]),
        &options(),
    )
    .unwrap();
    assert!(renders(&tree, "root/sec/box", "Button", "Tap night"));
    tap(&mut tree, "root/sec/box", "Tap night").unwrap();
    assert_eq!(state(&tree, "root"), json(r#"{ "n": 1 }"#));
    assert_eq!(state(&tree, "root/sec"), json(r#"{ "n": 0 }"#));
    tap(&mut tree, "root/sec/sec/box", "Tap night").unwrap();
    assert_eq!(state(&tree, "root"), json(r#"{ "n": 1 }"#));
    assert_eq!(state(&tree, "root/sec"), json(r#"{ "n": 1 }"#));
}

/// Review RF42: with the `Box` written before the nested `Sec` and visited after it, each tap
/// still runs at its own builder: the builder does not depend on the order of the visits.
#[test]
fn equal_placed_formulas_in_sibling_descriptors_keep_their_builders_whatever_the_visit_order() {
    let source = placed_siblings(true);
    let mut tree = open(&source);
    visit_siblings(&mut tree);
    tap(&mut tree, "root/sec/box", "Tap page").unwrap();
    assert_eq!(state(&tree, "root"), json(r#"{ "n": 1 }"#));
    assert_eq!(state(&tree, "root/sec"), json(r#"{ "n": 0 }"#));
    tap(&mut tree, "root/sec/sec/box", "Tap page").unwrap();
    assert_eq!(state(&tree, "root"), json(r#"{ "n": 1 }"#));
    assert_eq!(state(&tree, "root/sec"), json(r#"{ "n": 1 }"#));
}

/// The token a placed formula carries names it in one render of the node above: a token that
/// names none, as one from another render does, is refused as a handler's token is.
#[test]
fn a_placed_formulas_token_that_names_no_formula_of_the_render_above_is_refused() {
    let source = placed_siblings(false);
    let mut tree = open(&source);
    visit_siblings(&mut tree);
    let descriptor = find(&rendered(&tree, "root/sec"), "Box", None)
        .unwrap()
        .clone();
    let text = serde_json::to_string(&descriptor).unwrap();
    let token = text
        .split("\"token\":\"")
        .find(|part| part.starts_with('c'))
        .and_then(|part| part.split('"').next())
        .unwrap_or_else(|| panic!("no formula token: {text}"))
        .to_string();
    let stale: NxValue =
        serde_json::from_str(&text.replace(&token, &format!("c999{}", &token[1..]))).unwrap();
    // A new node at the place enters the descriptor.
    assert!(tree.remove("root/sec/box"));
    let error = tree
        .visit("root/sec/box", &stale, Some("root/sec"), &options())
        .unwrap_err();
    assert_eq!(error.diagnostics[0].code, "nx-ir-handler-token", "{error}");
    // The descriptor as rendered enters.
    tree.visit("root/sec/box", &descriptor, Some("root/sec"), &options())
        .unwrap();
}

/// A counter whose button, placed in a `Box`, reads the environment, so the button is a markup
/// formula the counter builds and the box runs.
const PLACED_COUNTER: &str = "
environment mode: string = \"page\"
component <Box extends Node content children?:Node+ /> = { <Stack>{children}</Stack> }
component <Counter /> = {
  state { n:int = 0 }
  <Box><Button Text={env.mode + \" \" + n} onTapped=<State.Update n={n + 1} /> /></Box>
}
let root() = { <Counter /> }
";

/// Review RF39: markup that shows the builder's state changes with every tap, and the holder
/// keeps the earlier markup until a pass. Each tap still runs at the builder.
#[test]
fn a_placed_counter_that_shows_its_count_takes_two_taps_without_a_pass() {
    let mut tree = open(PLACED_COUNTER);
    visit_child(&mut tree, "root/box", "Box", "root");
    tap(&mut tree, "root/box", "page 0").unwrap();
    tap(&mut tree, "root/box", "page 0").unwrap();
    assert_eq!(state(&tree, "root"), json(r#"{ "n": 2 }"#));
    let root = evaluated(&tree, "root");
    tree.begin();
    tree.visit("root", &root, None, &options()).unwrap();
    visit_child(&mut tree, "root/box", "Box", "root");
    tree.finish();
    assert!(renders(&tree, "root/box", "Button", "page 2"));
    tap(&mut tree, "root/box", "page 2").unwrap();
    assert_eq!(state(&tree, "root"), json(r#"{ "n": 3 }"#));
}

/// Review RF29: the node a formula and a handler record stays out of the host form, and a
/// stored instance keeps it.
#[test]
fn a_recorded_builder_stays_out_of_the_host_form_and_is_kept_when_stored() {
    let mut tree = open(PLACED_COUNTER);
    visit_child(&mut tree, "root/box", "Box", "root");
    for key in ["root", "root/box"] {
        let text = rendered(&tree, key).to_json_string().unwrap();
        assert!(
            !text.contains("builder") && !text.contains("note"),
            "{text}"
        );
    }
    let instance = tree.instance("root/box").unwrap();
    let stored = serde_json::to_string(instance).unwrap();
    assert!(stored.contains("\"builder\""), "{stored}");
    let restored = tree
        .program()
        .restore_component_instance(&mut serde_json::Deserializer::from_str(&stored))
        .unwrap();
    let again = serde_json::to_string(&restored).unwrap();
    assert_eq!(again, stored);
}

const PLACED_UNOWNED: &str = "
environment mode: string = \"page\"
component <Box extends Node content children?:Node+ /> = { <Stack>{children}</Stack> }
let tapper() = { <Button Text={\"Free \" + env.mode} onTapped=<Page.Saved mode={env.mode} /> /> }
component <Page emits { Saved { mode: string } } /> = { <Box>{tapper()}</Box> }
let held() = { <Box>{tapper()}</Box> }
component <Outer extends Node content children?:Node+ /> = { <Box>{children}</Box> }
let outer() = { <Outer>{tapper()}</Outer> }
let root() = { <Page /> }
";

/// Review RF29: a handler written in a module-level function has no owning component; one a run
/// makes still belongs to the node that built the markup, whose dispatch hands its action to the
/// host.
#[test]
fn an_unowned_placed_handler_runs_at_the_builder_and_its_action_reaches_the_host() {
    let mut tree = open(PLACED_UNOWNED);
    visit_child(&mut tree, "root/box", "Box", "root");
    let effects = tap(&mut tree, "root/box", "Free page").unwrap();
    assert_eq!(effects.len(), 1, "{effects:?}");
    assert_eq!(effects[0].key, "root");
    assert_eq!(type_of(&effects[0].action), Some("Page.Saved"));
}

/// Review RF29: markup the host hands a node it visits directly has no builder in the tree; the
/// node it was handed to, the farthest holder, runs its handlers.
#[test]
fn a_host_supplied_placed_handler_runs_at_the_node_the_host_gave_it_to() {
    let mut tree = linked(PLACED_UNOWNED);
    let held = evaluated(&tree, "held");
    tree.begin();
    tree.visit("root", &held, None, &options()).unwrap();
    tree.finish();
    let effects = tap(&mut tree, "root", "Free page").unwrap();
    assert_eq!(effects.len(), 1, "{effects:?}");
    assert_eq!(effects[0].key, "root");
}

/// Review RF29: markup the host hands a node that hands it on runs its handlers at that node, the
/// farthest holder, not at the node that places it.
#[test]
fn a_host_supplied_placed_handler_handed_on_runs_at_the_farthest_holder() {
    let mut tree = linked(PLACED_UNOWNED);
    let outer = evaluated(&tree, "outer");
    tree.begin();
    tree.visit("root", &outer, None, &options()).unwrap();
    visit_child(&mut tree, "root/box", "Box", "root");
    tree.finish();
    let effects = tap(&mut tree, "root/box", "Free page").unwrap();
    assert_eq!(effects.len(), 1, "{effects:?}");
    assert_eq!(effects[0].key, "root");
}
