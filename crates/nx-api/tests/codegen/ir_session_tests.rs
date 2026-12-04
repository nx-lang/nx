//! The template engine's build path against NX source: each test compiles a small program, links
//! it and renders a root through `Program::render_once` and `Session::start`.
//!
//! <para>The tests are the build scenarios of the `reactive-runtime` capability: a root rendered
//! once equals what a mirror reads from the first batch, an authored component is replaced by
//! its output, a fragment is evaluated only where it is placed or forced, the environment
//! reaches a component by its place, and the guards stop a build that does not end.</para>

use crate::ir_runtime_tests::{json, program};
use nx_ir_runtime::{
    Environment, Limit, NxIrRuntimeError, PreparedModule, Program, Session, SessionOptions,
};
use nx_value::NxValue;
use nx_value_stream::HostMirror;
use std::collections::BTreeMap;

fn arguments(text: &str) -> BTreeMap<String, NxValue> {
    match json(text) {
        NxValue::Record { properties, .. } => properties,
        other => panic!("expected an object, got {other:?}"),
    }
}

fn as_json(value: &NxValue) -> serde_json::Value {
    serde_json::from_str(&value.to_json_string().expect("json")).expect("json")
}

/// Renders a root once and through a session, checks that the two agree, and returns the value.
fn render(program: &Program, root: &str, args: &str) -> serde_json::Value {
    render_under(program, root, args, &SessionOptions::default()).expect("the root renders")
}

fn render_under(
    program: &Program,
    root: &str,
    args: &str,
    options: &SessionOptions,
) -> Result<serde_json::Value, NxIrRuntimeError> {
    let args = arguments(args);
    let once = program.render_once_reported(root, &args, Environment::default(), options);
    let started = Session::start(program, root, &args, Environment::default(), options);
    match (once, started) {
        (Ok(once), Ok((session, batch))) => {
            let mut mirror = HostMirror::new();
            mirror.apply(&batch).expect("the mirror applies the batch");
            assert_eq!(once.value, mirror.read_value());
            assert_eq!(once.fuel, session.fuel_spent());
            assert_eq!(mirror.live_nodes() as u64, session.live_nodes());
            assert_eq!(session.next_sequence(), 1);
            Ok(as_json(&once.value))
        }
        (Err(once), Err(started)) => {
            assert_eq!(once.to_string(), started.to_string());
            Err(started)
        }
        (once, started) => panic!(
            "render_once and start disagree: {:?} and {:?}",
            once.map(|rendered| rendered.value),
            started.map(|_| ())
        ),
    }
}

fn limit(error: &NxIrRuntimeError) -> Limit {
    let diagnostic = &error.diagnostics[0];
    assert_eq!(diagnostic.code, "nx-ir-resource-limit", "{error}");
    diagnostic.limit.expect("a limit")
}

fn expect(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap_or_else(|error| panic!("{text}: {error}"))
}

#[test]
fn an_authored_component_is_replaced_by_its_output() {
    let program = program(
        r#"
component <Card title:string /> = { <div class="card">{title}</div> }
let page() = <section><Card title="Hi" /></section>
"#,
    );
    assert_eq!(
        render(&program, "page", "{}"),
        expect(
            r#"{ "$type": "section", "content": { "$type": "div", "class": "card", "content": "Hi" } }"#
        )
    );
}

#[test]
fn a_component_root_takes_its_arguments_by_name_and_its_state_from_its_defaults() {
    let program = program(
        r#"
component <Counter step:int = 1 /> = {
  state { count:int = {step * 10} }
  <p class="count">{count}</p>
}
"#,
    );
    assert_eq!(
        render(&program, "Counter", r#"{ "step": 4 }"#),
        expect(r#"{ "$type": "p", "class": "count", "content": 40 }"#)
    );
    assert_eq!(
        render(&program, "Counter", "{}"),
        expect(r#"{ "$type": "p", "class": "count", "content": 10 }"#)
    );
}

#[test]
fn a_root_that_is_no_entrypoint_is_refused() {
    let program = program("let page() = <p />");
    let error = render_under(&program, "missing", "{}", &SessionOptions::default())
        .expect_err("no such root");
    assert_eq!(error.diagnostics[0].code, "nx-ir-missing-entrypoint");
}

#[test]
fn a_fragment_that_is_dropped_is_not_evaluated() {
    let program = program(
        r#"
let zero = 0
let dropped() = <ul>{if false { <li value={1 / zero} /> }}<li value=2 /></ul>
let other(item: object, n: int) = { n }
let unplaced() = <p>{other(<li value={1 / zero} />, 3)}</p>
let placed() = <ul><li value={1 / zero} /></ul>
"#,
    );
    assert_eq!(
        render(&program, "dropped", "{}"),
        expect(r#"{ "$type": "ul", "content": { "$type": "li", "value": 2 } }"#)
    );
    assert_eq!(
        render(&program, "unplaced", "{}"),
        expect(r#"{ "$type": "p", "content": 3 }"#)
    );
    assert!(render_under(&program, "placed", "{}", &SessionOptions::default()).is_err());
}

#[test]
fn a_member_read_forces_a_fragment() {
    let program = program(
        r#"
type Item = { label:string }
let pick(item: Item) = { item }
let read(name: string) = <p>{pick(<Item label={name} />).label}</p>
let made(name: string) = <b>{name}</b>
let same(name: string) = { made(name) == made(name) }
"#,
    );
    assert_eq!(
        render(&program, "read", r#"{ "name": "n" }"#),
        expect(r#"{ "$type": "p", "content": "n" }"#)
    );
    assert_eq!(
        render(&program, "same", r#"{ "name": "n" }"#),
        expect("true")
    );
}

#[test]
fn a_function_that_returns_a_fragment_is_instantiated_where_it_is_placed() {
    let program = program(
        r#"
let row(n: int, on: boolean) = <tr class={if on { "danger" } else { "" }}><td>{n}</td></tr>
let page() = <table>{for n in 1..=3 { row(n, n == 2) }}</table>
"#,
    );
    assert_eq!(
        render(&program, "page", "{}"),
        expect(
            r#"{ "$type": "table", "content": [
                { "$type": "tr", "class": "", "content": { "$type": "td", "content": 1 } },
                { "$type": "tr", "class": "danger", "content": { "$type": "td", "content": 2 } },
                { "$type": "tr", "class": "", "content": { "$type": "td", "content": 3 } } ] }"#
        )
    );
    // Three instances of one template: the batch defines it once.
    let (_, batch) = Session::start(
        &program,
        "page",
        &BTreeMap::new(),
        Environment::default(),
        &SessionOptions::default(),
    )
    .expect("starts");
    let decoded = nx_value_stream::decode_batch(&batch).expect("a batch");
    assert_eq!(decoded.templates.len(), 2);
    assert_eq!(decoded.ops.len(), 5, "three rows, the table and the root");
}

#[test]
fn content_reads_the_environment_it_was_written_in_and_a_component_the_one_of_its_place() {
    let program = program(
        r#"
environment mode: string = "light"
component <Leaf /> = { <i>{env.mode}</i> }
component <Box content body:object+ /> = { <div>{provide env.mode="box" { body }}</div> }
let page() = { provide env.mode="page" { <Box><b>{env.mode}</b><Leaf /></Box> } }
"#,
    );
    assert_eq!(
        render(&program, "page", "{}"),
        expect(
            r#"{ "$type": "div", "content": [
                { "$type": "b", "content": "page" },
                { "$type": "i", "content": "box" } ] }"#
        )
    );
}

#[test]
fn a_descriptor_inside_data_is_rendered_where_the_data_is_placed() {
    let program = program(
        r#"
type Tab = { title:string body:object }
component <Editor /> = { <textarea /> }
let tab(title: string, body: object) = <Tab title={title} body={body} />
let page() = <main>{tab("One", <Editor />)}</main>
"#,
    );
    assert_eq!(
        render(&program, "page", "{}"),
        expect(
            r#"{ "$type": "main", "content":
                { "$type": "Tab", "title": "One", "body": { "$type": "textarea" } } }"#
        )
    );
}

#[test]
fn a_function_that_renders_itself_ends_at_a_guard() {
    // Whichever guard the options reach first stops it. An unoptimized build uses more stack for
    // each level than the default budget has for 500, so the depth is tested with room to spare.
    let error = std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(|| {
            let program = program("let Tree(n: int) = <div>{Tree(n + 1)}</div>");
            let roomy = SessionOptions {
                max_stack_bytes: 128 << 20,
                ..SessionOptions::default()
            };
            render_under(&program, "Tree", r#"{ "n": 0 }"#, &roomy)
                .expect_err("the build does not end")
        })
        .expect("a thread")
        .join()
        .expect("the build fails");
    assert_eq!(limit(&error).name, "maxInstanceDepth");
    assert_eq!(limit(&error).value, Some(500));
    let program = program("let Tree(n: int) = <div>{Tree(n + 1)}</div>");
    let fuel = SessionOptions {
        max_fuel: 50,
        ..SessionOptions::default()
    };
    let error =
        render_under(&program, "Tree", r#"{ "n": 0 }"#, &fuel).expect_err("the build does not end");
    assert_eq!(limit(&error).name, "maxFuel");
    assert_eq!(limit(&error).value, Some(50));
    let error = render_under(
        &program,
        "Tree",
        r#"{ "n": 0 }"#,
        &SessionOptions::default(),
    )
    .expect_err("the build does not end");
    assert!(
        ["maxInstanceDepth", "maxStackBytes"].contains(&limit(&error).name),
        "{error}"
    );
}

/// The stack a build may use is measured from the start of the host's call, so a host with a
/// small stack that says so gets a diagnostic and not an overflow.
#[test]
fn a_function_that_renders_itself_ends_at_the_stack_budget_of_a_small_stack() {
    let program = program("let Tree(n: int) = <div>{Tree(n + 1)}</div>");
    let error = std::thread::Builder::new()
        .stack_size(512 << 10)
        .spawn(move || {
            let options = SessionOptions {
                max_stack_bytes: 128 << 10,
                max_instance_depth: 1_000_000,
                max_fuel: u64::MAX,
                max_live_nodes: u64::MAX,
                ..SessionOptions::default()
            };
            Session::start(
                &program,
                "Tree",
                &arguments(r#"{ "n": 0 }"#),
                Environment::default(),
                &options,
            )
            .map(|_| ())
            .expect_err("the build does not end")
        })
        .expect("a thread")
        .join()
        .expect("the build fails and does not overflow");
    assert_eq!(limit(&error).name, "maxStackBytes");
    assert_eq!(limit(&error).value, Some(128 << 10));
}

#[test]
fn a_loop_that_does_not_end_stops_at_the_fuel() {
    let program = program("let page(n: int) = <ul>{for i in 0..n { <li /> }}</ul>");
    let options = SessionOptions {
        max_range_length: 1_000_000_000,
        ..SessionOptions::default()
    };
    let error = render_under(&program, "page", r#"{ "n": 100000000 }"#, &options)
        .expect_err("the loop is stopped");
    assert_eq!(limit(&error).name, "maxFuel");
    assert_eq!(limit(&error).value, Some(10_000_000));
}

#[test]
fn an_output_cap_stops_a_build() {
    let program = program("let page(n: int) = <ul>{for i in 0..n { <li /> }}</ul>");
    let nodes = SessionOptions {
        max_live_nodes: 10,
        ..SessionOptions::default()
    };
    let error = render_under(&program, "page", r#"{ "n": 10 }"#, &nodes).expect_err("eleven nodes");
    assert_eq!(limit(&error).name, "maxLiveNodes");
    assert!(render_under(&program, "page", r#"{ "n": 9 }"#, &nodes).is_ok());
    let cells = SessionOptions {
        max_batch_cells: 40,
        ..SessionOptions::default()
    };
    let error =
        render_under(&program, "page", r#"{ "n": 10 }"#, &cells).expect_err("a large batch");
    assert_eq!(limit(&error).name, "maxBatchCells");
}

#[test]
fn nested_components_end_at_the_component_depth() {
    let program = program(
        r#"
component <Nest n:int /> = { <div>{if n > 0 { <Nest n={n - 1} /> }}</div> }
let page(n: int) = <Nest n={n} />
"#,
    );
    let options = SessionOptions {
        max_component_depth: 5,
        ..SessionOptions::default()
    };
    assert!(render_under(&program, "page", r#"{ "n": 4 }"#, &options).is_ok());
    let error = render_under(&program, "page", r#"{ "n": 5 }"#, &options).expect_err("six levels");
    assert_eq!(limit(&error).name, "maxComponentDepth");
}

#[test]
fn an_svg_subtree_is_typed_in_its_namespace() {
    let program = program(r#"let page() = <div><svg><a /></svg><a /></div>"#);
    let (_, batch) = Session::start(
        &program,
        "page",
        &BTreeMap::new(),
        Environment::default(),
        &SessionOptions::default(),
    )
    .expect("starts");
    let mut mirror = HostMirror::new();
    mirror.apply(&batch).expect("applies");
    let tagged = mirror.read_tagged().to_string();
    assert!(
        tagged.contains(r#"{"element":"a","fields":{},"ns":1}"#),
        "{tagged}"
    );
    assert!(
        tagged.contains(r#"{"element":"a","fields":{},"ns":0}"#),
        "{tagged}"
    );
}

#[test]
fn an_image_without_templates_is_refused() {
    let source = "let page() = <p />";
    let artifact = nx_api::build_program_artifact_from_source(
        source,
        "main.nx",
        &nx_api::ProgramBuildContext::empty(),
    )
    .expect("program artifact");
    let images = nx_codegen::emit_nx_ir(
        &artifact,
        &nx_codegen::NxIrEmitOptions {
            modules: Some(Vec::new()),
            debug: false,
        },
    )
    .expect("nx ir");
    let mut modules: BTreeMap<String, PreparedModule> = BTreeMap::new();
    for image in images {
        let mut model = nx_ir::NxIrImage::open(&image.bytes)
            .expect("opens")
            .to_artifact();
        if image.identity == "main.nx" {
            model.templates = None;
        }
        let bytes = nx_ir::write_nx_ir_image(&model).expect("an image");
        modules.insert(
            image.identity,
            PreparedModule::prepare(bytes).expect("prepares"),
        );
    }
    let program = Program::link(
        &modules["main.nx"],
        |identity| modules.get(identity).cloned(),
        &nx_ir_runtime::LinkOptions::default(),
    )
    .expect("links");
    // The image still evaluates.
    assert!(program
        .evaluate_function("page", &[], &nx_ir_runtime::RuntimeOptions::default())
        .is_ok());
    let error = render_under(&program, "page", "{}", &SessionOptions::default())
        .expect_err("no templates section");
    assert_eq!(error.diagnostics[0].code, "nx-ir-templates");
    assert!(error.to_string().contains("main.nx"), "{error}");
}
