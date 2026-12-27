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
fn markup_reads_the_environment_of_its_place() {
    // `Box` places its content under its own provide. Every piece of markup `page` hands it reads
    // "box" there, however it was written: between the tags, as a top-level `let`, as a helper
    // function's result or in a record's field. A component reads its place as it always did.
    let program = program(
        r#"
environment mode: string = "light"
type Slot = { body: object }
component <Leaf /> = { <i>{env.mode}</i> }
component <Box content body:object+ /> = { <div>{provide env.mode="box" { body }}</div> }
let named = <u>{env.mode}</u>
let helper() = <s>{env.mode}</s>
let slot() = <Slot body=<em>{env.mode}</em> />
let page() = { provide env.mode="page" { <Box><b>{env.mode}</b><Leaf /></Box> } }
let pieces() = { provide env.mode="page" { <Box>{named}{helper()}{slot().body}</Box> } }
let text() = { provide env.mode="page" { <Box>{env.mode}<b>{env.mode}</b></Box> } }
let choice() = {
  provide env.mode="page" { <Box>{if env.mode == "page" { <b /> } else { <i /> }}</Box> }
}
"#,
    );
    let read = |tag: &str, mode: &str| serde_json::json!({ "$type": tag, "content": mode });
    assert_eq!(
        render(&program, "page", "{}"),
        serde_json::json!({ "$type": "div", "content": [read("b", "box"), read("i", "box")] })
    );
    assert_eq!(
        render(&program, "pieces", "{}"),
        serde_json::json!({ "$type": "div", "content": [
            read("u", "box"), read("s", "box"), read("em", "box")] })
    );
    // Text and a choice written in a component use's content are not markup: they are computed
    // where the use is, and only the markup the choice yields is placed.
    assert_eq!(
        render(&program, "text", "{}"),
        serde_json::json!({ "$type": "div", "content": ["page", read("b", "box")] })
    );
    assert_eq!(
        render(&program, "choice", "{}"),
        serde_json::json!({ "$type": "div", "content": { "$type": "b" } })
    );
}

#[test]
fn a_fragment_passes_through_the_overrides_of_every_body_on_its_way() {
    // The environment of a place is the placing instance's, with the provide scopes around the
    // position inside it: `Inner` is placed by `Outer` under "outer" and places its content
    // under "inner", so the content reads "inner", and `tone`, which only `Outer` sets, "outer".
    let program = program(
        r#"
environment mode: string = "light"
environment tone: string = "plain"
component <Inner content body:object+ /> = { <p>{provide env.mode="inner" { body }}</p> }
component <Outer content body:object+ /> = {
  provide env with { mode="outer" tone="outer" } { <Inner>{body}</Inner> }
}
let page() = { provide env.mode="page" { <Outer><b class={env.tone}>{env.mode}</b></Outer> } }
"#,
    );
    assert_eq!(
        render(&program, "page", "{}"),
        expect(
            r#"{ "$type": "p", "content":
                { "$type": "b", "class": "outer", "content": "inner" } }"#
        )
    );
}

#[test]
fn a_record_that_holds_markup_is_data_computed_where_it_is_written() {
    // A record is data: its own fields are computed where it is written, under "page", and only
    // the markup it holds reads the place.
    let program = program(
        r#"
environment mode: string = "light"
type Tab = { title:string body:object }
external component <Frame content children:object+ />
let tab() = <Tab title={env.mode} body=<b>{env.mode}</b> />
let inBox(tab: Tab) = { provide env.mode="box" { <Frame>{tab}</Frame> } }
let page() = { provide env.mode="page" { inBox(tab()) } }
"#,
    );
    assert_eq!(
        render(&program, "page", "{}"),
        expect(
            r#"{ "$type": "Frame", "children": [
                { "$type": "Tab", "title": "page", "body": { "$type": "b", "content": "box" } } ] }"#
        )
    );
    assert_eq!(render(&program, "page", "{}"), evaluated(&program, "page"));
}

#[test]
fn an_operation_that_reads_markup_runs_it_where_the_operation_is() {
    // `==` runs the markup in the environment of the comparison; a pattern that tests no fields
    // and a count answer from the markup as it is, so the failing hole never runs.
    let program = program(
        r#"
environment mode: string = "light"
external component <Label text:string />
let same(piece: Label) = { provide env.mode="dark" { piece == <Label text="dark" /> } }
let equal() = <p>{same(<Label text={env.mode} />)}</p>
let failing(n: int) = <b class={env.mode} size={10 / n} />
let present(piece?: object) = { if piece is { {} => "none" else => "some" } }
let untested() = <p>{present(failing(0))}</p>
"#,
    );
    let said = |content: serde_json::Value| serde_json::json!({ "$type": "p", "content": content });
    assert_eq!(render(&program, "equal", "{}"), said(true.into()));
    assert_eq!(render(&program, "untested", "{}"), said("some".into()));
    for root in ["equal", "untested"] {
        assert_eq!(render(&program, root, "{}"), evaluated(&program, root));
    }
}

#[test]
fn a_record_intrinsic_copies_and_compares_deferred_markup_without_running_it() {
    // `apply` copies the markup a record holds as it is, so it still reads the place it is put
    // in; `diff` compares two pieces by computation, so the failing hole never runs.
    let program = program(
        r#"
environment mode: string = "light"
type Tab = { title:string body:object }
let piece(): object = <b>{env.mode}</b>
let tab(): Tab = <Tab title="t" body={piece()} />
let renamed(t: Tab): Tab = { apply(t, <Tab.Update title="u" />) }
let inner(piece: object) = <i>{provide env.mode="inner" { piece }}</i>
let plain() = <p>{provide env.mode="outer" { inner(tab().body) }}</p>
let viaApply() = <p>{provide env.mode="outer" { inner(renamed(tab()).body) }}</p>
let failing(n: int): object = <b class={env.mode} size={10 / n} />
let failingTab(n: int): Tab = <Tab title="t" body={failing(n)} />
let alike() = <p>{changed(diff(failingTab(0), failingTab(0)))}</p>
let unlike() = <p>{changed(diff(failingTab(0), failingTab(1)))}</p>
"#,
    );
    let placed = expect(
        r#"{ "$type": "p", "content": { "$type": "i", "content": { "$type": "b", "content": "inner" } } }"#,
    );
    assert_eq!(render(&program, "plain", "{}"), placed);
    assert_eq!(render(&program, "viaApply", "{}"), placed);
    assert_eq!(
        render(&program, "alike", "{}"),
        serde_json::json!({ "$type": "p" })
    );
    assert_eq!(
        render(&program, "unlike", "{}"),
        serde_json::json!({ "$type": "p", "content": "body" })
    );
    for root in ["plain", "viaApply", "alike", "unlike"] {
        assert_eq!(render(&program, root, "{}"), evaluated(&program, root));
    }
}

#[test]
fn deferred_markup_compares_alike_whether_or_not_forcing_captured_it() {
    // `tab()` is a record, so reading its `body` forces it and the markup arrives as the formula
    // forcing captures; `piece()` arrives as the engine's fragment. They are one computation.
    let program = program(
        r#"
environment mode: string = "light"
type Tab = { title:string body:object icon:object }
type Holder = { body:object }
let piece(): object = <b>{env.mode}</b>
let other(): object = <b class="x">{env.mode}</b>
let tab(): Tab = <Tab title="t" body={piece()} icon=<i /> />
let mixed() = <p>{changed(diff(<Holder body={tab().body} />, <Holder body={piece()} />))}</p>
let same() = <p>{changed(diff(<Holder body={piece()} />, <Holder body={piece()} />))}</p>
let unlike() = <p>{changed(diff(<Holder body={tab().body} />, <Holder body={other()} />))}</p>
"#,
    );
    let unchanged = serde_json::json!({ "$type": "p" });
    assert_eq!(render(&program, "mixed", "{}"), unchanged);
    assert_eq!(render(&program, "same", "{}"), unchanged);
    assert_eq!(
        render(&program, "unlike", "{}"),
        serde_json::json!({ "$type": "p", "content": "body" })
    );
    for root in ["mixed", "same", "unlike"] {
        assert_eq!(render(&program, root, "{}"), evaluated(&program, root));
    }
}

/// What a root gives or how it fails, for a comparison of the session with ordinary evaluation.
fn outcome(result: Result<serde_json::Value, NxIrRuntimeError>) -> String {
    match result {
        Ok(value) => value.to_string(),
        Err(error) => format!("fails: {}", error.diagnostics[0].code),
    }
}

#[test]
fn comparisons_agree_with_ordinary_evaluation_for_every_shape_of_markup() {
    // Every pair of shapes goes through `diff` and `==`, and every shape through a literal
    // pattern, alone and in a list. The session holds markup as fragments where ordinary
    // evaluation holds elements and formulas, and the answers have to be the same.
    let shapes = [
        ("text", r#""a""#),
        ("plain", "<i />"),
        ("plainText", "<i>a</i>"),
        ("deferred", "piece()"),
        ("deferredOther", r#"<b class="x">{env.mode}</b>"#),
        ("capturesText", r#"around("a")"#),
        ("capturesMarkup", "around(<i />)"),
        ("capturesOtherMarkup", "around(<u />)"),
        ("capturesDeferred", "around(piece())"),
        ("capturesRecord", r#"titled(<Tab title="t" body=<i /> />)"#),
        (
            "capturesDeferredRecord",
            r#"titled(<Tab title="t" body={piece()} />)"#,
        ),
        ("capturesList", "listed({ <i /> <u /> })"),
        ("capturesDeferredList", "listed({ piece() <i /> })"),
        ("stamped", r#"provide env.mode="dark" { piece() }"#),
        ("stampedPlain", r#"provide env.mode="dark" { <i /> }"#),
        (
            "stampedCapture",
            r#"provide env.mode="dark" { around(<i />) }"#,
        ),
        ("record", r#"<Tab title="t" body={piece()} />"#),
        ("recordPlain", r#"<Tab title="t" body=<i /> />"#),
        ("recordCapture", r#"<Tab title="t" body={around(<i />)} />"#),
        ("list", "piece() <i />"),
        ("listCapture", "around(<i />) around(<u />)"),
        ("member", "tab().body"),
        ("memberCapture", "capturedTab().body"),
        ("applied", r#"apply(tab(), <Tab.Update title="u" />).body"#),
        ("capturesDescriptor", "around(<Leaf />)"),
        ("descriptor", "<Leaf />"),
        ("unionCase", "<Shape.some view={piece()} />"),
        ("unionCasePlain", "<Shape.some view=<i /> />"),
        ("unionCaseCapture", "<Shape.some view={around(<i />)} />"),
    ];
    // Markup that holds a handler, which only a component's body can write. Each is written
    // twice in a comparison, so two of one kind are two constructions.
    let handlers = [
        r#"<Button label="k" onTapped=<State.Update saved="x" /> />"#,
        r#"<Button label={env.mode} onTapped=<State.Update saved="x" /> />"#,
        r#"<Button label={env.mode} onTapped=<State.Update saved={env.mode} /> />"#,
        r#"around(<Button label="k" onTapped=<State.Update saved="x" /> />)"#,
    ];
    // Values a copy passed on, placed: the output is compared, not an answer about it.
    let placed = [
        r#"apply(tab(), <Tab.Update title="u" />).body"#,
        r#"apply(capturedTab(), <Tab.Update title="u" />).body"#,
        r#"apply(tab(), merge(<Tab.Update title="u" />, <Tab.Update body={around(<i />)} />)).body"#,
        r#"apply(tab(), <Tab.Update body={around(<i />)} />).body"#,
        r#"diff(tab(), capturedTab()).body"#,
        r#"apply(<Holder body={around(<i />)} />, <Holder.Update />).body"#,
    ];
    let mut source = String::from(
        r#"
environment mode: string = "light"
type Tab = { title:string body:object }
type Holder = { body:object+ }
component <Box content body:object+ /> = { <div>{body}</div> }
let piece(): object = <b>{env.mode}</b>
let around(x: object): object = <b class={env.mode}>{x}</b>
let titled(t: Tab): object = <b class={env.mode}>{t.title}{t.body}</b>
let listed(xs: object+): object = <b class={env.mode}>{xs}</b>
let tab(): Tab = <Tab title="t" body={piece()} />
let capturedTab(): Tab = <Tab title="t" body={around(<i />)} />
let literal(items: object+) = { if items is { "a" => "a" else => "other" } }
type Shape = none | some { view:object }
external component <Button label:string emits { Tapped { } } />
component <Leaf /> = { <u>{env.mode}</u> }
let boxed() = <Box>{piece()}</Box>
let boxedCapture() = <Box>{around(<i />)}</Box>
"#,
    );
    let mut roots = Vec::new();
    for (name, shape) in shapes {
        source.push_str(&format!("let {name}(): object+ = {{ {shape} }}\n"));
    }
    for (left, _) in shapes {
        source.push_str(&format!(
            "let alone_{left}() = <p>{{literal({left}())}}</p>\n\
             let listed_{left}() = <p>{{literal({{ {left}() {left}() \"a\" }})}}</p>\n\
             let hostDiff_{left}(given: object+) = <p>{{changed(diff(<Holder body={{given}} />, <Holder body={{{left}()}} />))}}</p>\n\
             let hostEqual_{left}(given: object+) = <p>{{given == {left}()}}</p>\n"
        ));
        roots.push(format!("alone_{left}"));
        roots.push(format!("listed_{left}"));
        for (right, _) in shapes {
            source.push_str(&format!(
                "let diff_{left}_{right}() = <p>{{changed(diff(<Holder body={{{left}()}} />, <Holder body={{{right}()}} />))}}</p>\n\
                 let equal_{left}_{right}() = <p>{{{left}() == {right}()}}</p>\n"
            ));
            roots.push(format!("diff_{left}_{right}"));
            roots.push(format!("equal_{left}_{right}"));
        }
    }
    source.push_str("let hostAlone(given: object+) = <p>{literal(given)}</p>\n");
    for (index, expression) in placed.iter().enumerate() {
        source.push_str(&format!(
            "let placed_{index}() = <div>{{provide env.mode=\"inner\" {{ {expression} }}}}</div>\n"
        ));
        roots.push(format!("placed_{index}"));
    }
    let mut components = Vec::new();
    for (left, first) in handlers.iter().enumerate() {
        source.push_str(&format!(
            "component <Alone_{left} /> = {{\n  state {{ saved:string = \"\" }}\n  \
             <p>{{literal({{ {first} {first} }})}}</p>\n}}\n"
        ));
        components.push(format!("Alone_{left}"));
        for (right, second) in handlers.iter().enumerate() {
            source.push_str(&format!(
                "component <Diff_{left}_{right} /> = {{\n  state {{ saved:string = \"\" }}\n  \
                 <p>{{changed(diff(<Holder body={{{first}}} />, <Holder body={{{second}}} />))}}</p>\n}}\n\
                 component <Equal_{left}_{right} /> = {{\n  state {{ saved:string = \"\" }}\n  \
                 <p>{{{first} == {second}}}</p>\n}}\n"
            ));
            components.push(format!("Diff_{left}_{right}"));
            components.push(format!("Equal_{left}_{right}"));
        }
    }
    let program = program(&source);
    let options = nx_ir_runtime::RuntimeOptions::default();
    let mut differences = Vec::new();
    let mut compare = |root: &str, args: &str, given: &[NxValue]| {
        let session = outcome(render_under(
            &program,
            root,
            args,
            &SessionOptions::default(),
        ));
        let ordinary = outcome(
            program
                .evaluate_function(root, given, &options)
                .map(|value| as_json(&value)),
        );
        if session != ordinary {
            differences.push(format!("{root}: session {session}, ordinary {ordinary}"));
        }
    };
    for root in &roots {
        compare(root, "{}", &[]);
    }
    // A markup formula a host holds: the content ordinary evaluation hands it in a descriptor.
    for boxed in ["boxed", "boxedCapture"] {
        let descriptor = program
            .evaluate_function(boxed, &[], &options)
            .expect("the descriptor");
        let NxValue::Record { properties, .. } = &descriptor else {
            panic!("a descriptor: {descriptor:?}");
        };
        let given = properties["body"].clone();
        assert!(
            given.to_json_string().expect("json").contains("$content"),
            "{given:?}"
        );
        let args = format!(
            r#"{{ "given": {} }}"#,
            given.to_json_string().expect("json")
        );
        compare("hostAlone", &args, std::slice::from_ref(&given));
        for (name, _) in shapes {
            for root in [format!("hostDiff_{name}"), format!("hostEqual_{name}")] {
                compare(&root, &args, std::slice::from_ref(&given));
            }
        }
    }
    // A component root: the session against the bare lifecycle's first render.
    for component in &components {
        let session = outcome(render_under(
            &program,
            component,
            "{}",
            &SessionOptions::default(),
        ));
        let ordinary = outcome(
            program
                .initialize_component(
                    component,
                    &BTreeMap::new(),
                    &nx_ir_runtime::ComponentInit::default(),
                    &options,
                )
                .map(|result| as_json(&result.rendered)),
        );
        if session != ordinary {
            differences.push(format!(
                "{component}: session {session}, ordinary {ordinary}"
            ));
        }
    }
    // Review RF50: markup a deferred piece captured is compared as ordinary evaluation holds it.
    assert_eq!(
        render(&program, "diff_capturesMarkup_capturesMarkup", "{}"),
        serde_json::json!({ "$type": "p" })
    );
    assert_eq!(
        render(&program, "alone_text", "{}"),
        serde_json::json!({ "$type": "p", "content": "a" })
    );
    assert!(
        differences.is_empty(),
        "{} of the comparisons differ:\n{}",
        differences.len(),
        differences.join("\n")
    );
}

#[test]
fn a_pattern_compared_by_equality_runs_no_deferred_markup() {
    // A literal pattern is compared with the list as it stands. Markup the list holds is no
    // more run than ordinary evaluation runs a formula, so its failing hole never fails.
    let program = program(
        r#"
environment mode: string = "light"
let failing(n: int) = <b class={env.mode} size={10 / n} />
let check(items: object+) = { if items is { "a" => "a" else => "other" } }
let page() = <p>{check({ failing(0) failing(1) })}</p>
"#,
    );
    assert_eq!(
        render(&program, "page", "{}"),
        serde_json::json!({ "$type": "p", "content": "other" })
    );
    assert_eq!(render(&program, "page", "{}"), evaluated(&program, "page"));
}

#[test]
fn a_state_default_that_holds_markup_is_settled_where_the_component_starts() {
    // State is data: markup in a state default reads the component's environment, not the place
    // the body later puts it in.
    let program = program(
        r#"
environment mode: string = "light"
component <Keeper /> = {
  state { kept:object = <b>{env.mode}</b> }
  <div>{provide env.mode="later" { kept }}</div>
}
"#,
    );
    assert_eq!(
        render(&program, "Keeper", "{}"),
        expect(r#"{ "$type": "div", "content": { "$type": "b", "content": "light" } }"#)
    );
}

#[test]
fn a_markup_formula_a_host_supplies_is_placed_where_the_component_puts_it() {
    // The bare lifecycle hands a component's content to a host as a `$content` record. A host
    // that gives it back in a root's props gets it placed under the component's provide.
    let program = program(
        r#"
environment mode: string = "light"
component <Box content body:object+ /> = { <div>{provide env.mode="box" { body }}</div> }
let boxed() = <Box><b>{env.mode}</b></Box>
"#,
    );
    let descriptor = program
        .evaluate_function("boxed", &[], &nx_ir_runtime::RuntimeOptions::default())
        .expect("the function evaluates");
    let NxValue::Record { properties, .. } = &descriptor else {
        panic!("a descriptor: {descriptor:?}");
    };
    let held = as_json(&properties["body"]);
    assert_eq!(held[0]["$type"], "$content", "{held}");
    let rendered = program
        .render_once(
            "Box",
            properties,
            Environment::default(),
            &SessionOptions::default(),
        )
        .expect("the root renders");
    assert_eq!(
        as_json(&rendered),
        expect(r#"{ "$type": "div", "content": { "$type": "b", "content": "box" } }"#)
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

/// The `whole` field of the record a root renders, as the first batch holds it.
fn whole_of(program: &Program, root: &str, args: &[(&str, NxValue)]) -> NxValue {
    let args: BTreeMap<String, NxValue> = args
        .iter()
        .map(|(name, value)| ((*name).to_string(), value.clone()))
        .collect();
    let options = SessionOptions::default();
    let once = program
        .render_once_reported(root, &args, Environment::default(), &options)
        .expect("the root renders");
    match once.value {
        NxValue::Record { mut properties, .. } => properties.remove("whole").expect("whole"),
        other => panic!("expected a record, got {other:?}"),
    }
}

const NUMBERS_AT_AN_INT_FIELD: &str = r#"
    type Typed = { whole:int }
    let typed(whole:int): Typed = { <Typed whole={whole} /> }
    let squared(x:int): Typed = { <Typed whole={x * x} /> }
    let negated(x:int): Typed = { <Typed whole={x * -1} /> }
"#;

#[test]
fn a_float_a_host_passes_at_an_int_field_is_an_int_only_within_the_safe_range() {
    let program = program(NUMBERS_AT_AN_INT_FIELD);
    let typed = |value: f64| whole_of(&program, "typed", &[("whole", NxValue::Float(value))]);
    let limit = 9_007_199_254_740_992.0_f64;
    assert_eq!(typed(4.0), NxValue::Int(4));
    assert_eq!(typed(-0.0), NxValue::Int(0));
    assert_eq!(typed(limit), NxValue::Int(1 << 53));
    assert_eq!(typed(-limit), NxValue::Int(-(1 << 53)));
    // Beyond 2^53, a fraction and a number that is no number: the float the host passed.
    for value in [
        limit + 2.0,
        -limit - 2.0,
        1_152_921_504_606_846_976.0,
        9_223_372_036_854_775_808.0,
        1e20,
        -1e20,
        1e300,
        1.5,
        f64::INFINITY,
    ] {
        match typed(value) {
            NxValue::Float(found) => assert_eq!(found.to_bits(), value.to_bits(), "{value}"),
            other => panic!("{value} is written as {other:?}"),
        }
    }
}

/// Integer arithmetic wraps at 64 bits (`docs/nx-ir-format.md`, *Rust runtime*), so a product
/// that passes `2^63` is written as the wrapped int. The TypeScript runtime holds a number there
/// and writes it as a float; the two agree within the safe range only.
#[test]
fn a_computed_int_beyond_the_safe_range_is_a_wrapping_64_bit_int() {
    let program = program(NUMBERS_AT_AN_INT_FIELD);
    let squared = |x: i64| whole_of(&program, "squared", &[("x", NxValue::Int(x))]);
    assert_eq!(squared(1 << 26), NxValue::Int(1 << 52));
    assert_eq!(squared(94_906_266), NxValue::Int(9_007_199_326_062_756));
    assert_eq!(squared(1 << 31), NxValue::Int(1 << 62));
    assert_eq!(squared(1 << 32), NxValue::Int(0));
    assert_eq!(squared(1 << 40), NxValue::Int(0));
    assert_eq!(
        whole_of(&program, "negated", &[("x", NxValue::Int(0))]),
        NxValue::Int(0)
    );
}

#[test]
fn a_function_that_renders_itself_ends_at_a_guard() {
    // Whichever guard the options reach first stops it. An unoptimized build uses more stack for
    // each level than the default budget has for 500, so the depth is tested with room to spare.
    let error = std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(|| {
            let program = program("let Tree(n: int): object = <div>{Tree(n + 1)}</div>");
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
    let program = program("let Tree(n: int): object = <div>{Tree(n + 1)}</div>");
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
    let program = program("let Tree(n: int): object = <div>{Tree(n + 1)}</div>");
    let error = std::thread::Builder::new()
        .stack_size(512 << 10)
        .spawn(move || {
            let options = SessionOptions {
                max_stack_bytes: 128 << 10,
                max_instance_depth: 1_000_000,
                max_fuel: u64::MAX,
                max_live_nodes: u64::MAX,
                max_live_items: u64::MAX,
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

/// A loop that does not end stops at an output limit under the default fuel: one that makes
/// nodes at `maxLiveNodes`, failing while creating the 1,000,001st node, and one that makes none
/// at `maxLiveItems`, since each iteration holds a row and a leaf of one item, failing while
/// creating the row of iteration 2,000,001. The two run in one test, one after the other, as
/// each holds about a gigabyte at its limit.
#[test]
fn runaway_loops_stop_at_the_output_limits() {
    let options = SessionOptions {
        max_range_length: 1_000_000_000,
        ..SessionOptions::default()
    };
    let nodes = program("let page(n: int) = <ul>{for i in 0..n { <li /> }}</ul>");
    let error = render_under(&nodes, "page", r#"{ "n": 100000000 }"#, &options)
        .expect_err("the loop is stopped");
    assert_eq!(limit(&error).name, "maxLiveNodes");
    assert_eq!(limit(&error).value, Some(1_000_000));
    let items = program("let page(n: int) = <ul>{for i in 0..n { i }}</ul>");
    let error = render_under(&items, "page", r#"{ "n": 100000000 }"#, &options)
        .expect_err("the loop is stopped");
    assert_eq!(limit(&error).name, "maxLiveItems");
    assert_eq!(limit(&error).value, Some(4_000_000));
}

#[test]
fn a_loop_stops_at_the_fuel_where_it_takes_less() {
    let program = program("let page(n: int) = <ul>{for i in 0..n { <li /> }}</ul>");
    let fuel = SessionOptions {
        max_range_length: 1_000_000_000,
        max_fuel: 200_000,
        ..SessionOptions::default()
    };
    let error = render_under(&program, "page", r#"{ "n": 100000000 }"#, &fuel)
        .expect_err("the loop is stopped");
    assert_eq!(limit(&error).name, "maxFuel");
    assert_eq!(limit(&error).value, Some(200_000));
}

#[test]
fn a_loop_that_makes_no_node_stops_at_the_item_limit() {
    let program = program("let page(n: int) = <ul>{for i in 0..n { i }}</ul>");
    // The root's leaf holds the list, and ten iterations hold twenty more.
    let items = SessionOptions {
        max_live_items: 21,
        ..SessionOptions::default()
    };
    assert!(render_under(&program, "page", r#"{ "n": 10 }"#, &items).is_ok());
    let error = render_under(&program, "page", r#"{ "n": 11 }"#, &items).expect_err("23 items");
    assert_eq!(limit(&error).name, "maxLiveItems");
    assert_eq!(limit(&error).value, Some(21));
}

/// A value hole that places several items holds them in its leaf, counted once as that leaf's
/// items: `<div>{names}</div>` with three names counts three, beside the root's one item.
#[test]
fn a_value_hole_counts_its_items_once() {
    let program = program("let page(names?: string+) = <div>{names}</div>");
    let items = |names: &str| {
        let (session, _) = Session::start(
            &program,
            "page",
            &arguments(names),
            Environment::default(),
            &SessionOptions::default(),
        )
        .expect("the build");
        assert_eq!(session.live_items(), session.counted_live_items());
        session.live_items()
    };
    assert_eq!(items(r#"{ "names": ["ada", "kai", "lin"] }"#), 1 + 3);
    // An empty leaf holds no item.
    assert_eq!(items("{}"), 1);
}

/// A range is read by position and iterates in order; a keyed range still checks every key
/// before any row is built.
#[test]
fn a_range_iterates_in_order_and_a_keyed_range_checks_its_keys_first() {
    let ranged = program("let page() = <p>{for i in 2..=4 { <b>{i}</b> }}</p>");
    let value = render(&ranged, "page", "{}");
    assert_eq!(
        value,
        serde_json::json!({ "$type": "p", "content": [
            { "$type": "b", "content": 2 },
            { "$type": "b", "content": 3 },
            { "$type": "b", "content": 4 },
        ] })
    );
    let keyed = program("let page() = <p>{for i in 0..3 key 0 { <b>{i}</b> }}</p>");
    let error =
        render_under(&keyed, "page", "{}", &SessionOptions::default()).expect_err("a key repeats");
    assert_eq!(error.diagnostics[0].code, "nx-ir-duplicate-key");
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
}

/// Rendering once hands no batch to a host, so the batch size does not bind it; a session's
/// first batch still is bound.
#[test]
fn rendering_once_is_not_bound_by_the_batch_size() {
    let program = program("let page(n: int) = <ul>{for i in 0..n { <li /> }}</ul>");
    let cells = SessionOptions {
        max_batch_cells: 40,
        ..SessionOptions::default()
    };
    let args = arguments(r#"{ "n": 10 }"#);
    let once = program
        .render_once_reported("page", &args, Environment::default(), &cells)
        .expect("render once is not bound by the batch size");
    let unbound = program
        .render_once_reported(
            "page",
            &args,
            Environment::default(),
            &SessionOptions::default(),
        )
        .expect("the render");
    assert_eq!(once.value, unbound.value);
    assert_eq!(once.fuel, unbound.fuel);
    let error = Session::start(&program, "page", &args, Environment::default(), &cells)
        .map(|_| ())
        .expect_err("a large batch");
    assert_eq!(limit(&error).name, "maxBatchCells");
    assert_eq!(limit(&error).value, Some(40));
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

/// The default depth is 100 component instances, the root's among them. An unoptimized build
/// uses more stack for each level than the default budget has for a hundred, and ends at
/// `maxStackBytes` first, so the default depth is tested with a stack the nesting stays within.
#[test]
fn the_default_component_depth_is_a_hundred_where_the_stack_allows() {
    const SOURCE: &str = r#"
component <Nest depth:int /> = { if depth > 0 { <div><Nest depth={depth - 1} /></div> } else { <i /> } }
let page(depth: int) = <Nest depth={depth} />
"#;
    let error = std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(|| {
            let program = program(SOURCE);
            let roomy = SessionOptions {
                max_stack_bytes: 128 << 20,
                ..SessionOptions::default()
            };
            assert!(render_under(&program, "page", r#"{ "depth": 99 }"#, &roomy).is_ok());
            render_under(&program, "page", r#"{ "depth": 100 }"#, &roomy).expect_err("101 levels")
        })
        .expect("a thread")
        .join()
        .expect("the build fails");
    assert_eq!(limit(&error).name, "maxComponentDepth");
    assert_eq!(limit(&error).value, Some(100));
    // Under the default stack budget whichever of the two guards is reached first stops it.
    let error = render_under(
        &program(SOURCE),
        "page",
        r#"{ "depth": 100 }"#,
        &SessionOptions::default(),
    )
    .expect_err("101 levels");
    assert!(
        ["maxComponentDepth", "maxStackBytes"].contains(&limit(&error).name),
        "{error}"
    );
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

/// What ordinary evaluation gives for a function with no arguments.
fn evaluated(program: &Program, function: &str) -> serde_json::Value {
    as_json(
        &program
            .evaluate_function(function, &[], &nx_ir_runtime::RuntimeOptions::default())
            .expect("the function evaluates"),
    )
}

#[test]
fn a_top_level_element_reads_the_environment_of_each_place_it_is_read_in() {
    let program = program(
        r#"
environment mode: string = "light"
let label = <span>{env.mode}</span>
let twice() = <div>{provide env.mode="a" { label }}{provide env.mode="b" { label }}</div>
let mixed() = <div>{label}{provide env.mode="b" { label }}</div>
"#,
    );
    let spans = |first: &str, second: &str| {
        serde_json::json!({ "$type": "div", "content": [
            { "$type": "span", "content": first },
            { "$type": "span", "content": second } ] })
    };
    assert_eq!(render(&program, "twice", "{}"), spans("a", "b"));
    assert_eq!(render(&program, "mixed", "{}"), spans("light", "b"));
    for root in ["twice", "mixed"] {
        assert_eq!(render(&program, root, "{}"), evaluated(&program, root));
    }
}

#[test]
fn equality_reads_the_elements_a_list_or_a_record_holds() {
    let program = program(
        r#"
type Box = { item:object label:string }
let pair() = { <b /> <i /> }
let other() = { <b /> <u /> }
let boxed(label: string) = <Box item=<b class={label} /> label="x" />
let sameList() = <p>{pair() == pair()}</p>
let otherList() = <p>{pair() == other()}</p>
let sameRecord() = <p>{boxed("a") == boxed("a")}</p>
let otherRecord() = <p>{boxed("a") != boxed("b")}</p>
"#,
    );
    let said = |content: serde_json::Value| serde_json::json!({ "$type": "p", "content": content });
    assert_eq!(render(&program, "sameList", "{}"), said(true.into()));
    assert_eq!(render(&program, "otherList", "{}"), said(false.into()));
    assert_eq!(render(&program, "sameRecord", "{}"), said(true.into()));
    assert_eq!(render(&program, "otherRecord", "{}"), said(true.into()));
    for root in ["sameList", "otherList", "sameRecord", "otherRecord"] {
        assert_eq!(render(&program, root, "{}"), evaluated(&program, root));
    }
}

#[test]
fn a_descriptor_a_host_supplies_is_normalized_as_props_are() {
    let program = program(
        r#"
component <Card title:string = "dflt" /> = { <div>{title}</div> }
let host(x: object) = <section>{x}</section>
"#,
    );
    let card = |title: &str| serde_json::json!({ "$type": "section", "content": { "$type": "div", "content": title } });
    // A prop the descriptor leaves out takes its default, as the lifecycle gives it.
    assert_eq!(
        render(&program, "host", r#"{ "x": { "$type": "Card" } }"#),
        card("dflt")
    );
    assert_eq!(
        render(
            &program,
            "host",
            r#"{ "x": { "$type": "Card", "title": "Hi" } }"#
        ),
        card("Hi")
    );
    // A prop of the wrong type and a field the component does not declare are refused.
    let refused = |args: &str| {
        render_under(&program, "host", args, &SessionOptions::default())
            .expect_err("the descriptor is refused")
            .diagnostics[0]
            .code
            .to_string()
    };
    assert_eq!(
        refused(r#"{ "x": { "$type": "Card", "title": 5 } }"#),
        "nx-ir-boundary-type"
    );
    assert_eq!(
        refused(r#"{ "x": { "$type": "Card", "subtitle": "no" } }"#),
        "nx-ir-boundary-field"
    );
    assert_eq!(
        refused(
            r#"{ "x": { "$type": "Card", "$env": [{ "value": "nowhere::mode", "path": [], "to": 1 }] } }"#
        ),
        "nx-ir-environment-name"
    );
    // An `ActionHandler` record names a handler only through a parent instance, and a descriptor
    // placed as data has none: it is refused, and never reaches the output as data.
    let slotted = crate::ir_runtime_tests::program(
        r#"
component <Slot x:object /> = { <div>{x}</div> }
let host(x: object) = <section>{x}</section>
"#,
    );
    let error = render_under(
        &slotted,
        "host",
        r#"{ "x": { "$type": "Slot",
            "x": { "$type": "ActionHandler", "action": "Slot", "token": "h1-1" } } }"#,
        &SessionOptions::default(),
    )
    .expect_err("a handler record under no parent is refused");
    assert_eq!(error.diagnostics[0].code, "nx-ir-boundary-field");
    let as_root = render_under(
        &slotted,
        "Slot",
        r#"{ "x": { "$type": "ActionHandler", "action": "Slot", "token": "h1-1" } }"#,
        &SessionOptions::default(),
    )
    .expect_err("the boundary refuses it too");
    assert_eq!(as_root.diagnostics[0].code, "nx-ir-boundary-field");
}

/// A hole of a placed fragment is a computation of its own: the call that made the fragment has
/// returned, so its calls nest in nothing. Ordinary evaluation nests one call for each level of
/// output and ends at `maxCallDepth`; the engine bounds the nesting by the instance depth.
#[test]
fn output_nested_through_calls_is_bounded_by_the_instance_depth_and_not_the_call_depth() {
    let (built, error) = std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(|| {
            let program = program(
                "let deep(n: int): object = { if n > 0 { <div>{deep(n - 1)}</div> } else { <i /> } }",
            );
            let roomy = SessionOptions {
                max_stack_bytes: 128 << 20,
                ..SessionOptions::default()
            };
            let built = render_under(&program, "deep", r#"{ "n": 110 }"#, &roomy);
            let evaluated = program
                .evaluate_function(
                    "deep",
                    &[json("110")],
                    &nx_ir_runtime::RuntimeOptions {
                        max_stack_bytes: 128 << 20,
                        ..nx_ir_runtime::RuntimeOptions::default()
                    },
                )
                .expect_err("ordinary evaluation nests 110 calls");
            (built, evaluated)
        })
        .expect("a thread")
        .join()
        .expect("the build ends");
    assert_eq!(limit(&error).name, "maxCallDepth");
    let mut value = &built.expect("the engine builds 110 levels");
    for _ in 0..110 {
        assert_eq!(value["$type"], "div");
        value = &value["content"];
    }
    assert_eq!(value["$type"], "i");
}

#[test]
fn fuel_counts_derived_runs_bodies_and_overrides() {
    let program = program(
        r#"
environment mode: string = "light"
let items = { 1 2 3 }
component <Gate open:boolean /> = { if open { <b>{env.mode}</b> } }
let plain() = <p />
let derived() = <p>{items}</p>
let gated() = <Gate open=true />
let provided() = { provide env.mode="dark" { <p>{env.mode}</p> } }
let pick(s: string) = { s }
let inBlock() = <p>{provide env.mode="dark" { env.mode }}</p>
let inExpression() = <p>{pick(provide env.mode="dark" { env.mode })}</p>
environment accent: string = "plain"
let formula() = { provide env.accent={env.mode + "!"} { <p>{env.accent}<b>{env.accent}</b></p> } }
let updated() = <p>{pick(provide env with { mode="dark" } { env.mode })}</p>
let page(n: int): object = { provide env.mode="d" { <div>{if n > 0 { page(n - 1) }}</div> } }
"#,
    );
    let fuel = |root: &str| {
        program
            .render_once_reported(
                root,
                &BTreeMap::new(),
                Environment::default(),
                &SessionOptions::default(),
            )
            .expect("the root renders")
            .fuel
    };
    // One instantiation: a construction alone at the root's body is held there, with no run.
    assert_eq!(fuel("plain"), 1);
    // And the hole, and the top-level value it reads: a derived run.
    assert_eq!(fuel("derived"), 3);
    // The component, its body, the branch's instantiation, the hole, and the default of `mode`: a
    // derived run.
    assert_eq!(fuel("gated"), fuel("plain") + 4);
    // The root's body, the override's value, the capture of the markup, which reads the
    // environment in a function and so is an `envContent` node, the instantiation and the hole.
    assert_eq!(fuel("provided"), 5);
    // A provide that is a hole's expression is a provide scope: the instantiation, the hole, the
    // override's value and the provide's body, with the root's body and the capture of the `p`.
    assert_eq!(fuel("inBlock"), 6);
    // One inside an expression is evaluated as part of the hole: the root's body, the capture,
    // the instantiation, the hole and the call, and nothing for the override.
    assert_eq!(fuel("inExpression"), 5);
    // An `env.Update` is a value like any other, and its overrides are no events.
    assert_eq!(fuel("updated"), fuel("inExpression"));
    // Capturing a formula in a provide scope is one event, and computing it is part of the
    // hole that reads it, however often it is read: the root's body, the capture of the formula,
    // the default of `mode` the formula reads, a derived run, and the `p` and the `b`, which are
    // markup of their own. The `p` is its capture, its instantiation and two holes, the text
    // and the one whose expression is the `b`'s `envContent` node; the `b` is its capture, its
    // instantiation and its hole.
    assert_eq!(fuel("formula"), 10);
    // A root function that calls itself from a hole: only the root's own invocation has a body
    // that is a computation and a provide scope. Each further level is the call, the branch, the
    // instantiation and the hole, and its provide is part of the hole that made the call.
    let page = |n: i64| {
        program
            .render_once_reported(
                "page",
                &arguments(&format!(r#"{{ "n": {n} }}"#)),
                Environment::default(),
                &SessionOptions::default(),
            )
            .expect("the root renders")
            .fuel
    };
    assert_eq!([page(0), page(1), page(2)], [4, 8, 12]);
}

#[test]
fn root_environment_values_count_against_the_input_limit() {
    let program = program(
        r#"
environment mode: string = "light"
let page() = <p>{env.mode}</p>
"#,
    );
    let long = "m".repeat(64 * 200);
    let environment = || Environment::root([("mode".to_string(), NxValue::String(long.clone()))]);
    let limited = SessionOptions {
        max_input_size: Some(100),
        ..SessionOptions::default()
    };
    for options in [&limited, &SessionOptions::default()] {
        let once = program.render_once("page", &BTreeMap::new(), environment(), options);
        let started = Session::start(&program, "page", &BTreeMap::new(), environment(), options);
        if options.max_input_size.is_some() {
            assert_eq!(limit(&once.expect_err("too large")).name, "maxInputSize");
            assert_eq!(
                limit(&started.map(|_| ()).expect_err("too large")).name,
                "maxInputSize"
            );
        } else {
            assert_eq!(as_json(&once.expect("it renders"))["content"], long);
            started.expect("it starts");
        }
    }
}
