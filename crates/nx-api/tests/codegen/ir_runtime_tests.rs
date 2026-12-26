//! The Rust IR runtime against NX source: each test compiles source, emits IR and runs it on
//! `nx-ir-runtime`. The scenario tests state the expected values directly.

use nx_api::{
    build_program_artifact_from_source, build_workspace_program_artifact, LibraryRegistry,
    NxLibraryModule, NxLibrarySource, NxWorkspace, NxWorkspaceModule, ProgramArtifact,
    ProgramBuildContext,
};
use nx_codegen::emit_nx_ir;
use nx_codegen::NxIrEmitOptions;
use nx_ir_runtime::{
    apply, diff, input_size, merge, record_input_size, ComponentInit, Limit, LinkOptions,
    NxIrRuntimeError, PreparedModule, Program, RuntimeOptions, Usage, NX_DEFAULT_MAX_STACK_BYTES,
};
use nx_value::NxValue;
use std::collections::BTreeMap;
use std::sync::Arc;

fn artifact(source: &str) -> ProgramArtifact {
    build_program_artifact_from_source(source, "main.nx", &ProgramBuildContext::empty())
        .expect("program artifact")
}

/// Emits every module of the program and links the entry against the rest.
fn link(artifact: &ProgramArtifact, debug: bool) -> Program {
    let images = emit_nx_ir(
        artifact,
        &NxIrEmitOptions {
            modules: Some(Vec::new()),
            debug,
        },
    )
    .expect("nx ir");
    let modules: BTreeMap<String, PreparedModule> = images
        .into_iter()
        .map(|image| {
            let module = PreparedModule::prepare(image.bytes)
                .unwrap_or_else(|error| panic!("{}: {error}", image.identity));
            (image.identity, module)
        })
        .collect();
    let entry = modules
        .values()
        .find(|module| module.identity() == "main.nx")
        .expect("the entry");
    Program::link(
        entry,
        |identity| modules.get(identity).cloned(),
        &LinkOptions::default(),
    )
    .expect("links")
}

pub(crate) fn program(source: &str) -> Program {
    link(&artifact(source), true)
}

fn options() -> RuntimeOptions {
    RuntimeOptions::default()
}

pub(crate) fn json(text: &str) -> NxValue {
    NxValue::from_json_str(text).unwrap_or_else(|error| panic!("{text}: {error}"))
}

fn fields(text: &str) -> BTreeMap<String, NxValue> {
    match json(text) {
        NxValue::Record { properties, .. } => properties,
        other => panic!("expected an object, got {other:?}"),
    }
}

/// Canonical equality: numbers by value, records by their fields.
fn same(left: &NxValue, right: &NxValue) -> bool {
    let number = |value: &NxValue| match value {
        NxValue::Int32(value) => Some(f64::from(*value)),
        NxValue::Int(value) => Some(*value as f64),
        NxValue::Float32(value) => Some(f64::from(*value)),
        NxValue::Float(value) => Some(*value),
        _ => None,
    };
    if let (NxValue::Int(left), NxValue::Int(right)) = (left, right) {
        return left == right;
    }
    if let (Some(left), Some(right)) = (number(left), number(right)) {
        return left == right || (left.is_nan() && right.is_nan());
    }
    match (left, right) {
        (NxValue::Array(left), NxValue::Array(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right)
                    .all(|(left, right)| same(left, right))
        }
        (
            NxValue::Record {
                type_name: left_type,
                properties: left,
            },
            NxValue::Record {
                type_name: right_type,
                properties: right,
            },
        ) => {
            left_type == right_type
                && left.len() == right.len()
                && left
                    .iter()
                    .all(|(key, value)| right.get(key).is_some_and(|other| same(value, other)))
        }
        _ => left == right,
    }
}

#[track_caller]
fn assert_same(actual: &NxValue, expected: &str) {
    let expected = json(expected);
    assert!(
        same(actual, &expected),
        "expected {}, got {}",
        expected.to_json_string().unwrap(),
        actual.to_json_string().unwrap()
    );
}

#[track_caller]
fn failure<T>(result: Result<T, NxIrRuntimeError>) -> NxIrRuntimeError {
    match result {
        Ok(_) => panic!("expected a failure"),
        Err(error) => error,
    }
}

#[track_caller]
fn assert_code<T>(result: Result<T, NxIrRuntimeError>, code: &str, names: &[&str]) {
    let error = failure(result);
    assert_eq!(error.code(), code, "{error}");
    for name in names {
        assert!(
            error.to_string().contains(name),
            "'{error}' does not name '{name}'"
        );
    }
}

fn at<'a>(value: &'a NxValue, path: &[&str]) -> &'a NxValue {
    path.iter().fold(value, |value, step| match value {
        NxValue::Record { properties, .. } => properties
            .get(*step)
            .unwrap_or_else(|| panic!("no '{step}' in {value:?}")),
        NxValue::Array(items) => &items[step.parse::<usize>().expect("an index")],
        other => panic!("cannot read '{step}' of {other:?}"),
    })
}

// ------------------------------------------------------------------------------------------------
// Functions
// ------------------------------------------------------------------------------------------------

#[test]
fn a_root_function_evaluates() {
    let program = program("let root() = { 1 + 2 }");
    assert_eq!(
        program.evaluate_function("root", &[], &options()),
        Ok(NxValue::Int(3))
    );
}

#[test]
fn a_declared_result_is_normalized_and_an_empty_optional_result_is_null() {
    let program = program(
        "let many(): int+ = { 5 }
         let none(): int? = { if false { 1 } }
         let caller(): int* = { none() }",
    );
    assert_same(
        &program.evaluate_function("many", &[], &options()).unwrap(),
        "[5]",
    );
    assert_eq!(
        program.evaluate_function("none", &[], &options()),
        Ok(NxValue::Null)
    );
    assert_same(
        &program
            .evaluate_function("caller", &[], &options())
            .unwrap(),
        "[]",
    );
}

#[test]
fn a_cross_module_call_resolves_through_the_link() {
    let modules = [
        (
            "main.nx",
            "import { answer } from \"./model.nx\"\nlet root(): int = { answer() + 1 }",
        ),
        ("model.nx", "export let answer(): int = { 41 }"),
    ]
    .into_iter()
    .map(|(identity, source)| NxWorkspaceModule::from_source(identity, source).expect("module"))
    .collect();
    let workspace = NxWorkspace::new(modules).expect("workspace");
    let artifact =
        build_workspace_program_artifact(&workspace, "main.nx", &ProgramBuildContext::empty())
            .unwrap_or_else(|diagnostics| panic!("{diagnostics:?}"));
    let program = link(&artifact, false);
    assert_eq!(
        program.modules().collect::<Vec<_>>(),
        ["main.nx", "model.nx"]
    );
    assert_eq!(
        program.evaluate_function("root", &[], &options()),
        Ok(NxValue::Int(42))
    );
}

#[test]
fn either_integer_width_is_accepted_and_arguments_are_checked() {
    let program =
        program("let double(n:int): int = { n * 2 }\nlet half(x:float64): float64 = { x / 2.0 }");
    assert_eq!(
        program.evaluate_function("double", &[NxValue::Int32(3)], &options()),
        Ok(NxValue::Int(6))
    );
    assert_eq!(
        program.evaluate_function("double", &[NxValue::Int(3)], &options()),
        Ok(NxValue::Int(6))
    );
    assert_eq!(
        program.evaluate_function("half", &[NxValue::Int32(3)], &options()),
        Ok(NxValue::Float(1.5))
    );
    assert_eq!(
        program.evaluate_function("half", &[NxValue::Float32(3.0)], &options()),
        Ok(NxValue::Float(1.5))
    );

    assert_code(
        program.evaluate_function("double", &[], &options()),
        "nx-ir-arguments",
        &["n"],
    );
    assert_code(
        program.evaluate_function("double", &[NxValue::Int(1), NxValue::Int(2)], &options()),
        "nx-ir-arguments",
        &["double"],
    );
    assert_code(
        program.evaluate_function("double", &[NxValue::String("x".into())], &options()),
        "nx-ir-boundary-type",
        &["n"],
    );
    assert_code(
        program.evaluate_function("missing", &[], &options()),
        "nx-ir-missing-entrypoint",
        &["missing"],
    );
}

#[test]
fn integers_past_the_float_safe_range_compute_as_wrapping_int64() {
    let program = program(
        "let square(n:int): int = { n * n }
         let next(n:int): int = { n + 1 }
         let half(n:int): float64 = { n / 2 }
         let more(n:int): boolean = { n > 1 }
         let wide(): int = { 9007199254740993 }",
    );
    let call = |name: &str, n: i64| program.evaluate_function(name, &[NxValue::Int(n)], &options());

    // Exact where JavaScript's numbers are not.
    assert_eq!(
        call("next", 9_007_199_254_740_992),
        Ok(NxValue::Int(9_007_199_254_740_993))
    );
    assert_eq!(call("more", 9_007_199_254_740_993), Ok(NxValue::Bool(true)));
    assert_eq!(
        program.evaluate_function("wide", &[], &options()),
        Ok(NxValue::Int(9_007_199_254_740_993))
    );
    // Division is float division, whatever the operands.
    assert_eq!(
        call("half", 9_007_199_254_740_992),
        Ok(NxValue::Float(4_503_599_627_370_496.0))
    );
    // Past the 64 bits, the result wraps.
    assert_eq!(
        call("square", 3_037_000_500),
        Ok(NxValue::Int(3_037_000_500i64.wrapping_mul(3_037_000_500)))
    );
    assert_eq!(call("next", i64::MAX), Ok(NxValue::Int(i64::MIN)));

    // Canonical JSON spells a wide integer as a wrapper, which an integer site reads.
    let wrapped = json(r#"{ "$type": "nx.int", "value": "9007199254740993" }"#);
    assert_eq!(
        program.evaluate_function("next", &[wrapped], &options()),
        Ok(NxValue::Int(9_007_199_254_740_994))
    );
    assert_code(
        program.evaluate_function(
            "next",
            &[json(r#"{ "$type": "nx.int", "value": "many" }"#)],
            &options(),
        ),
        "nx-ir-boundary-type",
        &["n"],
    );
}

#[test]
fn a_function_record_is_called_by_parameter_name() {
    let program = program(
        "type Contact = { name:string }
         let <Row Item:Contact Index:int />: string = { Item.name + \"#\" + Index }
         let template() = { Row }",
    );
    let row = program
        .evaluate_function("template", &[], &options())
        .unwrap();
    assert_same(
        &row,
        r#"{ "$type": "Function", "module": "main.nx", "name": "Row" }"#,
    );

    let args = fields(r#"{ "Item": { "name": "Ada" }, "Index": 2, "Extra": true }"#);
    assert_eq!(
        program.call_function(&row, &args, &options()),
        Ok(NxValue::String("Ada#2".into()))
    );

    let args = fields(r#"{ "Item": { "name": "Ada" } }"#);
    assert_code(
        program.call_function(&row, &args, &options()),
        "nx-ir-arguments",
        &["Index"],
    );

    let other = json(r#"{ "$type": "Function", "module": "main.nx", "name": "Nope" }"#);
    assert_code(
        program.call_function(&other, &BTreeMap::new(), &options()),
        "nx-ir-function-value",
        &["Nope"],
    );
    assert_code(
        program.call_function(&NxValue::Int(1), &BTreeMap::new(), &options()),
        "nx-ir-function-value",
        &[],
    );
}

#[test]
fn a_subtype_declared_in_a_module_nothing_references_is_accepted_from_a_host() {
    let modules = [
        (
            "main.nx",
            "import \"./base.nx\"\nimport \"./x.nx\"\nlet f(s:Base): string = { \"ok\" }",
        ),
        (
            "base.nx",
            "export abstract type Base = { id:int }\nexport type A extends Base = { a:string }",
        ),
        (
            "x.nx",
            "import \"./base.nx\"\nexport type X extends Base = { x:string }",
        ),
        (
            "y.nx",
            "import \"./base.nx\"\nexport type Y extends Base = { y:string }",
        ),
    ];
    let workspace = NxWorkspace::new(
        modules
            .iter()
            .map(|(identity, source)| {
                NxWorkspaceModule::from_source(*identity, *source).expect("module")
            })
            .collect(),
    )
    .expect("workspace");
    let artifact =
        build_workspace_program_artifact(&workspace, "main.nx", &ProgramBuildContext::empty())
            .expect("program artifact");
    let program = link(&artifact, false);
    let f = json(r#"{ "$type": "Function", "module": "main.nx", "name": "f" }"#);
    for argument in [
        r#"{ "s": { "$type": "X", "id": 1, "x": "q" } }"#,
        r#"{ "s": { "$type": "Y", "id": 1, "y": "q" } }"#,
    ] {
        assert_eq!(
            program.call_function(&f, &fields(argument), &options()),
            Ok(NxValue::String("ok".into())),
            "{argument}"
        );
    }
}

// ------------------------------------------------------------------------------------------------
// The agent library and a host library that extends it
// ------------------------------------------------------------------------------------------------

/// Builds `source` as `main.nx` against a host library that imports `@nx/agent`, with both
/// implicitly imported, and links every emitted module.
fn agent_host_program(host_modules: &[(&str, &str)], source: &str) -> Program {
    let registry = LibraryRegistry::new();
    registry
        .load_library_from_sources(&NxLibrarySource::new(
            "libraries/chat-link",
            host_modules
                .iter()
                .map(|(identity, source)| NxLibraryModule::new(*identity, *source))
                .collect(),
        ))
        .unwrap_or_else(|diagnostics| panic!("host library: {diagnostics:?}"));
    let workspace = NxWorkspace::new(vec![
        NxWorkspaceModule::from_source("main.nx", source).expect("module")
    ])
    .expect("workspace");
    let context = registry
        .build_context()
        .with_implicit_imports(["libraries/chat-link", "@nx/agent"]);
    let artifact = build_workspace_program_artifact(&workspace, "main.nx", &context)
        .unwrap_or_else(|diagnostics| panic!("{diagnostics:?}"));
    link(&artifact, false)
}

/// A `Tool+` field holding a subtype a host library declares. The HIR interpreter rejects this
/// ("expected Tool, got RecordSearchTool") when the subtype and its abstract base are declared in
/// different modules, so the case is held on the IR runtime.
#[test]
fn a_tool_list_holds_a_subtype_declared_in_a_host_library() {
    let program = agent_host_program(
        &[(
            "Tools.nx",
            "import \"@nx/agent\"\n\
             export type RecordSearchTool extends Tool = { recordKind:string maxResults:int = 5 }",
        )],
        "let findPlans(teamSize:int): string* = { \"Team\" }
         let root() = {
           <Agent name=\"support\" tools={
             <WebSearchTool />
             <RecordSearchTool recordKind=\"company\" />
             <FunctionTool function={findPlans} />
           }>Be brief.</Agent>
         }",
    );
    assert_eq!(
        program.modules().collect::<Vec<_>>(),
        [
            "main.nx",
            "@nx/agent/agent.nx",
            "libraries/chat-link/Tools.nx"
        ]
    );
    let agent = program.evaluate_function("root", &[], &options()).unwrap();
    assert_same(
        at(&agent, &["tools"]),
        r#"[
            { "$type": "WebSearchTool" },
            { "$type": "RecordSearchTool", "recordKind": "company", "maxResults": 5 },
            { "$type": "FunctionTool",
              "function": { "$type": "Function", "module": "main.nx", "name": "findPlans" } }
        ]"#,
    );
}

/// A library default that names a value of another module of the library: ReachMe's
/// `agent: Agent = {surveyAgent}`. The HIR interpreter resolves the default in the wrong module's
/// scope ("Undefined variable: surveyAgent"), so the case is held on the IR runtime.
#[test]
fn an_omitted_property_takes_a_library_default_that_names_a_library_agent() {
    let program = agent_host_program(
        &[
            (
                "Agents.nx",
                "import \"@nx/agent\"\n\
                 export let surveyAgent: Agent = <Agent:markdown name=\"survey\">Ask one question at a time.</Agent>",
            ),
            (
                "Steps.nx",
                "import \"@nx/agent\"\n\
                 export abstract external component <FlowStep id:string />\n\
                 export external component <AgentStep extends FlowStep agent: Agent = {surveyAgent} content prompt: string />",
            ),
        ],
        "let root() = { <AgentStep id=\"a\">Ask for the order number.</AgentStep> }",
    );
    let step = program.evaluate_function("root", &[], &options()).unwrap();
    assert_same(
        at(&step, &["agent"]),
        r#"{ "$type": "Agent", "name": "survey", "instructions": "Ask one question at a time." }"#,
    );
    assert_eq!(
        at(&step, &["prompt"]),
        &NxValue::String("Ask for the order number.".into())
    );
}

// ------------------------------------------------------------------------------------------------
// Limits and diagnostics
// ------------------------------------------------------------------------------------------------

/// The limit a resource-limit failure names.
#[track_caller]
fn limit_of<T>(result: Result<T, NxIrRuntimeError>) -> Limit {
    let error = failure(result);
    assert_eq!(error.code(), "nx-ir-resource-limit", "{error}");
    error.diagnostics[0]
        .limit
        .unwrap_or_else(|| panic!("'{error}' names no limit"))
}

fn limit(name: &'static str, value: u64) -> Limit {
    Limit {
        name,
        value: Some(value),
    }
}

#[test]
fn unbounded_recursion_ends_in_a_diagnostic() {
    let program = program("let loop(n:int): int = { loop(n + 1) }\nlet root(): int = { loop(0) }");
    assert_code(
        program.evaluate_function("root", &[], &options()),
        "nx-ir-resource-limit",
        &["call depth 100"],
    );
    assert_eq!(
        limit_of(program.evaluate_function("root", &[], &options())),
        limit("maxCallDepth", 100)
    );

    // The host's limit is the host's to raise; the native stack is still never exhausted.
    let unlimited = RuntimeOptions {
        max_call_depth: u32::MAX,
        ..options()
    };
    // Whichever bound is met first names itself: an unoptimized build's frames can use the stack
    // up before a thousand nodes nest.
    let reached = limit_of(program.evaluate_function("root", &[], &unlimited));
    assert!(
        reached == limit("maxExpressionNesting", 1000)
            || reached == limit("maxStackBytes", NX_DEFAULT_MAX_STACK_BYTES as u64),
        "{reached:?}"
    );
}

#[test]
fn expressions_nested_past_the_bound_name_the_nesting_limit() {
    // A thousand and one nested negations, each a node inside the last. In an optimized build the
    // count is what stops them; an unoptimized build's frames are large enough that the stack
    // bound is met first, so the bound's own value is pinned in every build by the unit test
    // `expressions_nest_exactly_a_thousand_deep` in `nx-ir-runtime`, which starts the count near
    // it. The compiler recurses over them too, so all of it runs on a big stack.
    std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(|| {
            let source = format!(
                "let root(n:int): int = {{ {}n{} }}",
                "-(".repeat(1001),
                ")".repeat(1001)
            );
            let program = program(&source);
            let reached =
                limit_of(program.evaluate_function("root", &[NxValue::Int(1)], &options()));
            assert!(
                reached == limit("maxExpressionNesting", 1000)
                    || (cfg!(debug_assertions)
                        && reached == limit("maxStackBytes", NX_DEFAULT_MAX_STACK_BYTES as u64)),
                "{reached:?}"
            );
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn a_value_nested_too_deeply_names_the_value_nesting_limit() {
    let program = program("let id(x:object): object = { x }");
    let mut value = NxValue::Int(1);
    for _ in 0..300 {
        value = NxValue::Array(vec![value]);
    }
    assert_eq!(
        limit_of(program.evaluate_function("id", &[value], &options())),
        limit("maxValueNesting", 256)
    );
}

/// A function that recurses `n` calls deep, each call several nested expressions.
const PROBE: &str = "let probe(n:int): int = { if n <= 0 { 0 } else { 1 + probe(n - 1) } }";

#[test]
fn a_small_stack_budget_ends_deep_recursion_with_a_diagnostic() {
    let linked = program(PROBE);
    let deep = RuntimeOptions {
        max_call_depth: 10_000,
        ..options()
    };
    let small = RuntimeOptions {
        max_stack_bytes: 64 << 10,
        ..deep.clone()
    };
    let probe = |depth: i64, options: &RuntimeOptions| {
        linked.evaluate_function("probe", &[NxValue::Int(depth)], options)
    };

    // The host said it has 64 KiB free: the recursion ends there, naming the budget in force.
    let error = failure(probe(250, &small));
    assert_eq!(error.code(), "nx-ir-resource-limit");
    assert_eq!(
        error.diagnostics[0].limit,
        Some(limit("maxStackBytes", 65536))
    );
    assert!(error.to_string().contains("65536 bytes"), "{error}");
    // What fits in the budget still evaluates under it.
    assert!(same(&probe(5, &small).unwrap(), &NxValue::Int(5)));

    // The same call under the default budget returns, or meets the bound on nesting, which no
    // budget moves. An unoptimized build's frames are several times larger, so it is given the
    // stack to hold them: the budget is the host's to raise as well as to lower.
    let roomy = RuntimeOptions {
        max_stack_bytes: if cfg!(debug_assertions) {
            64 << 20
        } else {
            NX_DEFAULT_MAX_STACK_BYTES
        },
        ..deep
    };
    std::thread::Builder::new()
        .stack_size(128 << 20)
        .spawn(move || {
            match program(PROBE).evaluate_function("probe", &[NxValue::Int(250)], &roomy) {
                Ok(value) => assert!(same(&value, &NxValue::Int(250))),
                Err(error) => assert_eq!(
                    error.diagnostics[0].limit,
                    Some(limit("maxExpressionNesting", 1000))
                ),
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn the_default_stack_budget_is_a_mebibyte() {
    assert_eq!(NX_DEFAULT_MAX_STACK_BYTES, 1_048_576);
    assert_eq!(options().max_stack_bytes, 1_048_576);
}

#[test]
fn a_deeply_nested_host_value_is_refused_within_the_stack_budget() {
    let program = program(
        "type Box = { inner?:Box }\nlet held(box:Box): Box = { box }\nlet id(x:object): object = { x }",
    );
    // 200 levels: within what a value may nest, and more than a kibibyte of stack to walk.
    let mut boxed = json(r#"{ "$type": "Box" }"#);
    let mut listed = NxValue::Int(1);
    for _ in 0..200 {
        boxed = NxValue::Record {
            type_name: Some("Box".to_string()),
            properties: BTreeMap::from([("inner".to_string(), boxed)]),
        };
        listed = NxValue::Array(vec![listed]);
    }
    let tiny = RuntimeOptions {
        max_stack_bytes: 1 << 10,
        ..options()
    };
    for (function, value) in [("held", &boxed), ("id", &listed)] {
        let error =
            failure(program.evaluate_function(function, std::slice::from_ref(value), &tiny));
        assert_eq!(error.code(), "nx-ir-resource-limit", "{function}");
        assert_eq!(
            error.diagnostics[0].limit,
            Some(limit("maxStackBytes", 1024)),
            "{function}"
        );
    }
    // The values themselves are ones the runtime takes when the stack is there.
    assert!(program
        .evaluate_function("id", &[listed], &options())
        .is_ok());
}

/// The scenario's second half, on a real stack: a thread that has the budget and a margin and
/// no more, so a walk the budget does not bound ends the test run, not just the test.
#[test]
fn a_comparison_far_down_a_recursion_stays_within_a_small_stack() {
    // What the runtime may use past the budget between two checks of it and to report that it
    // met it: the README's 32 KiB in an optimized build. An unoptimized build's frames are
    // several times larger, so there both are, to leave room under the budget for the values.
    const BUDGET: usize = if cfg!(debug_assertions) {
        1 << 20
    } else {
        128 << 10
    };
    const MARGIN: usize = if cfg!(debug_assertions) {
        512 << 10
    } else {
        32 << 10
    };
    let program = program(
        "let burnEq(k:int, a:object, b:object): boolean = { if k <= 0 { a == b } else { burnEq(k - 1, a, b) } }",
    );
    let nested = || {
        (0..100).fold(json(r#"{ "leaf": 1 }"#), |inner, _| NxValue::Record {
            type_name: None,
            properties: BTreeMap::from([("inner".to_string(), inner)]),
        })
    };
    let (left, right) = (nested(), nested());
    let options = RuntimeOptions {
        max_call_depth: 10_000,
        max_stack_bytes: BUDGET,
        ..options()
    };
    let (equal, out_of_stack) = std::thread::Builder::new()
        .stack_size(BUDGET + MARGIN + (8 << 10))
        .spawn(move || {
            let (mut equal, mut out_of_stack) = (0, 0);
            for depth in 0..400 {
                let args = [NxValue::Int(depth), left.clone(), right.clone()];
                match program.evaluate_function("burnEq", &args, &options) {
                    Ok(NxValue::Bool(true)) => equal += 1,
                    Ok(other) => panic!("depth {depth}: {other:?}"),
                    Err(error) => match error.diagnostics[0].limit {
                        Some(reached) if reached == limit("maxStackBytes", BUDGET as u64) => {
                            out_of_stack += 1;
                        }
                        Some(reached) if reached == limit("maxExpressionNesting", 1000) => {}
                        _ => panic!("depth {depth}: {error}"),
                    },
                }
            }
            (equal, out_of_stack)
        })
        .unwrap()
        .join()
        .unwrap();
    // The comparison ran where there was stack for it, and where there was not it said so.
    assert!(equal > 0 && out_of_stack > 0, "{equal} {out_of_stack}");
}

/// A value that is wrong at its innermost level is found wrong in the deepest frame of the walk
/// that checks it, and the diagnostic names where: a path as long as the value is deep. Budgets
/// are swept across the point where the walk first fits, on a thread that has the budget and a
/// margin and no more, so reporting the failure may not take stack in proportion to the path.
#[test]
fn a_failure_at_the_bottom_of_a_deep_value_is_reported_within_a_small_stack() {
    const MARGIN: usize = if cfg!(debug_assertions) {
        512 << 10
    } else {
        32 << 10
    };
    let program = program("type Box = { inner?:Box n?:int }\nlet held(box:Box): int = { 1 }");
    let nested = (0..200).fold(json(r#"{ "$type": "Box", "n": "wrong" }"#), |inner, _| {
        NxValue::Record {
            type_name: Some("Box".to_string()),
            properties: BTreeMap::from([("inner".to_string(), inner)]),
        }
    });

    let (mut out_of_stack, mut reported) = (0, 0);
    let mut budget = 16 << 10;
    // Up from a budget far too small, in steps a frame or two wide, until the walk has fitted
    // for a while.
    while reported < 16 && budget < (64 << 20) {
        let options = RuntimeOptions {
            max_stack_bytes: budget,
            ..options()
        };
        let (program, value) = (program.clone(), nested.clone());
        let error = std::thread::Builder::new()
            .stack_size(budget + MARGIN + (8 << 10))
            .spawn(move || failure(program.evaluate_function("held", &[value], &options)))
            .unwrap()
            .join()
            .unwrap();
        match error.code() {
            "nx-ir-resource-limit" => {
                assert_eq!(
                    error.diagnostics[0].limit,
                    Some(limit("maxStackBytes", budget as u64))
                );
                assert_eq!(reported, 0, "a larger budget was enough: {budget}");
                out_of_stack += 1;
            }
            "nx-ir-boundary-type" => {
                // The whole path, root first: a field and the one value it holds, for each level.
                let message = &error.diagnostics[0].message;
                let path = format!("box{}.n", ".inner[0]".repeat(200));
                assert!(message.contains(&path), "{message}");
                assert_eq!(error.diagnostics[0].argument.as_deref(), Some("box"));
                reported += 1;
            }
            other => panic!("budget {budget}: {other}: {error}"),
        }
        budget += 2 << 10;
    }
    assert!(
        out_of_stack > 0 && reported == 16,
        "{out_of_stack} {reported}"
    );
}

#[test]
fn a_diagnostic_that_is_not_a_resource_limit_names_no_limit() {
    let program = program("let ratio(n:int): int = { n / 0 }");
    let error = failure(program.evaluate_function("ratio", &[NxValue::Int(1)], &options()));
    assert_eq!(error.code(), "nx-ir-division-by-zero");
    assert_eq!(error.diagnostics[0].limit, None);
}

#[test]
fn an_oversized_range_is_refused_before_its_body_runs() {
    let program = program("let root() = { for i in 0..2000000 { i } }");
    assert_code(
        program.evaluate_function("root", &[], &options()),
        "nx-ir-resource-limit",
        &["1000000"],
    );
    assert_eq!(
        limit_of(program.evaluate_function("root", &[], &options())),
        limit("maxRangeLength", 1_000_000)
    );
    let raised = RuntimeOptions {
        max_range_length: 2_000_001,
        ..options()
    };
    match program.evaluate_function("root", &[], &raised) {
        Ok(NxValue::Array(items)) => assert_eq!(items.len(), 2_000_000),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_runtime_failure_names_its_declaration_and_its_span_when_the_image_has_one() {
    let source = "let ratio(n:int): int = { n / 0 }";
    let artifact = artifact(source);
    for debug in [true, false] {
        let error = failure(link(&artifact, debug).evaluate_function(
            "ratio",
            &[NxValue::Int(1)],
            &options(),
        ));
        let diagnostic = &error.diagnostics[0];
        assert_eq!(diagnostic.code, "nx-ir-division-by-zero");
        assert_eq!(diagnostic.declaration.as_deref(), Some("main.nx::ratio"));
        match (&diagnostic.source, debug) {
            (Some(span), true) => {
                assert_eq!(span.identity, "main.nx");
                assert_eq!(&source[span.start as usize..span.end as usize], "n / 0");
            }
            (None, false) => {}
            (span, _) => panic!("debug {debug}: {span:?}"),
        }
    }
}

// ------------------------------------------------------------------------------------------------
// The argument a diagnostic names
// ------------------------------------------------------------------------------------------------

const ARGUMENT_SOURCE: &str = r#"
external component <Button label?:string />

type Item = { quantity:int }
type Order = { items:Item+ }
type Request = { order:Order }
type Req = { n:int share:int = { 100 / n } }
type Calling = { n:int share:int = { hundredth(n) } }
type Unfit = { n:int label:string = { untyped } }
type Endless = { n:int share:int = { spin(n) } }
type Stepper = { step: <function n:int />: int value:int = { <step n={1} /> } }

let hundredth(n:int): int = { 100 / n }
let spin(n:int): int = { spin(n) }
let needsTwo(n:int, m:int): int = { n + m }
let named(n:int): string = { "one" }
let untyped = {five}
let five = 5

let findPlans(teamSize:int, note?:string): string = { "plans" }
let total(request:Request): int = { 1 }
let through(step: <function n:int />: int): int = <step n={1} />
let share(req:Req): int = { req.share }
let calling(req:Calling): int = { req.share }
let unfit(req:Unfit): string = { req.label }
let endless(req:Endless): int = { req.share }
let defaulted(n:int, share:int = { 100 / n }): int = { share }
let inner(n:int): int = { hundredth(n) }
let count(items:Item+): int = { 1 }
let held(o:object): object = { o }
let stepperValue(s:Stepper): int = { s.value }
let stepped(step: <function n:int />: int, value:int = { <step n={1} /> }): int = { value }

component <Counter step:int /> = {
  <Button label="count" />
}
"#;

/// The code and the argument of the one diagnostic a call fails with.
#[track_caller]
fn code_and_argument<T>(result: Result<T, NxIrRuntimeError>) -> (&'static str, Option<String>) {
    let error = failure(result);
    assert_eq!(error.diagnostics.len(), 1, "{error}");
    let diagnostic = &error.diagnostics[0];
    assert_eq!(
        diagnostic.limit.is_some(),
        diagnostic.code == "nx-ir-resource-limit"
    );
    (diagnostic.code, diagnostic.argument.clone())
}

fn function(name: &str) -> NxValue {
    json(&format!(
        r#"{{ "$type": "Function", "module": "main.nx", "name": "{name}" }}"#
    ))
}

/// What a call of `name` fails with when its arguments are passed by name, under `options`.
#[track_caller]
fn by_name(
    program: &Program,
    name: &str,
    args: &str,
    options: &RuntimeOptions,
) -> (&'static str, Option<String>) {
    code_and_argument(program.call_function(&function(name), &fields(args), options))
}

/// What a call of `name` fails with when its arguments are passed by position, under `options`.
#[track_caller]
fn by_position(
    program: &Program,
    name: &str,
    args: &str,
    options: &RuntimeOptions,
) -> (&'static str, Option<String>) {
    let NxValue::Array(args) = json(args) else {
        panic!("expected a list of arguments");
    };
    code_and_argument(program.evaluate_function(name, &args, options))
}

fn named_argument(code: &'static str, argument: &str) -> (&'static str, Option<String>) {
    (code, Some(argument.to_string()))
}

#[test]
fn a_failure_in_a_value_the_host_passed_names_the_parameter_it_was_passed_for() {
    let program = program(ARGUMENT_SOURCE);
    let options = options();
    let wrong_type = named_argument("nx-ir-boundary-type", "teamSize");
    assert_eq!(
        by_name(&program, "findPlans", r#"{ "teamSize": "five" }"#, &options),
        wrong_type
    );
    assert_eq!(
        by_position(&program, "findPlans", r#"["five"]"#, &options),
        wrong_type
    );
    let second = named_argument("nx-ir-boundary-type", "note");
    assert_eq!(
        by_name(
            &program,
            "findPlans",
            r#"{ "teamSize": 5, "note": 7 }"#,
            &options
        ),
        second
    );
    assert_eq!(
        by_position(&program, "findPlans", "[5, 7]", &options),
        second
    );

    // Three levels down: the request, its order, the third of its items, that item's quantity.
    let request = r#"{ "$type": "Request", "order": { "$type": "Order", "items": [
        { "$type": "Item", "quantity": 1 },
        { "$type": "Item", "quantity": 2 },
        { "$type": "Item", "quantity": "three" }
    ] } }"#;
    let deep = named_argument("nx-ir-boundary-type", "request");
    assert_eq!(
        by_name(
            &program,
            "total",
            &format!(r#"{{ "request": {request} }}"#),
            &options
        ),
        deep
    );
    assert_eq!(
        by_position(&program, "total", &format!("[{request}]"), &options),
        deep
    );
    assert_eq!(
        by_name(
            &program,
            "total",
            r#"{ "request": { "$type": "Request", "order": { "$type": "Order", "items": [], "extra": 1 } } }"#,
            &options
        ),
        named_argument("nx-ir-boundary-field", "request")
    );

    let missing = named_argument("nx-ir-arguments", "teamSize");
    assert_eq!(by_name(&program, "findPlans", "{}", &options), missing);
    assert_eq!(by_position(&program, "findPlans", "[]", &options), missing);

    let no_function = named_argument("nx-ir-function-value", "step");
    let record = r#"{ "$type": "Function", "module": "main.nx", "name": "missing" }"#;
    assert_eq!(
        by_name(
            &program,
            "through",
            &format!(r#"{{ "step": {record} }}"#),
            &options
        ),
        no_function
    );
    assert_eq!(
        by_position(&program, "through", &format!("[{record}]"), &options),
        no_function
    );

    // The message names the argument in words as it did.
    let error = failure(program.call_function(
        &function("findPlans"),
        &fields(r#"{ "teamSize": "five" }"#),
        &options,
    ));
    assert_eq!(
        error.diagnostics[0].message,
        "Expected teamSize to be a number."
    );
}

#[test]
fn a_failure_a_default_raises_names_no_argument() {
    let program = program(ARGUMENT_SOURCE);
    let options = options();
    let division = ("nx-ir-division-by-zero", None);
    // A record's defaults are filled in while its argument is checked: a default's expression, a
    // function it calls, and its value not fitting its field.
    assert_eq!(
        by_name(
            &program,
            "share",
            r#"{ "req": { "$type": "Req", "n": 0 } }"#,
            &options
        ),
        division
    );
    assert_eq!(
        by_position(
            &program,
            "share",
            r#"[{ "$type": "Req", "n": 0 }]"#,
            &options
        ),
        division
    );
    assert_eq!(
        by_name(
            &program,
            "calling",
            r#"{ "req": { "$type": "Calling", "n": 0 } }"#,
            &options
        ),
        division
    );
    // The checker does not know the type of an unannotated value declared further down.
    assert_eq!(
        by_name(
            &program,
            "unfit",
            r#"{ "req": { "$type": "Unfit", "n": 1 } }"#,
            &options
        ),
        ("nx-ir-boundary-type", None)
    );
    assert_eq!(
        by_position(
            &program,
            "unfit",
            r#"[{ "$type": "Unfit", "n": 1 }]"#,
            &options
        ),
        ("nx-ir-boundary-type", None)
    );
    assert_eq!(
        by_name(&program, "defaulted", r#"{ "n": 0 }"#, &options),
        division
    );
    assert_eq!(
        by_position(&program, "defaulted", "[0]", &options),
        division
    );
    // A field the host did write is still the host's, in a record whose other field has a default.
    assert_eq!(
        by_name(
            &program,
            "share",
            r#"{ "req": { "$type": "Req", "n": 1, "share": "half" } }"#,
            &options
        ),
        named_argument("nx-ir-boundary-type", "req")
    );
}

/// A `Function` record of `main.nx`, as JSON text.
fn function_json(name: &str) -> String {
    format!(r#"{{ "$type": "Function", "module": "main.nx", "name": "{name}" }}"#)
}

#[test]
fn a_default_that_fails_with_a_code_an_argument_failure_has_names_no_argument() {
    let program = program(ARGUMENT_SOURCE);
    let options = options();
    // No gap in the checker is needed for these: the default calls a function value the host
    // supplied, which is accepted at a function type as any function of the program is, and the
    // call lacks an argument or its result does not fit. The codes alone would name the argument,
    // so these hold the mark a field default's failure is given.
    for (function, code) in [
        ("needsTwo", "nx-ir-arguments"),
        ("named", "nx-ir-boundary-type"),
    ] {
        let stepper = format!(
            r#"{{ "$type": "Stepper", "step": {} }}"#,
            function_json(function)
        );
        assert_eq!(
            by_name(
                &program,
                "stepperValue",
                &format!(r#"{{ "s": {stepper} }}"#),
                &options
            ),
            (code, None)
        );
        assert_eq!(
            by_position(&program, "stepperValue", &format!("[{stepper}]"), &options),
            (code, None)
        );
        // A parameter the host gave nothing for is the function's to fill, and its default's
        // failure is not in an argument whatever its code. Only that the binding is not the
        // host's says so.
        let step = function_json(function);
        assert_eq!(
            by_name(
                &program,
                "stepped",
                &format!(r#"{{ "step": {step} }}"#),
                &options
            ),
            (code, None)
        );
        assert_eq!(
            by_position(&program, "stepped", &format!("[{step}]"), &options),
            (code, None)
        );
    }
    // The record's own function field that names no function is the host's value, and is named.
    assert_eq!(
        by_name(
            &program,
            "stepperValue",
            &format!(
                r#"{{ "s": {{ "$type": "Stepper", "step": {} }} }}"#,
                function_json("missing")
            ),
            &options
        ),
        named_argument("nx-ir-function-value", "s")
    );
    // The defaulted parameter given a value is the host's again.
    let step = function_json("hundredth");
    assert_eq!(
        by_name(
            &program,
            "stepped",
            &format!(r#"{{ "step": {step}, "value": "one" }}"#),
            &options
        ),
        named_argument("nx-ir-boundary-type", "value")
    );
    assert_eq!(
        by_position(
            &program,
            "stepped",
            &format!(r#"[{step}, "one"]"#),
            &options
        ),
        named_argument("nx-ir-boundary-type", "value")
    );
}

#[test]
fn a_failure_inside_the_function_names_no_argument() {
    let program = program(ARGUMENT_SOURCE);
    let options = options();
    // The body, the arguments of a function the body calls, and the result.
    assert_eq!(
        by_name(&program, "inner", r#"{ "n": 0 }"#, &options),
        ("nx-ir-division-by-zero", None)
    );
    let step = |name: &str| {
        format!(r#"{{ "step": {{ "$type": "Function", "module": "main.nx", "name": "{name}" }} }}"#)
    };
    assert_eq!(
        by_name(&program, "through", &step("needsTwo"), &options),
        ("nx-ir-arguments", None)
    );
    assert_eq!(
        by_name(&program, "through", &step("named"), &options),
        ("nx-ir-boundary-type", None)
    );
}

#[test]
fn a_limit_names_no_argument_wherever_it_is_reached() {
    let program = program(ARGUMENT_SOURCE);
    let limited = |result| {
        let error = failure(result);
        assert_eq!(error.code(), "nx-ir-resource-limit", "{error}");
        let diagnostic = &error.diagnostics[0];
        assert_eq!(diagnostic.argument, None, "{error}");
        diagnostic.limit.expect("a limit").name
    };
    let find_plans = function("findPlans");
    let five = fields(r#"{ "teamSize": 5 }"#);
    assert_eq!(
        limited(program.call_function(&find_plans, &five, &input_limit(1))),
        "maxInputSize"
    );

    // The budget is spent while the argument is checked: fifty records under twenty operations.
    let fifty = NxValue::Array(vec![json(r#"{ "$type": "Item", "quantity": 1 }"#); 50]);
    let items = BTreeMap::from([("items".to_string(), fifty.clone())]);
    assert_eq!(
        limited(program.call_function(&function("count"), &items, &budget(20))),
        "maxOperations"
    );
    assert_eq!(
        limited(program.evaluate_function("count", &[fifty], &budget(20))),
        "maxOperations"
    );

    // A default that never returns reaches the call depth, and with that limit raised, the bound
    // on nesting or the stack, whichever an unoptimized build's frames meet first.
    let endless = fields(r#"{ "req": { "$type": "Endless", "n": 1 } }"#);
    assert_eq!(
        limited(program.call_function(&function("endless"), &endless, &options())),
        "maxCallDepth"
    );
    let unlimited = RuntimeOptions {
        max_call_depth: u32::MAX,
        ..options()
    };
    let reached = limited(program.call_function(&function("endless"), &endless, &unlimited));
    assert!(
        reached == "maxExpressionNesting" || reached == "maxStackBytes",
        "{reached}"
    );

    // A value that nests too deeply to be read is refused before it reaches a parameter.
    assert_eq!(
        limited(program.evaluate_function("held", &[nested(300)], &options())),
        "maxValueNesting"
    );
}

#[test]
fn what_is_not_an_argument_of_the_function_names_none() {
    let program = program(ARGUMENT_SOURCE);
    let options = options();
    // One positional argument too many, the record that says which function to call, and what
    // another entry point is given.
    assert_eq!(
        by_position(&program, "inner", "[1, 2]", &options),
        ("nx-ir-arguments", None)
    );
    assert_eq!(
        code_and_argument(program.call_function(&function("missing"), &BTreeMap::new(), &options)),
        ("nx-ir-function-value", None)
    );
    assert_eq!(
        code_and_argument(program.call_function(
            &NxValue::String("findPlans".into()),
            &BTreeMap::new(),
            &options
        )),
        ("nx-ir-function-value", None)
    );
    let init = ComponentInit::default();
    assert_eq!(
        code_and_argument(program.initialize_component(
            "Counter",
            &fields(r#"{ "step": "two" }"#),
            &init,
            &options
        )),
        ("nx-ir-boundary-type", None)
    );
    assert_eq!(
        code_and_argument(program.initialize_component(
            "Counter",
            &BTreeMap::new(),
            &init,
            &options
        )),
        ("nx-ir-boundary-field", None)
    );
}

// ------------------------------------------------------------------------------------------------
// The operation budget
// ------------------------------------------------------------------------------------------------

fn budget(operations: u64) -> RuntimeOptions {
    RuntimeOptions {
        max_operations: Some(operations),
        ..options()
    }
}

/// A budget no evaluation of these tests reaches: what a host sets to read a count and limit
/// nothing.
const AMPLE: u64 = 1 << 40;

/// What a call reports it used: its operations under an ample budget, and its outcome.
fn reported<T>(
    run: impl Fn(&RuntimeOptions) -> Result<T, NxIrRuntimeError>,
) -> (Option<u64>, Result<T, NxIrRuntimeError>) {
    let usage = Arc::new(Usage::new());
    let result = run(&RuntimeOptions {
        usage: Some(Arc::clone(&usage)),
        ..budget(AMPLE)
    });
    (usage.operations(), result)
}

/// What an evaluation costs: the least budget it succeeds under, found by doubling the budget and
/// then bisecting. The usage report gives the same number in one evaluation, which is checked for
/// every count found here.
#[track_caller]
fn cost<T>(run: impl Fn(&RuntimeOptions) -> Result<T, NxIrRuntimeError>) -> u64 {
    let succeeds = |operations: u64| run(&budget(operations)).is_ok();
    let mut high = 1;
    while !succeeds(high) {
        high *= 2;
    }
    let mut low = 0;
    while low < high {
        let middle = low + (high - low) / 2;
        if succeeds(middle) {
            high = middle;
        } else {
            low = middle + 1;
        }
    }
    assert_eq!(reported(&run).0, Some(high), "the usage report");
    high
}

/// Asserts that an evaluation costs exactly `operations`: it succeeds under that budget and fails
/// on the budget under one less.
#[track_caller]
fn assert_costs<T: std::fmt::Debug>(
    operations: u64,
    run: impl Fn(&RuntimeOptions) -> Result<T, NxIrRuntimeError>,
) {
    if let Err(error) = run(&budget(operations)) {
        panic!("fails under a budget of {operations}: {error}");
    }
    assert_eq!(
        limit_of(run(&budget(operations - 1))),
        limit("maxOperations", operations - 1)
    );
    assert_eq!(reported(&run).0, Some(operations), "the usage report");
}

const COST_SOURCE: &str = "
let add(a:int, b:int) = { a + b }
let squares() = { for i in 0..4 { i * i } }
let pick(flag:boolean) = { if flag { 1 } else { for i in 0..1000 { i } } }
let one() = { 1 }
let callOne() = { one() }
let twice(xs:int+) = { xs xs }
let same(xs:int+) = { xs }
let join(a:string, b:string) = { a + b }
let sameText(a:string, b:string) = { a == b }
type Shape = | dot | ring { radius:int } | box { side:int }
let corners(shape:Shape) = { if shape is { dot, ring => 0  box => 4 } }
let triple(n:int) = { n * 3 }
let through(f: <function n:int />: int) = <f n={2} />
let nested() = { for a in 0..1000 { for b in 0..1000 { for c in 0..1000 { a + b + c } } } }
let wide() = { for i in 0..1000000 { i } }
let growList(n:int, xs:int+): int+ = { if n == 0 { xs } else { growList(n - 1, { xs xs }) } }
let growText(n:int, s:string): string = { if n == 0 { s } else { growText(n - 1, s + s) } }
";

fn ints(count: usize) -> NxValue {
    NxValue::Array((0..count as i64).map(NxValue::Int).collect())
}

#[test]
fn an_evaluation_costs_its_nodes_its_items_and_its_text() {
    let program = program(COST_SOURCE);
    let run = |name: &'static str, args: Vec<NxValue>| {
        let program = &program;
        move |options: &RuntimeOptions| program.evaluate_function(name, &args, options)
    };
    // The worked counts of `docs/nx-ir-format.md`: what is evaluated, what is checked against a
    // type on the way in, what is placed, and what is written for the host on the way out.
    //
    // Two arguments checked, three nodes, one number written.
    assert_costs(6, run("add", vec![NxValue::Int(1), NxValue::Int(2)]));
    // The 21 of the loop itself, the three fields of its `Range` checked, and the list and its
    // four numbers written.
    assert_costs(29, run("squares", vec![]));
    // One argument checked, five for the branch taken, and its one-item list and number written.
    assert_costs(8, run("pick", vec![NxValue::Bool(true)]));
    assert_costs(4, run("callOne", vec![]));
    // 500 items checked, 1,003 to build the list, the list and its 1,000 items written.
    assert_costs(2504, run("twice", vec![ints(500)]));
    // A host's list is checked item by item and written item by item, around the one node.
    assert_costs(20_002, run("same", vec![ints(10_000)]));
    // A `concat` of 2,000 code units: two arguments checked, its node and two slots, 31 for the
    // length it builds, and 32 to write the string, one for the value and 31 for its length. A
    // short one pays for no length. `é` is one UTF-16 code unit and two UTF-8 bytes.
    let text = |unit: &str, count: usize| NxValue::String(unit.repeat(count));
    assert_costs(68, run("join", vec![text("a", 1000), text("b", 1000)]));
    assert_costs(68, run("join", vec![text("é", 1000), text("é", 1000)]));
    assert_costs(6, run("join", vec![text("a", 31), text("b", 32)]));
    assert_costs(8, run("join", vec![text("a", 32), text("b", 32)]));
    // An equality of two strings reads them: two arguments checked, its node and two slots, one
    // for the pair and 15 for the 1,000 code units of the shorter, and the boolean written.
    assert_costs(22, run("sameText", vec![text("a", 1000), text("a", 1000)]));
    assert_costs(22, run("sameText", vec![text("a", 1000), text("b", 5000)]));
    assert_costs(7, run("sameText", vec![text("a", 1000), text("a", 63)]));
}

#[test]
fn a_pattern_and_a_callee_cost_one_however_they_are_resolved() {
    let program = program(COST_SOURCE);
    let shape = |text: &str| json(text);
    // `ifIs`, its slot, the literal of the arm taken and the number written are four. The
    // argument is checked: one for a constant case, two for a case and its field. Each pattern
    // tested is one. `dot` is a constant case the runtime evaluates and then compares with the
    // scrutinee, which is one more; `ring` and `box` are cases with fields, which it reads in
    // place and matches by type, comparing nothing.
    for (value, checked, tested) in [
        (r#""dot""#, 1, 2),
        (r#"{ "$type": "Shape.ring", "radius": 1 }"#, 2, 3),
        (r#"{ "$type": "Shape.box", "side": 1 }"#, 2, 4),
    ] {
        let args = vec![shape(value)];
        assert_costs(4 + checked + tested, |options: &RuntimeOptions| {
            program.evaluate_function("corners", &args, options)
        });
    }
    // A function value called by name: the value checked, the named call, its slot callee and
    // the literal argument, then the argument checked and the body of `triple` (the binary node,
    // its slot and its literal), and the number written.
    let triple = json(r#"{ "$type": "Function", "module": "main.nx", "name": "triple" }"#);
    assert_costs(9, |options: &RuntimeOptions| {
        program.evaluate_function("through", std::slice::from_ref(&triple), options)
    });
}

#[test]
fn nested_loops_end_at_the_budget() {
    let program = program(COST_SOURCE);
    let error = failure(program.evaluate_function("nested", &[], &budget(100_000)));
    let diagnostic = &error.diagnostics[0];
    assert_eq!(diagnostic.limit, Some(limit("maxOperations", 100_000)));
    assert_eq!(diagnostic.declaration.as_deref(), Some("main.nx::nested"));
    assert!(diagnostic.source.is_some(), "{diagnostic:?}");
}

#[test]
fn an_absent_budget_is_unlimited() {
    let program = program(COST_SOURCE);
    match program.evaluate_function("wide", &[], &options()) {
        Ok(NxValue::Array(items)) => assert_eq!(items.len(), 1_000_000),
        other => panic!("{other:?}"),
    }
}

/// The source text a diagnostic's span covers.
fn spanned<'a>(error: &NxIrRuntimeError, source: &'a str) -> &'a str {
    let span = error.diagnostics[0]
        .source
        .as_ref()
        .unwrap_or_else(|| panic!("'{error}' carries no span"));
    &source[span.start as usize..span.end as usize]
}

#[test]
fn a_value_that_doubles_on_each_call_is_stopped_at_the_doubling_the_budget_cannot_pay_for() {
    // Sixty doublings would be 2^60 items or code units: without the budget this aborts the
    // process on an allocation failure, inside the default call depth.
    let program = program(COST_SOURCE);
    let list = || NxValue::Array(vec![NxValue::Int(1)]);
    let text = || NxValue::String("x".into());
    let grow = |name: &'static str, doublings: i64, seed: NxValue, operations: u64| {
        program.evaluate_function(name, &[NxValue::Int(doublings), seed], &budget(operations))
    };

    // A list is paid for where it is checked as well as where it is built: `growList` checks its
    // argument on the way in and its declared result on the way out of every call, so a list of
    // 2^k items costs about k times its length to return through k calls. Twelve doublings fit in
    // 100,000 and thirteen do not. Which charge the budget runs out at depends on the doublings
    // asked for, a check of the list or the placing of its items, and either way it is in
    // `growList`. That an item is charged before it is placed is pinned in `nx-ir-runtime`, by
    // the unit test `a_refused_placement_leaves_the_sequence_untouched`.
    match grow("growList", 12, list(), 100_000) {
        Ok(NxValue::Array(items)) => assert_eq!(items.len(), 1 << 12),
        other => panic!("{other:?}"),
    }
    for doublings in [13, 60] {
        let error = failure(grow("growList", doublings, list(), 100_000));
        assert_eq!(
            error.diagnostics[0].limit,
            Some(limit("maxOperations", 100_000))
        );
        assert_eq!(
            error.diagnostics[0].declaration.as_deref(),
            Some("main.nx::growList")
        );
    }

    // A string of 2^j code units costs 2^j / 64 to build, so the doublings through the
    // twenty-first cost 2^16 - 1, and writing the result costs 2^15 more: inside 100,000. The
    // twenty-second would cost 2^16 to build, and is refused at the `concat` that would build it;
    // `tests/allocation.rs` in `nx-ir-runtime` shows that nothing was allocated for it.
    match grow("growText", 21, text(), 100_000) {
        Ok(NxValue::String(built)) => assert_eq!(built.len(), 1 << 21),
        other => panic!("{other:?}"),
    }
    for doublings in [22, 60] {
        let error = failure(grow("growText", doublings, text(), 100_000));
        assert_eq!(
            error.diagnostics[0].limit,
            Some(limit("maxOperations", 100_000))
        );
        assert_eq!(spanned(&error, COST_SOURCE), "s + s");
    }

    // And the count is exact: a doubling whose items the budget covers to the last one runs, and
    // one operation fewer stops it.
    for (name, seed) in [("growList", list()), ("growText", text())] {
        let args = [NxValue::Int(10), seed];
        let run = |options: &RuntimeOptions| program.evaluate_function(name, &args, options);
        assert_costs(cost(run), run);
    }
}

const SHARED_SOURCE: &str = "
external component <Button emits { Tapped { } } />
type Tree = { kids?:Tree+ }
let growTree(n:int, t:Tree): Tree = { if n == 0 { t } else { growTree(n - 1, <Tree kids={ t t } />) } }
let held(n:int): int = { if growTree(n, <Tree />) == <Tree /> { 1 } else { 0 } }
let build(n:int): Tree = { growTree(n, <Tree />) }
let growPair(n:int, t:object): object = { if n == 0 { t } else { growPair(n - 1, <pair a={t} b={t} />) } }
let samePair(n:int): boolean = { growPair(n, <leaf />) == growPair(n, <leaf />) }
let buildPair(n:int): object = { growPair(n, <leaf />) }
let keepPair(n:int): int = { if growPair(n, <leaf />) is { {} => 0  else => 1 } }
let growText(n:int, s:string): string = { if n == 0 { s } else { growText(n - 1, s + s) } }
let repeat(s:string, count:int) = { for i in 0..count { s } }
let fan(n:int, count:int) = { repeat(growText(n, \"x\"), count) }
component <Holder /> = {
  state { view?:object }
  <Button onTapped=<State.Update view={growPair(40, <leaf />)} /> />
}";

/// A value that holds another value twice is one allocation reached by two paths: forty levels of
/// that are 2^40 values to anything that walks them as a tree, built for a few hundred operations.
/// Every walk the runtime makes is either paid for by the budget or follows the sharing, so each
/// of these ends in a diagnostic at once; without the charges none of them ends at all.
#[test]
fn a_value_shared_many_times_over_is_paid_for_wherever_it_is_walked() {
    let program = program(SHARED_SOURCE);
    let limited = budget(100_000);
    let exhausted = limit("maxOperations", 100_000);
    let levels = [NxValue::Int(40)];

    // Checked against a type: each call of `growTree` checks its argument, value by value.
    assert_eq!(
        limit_of(program.evaluate_function("held", &levels, &limited)),
        exhausted
    );
    assert_eq!(
        limit_of(program.evaluate_function("build", &levels, &limited)),
        exhausted
    );
    // Compared: `object` is checked as one opaque value and an element has no declared fields,
    // so nothing has walked these two values until `==` does, pair by pair.
    assert_eq!(
        limit_of(program.evaluate_function("samePair", &levels, &limited)),
        exhausted
    );
    // Written for the host: nothing walks this one until it is returned.
    let error = failure(program.evaluate_function("buildPair", &levels, &limited));
    assert_eq!(error.diagnostics[0].limit, Some(exhausted));
    assert_eq!(
        error.diagnostics[0].declaration.as_deref(),
        Some("main.nx::buildPair")
    );
    assert_eq!(error.diagnostics[0].source, None);
    // Held and never walked: it costs what building it costs, and nothing more.
    assert!(
        cost(|options| program.evaluate_function("keepPair", &levels, options)) < 1000,
        "a value nobody walks is not paid for by its size"
    );

    // Stored in state: the runtime's own depth check follows the sharing, so the batch gets as
    // far as writing the state for the host, which is where the budget refuses it.
    let instance = program
        .initialize_component(
            "Holder",
            &BTreeMap::new(),
            &ComponentInit::default(),
            &options(),
        )
        .unwrap()
        .instance;
    assert_eq!(
        limit_of(program.dispatch_component_actions(&instance, &[tap("h1-1")], &limited)),
        exhausted
    );
}

#[test]
fn a_string_held_many_times_over_is_paid_for_each_time_it_is_written() {
    // One string of 2^14 code units costs 255 operations to build, and a list of 100 references to
    // it 200 more. Written for the host it is 100 strings: each costs one and 256 for its length.
    let program = program(SHARED_SOURCE);
    let args = [NxValue::Int(14), NxValue::Int(100)];
    let run = |options: &RuntimeOptions| program.evaluate_function("fan", &args, options);
    let operations = cost(run);
    assert!(operations > 100 * 257, "{operations}");
    assert_eq!(limit_of(run(&budget(1000))), limit("maxOperations", 1000));
}

const WALK_SOURCE: &str = "
type F = { v:float64 }
type Opt = { a:int = 1 b?:int c?:string }
let selfEq(f:F): boolean = { f == f }
let same(o:object): boolean = { o == o }
let selfEqElement(v:float64): boolean = { same(<box v={v} />) }
let ignore(content c:object): int = { 1 }
let many(xs:object, count:int) = { for i in 0..count { ignore(xs) } }
let repeated(o:object, n:int) = { for i in 0..n { o } }
let passObject(o:object): object = { o }
let patchOnly() = { <Opt.Update b={5} /> }
let cmpMany(a:object, b:object, count:int) = { for i in 0..count { a == b } }
let bindObject(xs:object): int = { ignore(xs) }
external component <Button emits { Tapped { } } />
action Ping = { n:int }
let wideOther(): object = { 1152921504606846977 }
let wideSame(): object = { 1152921504606846976 }
let patWide(): int = { if wideOther() is { 1152921504606846976 => 1  else => 0 } }
let patWideSame(): int = { if wideSame() is { 1152921504606846976 => 1  else => 0 } }
let eqWide(o:object): boolean = { o == wideSame() }
let patHost(o:object): int = { if o is { 1152921504606846976 => 1  else => 0 } }
component <WideChild n:object /> = { <row same={n == 1152921504606846976} /> }
component <WideParent /> = { <WideChild n={1152921504606846976} /> }
component <WideHolder /> = {
  state { held:object = {1152921504606846976} }
  <row same={held == 1152921504606846976} />
}
let button(a:int, b:int) = <Button onTapped=<Ping n={a + b} /> />
let sameButton(a:int, b:int, c:int, d:int): boolean = { button(a, b) == button(c, d) }
component <Keeper /> = {
  state { data?:object n:int = {0} }
  <panel>
    <Button onTapped=<State.Update data=<bag>{for i in 0..50000 { <leaf /> }}</bag> /> />
    <Button onTapped=<State.Update data={data} n={n + 1} /> />
    <Button onTapped=<State.Update data=<box>{data}</box> n={n + 1} /> />
    <Button onTapped=<State.Update data=<leaf /> /> />
  </panel>
}
";

#[test]
fn two_handlers_are_compared_up_to_the_first_captured_value_that_differs() {
    // Each button holds a handler made by one node, which captured the two parameters of
    // `button`. Twenty-three is what surrounds the comparison in `sameButton`; the comparison is
    // the pair of buttons, the pair of handlers, and each pair of captured values compared. The
    // slots of a frame are in one order in every runtime, so the walk stops at the first that
    // differs: a walk to the end would cost one more where both differ.
    let program = program(WALK_SOURCE);
    let run = |args: [i64; 4]| {
        let args = args.map(NxValue::Int);
        let program = &program;
        move |options: &RuntimeOptions| program.evaluate_function("sameButton", &args, options)
    };
    assert_costs(23 + 4, run([1, 2, 1, 2]));
    assert_costs(23 + 3, run([9, 2, 1, 2]));
    assert_costs(23 + 4, run([1, 9, 1, 2]));
    assert_costs(23 + 3, run([9, 9, 1, 2]));
    for (args, equal) in [
        ([1, 2, 1, 2], true),
        ([9, 9, 1, 2], false),
        ([1, 9, 1, 2], false),
    ] {
        for options in [options(), budget(100_000)] {
            assert_eq!(run(args)(&options), Ok(NxValue::Bool(equal)));
        }
    }
}

#[test]
fn an_equality_gives_one_result_with_and_without_a_budget() {
    // A value that holds a NaN is not equal to itself, however it is held: the comparison looks
    // at the values under any budget and under none, and never at whether they are one allocation.
    let program = program(WALK_SOURCE);
    let record = NxValue::Record {
        type_name: None,
        properties: BTreeMap::from([("v".to_string(), NxValue::Float(f64::NAN))]),
    };
    for options in [options(), budget(100_000)] {
        assert_eq!(
            program.evaluate_function("selfEq", std::slice::from_ref(&record), &options),
            Ok(NxValue::Bool(false))
        );
        assert_eq!(
            program.evaluate_function("selfEqElement", &[NxValue::Float(f64::NAN)], &options),
            Ok(NxValue::Bool(false))
        );
        assert_eq!(
            program.evaluate_function("selfEqElement", &[NxValue::Float(1.5)], &options),
            Ok(NxValue::Bool(true))
        );
    }
}

#[test]
fn a_list_bound_to_a_content_parameter_is_paid_for_at_every_call() {
    // The list is built anew for each call, so each call places its items: a host's list at
    // `object`, which is checked as one value, is not copied for the price of a call.
    let program = program(WALK_SOURCE);
    let run = |length: usize, calls: i64| {
        let args = [ints(length), NxValue::Int(calls)];
        let program = &program;
        move |options: &RuntimeOptions| program.evaluate_function("many", &args, options)
    };
    // Two arguments checked; the loop and its `Range`, eight; and for each of ten calls the
    // `call`, its callee and its argument, 100 items bound, the list and the result checked, the
    // body, and the item the loop places; then the list and its ten numbers written.
    assert_costs(2 + 8 + 10 * (3 + 100 + 2 + 1 + 1) + 11, run(100, 10));
    let error = failure(run(20_000, 16_000)(&budget(100_000)));
    let diagnostic = &error.diagnostics[0];
    assert_eq!(diagnostic.limit, Some(limit("maxOperations", 100_000)));
    assert_eq!(diagnostic.declaration.as_deref(), Some("main.nx::ignore"));
    assert_eq!(diagnostic.source, None);
}

#[test]
fn names_a_host_supplied_are_paid_for_by_length_where_they_are_written_and_compared() {
    // A declared name is short and costs nothing. A host may send an object at `object` whose
    // key, or whose `$type`, is as long as it likes, and the Rust runtime copies both each time
    // the object is written: a megabyte key written 20 times is 20 megabytes.
    let program = program(WALK_SOURCE);
    let long = "k".repeat(1 << 20);
    let keyed = NxValue::Record {
        type_name: None,
        properties: BTreeMap::from([(long.clone(), NxValue::Int(1))]),
    };
    let typed = NxValue::Record {
        type_name: Some(long),
        properties: BTreeMap::from([("k".to_string(), NxValue::Int(1))]),
    };
    // Compared with itself, an object costs the pair, the names read and the pair of values: the
    // key twice, once for each record that holds it, or the type name once.
    for (object, names) in [(keyed, 2 << 14), (typed, 1 << 14)] {
        let args = [object.clone(), NxValue::Int(20)];
        let written = cost(|options| program.evaluate_function("repeated", &args, options));
        // Twenty objects, each one for the record, 16,384 for its name and one for its value.
        assert!(written > 20 * (1 << 14), "{written}");
        assert_eq!(
            limit_of(program.evaluate_function("repeated", &args, &budget(100_000))),
            limit("maxOperations", 100_000)
        );
        let compared = cost(|options| {
            program.evaluate_function("same", std::slice::from_ref(&object), options)
        });
        assert!((names..names + 100).contains(&compared), "{compared}");
    }
}

#[test]
fn text_in_a_form_the_runtime_gives_a_meaning_to_is_paid_for_by_its_length() {
    // A host can spell the forms a runtime gives a meaning to: the record a wide integer takes
    // in JSON, and records with the type name or the tag of a handler or a function. What it puts
    // in them is text like any other, written and compared at its length.
    let program = program(WALK_SOURCE);
    let long = "k".repeat(1 << 20);
    let spelled = [
        ("nx.int", "value"),
        ("ActionHandler", "action"),
        ("Function", "module"),
    ]
    .map(|(type_name, field)| NxValue::Record {
        type_name: Some(type_name.to_string()),
        properties: BTreeMap::from([(field.to_string(), NxValue::String(long.clone()))]),
    })
    .into_iter()
    .chain([NxValue::Record {
        type_name: Some("nx.int".to_string()),
        properties: BTreeMap::from([
            ("value".to_string(), NxValue::String("1".to_string())),
            ("extra".to_string(), NxValue::String(long.clone())),
        ]),
    }])
    .chain(
        ["actionHandler", "functionReference"].map(|tag| NxValue::Record {
            type_name: None,
            properties: BTreeMap::from([
                ("$nxKind".to_string(), NxValue::String(tag.to_string())),
                ("text".to_string(), NxValue::String(long.clone())),
            ]),
        }),
    );
    for object in spelled {
        let args = [object.clone(), NxValue::Int(20)];
        let written = cost(|options| program.evaluate_function("repeated", &args, options));
        assert!(written > 20 * (1 << 14), "{written}");
        assert_eq!(
            limit_of(program.evaluate_function("repeated", &args, &budget(100_000))),
            limit("maxOperations", 100_000)
        );
        let compared = cost(|options| {
            program.evaluate_function("same", std::slice::from_ref(&object), options)
        });
        assert!(compared >= 1 << 14, "{compared}");
    }
}

#[test]
fn a_wide_integer_pattern_matches_by_its_digits() {
    // An integer outside JavaScript's safe range is a number like any other here: a pattern that
    // is one matches by equality, and the comparison is paid for. The TypeScript runtime cannot
    // hold such an integer and refuses it where it reads it.
    let program = program(WALK_SOURCE);
    for (function, matched) in [("patWide", 0), ("patWideSame", 1)] {
        let run = |options: &RuntimeOptions| program.evaluate_function(function, &[], options);
        assert_eq!(run(&options()), Ok(NxValue::Int(matched)));
        assert_costs(10, run);
    }
}

#[test]
fn the_json_form_of_a_wide_integer_is_a_record_at_object() {
    // A host that means an integer outside JavaScript's safe range passes `NxValue::Int`. The
    // record canonical JSON spells one with is, at `object`, the record it is: it costs what a
    // record with one string field costs, it is not equal to the program's integer of those
    // digits, and it does not match that integer as a pattern. The TypeScript runtime reads the
    // record the same way, and refuses the program's own integer, which it cannot hold.
    let program = program(WALK_SOURCE);
    let spelled = json(r#"{ "$type": "nx.int", "value": "1152921504606846976" }"#);
    let wide = NxValue::Record {
        type_name: Some("nx.int".to_string()),
        properties: (0..8000)
            .map(|key| (format!("k{key}"), NxValue::Int(key)))
            .chain([(
                "value".to_string(),
                NxValue::String("1152921504606846976".to_string()),
            )])
            .collect(),
    };
    let integer = NxValue::Int(1152921504606846976);
    let run = |function: &'static str, argument: &NxValue| {
        let args = [argument.clone()];
        let program = &program;
        move |options: &RuntimeOptions| program.evaluate_function(function, &args, options)
    };
    // The program's own: the node, the result checked, and one value written.
    assert_costs(3, |options| {
        program.evaluate_function("wideSame", &[], options)
    });
    // Written as a record and its string, where a number is four.
    assert_costs(5, run("passObject", &spelled));
    // One pair: a record is no integer, however wide it is.
    assert_costs(10, run("eqWide", &spelled));
    assert_costs(10, run("eqWide", &wide));
    assert_costs(8, run("patHost", &spelled));
    assert_eq!(run("passObject", &spelled)(&options()), Ok(spelled.clone()));
    assert_eq!(
        run("eqWide", &spelled)(&options()),
        Ok(NxValue::Bool(false))
    );
    assert_eq!(run("patHost", &spelled)(&options()), Ok(NxValue::Int(0)));
    assert_eq!(
        run("same", &spelled)(&budget(100_000)),
        Ok(NxValue::Bool(true))
    );
    assert_eq!(run("eqWide", &integer)(&options()), Ok(NxValue::Bool(true)));
    assert_eq!(run("patHost", &integer)(&options()), Ok(NxValue::Int(1)));

    // The integer stays the integer where a host hands it on: as a prop of a child, and in state
    // passed to the next call. The wrapper in either place, at `object`, is the record.
    let rendered = |component: &str, props: &[(&str, &NxValue)], state: Option<&NxValue>| {
        let props: BTreeMap<String, NxValue> = props
            .iter()
            .map(|(name, value)| (name.to_string(), (*value).clone()))
            .collect();
        let state = state.map(|held| BTreeMap::from([("held".to_string(), held.clone())]));
        let init = ComponentInit {
            state: state.as_ref(),
            ..ComponentInit::default()
        };
        program
            .initialize_component(component, &props, &init, &options())
            .expect("the component initializes")
            .rendered
    };
    let same = json(r#"{ "$type": "row", "same": true }"#);
    let differs = json(r#"{ "$type": "row", "same": false }"#);
    assert_eq!(rendered("WideChild", &[("n", &integer)], None), same);
    assert_eq!(rendered("WideChild", &[("n", &spelled)], None), differs);
    assert_eq!(rendered("WideHolder", &[], None), same);
    assert_eq!(rendered("WideHolder", &[], Some(&integer)), same);
    assert_eq!(rendered("WideHolder", &[], Some(&spelled)), differs);
}

#[test]
fn two_records_are_lined_up_by_name_and_every_name_is_paid_for() {
    // Lining two records up reads the names of both, so a comparison that fails on the names is
    // paid for by the names: a wide object a host passed at `object` is not compared with another
    // for the price of one operation, whichever of the two is the wide one.
    let program = program(WALK_SOURCE);
    let run = |left: &str, right: &str, count: i64| {
        let args = [json(left), json(right), NxValue::Int(count)];
        let program = &program;
        move |options: &RuntimeOptions| program.evaluate_function("cmpMany", &args, options)
    };
    // Three arguments checked, eight for the loop and its `Range`, the `binary` and its two
    // slots, the item placed, and the list and its boolean written: 17, and then the comparison.
    // The pair of records, the pair of values under `a`, and one for each of `b` and `c`, which
    // only one holds.
    assert_costs(17 + 4, run(r#"{"a":1,"b":2}"#, r#"{"a":1,"c":2}"#, 1));
    // The pair of records and the pair under `a`; `b` is held by the second alone, and the first.
    assert_costs(17 + 3, run(r#"{"a":1}"#, r#"{"a":1,"b":2}"#, 1));
    assert_costs(17 + 3, run(r#"{"a":1,"b":2}"#, r#"{"a":1}"#, 1));
    // Records of different types: the pair, and nothing about their fields.
    assert_costs(
        17 + 1,
        run(r#"{"$type":"A","a":1,"b":2}"#, r#"{"$type":"B","a":1}"#, 1),
    );

    let wide = format!(
        "{{{}}}",
        (0..8000)
            .map(|key| format!(r#""k{key}":{key}"#))
            .collect::<Vec<_>>()
            .join(",")
    );
    for (left, right) in [(wide.as_str(), r#"{"x":1}"#), (r#"{"x":1}"#, wide.as_str())] {
        assert!(cost(run(left, right, 1)) > 8000);
        assert_eq!(
            limit_of(run(left, right, 16_000)(&budget(100_000))),
            limit("maxOperations", 100_000)
        );
    }
}

#[test]
fn two_lists_are_compared_in_order_up_to_the_first_pair_that_differs() {
    // A list's items are in one order in every runtime, so a comparison that stops at the first
    // difference costs the same everywhere. Seventeen is what surrounds each comparison in
    // `cmpMany`; the comparison is the pair of lists and each pair of items compared.
    let program = program(WALK_SOURCE);
    let run = |left: &str, right: &str, count: i64| {
        let args = [json(left), json(right), NxValue::Int(count)];
        let program = &program;
        move |options: &RuntimeOptions| program.evaluate_function("cmpMany", &args, options)
    };
    assert_costs(17 + 4, run("[1,2,3]", "[1,2,3]", 1));
    assert_costs(17 + 4, run("[1,2,3]", "[1,2,9]", 1));
    assert_costs(17 + 2, run("[0,1,2]", "[9,1,2]", 1));
    // Lists of different lengths compare no items.
    assert_costs(17 + 1, run("[1,2]", "[1,2,3]", 1));
    // The first items are lists that differ in their second item: the outer pair, the inner
    // pair, and two pairs of numbers. The second items are not reached.
    assert_costs(17 + 4, run("[[1,2],[3,4]]", "[[1,9],[3,4]]", 1));
    // Two records are compared field by field to the end, whichever differs, so the first items
    // cost the pair and both pairs of fields; the list then stops there.
    assert_costs(
        17 + 4,
        run(
            r#"[{"a":1,"b":2},{"a":5}]"#,
            r#"[{"a":9,"b":9},{"a":5}]"#,
            1,
        ),
    );

    // Two lists of 100,000 that differ in their first item cost two operations to compare, under
    // a budget as under none, so 200 comparisons fit a budget of 100,000 many times over.
    let long = |first: i64| {
        NxValue::Array(
            std::iter::once(first)
                .chain(1..100_000)
                .map(NxValue::Int)
                .collect(),
        )
    };
    let args = [long(0), long(-1), NxValue::Int(200)];
    let operations = cost(|options| program.evaluate_function("cmpMany", &args, options));
    assert!(operations < 2000, "{operations}");
}

#[test]
fn a_value_made_of_empty_values_costs_its_length_to_write_and_to_bind() {
    // An empty value takes a place in a list like any other, so a list of them is as long to copy
    // as a list of numbers. A program cannot build one, since sequences flatten, but a host can
    // pass one at `object`: 20,000 of them in a list, as `null` or as `[]`, or under 8,000 keys.
    let program = program(WALK_SOURCE);
    let nulls = format!(r#"{{"a":[{}]}}"#, vec!["null"; 20_000].join(","));
    let empties = format!(r#"{{"a":[{}]}}"#, vec!["[]"; 20_000].join(","));
    let keys = format!(
        "{{{}}}",
        (0..8000)
            .map(|key| format!(r#""k{key}":null"#))
            .collect::<Vec<_>>()
            .join(",")
    );
    for (object, values) in [(nulls, 20_000), (empties, 20_000), (keys, 8000)] {
        let args = [json(&object), NxValue::Int(500)];
        let run = |options: &RuntimeOptions| program.evaluate_function("repeated", &args, options);
        // Written 500 times, it costs its values 500 times.
        assert!(
            cost(|options| {
                program.evaluate_function("repeated", &[args[0].clone(), NxValue::Int(2)], options)
            }) > 2 * values
        );
        assert_eq!(
            limit_of(run(&budget(100_000))),
            limit("maxOperations", 100_000)
        );
    }
    // Bound to a content parameter 10,000 times, a list of 20,000 empty values costs its length
    // each time, as a list of numbers does.
    let args = [
        json(&format!("[{}]", vec!["null"; 20_000].join(","))),
        NxValue::Int(10_000),
    ];
    let error = failure(program.evaluate_function("many", &args, &budget(100_000)));
    assert_eq!(
        error.diagnostics[0].limit,
        Some(limit("maxOperations", 100_000))
    );
    assert_eq!(
        error.diagnostics[0].declaration.as_deref(),
        Some("main.nx::ignore")
    );
}

#[test]
fn every_item_bound_to_a_content_parameter_costs_one_whatever_it_holds() {
    // The argument checked, the `call`, its callee and its slot, the list checked, the body, both
    // results checked, and the number written: nine, and one for each item of the list, empty or
    // not. A list among the items costs one for each item it contributes, and one when it
    // contributes none.
    let program = program(WALK_SOURCE);
    for (list, items) in [
        ("[null]", 1),
        ("[1,null]", 2),
        ("[null,[null],1]", 3),
        ("[[null,null],1]", 3),
        ("[[],[],[1,2,3]]", 5),
    ] {
        let args = [json(list)];
        assert_costs(9 + items, |options: &RuntimeOptions| {
            program.evaluate_function("bindObject", &args, options)
        });
    }
}

#[test]
fn a_patch_that_supplies_a_large_value_again_does_not_walk_it_again() {
    // The depth check after a patch is the runtime's own walk, which nothing pays for. It
    // remembers what it found for the batch, so 4,000 patches that each hand the same 50,000
    // elements back, or wrap them once more, do not walk them 4,000 times.
    let program = program(WALK_SOURCE);
    let instance = program
        .initialize_component(
            "Keeper",
            &BTreeMap::new(),
            &ComponentInit::default(),
            &options(),
        )
        .unwrap()
        .instance;
    let batch = |token: &str, count: usize| -> Vec<NxValue> {
        std::iter::once(tap("h1-1"))
            .chain(std::iter::repeat_n(tap(token), count))
            .collect()
    };
    let started = std::time::Instant::now();
    let kept = program
        .dispatch_component_actions(&instance, &batch("h1-2", 4000), &options())
        .unwrap();
    assert_eq!(kept.state["n"], NxValue::Int(4000));
    // Wrapped once more by each patch, the value nests one level deeper each time. Each batch
    // ends by storing a shallow value, so the state it leaves is never too deep to write and
    // only the check after a patch can refuse it: the element, its content list and a leaf are
    // three levels, so 253 wraps reach the 256th and one more is refused, found by adding the
    // levels remembered for the old value to the depth it now sits at.
    let wrapped = |wraps: usize| {
        let mut entries = batch("h1-3", wraps);
        entries.push(tap("h1-4"));
        program.dispatch_component_actions(&instance, &entries, &options())
    };
    let first_refused = (1..400).find(|wraps| wrapped(*wraps).is_err());
    assert_eq!(first_refused, Some(254));
    assert_eq!(limit_of(wrapped(254)), limit("maxValueNesting", 256));
    // Walking 50,000 elements 4,000 times would take a second in a release build and many in
    // this one; the three batches take a small fraction of that.
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_null_in_an_opaque_host_value_is_the_empty_value_and_one_value_written() {
    // The argument and the result are each checked as one value and the slot is one node. Every
    // value written is one, the empty ones too: the record, the empty value under `a`, the list
    // under `b` and its two empty items, and the empty list under `c`.
    let program = program(WALK_SOURCE);
    let object = json(r#"{ "a": null, "b": [null, null], "c": [] }"#);
    assert_costs(3 + 6, |options: &RuntimeOptions| {
        program.evaluate_function("passObject", std::slice::from_ref(&object), options)
    });
}

#[test]
fn a_field_of_an_update_record_is_checked_for_the_update_record() {
    // The record's node, its literal, the field checked, and the record and its field written.
    let program = program(WALK_SOURCE);
    let run = |options: &RuntimeOptions| program.evaluate_function("patchOnly", &[], options);
    assert_costs(5, run);
    // The third charge is the check of `b`, which belongs to the update record and to no node.
    let error = failure(run(&budget(2)));
    assert_eq!(
        error.diagnostics[0].declaration.as_deref(),
        Some("main.nx::Opt.Update")
    );
    assert_eq!(error.diagnostics[0].source, None);
}

const BUSY_SOURCE: &str = "
external component <Button emits { Tapped { } } />
component <Busy /> = {
  state { items?:int+ }
  <Button onTapped=<State.Update items={for i in 0..300 { i }} /> />
}
type Bag = { items?:int+ }
component <Eager /> = {
  state { bag:Bag = <Bag items={for i in 0..100000 { i }} /> }
  <Button />
}
type Heavy = { bag:Bag = <Bag items={for i in 0..100000 { i }} /> }
component <Costly heavy:Heavy = <Heavy /> /> = {
  state { held?:Heavy }
  <Button />
}";

#[test]
fn a_batch_shares_one_budget_and_leaves_the_instance_usable() {
    let program = program(BUSY_SOURCE);
    let instance = program
        .initialize_component(
            "Busy",
            &BTreeMap::new(),
            &ComponentInit::default(),
            &options(),
        )
        .unwrap()
        .instance;
    let one =
        cost(|options| program.dispatch_component_actions(&instance, &[tap("h1-1")], options));
    // Each handler costs well over a third of the budget, so three of them exceed it together.
    let limited = budget(one * 2);
    assert_eq!(
        limit_of(program.dispatch_component_actions(
            &instance,
            &[tap("h1-1"), tap("h1-1"), tap("h1-1")],
            &limited
        )),
        limit("maxOperations", one * 2)
    );
    assert!(program
        .dispatch_component_actions(&instance, &[tap("h1-1")], &limited)
        .is_ok());
}

#[test]
fn a_state_default_is_under_the_budget() {
    let program = program(BUSY_SOURCE);
    assert_eq!(
        limit_of(program.initialize_component(
            "Eager",
            &BTreeMap::new(),
            &ComponentInit::default(),
            &budget(1000)
        )),
        limit("maxOperations", 1000)
    );
}

#[test]
fn every_component_api_is_under_the_budget() {
    // `Heavy` has a field whose default is a loop of 100,000. It runs when a `Heavy` is
    // constructed, whether as the default of the `heavy` prop or from a host's `{}`, and each API
    // that constructs one is stopped by a budget of 1,000.
    let program = program(BUSY_SOURCE);
    let none = BTreeMap::new();
    let held = fields(r#"{ "held": {} }"#);
    let limited = budget(1000);
    let exhausted = limit("maxOperations", 1000);

    assert_eq!(
        limit_of(program.construct_component_descriptor("Costly", &none, &[], &limited)),
        exhausted
    );
    assert_eq!(
        limit_of(program.evaluate_component("Costly", &none, &none, &limited)),
        exhausted
    );
    assert_eq!(
        limit_of(program.normalize_component_state("Costly", &held, &limited)),
        exhausted
    );
    assert_eq!(
        limit_of(program.apply_component_state_patch(
            "Costly",
            &none,
            &json(r#"{ "held": {} }"#),
            &limited
        )),
        exhausted
    );

    // With no budget each of them evaluates the loop and succeeds.
    assert!(program
        .construct_component_descriptor("Costly", &none, &[], &options())
        .is_ok());
    assert!(program
        .evaluate_component("Costly", &none, &none, &options())
        .is_ok());
    assert!(program
        .normalize_component_state("Costly", &held, &options())
        .is_ok());
    assert!(program
        .apply_component_state_patch("Costly", &none, &json(r#"{ "held": {} }"#), &options())
        .is_ok());
}

#[test]
fn each_call_starts_with_the_whole_budget() {
    let program = program(COST_SOURCE);
    let operations = cost(|options| program.evaluate_function("squares", &[], options));
    let shared = budget(operations * 3 / 2);
    assert!(program.evaluate_function("squares", &[], &shared).is_ok());
    assert!(program.evaluate_function("squares", &[], &shared).is_ok());
}

#[test]
fn call_function_is_under_the_budget() {
    let program = program(COST_SOURCE);
    let squares = json(r#"{ "$type": "Function", "module": "main.nx", "name": "squares" }"#);
    assert_costs(29, |options: &RuntimeOptions| {
        program.call_function(&squares, &BTreeMap::new(), options)
    });
}

// ------------------------------------------------------------------------------------------------
// The input limit
// ------------------------------------------------------------------------------------------------

const INPUT_SOURCE: &str = "
let pass(o:object): object = { o }
let ints(xs:int+) = { xs }
let add(a:int, b:int): int = { a + b }
external component <Button label?:string emits { Tapped { } } />
external component <Text value:string />
component <Card title:string = \"none\" count:int = 0 content body?:object+ /> = {
  <Text value={title} />
}
component <Counter /> = {
  state { count:int = 0 note?:string data?:object }
  <Button onTapped=<State.Update count={count + 1} /> />
}";

fn input_limit(size: u64) -> RuntimeOptions {
    RuntimeOptions {
        max_input_size: Some(size),
        ..options()
    }
}

/// A list nested `levels` deep around one number: its size is `levels + 1`.
fn nested(levels: usize) -> NxValue {
    (0..levels).fold(NxValue::Int(1), |value, _| NxValue::Array(vec![value]))
}

fn object(fields: &[(&str, NxValue)]) -> NxValue {
    NxValue::Record {
        type_name: None,
        properties: fields
            .iter()
            .map(|(name, value)| (name.to_string(), value.clone()))
            .collect(),
    }
}

/// Asserts that a failure is the input limit's, set to `size`, and that it names no declaration
/// and no span: nothing had been evaluated.
#[track_caller]
fn assert_input_refused<T>(result: Result<T, NxIrRuntimeError>, size: u64) {
    let error = failure(result);
    let diagnostic = &error.diagnostics[0];
    assert_eq!(error.code(), "nx-ir-resource-limit", "{error}");
    assert_eq!(
        diagnostic.limit,
        Some(limit("maxInputSize", size)),
        "{error}"
    );
    assert_eq!(
        (&diagnostic.declaration, &diagnostic.source),
        (&None, &None)
    );
}

/// Asserts that the input of a call has exactly the size `size`: the call proceeds under that
/// limit and reports that size, and is refused under one less.
#[track_caller]
fn assert_input_size<T: std::fmt::Debug>(
    size: u64,
    run: impl Fn(&RuntimeOptions) -> Result<T, NxIrRuntimeError>,
) {
    let usage = Arc::new(Usage::new());
    let result = run(&RuntimeOptions {
        usage: Some(Arc::clone(&usage)),
        ..input_limit(size)
    });
    if let Err(error) = result {
        panic!("fails under an input limit of {size}: {error}");
    }
    assert_eq!(usage.input_size(), Some(size));
    assert_eq!(usage.operations(), None);
    assert_input_refused(
        run(&RuntimeOptions {
            usage: Some(Arc::clone(&usage)),
            ..input_limit(size - 1)
        }),
        size - 1,
    );
    assert_eq!((usage.operations(), usage.input_size()), (None, None));
}

fn counter(program: &Program) -> nx_ir_runtime::ComponentInstance {
    program
        .initialize_component(
            "Counter",
            &BTreeMap::new(),
            &ComponentInit::default(),
            &options(),
        )
        .unwrap()
        .instance
}

#[test]
fn the_default_options_set_no_input_limit_and_ask_for_no_report() {
    let options = RuntimeOptions::default();
    assert_eq!(options.max_input_size, None);
    assert!(options.usage.is_none());
    // With no limit a list of a million integers is input like any other.
    let program = program(INPUT_SOURCE);
    match program.evaluate_function("ints", &[ints(1_000_000)], &options) {
        Ok(NxValue::Array(items)) => assert_eq!(items.len(), 1_000_000),
        other => panic!("{other:?}"),
    }
}

#[test]
fn input_over_the_limit_is_refused_before_anything_runs() {
    let program = program(INPUT_SOURCE);
    let usage = Arc::new(Usage::new());
    // A budget of nothing beside the limit: the first node would exhaust it, and it is the input
    // that is reported, with no operation used.
    let limited = RuntimeOptions {
        max_operations: Some(0),
        usage: Some(Arc::clone(&usage)),
        ..input_limit(1000)
    };
    assert_input_refused(
        program.evaluate_function("ints", &[ints(20_000)], &limited),
        1000,
    );
    assert_eq!((usage.operations(), usage.input_size()), (Some(0), None));
}

#[test]
fn every_method_measures_what_the_host_passes_it() {
    // The worked sizes of `docs/nx-ir-format.md`, the same numbers the TypeScript runtime's tests
    // assert, and one call of each method over its limit.
    let program = program(INPUT_SOURCE);
    let none = BTreeMap::new();

    // `evaluate_function`: each positional argument. A list is its items and itself.
    assert_input_size(1001, |options| {
        program.evaluate_function("ints", &[ints(1000)], options)
    });
    assert_input_size(2, |options| {
        program.evaluate_function("add", &[NxValue::Int(1), NxValue::Int(2)], options)
    });
    // Text costs its length, and a name its own.
    let pass = |value: NxValue| {
        let program = &program;
        move |options: &RuntimeOptions| {
            program.evaluate_function("pass", std::slice::from_ref(&value), options)
        }
    };
    assert_input_size(101, pass(NxValue::String("a".repeat(6400))));
    assert_input_size(101, pass(NxValue::String("é".repeat(6400))));
    assert_input_size(
        16_386,
        pass(object(&[(&"k".repeat(1 << 20), NxValue::Int(1))])),
    );
    // The JSON form of a wide integer is the record it is; the integer itself is one value.
    let wide = json(r#"{ "$type": "nx.int", "value": "9007199254740993" }"#);
    assert_input_size(2, pass(wide.clone()));
    assert_input_size(5, pass(NxValue::Array(vec![wide.clone(), wide])));
    assert_input_size(1, pass(NxValue::Int(9_007_199_254_740_993)));
    let text = NxValue::String("9".repeat(1 << 20));
    assert_input_size(
        16_386,
        pass(NxValue::Record {
            type_name: Some("nx.int".to_string()),
            properties: BTreeMap::from([("value".to_string(), text.clone())]),
        }),
    );
    // An object that carries the TypeScript runtime's marking is a plain object here too: the
    // object, its tag, and the string with its 16,384.
    assert_input_size(
        16_387,
        pass(object(&[
            ("$nxKind", NxValue::String("actionHandler".into())),
            ("text", text),
        ])),
    );

    // `call_function`: the function record, and the arguments by name as one record.
    let add = json(r#"{ "$type": "Function", "module": "main.nx", "name": "add" }"#);
    assert_input_size(6, |options| {
        program.call_function(&add, &fields(r#"{ "a": 1, "b": 2 }"#), options)
    });

    // `construct_component_descriptor`: the props as one record, and each content item.
    let props = fields(r#"{ "title": "Home", "count": 3 }"#);
    let content = [NxValue::Int(1), NxValue::Int(2), NxValue::Int(3)];
    assert_input_size(6, |options| {
        program.construct_component_descriptor("Card", &props, &content, options)
    });

    // `initialize_component`: the props, and a state when one is passed. Props left empty are an
    // empty record; a state not passed is not input.
    let init = ComponentInit::default();
    assert_input_size(3, |options| {
        program.initialize_component("Card", &props, &init, options)
    });
    assert_input_size(1, |options| {
        program.initialize_component("Card", &none, &init, options)
    });
    let state = fields(r#"{ "count": 3, "note": "x" }"#);
    let with_state = ComponentInit {
        state: Some(&state),
        ..ComponentInit::default()
    };
    assert_input_size(4, |options| {
        program.initialize_component("Counter", &none, &with_state, options)
    });

    // `evaluate_component`: the props and the state.
    assert_input_size(4, |options| {
        program.evaluate_component("Counter", &none, &state, options)
    });

    // `dispatch_component_actions`: each entry of the batch. An invocation is its record, its
    // token and its action.
    let instance = counter(&program);
    assert_input_size(6, |options| {
        program.dispatch_component_actions(&instance, &[tap("h1-1"), tap("h1-1")], options)
    });

    // `normalize_component_state`: the state.
    assert_input_size(3, |options| {
        program.normalize_component_state("Counter", &state, options)
    });

    // `apply_component_state_patch`: the state and the patch.
    let patch = json(r#"{ "count": 4 }"#);
    assert_input_size(5, |options| {
        program.apply_component_state_patch("Counter", &state, &patch, options)
    });
}

#[test]
fn a_type_name_among_props_is_a_type_name() {
    // The record and the title: a `$type` member that holds a string counts its length alone.
    // The component does not declare it, so the call within the limit is refused for the field,
    // and the one over the limit for its input.
    let program = program(INPUT_SOURCE);
    let props = BTreeMap::from([
        ("$type".to_string(), NxValue::String("Card".into())),
        ("title".to_string(), NxValue::String("Home".into())),
    ]);
    assert_eq!(record_input_size(&props, None), 2);
    let init = ComponentInit::default();
    assert_code(
        program.initialize_component("Card", &props, &init, &input_limit(2)),
        "nx-ir-boundary-field",
        &["$type"],
    );
    assert_input_refused(
        program.initialize_component("Card", &props, &init, &input_limit(1)),
        1,
    );
}

#[test]
fn oversized_input_is_reported_before_any_other_fault_of_the_call() {
    let program = program(INPUT_SOURCE);
    let large = ints(20_000);
    let limited = input_limit(1000);

    // An entrypoint the program lacks, a function record that names nothing, and a component it
    // does not declare.
    assert_input_refused(
        program.evaluate_function("noSuchFunction", std::slice::from_ref(&large), &limited),
        1000,
    );
    assert_code(
        program.evaluate_function("noSuchFunction", &[ints(10)], &limited),
        "nx-ir-missing-entrypoint",
        &[],
    );
    let args = BTreeMap::from([("a".to_string(), large.clone())]);
    assert_input_refused(
        program.call_function(&NxValue::Int(1), &args, &limited),
        1000,
    );
    assert_input_refused(
        program.normalize_component_state("NoSuchComponent", &args, &limited),
        1000,
    );

    // Props of the wrong type beside a state larger than the limit.
    let wrong = fields(r#"{ "title": 5 }"#);
    let state = BTreeMap::from([("data".to_string(), large.clone())]);
    assert_input_refused(
        program.evaluate_component("Card", &wrong, &state, &limited),
        1000,
    );
    assert_code(
        program.evaluate_component("Card", &wrong, &BTreeMap::new(), &limited),
        "nx-ir-boundary-type",
        &["title"],
    );
    let init = ComponentInit {
        state: Some(&state),
        ..ComponentInit::default()
    };
    assert_input_refused(
        program.initialize_component("Card", &wrong, &init, &limited),
        1000,
    );

    // Content, and a patch.
    assert_input_refused(
        program.construct_component_descriptor(
            "Card",
            &BTreeMap::new(),
            std::slice::from_ref(&large),
            &limited,
        ),
        1000,
    );
    let patch = object(&[("data", large)]);
    assert_input_refused(
        program.apply_component_state_patch("Counter", &BTreeMap::new(), &patch, &limited),
        1000,
    );
}

#[test]
fn a_batch_is_measured_whole_before_any_of_it_runs() {
    let program = program(INPUT_SOURCE);
    let instance = counter(&program);
    let usage = Arc::new(Usage::new());
    // A first entry that would run, and exhaust a budget of nothing at its first node, and a
    // second that is too large. The dispatch is refused for its input and no handler has run.
    let large = object(&[("data", ints(20_000))]);
    let limited = RuntimeOptions {
        max_operations: Some(0),
        usage: Some(Arc::clone(&usage)),
        ..input_limit(100)
    };
    assert_input_refused(
        program.dispatch_component_actions(&instance, &[tap("h1-1"), large], &limited),
        100,
    );
    assert_eq!(usage.operations(), Some(0));

    // The instance given is untouched, and dispatches a batch the limit covers.
    let dispatched = program
        .dispatch_component_actions(&instance, &[tap("h1-1")], &input_limit(100))
        .unwrap();
    assert_eq!(dispatched.state.get("count"), Some(&NxValue::Int(1)));
}

#[test]
fn size_is_reported_before_nesting_and_nesting_is_still_refused() {
    let program = program(INPUT_SOURCE);
    let limited = input_limit(1000);
    // Deeper than a host value may nest and larger than the limit: reported for its size. No
    // deeper than this, since dropping a much deeper `NxValue` overflows the stack by itself.
    assert_input_refused(
        program.evaluate_function("pass", &[nested(2000)], &limited),
        1000,
    );
    // Within the limit, at a size of 301, and still too deep: refused for its nesting, which the
    // TypeScript runtime does not bound.
    assert_eq!(input_size(&nested(300), None), 301);
    assert_eq!(
        limit_of(program.evaluate_function("pass", &[nested(300)], &limited)),
        limit("maxValueNesting", 256)
    );
}

#[test]
fn an_input_limit_costs_no_operations() {
    let program = program(INPUT_SOURCE);
    let args = [ints(1000)];
    let unlimited = cost(|options| program.evaluate_function("ints", &args, options));
    let limited = cost(|options| {
        program.evaluate_function(
            "ints",
            &args,
            &RuntimeOptions {
                max_input_size: Some(1001),
                ..options.clone()
            },
        )
    });
    assert_eq!(unlimited, limited);
    // And a budget of nothing does not keep the input from being measured: the call is refused
    // for the budget, having been measured in full.
    let usage = Arc::new(Usage::new());
    let both = RuntimeOptions {
        max_operations: Some(0),
        usage: Some(Arc::clone(&usage)),
        ..input_limit(1001)
    };
    assert_eq!(
        limit_of(program.evaluate_function("ints", &args, &both)),
        limit("maxOperations", 0)
    );
    assert_eq!(
        (usage.operations(), usage.input_size()),
        (Some(0), Some(1001))
    );
}

#[test]
fn an_instance_is_not_input() {
    // The first button of `Keeper` stores 50,000 values in its state. A batch of one small entry
    // against that instance is three, whatever the instance holds.
    let program = program(WALK_SOURCE);
    let instance = program
        .initialize_component(
            "Keeper",
            &BTreeMap::new(),
            &ComponentInit::default(),
            &options(),
        )
        .unwrap()
        .instance;
    let full = program
        .dispatch_component_actions(&instance, &[tap("h1-1")], &options())
        .unwrap();
    match full.state.get("data") {
        Some(NxValue::Record { properties, .. }) => match properties.get("content") {
            Some(NxValue::Array(items)) => assert_eq!(items.len(), 50_000),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
    assert_input_size(3, |options| {
        program.dispatch_component_actions(&full.instance, &[tap("h2-2")], options)
    });
    assert!(program
        .dispatch_component_actions(&full.instance, &[tap("h2-2")], &input_limit(100))
        .is_ok());
}

// ------------------------------------------------------------------------------------------------
// The usage report and the exported measure
// ------------------------------------------------------------------------------------------------

fn with_usage(options: RuntimeOptions) -> (RuntimeOptions, Arc<Usage>) {
    let usage = Arc::new(Usage::new());
    (
        RuntimeOptions {
            usage: Some(Arc::clone(&usage)),
            ..options
        },
        usage,
    )
}

#[test]
fn a_call_reports_the_operations_it_used() {
    let program = program(COST_SOURCE);
    // A call that succeeds reports its count, the least budget it succeeds under.
    let (options, usage) = with_usage(budget(100_000));
    assert!(program.evaluate_function("squares", &[], &options).is_ok());
    assert_eq!((usage.operations(), usage.input_size()), (Some(29), None));

    // A call that fails for its budget reports what it used, which is no more than the budget.
    let (options, usage) = with_usage(budget(10));
    assert_eq!(
        limit_of(program.evaluate_function("squares", &[], &options)),
        limit("maxOperations", 10)
    );
    assert!(
        usage.operations().is_some_and(|used| used <= 10),
        "{usage:?}"
    );

    // A charge the budget refused is not among them. `join` of 2,000 code units checks its two
    // arguments and evaluates its node and two slots, which is five; its sixth charge is 31 for
    // the length the `concat` would build, and a budget of ten does not cover it.
    let text = |unit: &str| NxValue::String(unit.repeat(1000));
    assert_eq!(
        limit_of(program.evaluate_function("join", &[text("a"), text("b")], &options)),
        limit("maxOperations", 10)
    );
    assert_eq!(usage.operations(), Some(5));

    // A failure that is no limit's reports what ran before it.
    let failing = link(&artifact("let ratio(n:int): int = { n / 0 }"), true);
    assert_code(
        failing.evaluate_function("ratio", &[NxValue::Int(1)], &options),
        "nx-ir-division-by-zero",
        &[],
    );
    assert_eq!(usage.operations(), Some(4));
}

#[test]
fn nothing_is_counted_for_the_report_alone_and_a_report_does_not_carry_over() {
    let program = program(COST_SOURCE);
    let (limited, usage) = with_usage(RuntimeOptions {
        max_input_size: Some(5000),
        ..budget(100_000)
    });
    let args = [ints(1000)];
    assert!(program.evaluate_function("same", &args, &limited).is_ok());
    assert_eq!(
        (usage.operations(), usage.input_size()),
        (Some(2002), Some(1001))
    );

    // The same report given to a call with no budget and no limit: both numbers are gone.
    let unlimited = RuntimeOptions {
        usage: Some(Arc::clone(&usage)),
        ..options()
    };
    assert!(program.evaluate_function("same", &args, &unlimited).is_ok());
    assert_eq!((usage.operations(), usage.input_size()), (None, None));

    // Each number is reported for its own option.
    let (only_input, usage) = with_usage(input_limit(5000));
    assert!(program
        .evaluate_function("same", &args, &only_input)
        .is_ok());
    assert_eq!((usage.operations(), usage.input_size()), (None, Some(1001)));
}

#[test]
fn a_dispatch_reports_one_number_for_the_batch() {
    let program = program(COUNTER_SOURCE);
    let instance = program
        .initialize_component(
            "Counter",
            &BTreeMap::new(),
            &ComponentInit::default(),
            &options(),
        )
        .unwrap()
        .instance;
    let dispatch = |entries: usize| {
        let batch = vec![tap("h1-1"); entries];
        let program = &program;
        let instance = &instance;
        move |options: &RuntimeOptions| {
            program.dispatch_component_actions(instance, &batch, options)
        }
    };
    // The render and the state written are paid once, and each handler once for each entry.
    let (none, one, three) = (cost(dispatch(0)), cost(dispatch(1)), cost(dispatch(3)));
    assert!(one > none);
    assert_eq!(three - none, 3 * (one - none));
    let (options, usage) = with_usage(RuntimeOptions {
        max_input_size: Some(100),
        ..budget(100_000)
    });
    assert!(dispatch(3)(&options).is_ok());
    assert_eq!(
        (usage.operations(), usage.input_size()),
        (Some(three), Some(9))
    );
}

#[test]
fn a_value_measured_alone_has_the_size_it_has_in_a_call() {
    let program = program(INPUT_SOURCE);
    let measured = |run: &dyn Fn(&RuntimeOptions)| {
        let (options, usage) = with_usage(input_limit(1 << 30));
        run(&options);
        usage.input_size().expect("an input size")
    };
    let values = [
        NxValue::Null,
        ints(1000),
        NxValue::String("é".repeat(6400)),
        object(&[(&"k".repeat(1 << 20), NxValue::Int(1))]),
        json(r#"{ "$type": "nx.int", "value": "9007199254740993" }"#),
        json(r#"{ "a": [null, [], {}], "b": { "$type": "T", "c": "d" } }"#),
    ];
    for value in &values {
        let alone = input_size(value, None);
        let in_a_call = measured(&|options| {
            program
                .evaluate_function("pass", std::slice::from_ref(value), options)
                .unwrap();
        });
        assert_eq!(alone, in_a_call, "{value:?}");
        // With a limit under the size the measure stops and answers past the limit.
        if alone > 1 {
            assert!(input_size(value, Some(alone - 1)) > alone - 1);
        }
        assert_eq!(input_size(value, Some(alone)), alone);
    }
    // A list of arguments measured as one value is one more than its entries add to a call.
    let together = measured(&|options| {
        let _ = program.evaluate_function("pass", &values, options);
    });
    assert_eq!(
        input_size(&NxValue::Array(values.to_vec()), None),
        together + 1
    );

    // A map is measured as the record it is passed as: props, a state, arguments by name.
    let props = fields(r#"{ "title": "Home", "count": 3 }"#);
    assert_eq!(record_input_size(&props, None), 3);
    assert_eq!(
        measured(&|options| {
            program
                .initialize_component("Card", &props, &ComponentInit::default(), options)
                .unwrap();
        }),
        3
    );
    assert_eq!(record_input_size(&BTreeMap::new(), None), 1);
    // Stopping at the limit: a million integers under a limit of 1,000 are not read to the end.
    assert_eq!(input_size(&ints(1_000_000), Some(1000)), 1001);
    let wide: BTreeMap<String, NxValue> = (0..100_000)
        .map(|key| (format!("k{key}"), NxValue::Int(key)))
        .collect();
    assert_eq!(record_input_size(&wide, Some(1000)), 1001);
}

// ------------------------------------------------------------------------------------------------
// The host boundary
// ------------------------------------------------------------------------------------------------

const LIST_SOURCE: &str = "
abstract type Base = { id:int }
type User extends Base = { name:string }
type Team = { title:string }
external component <Text value:string />
component <Listing subtitle?:string items:string+ owner?:Base /> = {
  <Text value={subtitle ?? \"none\"} />
}";

#[test]
fn host_absence_decodes_by_the_declared_occurrence() {
    let program = program(LIST_SOURCE);
    let init = ComponentInit::default();
    let rendered = program
        .initialize_component(
            "Listing",
            &fields(r#"{ "subtitle": null, "items": "one" }"#),
            &init,
            &options(),
        )
        .unwrap()
        .rendered;
    assert_same(&rendered, r#"{ "$type": "Text", "value": "none" }"#);

    assert_code(
        program.initialize_component(
            "Listing",
            &fields(r#"{ "items": null }"#),
            &init,
            &options(),
        ),
        "nx-ir-boundary-type",
        &["items"],
    );
    assert_code(
        program.initialize_component("Listing", &fields(r#"{ "items": [] }"#), &init, &options()),
        "nx-ir-boundary-type",
        &["items"],
    );
}

#[test]
fn a_host_null_at_an_object_site_is_the_empty_list() {
    // `null` is the empty value before any type is known, and `object` takes any value.
    let program = program("let o(x:object): object = { x }");
    assert_same(
        &program
            .evaluate_function("o", &[NxValue::Null], &options())
            .unwrap(),
        "[]",
    );
    assert_same(
        &program
            .evaluate_function("o", &[json(r#"{ "a": null, "b": [null, 1] }"#)], &options())
            .unwrap(),
        r#"{ "a": [], "b": [[], 1] }"#,
    );
}

#[test]
fn malformed_host_input_is_rejected_with_the_boundary_codes() {
    let program = program(LIST_SOURCE);
    let init = ComponentInit::default();
    let initialize =
        |props: &str| program.initialize_component("Listing", &fields(props), &init, &options());

    assert_code(
        initialize(r#"{ "items": ["a"], "extra": 1 }"#),
        "nx-ir-boundary-field",
        &["extra"],
    );
    assert_code(initialize(r#"{}"#), "nx-ir-boundary-field", &["items"]);
    assert_code(
        initialize(r#"{ "items": ["a"], "owner": { "$type": "Team", "title": "x" } }"#),
        "nx-ir-boundary-type",
        &["Team"],
    );
    assert_code(
        initialize(r#"{ "items": ["a"], "owner": { "id": 1 } }"#),
        "nx-ir-boundary-type",
        &["Base"],
    );
    assert!(initialize(
        r#"{ "items": ["a"], "owner": { "$type": "User", "id": 1, "name": "Ada" } }"#
    )
    .is_ok());
}

// ------------------------------------------------------------------------------------------------
// Components
// ------------------------------------------------------------------------------------------------

const COUNTER_SOURCE: &str = "
external component <Button label?:string emits { Tapped { } } />
external component <TextInput value:string />
action SearchSubmitted = { searchString:string }
action DoSearch = { search:string }
component <Counter /> = {
  state { count:int = 0 note?:string }
  <Button onTapped=<State.Update count={count + 1} /> />
}
component <SearchBox placeholder:string = \"Find\" emits { SearchSubmitted } /> = {
  state { query:string = {placeholder} }
  <TextInput value={query} />
}
component <Page emits { DoSearch } /> = {
  state { count:int = 0 }
  <SearchBox onSearchSubmitted=<DoSearch search={action.searchString} /> />
}";

fn tap(token: &str) -> NxValue {
    json(&format!(
        r#"{{ "$type": "ActionHandlerInvocation", "token": "{token}", "action": {{ "$type": "Button.Tapped" }} }}"#
    ))
}

#[test]
fn initialization_returns_rendered_output_state_and_an_instance() {
    let program = program(COUNTER_SOURCE);
    let initialized = program
        .initialize_component(
            "Counter",
            &BTreeMap::new(),
            &ComponentInit::default(),
            &options(),
        )
        .unwrap();
    assert_same(
        &initialized.rendered,
        r#"{ "$type": "Button", "onTapped": { "$type": "ActionHandler", "action": "Button.Tapped", "token": "h1-1" } }"#,
    );
    assert_same(
        &NxValue::Record {
            type_name: None,
            properties: initialized.state,
        },
        r#"{ "count": 0 }"#,
    );
    assert_eq!(initialized.instance.component(), "Counter");
    assert_eq!(initialized.instance.generation(), 1);
}

#[test]
fn a_handler_invocation_patches_state_and_patches_compound_within_a_batch() {
    let program = program(COUNTER_SOURCE);
    let initialized = program
        .initialize_component(
            "Counter",
            &BTreeMap::new(),
            &ComponentInit::default(),
            &options(),
        )
        .unwrap();
    let dispatched = program
        .dispatch_component_actions(
            &initialized.instance,
            &[tap("h1-1"), tap("h1-1")],
            &options(),
        )
        .unwrap();
    assert_eq!(dispatched.state.get("count"), Some(&NxValue::Int(2)));
    assert!(dispatched.effects.is_empty());
    assert_eq!(
        at(&dispatched.rendered, &["onTapped", "token"]),
        &NxValue::String("h2-1".into())
    );

    // The instance given is untouched: dispatching against it again starts from its state.
    let again = program
        .dispatch_component_actions(&initialized.instance, &[tap("h1-1")], &options())
        .unwrap();
    assert_eq!(again.state.get("count"), Some(&NxValue::Int(1)));
}

#[test]
fn a_stale_token_is_rejected_and_the_instance_survives() {
    let program = program(COUNTER_SOURCE);
    let instance = program
        .initialize_component(
            "Counter",
            &BTreeMap::new(),
            &ComponentInit::default(),
            &options(),
        )
        .unwrap()
        .instance;
    let next = program
        .dispatch_component_actions(&instance, &[tap("h1-1")], &options())
        .unwrap()
        .instance;

    assert_code(
        program.dispatch_component_actions(&next, &[tap("h2-1"), tap("h1-1")], &options()),
        "nx-ir-handler-token",
        &["h1-1"],
    );
    let after = program
        .dispatch_component_actions(&next, &[tap("h2-1")], &options())
        .unwrap();
    assert_eq!(after.state.get("count"), Some(&NxValue::Int(2)));

    assert_code(
        program.dispatch_component_actions(&next, &[json(r#"{ "$type": "Nope" }"#)], &options()),
        "nx-ir-component-action",
        &["Nope"],
    );
    assert_code(
        program.dispatch_component_actions(&next, &[NxValue::Int(1)], &options()),
        "nx-ir-boundary-type",
        &["dispatch entry 0"],
    );
}

#[test]
fn a_parent_bound_handlers_results_are_effects() {
    let program = program(COUNTER_SOURCE);
    let page = program
        .initialize_component(
            "Page",
            &BTreeMap::new(),
            &ComponentInit::default(),
            &options(),
        )
        .unwrap();
    let NxValue::Record {
        type_name,
        properties,
    } = &page.rendered
    else {
        panic!("{:?}", page.rendered);
    };
    assert_eq!(type_name.as_deref(), Some("SearchBox"));

    // Without the parent an ActionHandler record names nothing.
    assert_code(
        program.initialize_component(
            "SearchBox",
            properties,
            &ComponentInit::default(),
            &options(),
        ),
        "nx-ir-boundary-field",
        &["onSearchSubmitted"],
    );

    let init = ComponentInit {
        parent: Some(&page.instance),
        state: None,
    };
    let child = program
        .initialize_component("SearchBox", properties, &init, &options())
        .unwrap();
    let dispatched = program
        .dispatch_component_actions(
            &child.instance,
            &[json(
                r#"{ "$type": "SearchSubmitted", "searchString": "docs" }"#,
            )],
            &options(),
        )
        .unwrap();
    // The handler the child holds is the very handler the parent rendered.
    assert!(child
        .instance
        .bound_handler_is("onSearchSubmitted", &page.instance, "h1-1"));
    assert!(!child
        .instance
        .bound_handler_is("onSearchSubmitted", &page.instance, "h1-2"));
    assert_eq!(dispatched.effects.len(), 1);
    assert_same(
        &dispatched.effects[0],
        r#"{ "$type": "DoSearch", "search": "docs" }"#,
    );
    assert_eq!(dispatched.state, child.state);

    // A malformed payload fails whether or not a handler is bound.
    assert_code(
        program.dispatch_component_actions(
            &child.instance,
            &[json(r#"{ "$type": "SearchSubmitted" }"#)],
            &options(),
        ),
        "nx-ir-boundary-field",
        &["searchString"],
    );
}

#[test]
fn an_invalid_state_or_patch_is_rejected() {
    let program = program(COUNTER_SOURCE);
    let none = BTreeMap::new();
    assert_code(
        program.evaluate_component(
            "Counter",
            &none,
            &fields(r#"{ "count": 1, "extra": 2 }"#),
            &options(),
        ),
        "nx-ir-boundary-field",
        &["extra"],
    );
    assert_code(
        program.normalize_component_state("Counter", &fields(r#"{}"#), &options()),
        "nx-ir-boundary-field",
        &["count"],
    );
    let current = fields(r#"{ "count": 1, "note": "kept" }"#);
    assert_code(
        program.apply_component_state_patch(
            "Counter",
            &current,
            &json(r#"{ "count": "two" }"#),
            &options(),
        ),
        "nx-ir-boundary-type",
        &["count"],
    );
    assert_code(
        program.apply_component_state_patch(
            "Counter",
            &current,
            &json(r#"{ "nope": 1 }"#),
            &options(),
        ),
        "nx-ir-state-field",
        &["nope"],
    );
    assert_code(
        program.apply_component_state_patch(
            "Counter",
            &current,
            &json(r#"{ "$type": "Page.Update" }"#),
            &options(),
        ),
        "nx-ir-state-patch",
        &["Counter.State.Update"],
    );
    // A component has no update record of its own, so a `Counter.Update` patches nothing.
    assert_code(
        program.apply_component_state_patch(
            "Counter",
            &current,
            &json(r#"{ "$type": "Counter.Update", "count": 5 }"#),
            &options(),
        ),
        "nx-ir-state-patch",
        &["Counter.State.Update"],
    );

    let next = program
        .apply_component_state_patch(
            "Counter",
            &current,
            &json(r#"{ "$type": "Counter.State.Update", "count": 5, "note": null }"#),
            &options(),
        )
        .unwrap();
    assert_same(
        &NxValue::Record {
            type_name: None,
            properties: next,
        },
        r#"{ "count": 5 }"#,
    );

    // A supplied state replaces the initial one.
    let init = ComponentInit {
        parent: None,
        state: Some(&current),
    };
    let initialized = program
        .initialize_component("Counter", &none, &init, &options())
        .unwrap();
    assert_eq!(initialized.state, current);
}

#[test]
fn pure_evaluation_and_descriptors_carry_no_tokens() {
    let program = program(COUNTER_SOURCE);
    let rendered = program
        .evaluate_component(
            "Counter",
            &BTreeMap::new(),
            &fields(r#"{ "count": 3 }"#),
            &options(),
        )
        .unwrap();
    assert_same(
        &rendered,
        r#"{ "$type": "Button", "onTapped": { "$type": "ActionHandler", "action": "Button.Tapped" } }"#,
    );

    let descriptor = program
        .construct_component_descriptor(
            "SearchBox",
            &fields(r#"{ "placeholder": "Look" }"#),
            &[],
            &options(),
        )
        .unwrap();
    assert_same(
        &descriptor,
        r#"{ "$type": "SearchBox", "placeholder": "Look" }"#,
    );
    assert_code(
        program.construct_component_descriptor(
            "SearchBox",
            &BTreeMap::new(),
            &[NxValue::Int(1)],
            &options(),
        ),
        "nx-ir-boundary-field",
        &["content"],
    );
}

// ------------------------------------------------------------------------------------------------
// Stored instances
// ------------------------------------------------------------------------------------------------

#[test]
fn a_restored_instance_dispatches_as_the_original_does() {
    let artifact = artifact(COUNTER_SOURCE);
    let first = link(&artifact, false);
    let page = first
        .initialize_component(
            "Page",
            &BTreeMap::new(),
            &ComponentInit::default(),
            &options(),
        )
        .unwrap();
    let NxValue::Record { properties, .. } = &page.rendered else {
        panic!()
    };
    let init = ComponentInit {
        parent: Some(&page.instance),
        state: None,
    };
    let child = first
        .initialize_component("SearchBox", properties, &init, &options())
        .unwrap();
    let counter = first
        .initialize_component(
            "Counter",
            &BTreeMap::new(),
            &ComponentInit::default(),
            &options(),
        )
        .unwrap();

    // A later process: the same images, prepared and linked again.
    let second = link(&artifact, false);
    let stored_counter = serde_json::to_string(&counter.instance).unwrap();
    let restored = second
        .restore_component_instance(&mut serde_json::Deserializer::from_str(&stored_counter))
        .unwrap();
    let original = first
        .dispatch_component_actions(&counter.instance, &[tap("h1-1")], &options())
        .unwrap();
    let replayed = second
        .dispatch_component_actions(&restored, &[tap("h1-1")], &options())
        .unwrap();
    assert_eq!(replayed.rendered, original.rendered);
    assert_eq!(replayed.effects, original.effects);
    assert_eq!(replayed.state, original.state);

    // A child's handler from its parent survives storage and still equals the parent's.
    let stored_child = serde_json::to_string(&child.instance).unwrap();
    let stored_page = serde_json::to_string(&page.instance).unwrap();
    let restored_child = second
        .restore_component_instance(&mut serde_json::Deserializer::from_str(&stored_child))
        .unwrap();
    let restored_page = second
        .restore_component_instance(&mut serde_json::Deserializer::from_str(&stored_page))
        .unwrap();
    let submit = [json(
        r#"{ "$type": "SearchSubmitted", "searchString": "docs" }"#,
    )];
    assert_eq!(
        second
            .dispatch_component_actions(&restored_child, &submit, &options())
            .unwrap()
            .effects,
        first
            .dispatch_component_actions(&child.instance, &submit, &options())
            .unwrap()
            .effects
    );
    assert!(restored_page.same_handler("h1-1", &page.instance, "h1-1"));
    assert!(!restored_page.same_handler("h1-1", &counter.instance, "h1-1"));
    let init = ComponentInit {
        parent: Some(&restored_page),
        state: None,
    };
    assert!(second
        .initialize_component("SearchBox", properties, &init, &options())
        .is_ok());
}

#[test]
fn an_instance_of_another_program_revision_is_refused() {
    let first = program(COUNTER_SOURCE);
    let revised = program(&format!("{COUNTER_SOURCE}\n// revised"));
    let instance = first
        .initialize_component(
            "Counter",
            &BTreeMap::new(),
            &ComponentInit::default(),
            &options(),
        )
        .unwrap()
        .instance;

    assert_code(
        revised.dispatch_component_actions(&instance, &[tap("h1-1")], &options()),
        "nx-ir-component",
        &["another program"],
    );
    let init = ComponentInit {
        parent: Some(&instance),
        state: None,
    };
    assert_code(
        revised.initialize_component("Counter", &BTreeMap::new(), &init, &options()),
        "nx-ir-component",
        &["another program"],
    );
    let stored = serde_json::to_string(&instance).unwrap();
    assert_code(
        revised.restore_component_instance(&mut serde_json::Deserializer::from_str(&stored)),
        "nx-ir-component",
        &["another program"],
    );
}

#[test]
fn an_altered_instance_is_refused() {
    let program = program(COUNTER_SOURCE);
    let instance = program
        .initialize_component(
            "Counter",
            &BTreeMap::new(),
            &ComponentInit::default(),
            &options(),
        )
        .unwrap()
        .instance;
    let stored: serde_json::Value = serde_json::to_value(&instance).unwrap();
    let restore = |altered: &serde_json::Value| program.restore_component_instance(altered.clone());
    assert!(restore(&stored).is_ok());

    // The handler: only a handler node of the declaration it names is one.
    let handler = stored["handlers"][0].as_u64().expect("the handler's value") as usize;
    let node = stored["values"][handler]["Handler"]["node"]
        .as_u64()
        .expect("the handler's node");
    for (field, value) in [
        ("node", serde_json::json!(node - 1)),
        ("node", serde_json::json!(4_000_000_000u32)),
        ("module", serde_json::json!("other.nx")),
        ("declaration", serde_json::json!("Page")),
        ("declaration", serde_json::json!("Nope")),
    ] {
        let mut altered = stored.clone();
        altered["values"][handler]["Handler"][field] = value.clone();
        assert_code(restore(&altered), "nx-ir-component", &[]);
    }

    // The values: an entry names only entries before it, and a token names a handler.
    let count = stored["state"][0][1].as_u64().expect("the count's value") as usize;
    let mut altered = stored.clone();
    altered["values"][handler]["Handler"]["captured"][0] = serde_json::json!(handler);
    assert_code(restore(&altered), "nx-ir-component", &["before"]);
    let mut altered = stored.clone();
    altered["handlers"][0] = serde_json::json!(count);
    assert_code(restore(&altered), "nx-ir-component", &["not a handler"]);
    let mut altered = stored.clone();
    altered["values"][count] =
        serde_json::json!({ "Function": { "module": "main.nx", "name": "nope" } });
    assert_code(restore(&altered), "nx-ir-component", &["nope"]);

    // The state, the props and the handler properties: what the component declares.
    let mut altered = stored.clone();
    altered["values"][count] = serde_json::json!({ "Str": "oops" });
    assert_code(
        restore(&altered),
        "nx-ir-component",
        &["Counter state.count"],
    );
    let mut altered = stored.clone();
    altered["state"] = serde_json::json!([]);
    assert_code(restore(&altered), "nx-ir-component", &["count"]);
    let mut altered = stored.clone();
    altered["state"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!(["bogus", count]));
    assert_code(restore(&altered), "nx-ir-component", &["bogus"]);
    let mut altered = stored.clone();
    altered["props"] = serde_json::json!([["bogus", count]]);
    assert_code(restore(&altered), "nx-ir-component", &["bogus"]);
    for property in ["onTapped", "bogus"] {
        let mut altered = stored.clone();
        altered["handler_props"] = serde_json::json!([[property, handler]]);
        assert_code(restore(&altered), "nx-ir-component", &[property]);
    }

    let mut altered = stored.clone();
    altered["component"] = serde_json::json!("Nope");
    assert_code(restore(&altered), "nx-ir-component", &["Nope"]);
    assert_code(
        restore(&serde_json::json!({ "handlers": 3 })),
        "nx-ir-component",
        &[],
    );
    assert_code(
        restore(&serde_json::json!("nonsense")),
        "nx-ir-component",
        &[],
    );
}

#[test]
fn an_instance_is_tied_to_the_images_and_not_only_to_the_source() {
    // The same source emitted twice, with and without its debug section: the fingerprints are
    // equal and the images are not, and a handler names its node by index into the image.
    let artifact = artifact(COUNTER_SOURCE);
    let (with_debug, stripped) = (link(&artifact, true), link(&artifact, false));
    assert_eq!(
        with_debug.entry().fingerprint(),
        stripped.entry().fingerprint()
    );
    let instance = with_debug
        .initialize_component(
            "Counter",
            &BTreeMap::new(),
            &ComponentInit::default(),
            &options(),
        )
        .unwrap()
        .instance;
    assert_code(
        stripped.dispatch_component_actions(&instance, &[tap("h1-1")], &options()),
        "nx-ir-component",
        &["another program"],
    );
    assert_code(
        stripped.restore_component_instance(serde_json::to_value(&instance).unwrap()),
        "nx-ir-component",
        &["another program"],
    );
}

const NESTING_SOURCE: &str = "
external component <Button emits { Tapped { } } />
type Link = { child?:Link }
component <Deep /> = {
  state { tree?:Link }
  <Button onTapped=<State.Update tree=<Link child={tree} /> /> />
}
component <Holder data:object /> = {
  state { n:int = 0 }
  <Button onTapped=<State.Update n={n + 1} /> />
}
component <Rows items:string+ /> = {
  state { n:int = 0 }
  for item in items { <Button onTapped=<State.Update n={n + 1} /> /> }
}";

/// Runs `test` on a thread with the stack a Rust test thread has by default.
fn on_a_small_stack(test: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(test)
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn a_batch_that_nests_state_past_the_limit_fails_at_the_entry_that_crosses_it() {
    on_a_small_stack(|| {
        let program = program(NESTING_SOURCE);
        let instance = program
            .initialize_component(
                "Deep",
                &BTreeMap::new(),
                &ComponentInit::default(),
                &options(),
            )
            .unwrap()
            .instance;
        let batch = |length: usize| vec![tap("h1-1"); length];
        assert!(program
            .dispatch_component_actions(&instance, &batch(50), &options())
            .is_ok());
        for length in [300, 5_000, 200_000] {
            assert_code(
                program.dispatch_component_actions(&instance, &batch(length), &options()),
                "nx-ir-resource-limit",
                &[],
            );
        }
    });
}

#[test]
fn a_stored_instance_writes_a_shared_value_once_and_nests_no_deeper_than_its_table() {
    on_a_small_stack(|| {
        let program = program(NESTING_SOURCE);

        // Every row's handler captures the whole list; the stored form holds one copy of it.
        let size = |rows: usize| {
            let items: Vec<String> = (0..rows).map(|row| format!("row {row}")).collect();
            let props = fields(&serde_json::json!({ "items": items }).to_string());
            let rows = program
                .initialize_component("Rows", &props, &ComponentInit::default(), &options())
                .unwrap();
            let stored = serde_json::to_string(&rows.instance).unwrap();
            assert!(program
                .restore_component_instance(&mut serde_json::Deserializer::from_str(&stored))
                .is_ok());
            stored.len()
        };
        let (small, large) = (size(10), size(1_000));
        assert!(
            large < small * 200,
            "{small} bytes for 10 rows, {large} for 1,000"
        );

        // A value nested as deeply as the boundary admits round-trips through a deserializer
        // that refuses deep input, and dispatches as the original does.
        let mut data = NxValue::Bool(true);
        for _ in 0..125 {
            data = NxValue::Record {
                type_name: None,
                properties: BTreeMap::from([("inner".to_string(), NxValue::Array(vec![data]))]),
            };
        }
        let props = BTreeMap::from([("data".to_string(), data)]);
        let holder = program
            .initialize_component("Holder", &props, &ComponentInit::default(), &options())
            .unwrap();
        let stored = serde_json::to_string(&holder.instance).unwrap();
        let restored = program
            .restore_component_instance(&mut serde_json::Deserializer::from_str(&stored))
            .unwrap();
        let dispatch = |instance| {
            program
                .dispatch_component_actions(instance, &[tap("h1-1")], &options())
                .unwrap()
        };
        let (original, again) = (dispatch(&holder.instance), dispatch(&restored));
        assert_eq!(original.rendered, again.rendered);
        assert_eq!(original.state, again.state);

        // A table that nests deeper than a stored instance may is refused, not rebuilt.
        let mut altered: serde_json::Value = serde_json::from_str(&stored).unwrap();
        let values = altered["values"].as_array_mut().unwrap();
        let first = values.len();
        values.push(serde_json::json!({ "Bool": true }));
        for index in first..first + 2_000 {
            values.push(serde_json::json!({ "Seq": [index] }));
        }
        assert_code(
            program.restore_component_instance(altered),
            "nx-ir-component",
            &["1024"],
        );

        // So is a table that names one entry twice at every level: small, and enormous written
        // out, which is how dispatch would return it.
        let mut altered: serde_json::Value = serde_json::from_str(&stored).unwrap();
        let data = altered["props"][0][1].clone();
        let values = altered["values"].as_array_mut().unwrap();
        let first = values.len();
        values.push(serde_json::json!({ "Bool": true }));
        for index in first..first + 60 {
            values.push(serde_json::json!({ "Seq": [index, index] }));
        }
        assert_ne!(data, serde_json::json!(first + 60));
        altered["props"][0][1] = serde_json::json!(first + 60);
        assert_code(
            program.restore_component_instance(altered),
            "nx-ir-component",
            &["16777216"],
        );
    });
}

// ------------------------------------------------------------------------------------------------
// Update helpers
// ------------------------------------------------------------------------------------------------

#[test]
fn the_update_helpers_follow_the_intrinsics() {
    let user = json(r#"{ "$type": "User", "name": "Ada", "email": "x@y" }"#);
    let applied = apply(&user, &json(r#"{ "$type": "User.Update", "email": null }"#)).unwrap();
    assert_same(&applied, r#"{ "$type": "User", "name": "Ada" }"#);
    assert_code(
        apply(&user, &json(r#"{ "$type": "Team.Update", "name": "x" }"#)),
        "nx-ir-intrinsic",
        &["Team.Update", "User"],
    );

    let merged = merge(
        &json(r#"{ "$type": "User.Update", "name": "Kai", "email": "a@b" }"#),
        &json(r#"{ "$type": "User.Update", "email": null }"#),
    )
    .unwrap();
    assert_eq!(
        merged,
        json(r#"{ "$type": "User.Update", "name": "Kai", "email": null }"#)
    );

    let changed = diff(&user, &json(r#"{ "$type": "User", "name": "Kai" }"#)).unwrap();
    assert_eq!(
        changed,
        json(r#"{ "$type": "User.Update", "name": "Kai", "email": null }"#)
    );

    let program = program(
        "type User = { name:string email?:string age?:int }
         let root(): User.Update = { <User.Update name=\"x\" /> }",
    );
    assert_eq!(
        program.changed(&json(
            r#"{ "$type": "User.Update", "age": 3, "email": null, "name": "x" }"#
        )),
        Ok(vec![
            "name".to_string(),
            "email".to_string(),
            "age".to_string()
        ])
    );
    assert_code(
        program.changed(&json(r#"{ "$type": "Team.Update" }"#)),
        "nx-ir-intrinsic",
        &["Team.Update"],
    );
    assert_code(
        apply(&NxValue::Int(1), &user),
        "nx-ir-intrinsic",
        &["apply"],
    );
}

// ------------------------------------------------------------------------------------------------
/// A component's derived props record, built, patched and compared like any record.
const PROPS_SOURCE: &str = "
abstract component <Question label:string />
component <Card extends Question title:string subtitle?:string /> = { <Panel /> }
let patched(): Card.Props = {
  apply(<Card.Props label=\"Q\" title=\"Old\" subtitle=\"Sub\" />, <Card.Props.Update title=\"New\" subtitle={} />)
}
let changes(): Card.Props.Update = {
  diff(<Card.Props label=\"Q\" title=\"Old\" />, <Card.Props label=\"Q\" title=\"New\" />)
}
let key(): Card.Props.Property = { Card.Props.Property.label }
";

#[test]
fn a_components_props_record_is_an_ordinary_record() {
    let program = program(PROPS_SOURCE);
    assert_same(
        &program
            .evaluate_function("patched", &[], &options())
            .unwrap(),
        r#"{ "$type": "Card.Props", "label": "Q", "title": "New" }"#,
    );
    assert_same(
        &program
            .evaluate_function("changes", &[], &options())
            .unwrap(),
        r#"{ "$type": "Card.Props.Update", "title": "New" }"#,
    );
    assert_eq!(
        program.evaluate_function("key", &[], &options()),
        Ok(NxValue::String("label".to_string()))
    );
}

#[test]
fn visualizer_declarations_leave_the_image_unchanged() {
    let declarations = "import \"@nx/visualizer\"
type Choice = { value:string label:string }
type Color = string
component <Card title:string /> = { <Panel /> }
let root(): Choice = { <Choice value=\"a\" label=\"A\" /> }
";
    let visualizers = "visualizer Choice = <ElementVisualizer title=label><PropertyVisualizer property=value format=id /></ElementVisualizer>
visualizer Color = <ValueVisualizer format=color />
visualizer Card = <ElementVisualizer title=title />
";
    let image = |source: &str| {
        let artifact = artifact(source);
        assert!(
            artifact.diagnostics.is_empty(),
            "{:#?}",
            artifact.diagnostics
        );
        emit_nx_ir(
            &artifact,
            &NxIrEmitOptions {
                modules: Some(Vec::new()),
                debug: false,
            },
        )
        .expect("nx ir")
        .into_iter()
        .map(|image| {
            // The fingerprint hashes the module's source text, which the visualizer declarations
            // are part of; everything else must match.
            let fingerprint = image.metadata.fingerprint.to_le_bytes();
            let mut bytes = image.bytes;
            let at = bytes
                .windows(fingerprint.len())
                .position(|window| window == fingerprint)
                .expect("the image holds its fingerprint");
            bytes[at..at + fingerprint.len()].fill(0);
            (image.identity, bytes)
        })
        .collect::<BTreeMap<_, _>>()
    };
    assert_eq!(
        image(declarations),
        image(&format!("{declarations}{visualizers}"))
    );
    let program = link(&artifact(&format!("{declarations}{visualizers}")), false);
    assert_same(
        &program.evaluate_function("root", &[], &options()).unwrap(),
        r#"{ "$type": "Choice", "value": "a", "label": "A" }"#,
    );
}

#[test]
fn standard_math_smoke() {
    let source = "import \"@nx/math\" as math\nlet root() = { math.sin(math.pi / 2.0) }";
    let program = program(source);
    assert_eq!(
        program.evaluate_function("root", &[], &options()).unwrap(),
        NxValue::Float(1.0)
    );
}

// ------------------------------------------------------------------------------------------------
// Value constraints
// ------------------------------------------------------------------------------------------------

/// The argument a failure names, if any.
fn argument_of(error: &NxIrRuntimeError) -> Option<&str> {
    error.diagnostics.first()?.argument.as_deref()
}

#[test]
fn a_host_argument_outside_its_constraint_is_refused_naming_the_argument() {
    let program = program("let pick(count: int where in 1..=10): int = { count }");
    assert_eq!(
        program.evaluate_function("pick", &[NxValue::Int(10)], &options()),
        Ok(NxValue::Int(10))
    );
    let error = failure(program.evaluate_function("pick", &[NxValue::Int(11)], &options()));
    assert_eq!(error.code(), "nx-ir-boundary-constraint", "{error}");
    assert_eq!(argument_of(&error), Some("count"));
    assert!(error.to_string().contains("1..=10"), "{error}");
}

#[test]
fn a_nested_host_field_outside_its_constraint_is_refused_with_its_path() {
    let program = program(
        "type Paint = { opacity: float64 where in 0.0..=1.0 }
         let paint(p: Paint) = { p.opacity }",
    );
    let error = failure(program.evaluate_function(
        "paint",
        &[json(r#"{ "$type": "Paint", "opacity": 1.5 }"#)],
        &options(),
    ));
    assert_eq!(error.code(), "nx-ir-boundary-constraint", "{error}");
    assert_eq!(argument_of(&error), Some("p"));
    assert!(error.to_string().contains("opacity"), "{error}");
}

#[test]
fn a_float32_constraint_is_spelled_in_float32_digits() {
    let program = program(
        "let tenth(x: float32 where <= 0.1) = { x }
         let scaled(x: float32) = { tenth(x * 2.0) }",
    );
    let boundary = failure(program.evaluate_function("tenth", &[NxValue::Float(0.2)], &options()));
    assert_eq!(boundary.code(), "nx-ir-boundary-constraint", "{boundary}");
    assert!(
        boundary
            .to_string()
            .contains("Expected x to be in <= 0.1, got 0.2."),
        "{boundary}"
    );
    let check = failure(program.evaluate_function("scaled", &[NxValue::Float(0.1)], &options()));
    assert_eq!(check.code(), "nx-ir-constraint", "{check}");
    assert!(
        check
            .to_string()
            .contains("The value 0.2 for 'x' is outside its constraint <= 0.1."),
        "{check}"
    );
}

const METER_SOURCE: &str = "
external component <Button label?:string emits { Tapped { } } />
action Bump = { by: int where in 1..=5 }
component <Meter step: int where in 1..=10 = 1 emits { Bump } /> = {
  state { count: int where in 0..=3 = 0 }
  <Button onTapped=<State.Update count={count + step} /> />
}";

#[test]
fn a_component_boundary_outside_its_constraint_is_refused() {
    let program = program(METER_SOURCE);
    let init = ComponentInit::default();
    let boundary = |result: Result<_, NxIrRuntimeError>, message: &str| {
        let error = failure(result);
        assert_eq!(error.code(), "nx-ir-boundary-constraint", "{error}");
        assert_eq!(argument_of(&error), None);
        assert!(error.to_string().contains(message), "{error}");
    };
    boundary(
        program
            .initialize_component("Meter", &fields(r#"{ "step": 11 }"#), &init, &options())
            .map(|_| ()),
        "Expected Meter props.step to be in 1..=10, got 11.",
    );
    let state = fields(r#"{ "count": 9 }"#);
    boundary(
        program
            .initialize_component(
                "Meter",
                &fields(r#"{ "step": 2 }"#),
                &ComponentInit {
                    state: Some(&state),
                    ..ComponentInit::default()
                },
                &options(),
            )
            .map(|_| ()),
        "Expected Meter state.count to be in 0..=3, got 9.",
    );
    let meter = program
        .initialize_component("Meter", &fields(r#"{ "step": 2 }"#), &init, &options())
        .unwrap();
    let bump = json(r#"{ "$type": "Bump", "by": 9 }"#);
    boundary(
        program
            .dispatch_component_actions(&meter.instance, &[bump], &options())
            .map(|_| ()),
        "Expected Bump action.by to be in 1..=5, got 9.",
    );
    // A state update the handler computes is checked inside the program.
    let once = program
        .dispatch_component_actions(&meter.instance, &[tap("h1-1")], &options())
        .unwrap();
    let error =
        failure(program.dispatch_component_actions(&once.instance, &[tap("h2-1")], &options()));
    assert_eq!(error.code(), "nx-ir-constraint", "{error}");
    assert_eq!(argument_of(&error), None);
    assert!(
        error
            .to_string()
            .contains("The value 4 for 'count' is outside its constraint 0..=3."),
        "{error}"
    );
}

#[test]
fn a_check_inside_the_program_fails_naming_no_argument() {
    let program = program(
        "let fade(amount: float64 where in 0.0..=1.0) = { amount }
         let twice(x: float64) = { fade(x * 2.0) }",
    );
    assert_eq!(
        program.evaluate_function("twice", &[NxValue::Float(0.5)], &options()),
        Ok(NxValue::Float(1.0))
    );
    let error = failure(program.evaluate_function("twice", &[NxValue::Float(0.75)], &options()));
    assert_eq!(error.code(), "nx-ir-constraint", "{error}");
    assert_eq!(argument_of(&error), None);
    assert!(error.to_string().contains("amount"), "{error}");
}

#[test]
fn checks_fail_at_an_exclusive_end_and_on_nan() {
    let program = program(
        "type Unit = float64 where > 0.0 && < 1.0
         let take(u: Unit) = { u }
         let pass(x: float64) = { take(x) }",
    );
    assert!(program
        .evaluate_function("pass", &[NxValue::Float(0.5)], &options())
        .is_ok());
    for value in [0.0, 1.0, f64::NAN] {
        assert_code(
            program.evaluate_function("pass", &[NxValue::Float(value)], &options()),
            "nx-ir-constraint",
            &["u"],
        );
    }
}

#[test]
fn a_float32_bound_admits_the_float32_it_names() {
    let program = program("let f(x: float32 where <= 0.1) = { x }");
    assert!(program
        .evaluate_function("f", &[NxValue::Float(0.1)], &options())
        .is_ok());
}

#[test]
fn a_sequence_is_checked_item_by_item_and_costs_one_per_item() {
    let program = program(
        "type Score = int where >= 0
         let scores(xs: int+): Score+ = { for x in xs { x - 1 } }",
    );
    assert_same(
        &program
            .evaluate_function("scores", &[json("[1, 2]")], &options())
            .unwrap(),
        "[0, 1]",
    );
    assert_code(
        program.evaluate_function("scores", &[json("[1, 0]")], &options()),
        "nx-ir-constraint",
        &["result", "-1"],
    );
    let plain = program_cost("let scores(xs: int+): int+ = { for x in xs { x - 1 } }");
    let checked = program_cost(
        "type Score = int where >= 0
         let scores(xs: int+): Score+ = { for x in xs { x - 1 } }",
    );
    // The check node, then one for each of the three items.
    assert_eq!(checked, plain + 4);
}

fn program_cost(source: &str) -> u64 {
    let program = program(source);
    cost(|options| program.evaluate_function("scores", &[json("[1, 2, 3]")], options))
}

#[test]
fn interval_patterns_match_their_ranges_and_cost_what_a_literal_does() {
    let program = program(
        r#"let flag(n: int) = { if n is { < 0, > 100 => "out" else => "in" } }
           let half(x: float64) = { if x is { in 0.0..0.5 => "low" in 0.5..=1.0 => "high" } }
           let literal(n: int) = { if n is { 0 => "zero" else => "other" } }
           let ranged(n: int) = { if n is { in 0..=0 => "zero" else => "other" } }"#,
    );
    for (value, expected) in [(-1, "out"), (0, "in"), (100, "in"), (101, "out")] {
        assert_eq!(
            program.evaluate_function("flag", &[NxValue::Int(value)], &options()),
            Ok(NxValue::String(expected.into())),
            "{value}"
        );
    }
    assert_eq!(
        program.evaluate_function("half", &[NxValue::Float(0.5)], &options()),
        Ok(NxValue::String("high".into()))
    );
    assert_eq!(
        program.evaluate_function("half", &[NxValue::Float(f64::NAN)], &options()),
        Ok(NxValue::Null)
    );
    let literal = cost(|options| program.evaluate_function("literal", &[NxValue::Int(1)], options));
    let ranged = cost(|options| program.evaluate_function("ranged", &[NxValue::Int(1)], options));
    assert_eq!(literal, ranged);
}

#[test]
fn a_host_record_with_only_a_same_named_base_is_rejected() {
    let modules = [
        ("main.nx", "import { Shape } from \"./expected.nx\"\nimport { Other } from \"./wrong.nx\"\nlet f(s:Shape): string = { \"ok\" }"),
        ("expected.nx", "export abstract type Shape = { label?:string }\nexport type Good extends Shape = { r:int }"),
        ("wrong.nx", "abstract type Shape = { label?:string }\nexport type Other extends Shape = { r:int }"),
    ];
    let workspace = NxWorkspace::new(
        modules
            .into_iter()
            .map(|(identity, source)| NxWorkspaceModule::from_source(identity, source).unwrap())
            .collect(),
    )
    .unwrap();
    let artifact =
        build_workspace_program_artifact(&workspace, "main.nx", &ProgramBuildContext::empty())
            .unwrap();
    let runtime = link(&artifact, false);
    let function = json(r#"{"$type":"Function","module":"main.nx","name":"f"}"#);
    assert_code(
        runtime.call_function(
            &function,
            &fields(r#"{"s":{"$type":"Other","r":1}}"#),
            &options(),
        ),
        "nx-ir-boundary-type",
        &["Shape", "Other"],
    );
    assert_same(
        &runtime
            .call_function(
                &function,
                &fields(r#"{"s":{"$type":"Good","r":1}}"#),
                &options(),
            )
            .unwrap(),
        r#""ok""#,
    );
}

#[test]
fn program_internal_component_descriptors_keep_defaults_handlers_and_cost() {
    let runtime = program(include_str!(
        "../../../../runtime/typescript/test/retirement-descriptor.nx"
    ));
    let (options, usage) = with_usage(budget(100_000));
    let value = runtime.evaluate_function("root", &[], &options).unwrap();
    assert_same(
        &value,
        r#"{"$type":"Child","label":"default","onTap":{"$type":"ActionHandler","action":"Child.Tap"}}"#,
    );
    assert_eq!(usage.operations(), Some(16));
}

#[test]
fn component_boundary_widths_and_nominal_cases_are_validated() {
    let runtime = program(
        r#"
        type Tone = light | dark
        type Contact = { title:string subtitle:string }
        component <Table sortBy:Contact.Property /> = { <TableView sortBy={sortBy} /> }
        component <Sorted /> = { <Table sortBy={Contact.Property.subtitle} /> }
        component <Panel n:int32 = 1 tone:Tone = light emits { Done { tone:Tone } } /> = {
          <Text n={n} tone={tone} />
        }
        action Report = { tone:Tone }
        component <Parent emits { Report } /> = {
          <Panel onDone=<Report tone={action.tone} /> />
        }
        external component <External label:string = "hello" /> = { state { count:int = 0 } }
        abstract component <Base />
    "#,
    );
    let init = |name: &str, props: BTreeMap<String, NxValue>| {
        runtime.initialize_component(name, &props, &ComponentInit::default(), &options())
    };
    assert_same(
        &init("Panel", fields(r#"{"n":42,"tone":"dark"}"#))
            .unwrap()
            .rendered,
        r#"{"$type":"Text","n":42,"tone":"dark"}"#,
    );
    assert_code(
        init("Panel", fields(r#"{"n":2147483648}"#)),
        "nx-ir-boundary-type",
        &["int32"],
    );
    assert_code(
        init("Panel", fields(r#"{"tone":"blue"}"#)),
        "nx-ir-boundary-type",
        &["Tone"],
    );
    assert_same(
        &init("Table", fields(r#"{"sortBy":"title"}"#))
            .unwrap()
            .rendered,
        r#"{"$type":"TableView","sortBy":"title"}"#,
    );
    assert_same(
        &init("Sorted", BTreeMap::new()).unwrap().rendered,
        r#"{"$type":"Table","sortBy":"subtitle"}"#,
    );
    assert_code(
        init("Table", fields(r#"{"sortBy":"nickname"}"#)),
        "nx-ir-boundary-type",
        &["Contact.Property"],
    );
    let external = runtime
        .construct_component_descriptor("External", &BTreeMap::new(), &[], &options())
        .unwrap();
    assert_same(&external, r#"{"$type":"External","label":"hello"}"#);
    assert_code(
        runtime.construct_component_descriptor(
            "External",
            &fields(r#"{"count":3}"#),
            &[],
            &options(),
        ),
        "nx-ir-boundary-field",
        &["count"],
    );
    assert!(init("Base", BTreeMap::new()).is_err());
    let parent = init("Parent", BTreeMap::new()).unwrap();
    let NxValue::Record { properties, .. } = &parent.rendered else {
        panic!("expected Panel")
    };
    let child = runtime
        .initialize_component(
            "Panel",
            properties,
            &ComponentInit {
                parent: Some(&parent.instance),
                state: None,
            },
            &options(),
        )
        .unwrap();
    let result = runtime
        .dispatch_component_actions(
            &child.instance,
            &[json(r#"{"$type":"Panel.Done","tone":"dark"}"#)],
            &options(),
        )
        .unwrap();
    assert_eq!(result.effects.len(), 1);
    assert_same(&result.effects[0], r#"{"$type":"Report","tone":"dark"}"#);
    assert!(runtime
        .dispatch_component_actions(&child.instance, &[json(r#"{"tone":"dark"}"#)], &options())
        .is_err());
    assert!(runtime
        .dispatch_component_actions(
            &child.instance,
            &[json(r#"{"$type":"ActionHandlerInvocation","token":42}"#)],
            &options()
        )
        .is_err());
}

#[test]
fn an_imported_components_handler_binds_its_action_wherever_it_is_written() {
    let base = r#"
      export abstract external component <Element />
      export external component <Field extends Element emits { Changed { value:string } } />
      export external component <Frame extends Element content child:Element />
      export type Held = { editor:Element  name:string = "held" }
      export let <Placed editor:Element />: Element = <Frame>{editor}</Frame>
    "#;
    let more = r#"
      import "./base.nx"
      export external component <Input extends Element emits { Changed { value:string } } />
      export let <Placed editor:Element />: Element = <Frame>{editor}</Frame>
    "#;
    let handled = "<Field onChanged=<Form.Edited text={action.value} /> />";
    for (top, body) in [
        // A function's property, plain and conditional.
        ("", format!("<Framed editor={handled} />")),
        ("", format!("<Framed if on {{ editor={handled} }} else {{ editor=<Field /> }} />")),
        ("", format!("<Framed if on is {{ true => editor={handled} else => editor=<Field /> }} />")),
        // A record's property.
        ("", format!("<Opened slot=<Slot editor={handled} /> />")),
        // A property of a function held in a prop.
        ("", format!("<look editor={handled} />")),
        // The same of tags that are imported too.
        ("", format!("<Placed editor={handled} />")),
        (
            "",
            format!("<Opened slot=<Slot editor={{<Held if on {{ editor={handled} }} else {{ editor=<Field /> }} />.editor}} /> />"),
        ),
        // A tag and a component reached through a namespace.
        (
            "import \"./more.nx\" as more",
            "<more.Placed editor=<more.Input onChanged=<Form.Edited text={action.value} /> /> />"
                .to_string(),
        ),
        // The main module's `provide`, of one value and of a bundle.
        (
            "provide env.slot = <Field onChanged=<Form.Edited text={action.value} /> />",
            "<Frame>{env.slot}</Frame>".to_string(),
        ),
        (
            "provide env with { slot=<Field onChanged=<Form.Edited text={action.value} /> /> }",
            "<Frame>{env.slot}</Frame>".to_string(),
        ),
    ] {
        let main = format!(
            r#"
              import "./base.nx"
              {top}
              environment slot: Element = <Field />
              type Slot = {{ editor:Element  name:string = "slot" }}
              type Look = <function editor:Element />: Element
              let <Framed editor:Element />: Element = <Frame>{{editor}}</Frame>
              let <Opened slot:Slot />: Element = <Frame>{{slot.editor}}</Frame>
              component <Form on:boolean = true look:Look = {{Framed}} emits {{ Edited {{ text:string }} }} /> =
                {{ {body} }}
            "#
        );
        let workspace = NxWorkspace::new(
            [("main.nx", main.as_str()), ("base.nx", base), ("more.nx", more)]
                .into_iter()
                .map(|(identity, source)| NxWorkspaceModule::from_source(identity, source).unwrap())
                .collect(),
        )
        .unwrap();
        let artifact =
            build_workspace_program_artifact(&workspace, "main.nx", &ProgramBuildContext::empty())
                .unwrap_or_else(|error| panic!("{top}{body}: {error:?}"));
        let runtime = link(&artifact, false);
        let form = runtime
            .initialize_component(
                "Form",
                &BTreeMap::new(),
                &ComponentInit::default(),
                &options(),
            )
            .unwrap_or_else(|error| panic!("{top}{body}: {error:?}"));
        let NxValue::Record { properties, .. } = &form.rendered else {
            panic!("{top}{body}: expected Frame")
        };
        let NxValue::Record {
            type_name: Some(field),
            properties,
        } = &properties["child"]
        else {
            panic!("{top}{body}: expected Field")
        };
        let token = token_of(properties.get("onChanged"));
        let invocation = format!(
            r#"{{"$type":"ActionHandlerInvocation","token":"{token}","action":{{"$type":"{field}.Changed","value":"hi"}}}}"#
        );
        let result = runtime
            .dispatch_component_actions(&form.instance, &[json(&invocation)], &options())
            .unwrap_or_else(|error| panic!("{top}{body}: {error:?}"));
        assert_eq!(result.effects.len(), 1, "{top}{body}");
        assert_eq!(
            result.effects[0],
            json(r#"{"$type":"Form.Edited","text":"hi"}"#),
            "{top}{body}"
        );
    }
}

#[test]
fn an_imported_components_handler_inside_another_handler_binds_its_own_action() {
    // The two payloads share no field, so the inner body only compiles against its own action.
    let base = r#"
      export abstract external component <Element />
      export external component <Field extends Element emits { Changed { value:string } } />
      export external component <Group extends Element emits { Grouped { size:int } } />
    "#;
    let main = r#"
      import "./base.nx"
      let <Same editor:Element />: Element = {editor}
      component <Form emits { Edited { text:string } Opened { size:int editor:Element } } /> = {
        <Group onGrouped=<Form.Opened
          size={action.size}
          editor=<Same editor=<Field onChanged=<Form.Edited text={action.value} /> /> />
        /> />
      }
    "#;
    let workspace = NxWorkspace::new(
        [("main.nx", main), ("base.nx", base)]
            .into_iter()
            .map(|(identity, source)| NxWorkspaceModule::from_source(identity, source).unwrap())
            .collect(),
    )
    .unwrap();
    let artifact =
        build_workspace_program_artifact(&workspace, "main.nx", &ProgramBuildContext::empty())
            .expect("each handler reads its own action");
    let runtime = link(&artifact, false);
    let form = runtime
        .initialize_component(
            "Form",
            &BTreeMap::new(),
            &ComponentInit::default(),
            &options(),
        )
        .unwrap();
    let NxValue::Record { properties, .. } = &form.rendered else {
        panic!("expected Group")
    };
    let token = token_of(properties.get("onGrouped"));
    let invocation = format!(
        r#"{{"$type":"ActionHandlerInvocation","token":"{token}","action":{{"$type":"Group.Grouped","size":3}}}}"#
    );
    let opened = runtime
        .dispatch_component_actions(&form.instance, &[json(&invocation)], &options())
        .unwrap();
    // A handler inside an effect has no token to dispatch, but it is one, of its own action.
    assert_same(
        &opened.effects[0],
        r#"{"$type":"Form.Opened","size":3,"editor":{"$type":"Field","onChanged":{"$type":"ActionHandler","action":"Field.Changed"}}}"#,
    );
}

#[test]
fn imported_component_actions_use_the_declaring_modules_payload_and_defaults() {
    let modules = [
        (
            "main.nx",
            r#"
          import { Base, Box } from "./base.nx"
          action Submitted = { query:int }
          action Report = { query:string }
          component <Local extends Base /> = { <Text label={label} /> }
          component <Parent emits { Report } /> = { <Local onSubmitted=<Report query={action.query} /> /> }
          component <Imported emits { Report } /> = { <Box onSubmitted=<Report query={action.query} /> /> }
        "#,
        ),
        (
            "base.nx",
            r#"
          action Submitted = { query:string }
          export abstract component <Base label:string = "default" emits { Submitted } />
          export component <Box extends Base /> = { <Text label={label} /> }
        "#,
        ),
    ];
    let workspace = NxWorkspace::new(
        modules
            .into_iter()
            .map(|(identity, source)| NxWorkspaceModule::from_source(identity, source).unwrap())
            .collect(),
    )
    .unwrap();
    let artifact =
        build_workspace_program_artifact(&workspace, "main.nx", &ProgramBuildContext::empty())
            .unwrap();
    let runtime = link(&artifact, false);
    let (parent_name, child_name) = ("Parent", "Local");
    let parent = runtime
        .initialize_component(
            parent_name,
            &BTreeMap::new(),
            &ComponentInit::default(),
            &options(),
        )
        .unwrap();
    let NxValue::Record { properties, .. } = &parent.rendered else {
        panic!("expected child")
    };
    let child = runtime
        .initialize_component(
            child_name,
            properties,
            &ComponentInit {
                parent: Some(&parent.instance),
                state: None,
            },
            &options(),
        )
        .unwrap();
    assert_same(&child.rendered, r#"{"$type":"Text","label":"default"}"#);
    assert_code(
        runtime.dispatch_component_actions(
            &child.instance,
            &[json(r#"{"$type":"Submitted","query":7}"#)],
            &options(),
        ),
        "nx-ir-boundary-type",
        &["query", "string"],
    );
    let result = runtime
        .dispatch_component_actions(
            &child.instance,
            &[json(r#"{"$type":"Submitted","query":"docs"}"#)],
            &options(),
        )
        .unwrap();
    assert_eq!(result.effects.len(), 1);
    assert_same(&result.effects[0], r#"{"$type":"Report","query":"docs"}"#);

    // Direct component APIs run a declaration in the selected entry module. Select the library
    // image for the fully imported component; no flat source-evaluation API is involved.
    let modules: BTreeMap<_, _> =
        emit_nx_ir(&artifact, &NxIrEmitOptions::every_module_with_debug())
            .unwrap()
            .into_iter()
            .map(|image| {
                (
                    image.identity,
                    PreparedModule::prepare(image.bytes).unwrap(),
                )
            })
            .collect();
    let library = Program::link(
        &modules["base.nx"],
        |identity| modules.get(identity).cloned(),
        &LinkOptions::default(),
    )
    .unwrap();
    let child = library
        .initialize_component(
            "Box",
            &BTreeMap::new(),
            &ComponentInit::default(),
            &options(),
        )
        .unwrap();
    assert_same(&child.rendered, r#"{"$type":"Text","label":"default"}"#);
    assert_code(
        library.dispatch_component_actions(
            &child.instance,
            &[json(r#"{"$type":"Submitted","query":7}"#)],
            &options(),
        ),
        "nx-ir-boundary-type",
        &["query"],
    );
    assert!(library
        .dispatch_component_actions(
            &child.instance,
            &[json(r#"{"$type":"Submitted","query":"docs"}"#)],
            &options()
        )
        .is_ok());
}

#[test]
fn component_explicit_state_preserves_numeric_sites_and_polymorphic_results() {
    let runtime = program(
        r#"
        external component <Gauge count:int32 ratio:float32 scale:float32 />
        component <Meter count:int32 ratio:float32 scale:float32 /> = {
          state { step:int32 }
          <Gauge count={count + step} ratio={ratio} scale={scale} />
        }
        abstract type Question = { label:string }
        type ShortTextQuestion extends Question = { placeholder:string }
        component <Flow /> = {
          state { label:string }
          <ShortTextQuestion label={label} placeholder="Enter your name" />
        }
    "#,
    );
    let state = fields(r#"{"step":1}"#);
    let props = fields(r#"{"count":7,"ratio":0.1,"scale":2}"#);
    let rendered = runtime
        .evaluate_component("Meter", &props, &state, &options())
        .unwrap();
    assert_same(
        &rendered,
        r#"{"$type":"Gauge","count":8,"ratio":0.10000000149011612,"scale":2.0}"#,
    );
    assert_code(
        runtime.evaluate_component(
            "Meter",
            &fields(r#"{"count":1.5,"ratio":0.1,"scale":2}"#),
            &state,
            &options(),
        ),
        "nx-ir-boundary-type",
        &["count"],
    );
    let rendered = runtime
        .evaluate_component(
            "Flow",
            &BTreeMap::new(),
            &fields(r#"{"label":"Name"}"#),
            &options(),
        )
        .unwrap();
    assert_same(
        &rendered,
        r#"{"$type":"ShortTextQuestion","label":"Name","placeholder":"Enter your name"}"#,
    );
}

// ------------------------------------------------------------------------------------------------
// Derived results reused within one call
// ------------------------------------------------------------------------------------------------

/// Every derived result here calls `weight`, which costs thousands of operations while the rest of
/// an entrypoint costs a few dozen, so an entrypoint's count divided by `weight`'s, rounded, is how
/// many derived results it evaluated.
const REUSE_SOURCE: &str = "
type Mode = light | dark
type Colors = { accent:string surface:string }
let count(xs?:int+): int = { 1 }
let weight(): int = { count(for i in 0..2000 { i }) }
let weighOnce(): int = { weight() }
environment colorMode: Mode = light
environment highContrast: boolean = false
environment locale: string = \"en-US\"
environment color: Colors = {
  if weight() == 1 {
    if env.colorMode is {
      light => <Colors accent=\"blue\" surface=\"white\" />
      dark => <Colors accent=\"navy\" surface=\"black\" />
    }
  } else { <Colors accent=\"\" surface=\"\" /> }
}
environment tone: string = {
  if weight() == 1 {
    if env.highContrast { if env.colorMode is { light => \"ink\" dark => \"chalk\" } } else { \"soft\" }
  } else { \"\" }
}
environment space: int = 4
environment gap: int = 0
let palette: int = { weight() }
let tripled: int = { env.space * weight() * 3 }
let darkAccent(): string = { provide env.colorMode=dark { env.color.accent } }
let lightAccent(): string = { provide env.colorMode=light { env.color.accent } }
let frenchAccent(): string = { provide env.locale=\"fr-FR\" { env.color.accent } }
let redAccent(): string = { provide env.color.accent=\"red\" { env.color.accent } }
let darkTone(): string = { provide env.colorMode=dark { env.tone } }
let spaceOne(): int = { provide env.space=1 { env.gap } }
let tripledOne(): int = { provide env.space=1 { tripled } }
let once(): string = { env.color.accent }
let both(): string+ = { env.color.accent env.color.surface }
let modeOverride(): string+ = { env.color.accent darkAccent() }
let unrelatedOverride(): string+ = { env.color.accent frenchAccent() }
let branchNotTaken(): string+ = { env.tone darkTone() }
let equalOverride(): string+ = { env.color.accent lightAccent() }
let fieldOverride(): string+ = { env.color.accent redAccent() }
let valueTwice(): int+ = { palette palette }
let valueOverride(): int+ = { tripled tripled tripledOne() }
let formulaTwice(): int+ = { provide env.gap={env.space * weight()} { env.gap env.gap } }
let formulaOverride(): int+ = { provide env.gap={env.space * weight()} { env.gap spaceOne() } }
";

/// The entry module's bundle reads `scale`, which it sets.
const REUSE_BUNDLE_SOURCE: &str = "
let count(xs?:int+): int = { 1 }
let weight(): int = { count(for i in 0..2000 { i }) }
let weighOnce(): int = { weight() }
environment scale: int = 1
environment ring: int = 0
let sized(scale:int): env.Update = <env.Update scale={scale + weight()} ring={scale * 10} />
provide env with sized(env.scale)
let ringOnce(): int = { env.ring }
let scaleOnce(): int = { env.scale }
let reads(): int+ = { env.ring env.scale env.ring env.scale }
";

/// What `function` gives with `roots`, and how many derived results it evaluated.
fn evaluations(program: &Program, function: &str, roots: &[(&str, NxValue)]) -> (NxValue, u64) {
    let environment = nx_ir_runtime::Environment::root(roots.iter().cloned());
    let run = |function: &str, options: &RuntimeOptions| {
        program.evaluate_function(
            function,
            &[],
            &RuntimeOptions {
                environment: environment.clone(),
                ..options.clone()
            },
        )
    };
    let weight = cost(|options: &RuntimeOptions| run("weighOnce", options));
    let count = cost(|options: &RuntimeOptions| run(function, options));
    let value = run(function, &options()).unwrap_or_else(|error| panic!("{function}: {error}"));
    (value, (count + weight / 2) / weight)
}

fn strings(items: &[&str]) -> NxValue {
    NxValue::Array(
        items
            .iter()
            .map(|item| NxValue::String(item.to_string()))
            .collect(),
    )
}

#[test]
fn a_default_is_evaluated_once_in_one_environment() {
    let program = program(REUSE_SOURCE);
    assert_eq!(
        evaluations(&program, "both", &[]),
        (strings(&["blue", "white"]), 1)
    );
    // The default is paid for once whatever reads it: the second read costs only its own nodes.
    assert_eq!(evaluations(&program, "once", &[]).1, 1);
}

#[test]
fn an_override_of_a_value_a_default_read_evaluates_it_again() {
    let program = program(REUSE_SOURCE);
    assert_eq!(
        evaluations(&program, "modeOverride", &[]),
        (strings(&["blue", "navy"]), 2)
    );
}

#[test]
fn an_override_of_a_value_a_default_did_not_read_reuses_it() {
    let program = program(REUSE_SOURCE);
    assert_eq!(
        evaluations(&program, "unrelatedOverride", &[]),
        (strings(&["blue", "blue"]), 1)
    );
}

#[test]
fn only_the_reads_a_default_made_are_its_dependencies() {
    let program = program(REUSE_SOURCE);
    assert_eq!(
        evaluations(&program, "branchNotTaken", &[]),
        (strings(&["soft", "soft"]), 1)
    );
    // With the branch taken, `colorMode` is a read, and its override a reason to evaluate again.
    assert_eq!(
        evaluations(
            &program,
            "branchNotTaken",
            &[("highContrast", NxValue::Bool(true))]
        ),
        (strings(&["ink", "chalk"]), 2)
    );
}

#[test]
fn an_equal_override_is_still_a_new_override() {
    let program = program(REUSE_SOURCE);
    assert_eq!(
        evaluations(&program, "equalOverride", &[]),
        (strings(&["blue", "blue"]), 2)
    );
}

#[test]
fn a_field_override_is_applied_to_a_reused_default() {
    let program = program(REUSE_SOURCE);
    assert_eq!(
        evaluations(&program, "fieldOverride", &[]),
        (strings(&["blue", "red"]), 1)
    );
}

#[test]
fn a_value_read_twice_is_evaluated_once_and_again_under_a_new_override_of_what_it_reads() {
    let program = program(REUSE_SOURCE);
    assert_eq!(
        evaluations(&program, "valueTwice", &[]),
        (NxValue::Array(vec![NxValue::Int(1), NxValue::Int(1)]), 1)
    );
    assert_eq!(
        evaluations(&program, "valueOverride", &[]),
        (
            NxValue::Array(vec![NxValue::Int(12), NxValue::Int(12), NxValue::Int(3)]),
            2
        )
    );
}

#[test]
fn a_formula_is_evaluated_again_only_under_a_new_override_of_what_it_reads() {
    let program = program(REUSE_SOURCE);
    assert_eq!(
        evaluations(&program, "formulaTwice", &[]),
        (NxValue::Array(vec![NxValue::Int(4), NxValue::Int(4)]), 1)
    );
    assert_eq!(
        evaluations(&program, "formulaOverride", &[]),
        (NxValue::Array(vec![NxValue::Int(4), NxValue::Int(1)]), 2)
    );
}

#[test]
fn a_bundle_that_reads_a_value_it_sets_is_kept_for_each_value_read() {
    let program = program(REUSE_BUNDLE_SOURCE);
    // A read of `scale` alone builds the bundle from `scale`'s default; a read of `ring` builds
    // it from the provided `scale`, which needs the bundle read for `scale` first.
    assert_eq!(
        evaluations(&program, "scaleOnce", &[]),
        (NxValue::Int(2), 1)
    );
    assert_eq!(
        evaluations(&program, "ringOnce", &[]),
        (NxValue::Int(20), 2)
    );
    // Each read gives what a fresh evaluation gives, and the bundle is evaluated once for each
    // value read, not again for the reads that follow.
    assert_eq!(
        evaluations(&program, "reads", &[]),
        (
            NxValue::Array(vec![
                NxValue::Int(20),
                NxValue::Int(2),
                NxValue::Int(20),
                NxValue::Int(2)
            ]),
            2
        )
    );
}

#[test]
fn results_do_not_survive_the_call() {
    let program = program(REUSE_SOURCE);
    let run = |options: &RuntimeOptions| program.evaluate_function("both", &[], options);
    assert_eq!(cost(run), cost(run));
}

// ------------------------------------------------------------------------------------------------
// Handlers keep the overrides written around them
// ------------------------------------------------------------------------------------------------

/// Handlers inside overrides: `Page` holds them in a `provide` block, on an element with `env.`
/// attributes, behind a call, under formulas, and for a child's emit; `Quiet` reads nothing in its
/// render, so only its handler sees a root change; `LocaleList` passes its own `env.locale` to its
/// parent in an action field.
const HANDLER_ENVIRONMENT_SOURCE: &str = "
external component <Button Text?:string emits { Tapped { } } />
external component <Label Text?:string />
external component <Stack content Children?:object+ />
environment mode: string = \"outer\"
environment space: int = 1
environment gap: int = 0
environment locale: string = \"en-US\"
let current() = { env.mode }
let letters = { \"a\" \"b\" }
component <Card emits { Logged { } } /> = { <Button Text=\"Log\" onTapped=<Card.Logged /> /> }
component <Page /> = {
  state { last:string = \"\" count:int = 0 }
  <Stack>
  <Label Text={last} />
  { provide env.mode=\"block\" { <Button Text=\"Block\" onTapped=<State.Update last={env.mode} /> /> } }
  <Button env.mode=\"attr\" Text=\"Attr\" onTapped=<State.Update last={env.mode} /> />
  <Button env.mode=\"call\" Text=\"Call\" onTapped=<State.Update last={current()} /> />
  { provide env.mode={env.mode + \"!\"} { <Button Text=\"Formula\" onTapped=<State.Update last={env.mode} /> /> } }
  <Button Text=\"Plain\" onTapped=<State.Update last={env.mode} /> />
  { provide env.mode=\"count\" { <Button Text=\"Count\" onTapped=<State.Update count={count + 1} /> /> } }
  <Card env.mode=\"card\" onLogged=<State.Update last={env.mode} /> />
  <Card env.space={env.space * 2} onLogged=<State.Update last={\"\" + env.space} /> />
  </Stack>
}
component <Quiet /> = {
  state { last:string = \"\" }
  <Stack>{ provide env.gap={env.space * 2} { <Button Text=\"Gap\" onTapped=<State.Update last={\"\" + env.gap} /> /> } }</Stack>
}
component <LocaleList emits { Picked { item:string locale:string } } /> = {
  <Stack>
    {
      for item in letters {
        <Button Text={item} onTapped=<LocaleList.Picked item={item} locale={env.locale} /> />
      }
    }
  </Stack>
}
component <Section content Children:object+ /> = { <Stack>{ provide env.locale=\"fr-FR\" { Children } }</Stack> }
component <Chooser /> = {
  state { picked:string = \"\" }
  <Section>
    <LocaleList onPicked=<State.Update picked={action.item + \" \" + action.locale + \" \" + env.locale} /> />
  </Section>
}
";

fn roots_of(values: &[(&str, NxValue)]) -> RuntimeOptions {
    RuntimeOptions {
        environment: nx_ir_runtime::Environment::root(values.iter().cloned()),
        ..options()
    }
}

/// The first record of `type_name` whose `Text` is `text`, depth first.
fn find_text<'a>(value: &'a NxValue, type_name: &str, text: &str) -> Option<&'a NxValue> {
    match value {
        NxValue::Array(items) => items
            .iter()
            .find_map(|item| find_text(item, type_name, text)),
        NxValue::Record {
            type_name: found,
            properties,
        } => {
            if found.as_deref() == Some(type_name)
                && properties.get("Text") == Some(&NxValue::String(text.to_string()))
            {
                return Some(value);
            }
            properties
                .values()
                .find_map(|item| find_text(item, type_name, text))
        }
        _ => None,
    }
}

/// The token a handler record carries.
fn token_of(handler: Option<&NxValue>) -> String {
    match handler {
        Some(NxValue::Record { properties, .. }) => match properties.get("token") {
            Some(NxValue::String(token)) => token.clone(),
            other => panic!("no token: {other:?}"),
        },
        other => panic!("not a handler: {other:?}"),
    }
}

fn property<'a>(value: &'a NxValue, name: &str) -> Option<&'a NxValue> {
    match value {
        NxValue::Record { properties, .. } => properties.get(name),
        _ => None,
    }
}

/// Taps the button `text` of `component`, initialized and dispatched under `options`, and returns
/// the state field `field` after.
fn tapped_state(
    program: &Program,
    component: &str,
    text: &str,
    field: &str,
    init: &RuntimeOptions,
    dispatch: &RuntimeOptions,
) -> NxValue {
    let initialized = program
        .initialize_component(component, &BTreeMap::new(), &ComponentInit::default(), init)
        .unwrap();
    let button = find_text(&initialized.rendered, "Button", text).expect("the button");
    let token = token_of(property(button, "onTapped"));
    let result = program
        .dispatch_component_actions(&initialized.instance, &[tap(&token)], dispatch)
        .unwrap();
    result.state[field].clone()
}

#[test]
fn a_handler_sees_the_overrides_written_around_it() {
    let program = program(HANDLER_ENVIRONMENT_SOURCE);
    for (text, expected) in [
        ("Block", "block"),
        ("Attr", "attr"),
        ("Call", "call"),
        ("Formula", "outer!"),
        ("Plain", "outer"),
    ] {
        assert_eq!(
            tapped_state(&program, "Page", text, "last", &options(), &options()),
            NxValue::String(expected.to_string()),
            "{text}"
        );
    }
    // A place's value is seen beneath the overrides around the handler.
    let placed = roots_of(&[("mode", NxValue::String("placed".to_string()))]);
    assert_eq!(
        tapped_state(&program, "Page", "Plain", "last", &placed, &placed),
        NxValue::String("placed".to_string())
    );
    assert_eq!(
        tapped_state(&program, "Page", "Formula", "last", &placed, &placed),
        NxValue::String("placed!".to_string())
    );
}

#[test]
fn a_captured_formula_follows_the_environment_of_the_dispatch() {
    let program = program(HANDLER_ENVIRONMENT_SOURCE);
    let one = roots_of(&[("space", NxValue::Int(1))]);
    let five = roots_of(&[("space", NxValue::Int(5))]);
    assert_eq!(
        tapped_state(&program, "Quiet", "Gap", "last", &one, &one),
        NxValue::String("2".to_string())
    );
    assert_eq!(
        tapped_state(&program, "Quiet", "Gap", "last", &one, &five),
        NxValue::String("10".to_string())
    );
}

#[test]
fn an_emit_handler_runs_exactly_against_the_parent_and_twice_through_the_child() {
    let program = program(HANDLER_ENVIRONMENT_SOURCE);
    let four = roots_of(&[("space", NxValue::Int(4))]);
    let page = program
        .initialize_component("Page", &BTreeMap::new(), &ComponentInit::default(), &four)
        .unwrap();
    let NxValue::Record { properties, .. } = &page.rendered else {
        panic!("{:?}", page.rendered)
    };
    let NxValue::Array(children) = &properties["Children"] else {
        panic!("{properties:?}")
    };
    let cards: Vec<&NxValue> = children
        .iter()
        .filter(|child| matches!(child, NxValue::Record { type_name: Some(name), .. } if name == "Card"))
        .collect();
    assert_eq!(cards.len(), 2);
    let logged = |token: &str| {
        json(&format!(
            r#"{{ "$type": "ActionHandlerInvocation", "token": "{token}", "action": {{ "$type": "Card.Logged" }} }}"#
        ))
    };
    // Dispatched by the parent's token against the parent, in the parent's environment.
    for (card, expected) in [(cards[0], "card"), (cards[1], "8")] {
        let token = token_of(property(card, "onLogged"));
        let result = program
            .dispatch_component_actions(&page.instance, &[logged(&token)], &four)
            .unwrap();
        assert_eq!(result.state["last"], NxValue::String(expected.to_string()));
    }
    // Through the child, in the child's environment: an override that sets a value gives the
    // same result, and one that reads the value it sets applies twice.
    for (card, expected) in [(cards[0], "card"), (cards[1], "16")] {
        let NxValue::Record { properties, .. } = card else {
            panic!()
        };
        let mut props = properties.clone();
        props.remove("$env");
        let child_options = RuntimeOptions {
            environment: four.environment.enter(card).unwrap(),
            ..options()
        };
        let init = ComponentInit {
            parent: Some(&page.instance),
            state: None,
        };
        let child = program
            .initialize_component("Card", &props, &init, &child_options)
            .unwrap();
        let result = program
            .dispatch_component_actions(
                &child.instance,
                &[json(r#"{ "$type": "Card.Logged" }"#)],
                &child_options,
            )
            .unwrap();
        assert_same(
            &NxValue::Array(result.effects.clone()),
            &format!(r#"[{{ "$type": "Page.State.Update", "last": "{expected}" }}]"#),
        );
    }
}

#[test]
fn a_child_passes_its_environment_to_its_parent_in_an_action_field() {
    let program = program(HANDLER_ENVIRONMENT_SOURCE);
    let chooser = program
        .initialize_component(
            "Chooser",
            &BTreeMap::new(),
            &ComponentInit::default(),
            &options(),
        )
        .unwrap();
    // A host composes Section under Chooser and LocaleList under Section, each in the environment
    // it enters for the descriptor.
    let child = |parent: &nx_ir_runtime::ComponentInitResult,
                 descriptor: &NxValue,
                 environment: &nx_ir_runtime::Environment,
                 component: &str| {
        let NxValue::Record { properties, .. } = descriptor else {
            panic!("{descriptor:?}")
        };
        let mut props = properties.clone();
        props.remove("$env");
        let child_options = RuntimeOptions {
            environment: environment.enter(descriptor).unwrap(),
            ..options()
        };
        let init = ComponentInit {
            parent: Some(&parent.instance),
            state: None,
        };
        let initialized = program
            .initialize_component(component, &props, &init, &child_options)
            .unwrap();
        (initialized, child_options)
    };
    let (section, section_options) = child(
        &chooser,
        &chooser.rendered,
        &options().environment,
        "Section",
    );
    let list_descriptor = match property(&section.rendered, "Children") {
        Some(NxValue::Array(items)) => items[0].clone(),
        Some(other) => other.clone(),
        None => panic!("{:?}", section.rendered),
    };
    let (list, list_options) = child(
        &section,
        &list_descriptor,
        &section_options.environment,
        "LocaleList",
    );
    let button = find_text(&list.rendered, "Button", "b").expect("the row");
    let token = token_of(property(button, "onTapped"));
    let emitted = program
        .dispatch_component_actions(&list.instance, &[tap(&token)], &list_options)
        .unwrap();
    assert_same(
        &NxValue::Array(emitted.effects.clone()),
        r#"[{ "$type": "LocaleList.Picked", "item": "b", "locale": "fr-FR" }]"#,
    );
    // The parent reads the child's value from the action, a plain string, and its own from
    // `env.`: the place where the parent wrote the handler sets no locale.
    let NxValue::Record { properties, .. } = &chooser.rendered else {
        panic!()
    };
    let list = match &properties["Children"] {
        NxValue::Array(content) => content[0].clone(),
        other => other.clone(),
    };
    let picked = token_of(property(&list, "onPicked"));
    let invocation = json(&format!(
        r#"{{ "$type": "ActionHandlerInvocation", "token": "{picked}", "action": {{ "$type": "LocaleList.Picked", "item": "b", "locale": "fr-FR" }} }}"#
    ));
    let result = program
        .dispatch_component_actions(&chooser.instance, &[invocation], &options())
        .unwrap();
    assert_eq!(
        result.state["picked"],
        NxValue::String("b fr-FR en-US".to_string())
    );
}

/// The explained text of the entry image `source` emits.
fn explained_entry(source: &str) -> String {
    let images = emit_nx_ir(
        &artifact(source),
        &NxIrEmitOptions {
            modules: Some(Vec::new()),
            debug: false,
        },
    )
    .expect("nx ir");
    let entry = images
        .into_iter()
        .find(|image| image.identity == "main.nx")
        .expect("the entry");
    nx_ir::explain_nx_ir_image(&entry.bytes).expect("explains")
}

#[test]
fn a_handler_whose_body_can_read_the_environment_is_flagged_behind_environment_v3() {
    let controls = "
external component <Button Text?:string emits { Tapped { } } />
external component <Stack content Children?:object+ />
environment mode: string = \"outer\"
let current() = { env.mode }
component <Badge text:string = {env.mode} /> = { <Button Text={text} /> }
type Pick = <function />: string
let through(pick:Pick): string = { <pick /> }
";
    let reads = |handler: &str| {
        let text = explained_entry(&format!(
            "{controls}
component <Page /> = {{
  state {{ last:string = \"\" count:int = 0 }}
  <Stack>{{ provide env.mode=\"block\" {{ <Button onTapped={handler} /> }} }}</Stack>
}}"
        ));
        let flagged = text.contains(" reads env =>");
        let listed = text
            .lines()
            .any(|line| line.starts_with("requires") && line.contains("environment-v3"));
        assert_eq!(flagged, listed, "{handler}: {text}");
        flagged
    };
    assert!(reads("<State.Update last={env.mode} />"));
    assert!(reads("<State.Update last={current()} />"));
    assert!(reads(
        "{ <State.Update last={\"\" + (<Badge /> == <Badge />)} /> }"
    ));
    assert!(reads("<State.Update last={through(current)} />"));
    assert!(!reads("<State.Update count={count + 1} />"));
    assert!(!reads(
        "{ provide env.mode=\"inner\" { <State.Update count={count + 1} /> } }"
    ));
}

#[test]
fn a_flagged_handler_without_environment_v3_is_refused() {
    let images = emit_nx_ir(
        &artifact(HANDLER_ENVIRONMENT_SOURCE),
        &NxIrEmitOptions {
            modules: Some(Vec::new()),
            debug: false,
        },
    )
    .expect("nx ir");
    let entry = images
        .into_iter()
        .find(|image| image.identity == "main.nx")
        .expect("the entry");
    let mut model = nx_ir::NxIrImage::open(&entry.bytes)
        .expect("opens")
        .to_artifact();
    assert!(PreparedModule::prepare(nx_ir::write_nx_ir_image(&model).unwrap()).is_ok());
    model
        .required_features
        .retain(|feature| feature != "environment-v3");
    let error =
        PreparedModule::prepare(nx_ir::write_nx_ir_image(&model).unwrap()).expect_err("refused");
    assert!(error.to_string().contains("environment-v3"), "{error}");

    // A flag cell that is not `1` is malformed whatever the module lists.
    model.required_features.push("environment-v3".to_string());
    let handler = model
        .nodes
        .iter_mut()
        .find_map(|node| match node {
            nx_ir::IrItem::List(cells)
                if cells.first()
                    == Some(&nx_ir::IrItem::Int(nx_ir::kinds::node::ACTION_HANDLER))
                    && cells.len() == 10 =>
            {
                Some(cells)
            }
            _ => None,
        })
        .expect("a flagged handler");
    handler[9] = nx_ir::IrItem::Int(2);
    assert!(PreparedModule::prepare(nx_ir::write_nx_ir_image(&model).unwrap()).is_err());
}

#[test]
fn a_stored_instance_keeps_the_overrides_its_handlers_captured() {
    let artifact = artifact(HANDLER_ENVIRONMENT_SOURCE);
    let first = link(&artifact, false);
    let page = first
        .initialize_component(
            "Page",
            &BTreeMap::new(),
            &ComponentInit::default(),
            &options(),
        )
        .unwrap();
    let stored = serde_json::to_string(&page.instance).unwrap();
    let second = link(&artifact, false);
    let restored = second
        .restore_component_instance(&mut serde_json::Deserializer::from_str(&stored))
        .unwrap();
    for (text, expected) in [("Block", "block"), ("Attr", "attr"), ("Formula", "outer!")] {
        let button = find_text(&page.rendered, "Button", text).expect("the button");
        let token = token_of(property(button, "onTapped"));
        let original = first
            .dispatch_component_actions(&page.instance, &[tap(&token)], &options())
            .unwrap();
        let again = second
            .dispatch_component_actions(&restored, &[tap(&token)], &options())
            .unwrap();
        assert_eq!(original.state, again.state);
        assert_eq!(again.state["last"], NxValue::String(expected.to_string()));
    }

    // An entry that names a value the program does not declare is refused, not run.
    assert!(stored.contains("main.nx::mode"));
    let altered = stored.replace("main.nx::mode", "main.nx::missing");
    assert!(second
        .restore_component_instance(&mut serde_json::Deserializer::from_str(&altered))
        .is_err());
}

#[test]
fn handlers_under_one_provide_share_their_stored_overrides() {
    let program = program(
        "
external component <Button Text?:string emits { Tapped { } } />
external component <Stack content Children?:object+ />
environment mode: string = \"outer\"
component <Rows items?:string+ /> = {
  state { last:string = \"\" }
  <Stack>{ provide env.mode=\"a-rather-long-value-that-would-show-if-it-were-written-for-every-row\" {
    for item in items { <Button Text={item} onTapped=<State.Update last={item + env.mode} /> /> }
  } }</Stack>
}",
    );
    let size = |rows: usize| {
        let items: Vec<String> = (0..rows).map(|row| format!("{row}")).collect();
        let props = fields(&serde_json::json!({ "items": items }).to_string());
        let rows = program
            .initialize_component("Rows", &props, &ComponentInit::default(), &options())
            .unwrap();
        let stored = serde_json::to_string(&rows.instance).unwrap();
        assert_eq!(stored.matches("a-rather-long-value").count(), 1);
        stored.len()
    };
    let (small, large) = (size(10), size(1_000));
    assert!(
        large < small * 200,
        "{small} bytes for 10 rows, {large} for 1,000"
    );
}

// ------------------------------------------------------------------------------------------------
// Loop keys
// ------------------------------------------------------------------------------------------------

const KEYED: &str = "type Member = { key email email: string name: string }\n\
                     let members(): Member+ = { <Member email=\"a\" name=\"A\" /> <Member email=\"b\" name=\"B\" /> }\n";

/// The value and operation count of `root` in a program.
fn value_and_count(source: &str) -> (Option<u64>, NxValue) {
    let program = program(source);
    let (count, result) = reported(|options| program.evaluate_function("root", &[], options));
    (count, result.expect("evaluates"))
}

#[test]
fn a_key_changes_no_value_and_no_count() {
    let keyed = value_and_count(&format!(
        "{KEYED}let root() = {{ for m in members() {{ m.name }} }}"
    ));
    let written = value_and_count(&format!(
        "{KEYED}let root() = {{ for m, i in members() key {{ m.email i }} {{ m.name }} }}"
    ));
    let unkeyed = value_and_count(
        "type Member = { email: string name: string }\n\
         let members(): Member+ = { <Member email=\"a\" name=\"A\" /> <Member email=\"b\" name=\"B\" /> }\n\
         let root() = { for m in members() { m.name } }",
    );
    assert_same(&unkeyed.1, r#"["A", "B"]"#);
    assert_eq!(keyed, unkeyed);
    assert_eq!(written, unkeyed);
}

/// A key is a child for every walk but evaluation, so a handler whose only read of a local is in
/// a loop's key captures that local: two handlers made with different values of it differ.
#[test]
fn a_handler_captures_the_slots_a_key_reads() {
    let source = |key: &str| {
        format!(
            "external component <Button label: string emits {{ Tapped {{ }} }} />\n\
             action Ping = {{ n: int }}\n\
             let xs: int+ = {{ 1 2 }}\n\
             let size(items: int+): int = {{ 1 }}\n\
             let pinger(w: int) = {{ <Button label=\"P\" onTapped=<Ping n={{size(for x in xs key {key} {{ x }})}} /> /> }}\n\
             let root() = {{ pinger(1) == pinger(2) }}"
        )
    };
    let (_, captured) = value_and_count(&source("w"));
    assert_same(&captured, "false");
    let (_, uncaptured) = value_and_count(&source("x"));
    assert_same(&uncaptured, "true");
}

#[test]
fn a_key_that_would_fail_is_not_evaluated() {
    let source = "let checked(n: int where > 5): int = { n }\n\
                  let fails(n: int) = { checked(n) }\n\
                  let root() = { for i in 0..3 key checked(i) { i * 2 } }";
    // The key's call fails for every item, as a call outside a key does.
    assert!(program(source)
        .evaluate_function("fails", &[NxValue::Int(1)], &options())
        .is_err());
    let (_, value) = value_and_count(source);
    assert_same(&value, "[0, 2, 4]");
}

#[test]
fn a_key_without_the_feature_is_refused_by_the_runtime() {
    let artifact = artifact(&format!(
        "{KEYED}let root() = {{ for m in members() {{ m.name }} }}"
    ));
    let image = emit_nx_ir(&artifact, &NxIrEmitOptions::entry_only())
        .expect("nx ir")
        .remove(0);
    let mut model = nx_ir::NxIrImage::open(&image.bytes)
        .expect("a keyed image")
        .to_artifact();
    model
        .required_features
        .retain(|feature| feature != nx_ir::NX_IR_REQUIRED_FEATURE_KEYS_V1);
    let bytes = nx_ir::write_nx_ir_image(&model).expect("written");
    let error = PreparedModule::prepare(bytes).expect_err("refused");
    assert!(error.to_string().contains("keys-v1"), "{error}");
}

const PLACED_SOURCE: &str = r#"
external component <Panel content children?:object+ />
environment surface: string = "light"
component <Box content body:object+ /> = { <Panel>{body}</Panel> }
let unrendered() = { <Box><b tone={env.surface} /></Box> }
let failing(n: int) = { <b tone={env.surface} size={10 / n} /> }
let ignore(piece: object) = { "unused" }
let inDark(piece: object) = { provide env.surface="dark" { <Panel>{piece}</Panel> } }
let neverPlaced() = { ignore(failing(0)) }
let placedFailing() = { inDark(failing(0)) }
"#;

#[test]
fn markup_handed_to_a_child_runs_in_the_childs_environment_and_a_stale_one_is_refused() {
    let program = program(PLACED_SOURCE);
    let box_ = program
        .evaluate_function("unrendered", &[], &options())
        .unwrap();
    let NxValue::Record { properties, .. } = &box_ else {
        panic!("{box_:?}");
    };
    let body = properties["body"].clone();
    let text = body.to_json_string().unwrap();
    assert!(text.contains("\"$content\""), "{text}");
    let render = |body: NxValue, surface: &str| {
        let options = RuntimeOptions {
            environment: nx_ir_runtime::Environment::root([(
                "surface",
                NxValue::String(surface.to_string()),
            )]),
            ..RuntimeOptions::default()
        };
        let props = BTreeMap::from([("body".to_string(), body)]);
        program
            .initialize_component("Box", &props, &ComponentInit::default(), &options)
            .map(|initialized| initialized.rendered.to_json_string().unwrap())
    };
    let carried = NxValue::from_json_str(&text).unwrap();
    assert_eq!(
        render(carried.clone(), "dim").unwrap(),
        r#"{"$type":"Panel","children":[{"$type":"b","tone":"dim"}]}"#
    );
    let stale =
        NxValue::from_json_str(&text.replacen("\"fingerprint\":\"", "\"fingerprint\":\"1", 1))
            .unwrap();
    let error = render(stale, "dim").unwrap_err();
    assert_eq!(error.diagnostics[0].code, "nx-ir-boundary-type", "{error}");
}

#[test]
fn an_error_in_markup_is_raised_where_it_is_placed_and_never_when_it_is_not() {
    let program = program(PLACED_SOURCE);
    assert_eq!(
        program
            .evaluate_function("neverPlaced", &[], &options())
            .unwrap(),
        NxValue::String("unused".to_string())
    );
    assert!(program
        .evaluate_function("placedFailing", &[], &options())
        .is_err());
}

const MISTYPED_SOURCE: &str = r#"
external component <Panel content children?:object+ />
environment surface: string = "light"
component <Heading text:string /> = { <h1>{text}</h1> }
component <Logo tone:string /> = { <i tone={tone} /> }
component <Holder content body:Logo /> = { <Panel>{body}</Panel> }
component <Card content body:Heading /> = { <Panel>{body}</Panel> }
component <Shelf content body:object /> = { <Panel /> }
component <Relay content body:Heading /> = { <Shelf>{body}</Shelf> }
let held() = { <Holder><Logo tone={env.surface} /></Holder> }
"#;

#[test]
fn a_host_supplied_formula_of_the_wrong_type_is_refused_when_it_first_runs() {
    let program = program(MISTYPED_SOURCE);
    let held = program.evaluate_function("held", &[], &options()).unwrap();
    let NxValue::Record { properties, .. } = &held else {
        panic!("{held:?}");
    };
    let body = properties["body"].clone();
    let init = |component: &str| {
        let props = BTreeMap::from([("body".to_string(), body.clone())]);
        program.initialize_component(component, &props, &ComponentInit::default(), &options())
    };
    // In a prop typed `Logo` it runs; in one typed `Heading` entering succeeds and the run fails.
    assert_eq!(
        init("Holder").unwrap().rendered.to_json_string().unwrap(),
        r#"{"$type":"Panel","children":[{"$type":"Logo","tone":"light"}]}"#
    );
    let error = init("Card").unwrap_err();
    assert_eq!(error.diagnostics[0].code, "nx-ir-boundary-type", "{error}");
    assert!(error.to_string().contains("'Logo'"), "{error}");
    // Review RF35: the verdict is the runtime's own note, not a field. `Relay` hands the formula
    // on unrun: neither its stored instance nor its output carries the verdict, the output holds
    // the formula exactly as the host gave it, and `Shelf`, whose prop takes any markup, enters it.
    let relay = init("Relay").unwrap();
    let stored = serde_json::to_string(&relay.instance).unwrap();
    assert!(
        stored.contains("$content") && !stored.contains("mismatch"),
        "{stored}"
    );
    let relayed = relay.rendered;
    let text = relayed.to_json_string().unwrap();
    assert!(!text.contains("mismatch"), "{text}");
    let NxValue::Record { properties, .. } = &relayed else {
        panic!("{relayed:?}");
    };
    assert_eq!(properties["body"], body);
    let props = BTreeMap::from([("body".to_string(), properties["body"].clone())]);
    program
        .initialize_component("Shelf", &props, &ComponentInit::default(), &options())
        .unwrap();
}

#[test]
fn a_restored_instance_keeps_its_markup_and_refuses_a_stale_one_when_restored() {
    let source = artifact(PLACED_SOURCE);
    let first = link(&source, false);
    let box_ = first
        .evaluate_function("unrendered", &[], &options())
        .unwrap();
    let NxValue::Record { properties, .. } = &box_ else {
        panic!("{box_:?}");
    };
    let props = BTreeMap::from([("body".to_string(), properties["body"].clone())]);
    let initialized = first
        .initialize_component("Box", &props, &ComponentInit::default(), &options())
        .unwrap();
    let stored = serde_json::to_string(&initialized.instance).unwrap();
    assert!(stored.contains("$content"), "{stored}");
    // A later process: the same images, prepared and linked again.
    let second = link(&source, false);
    let restored = second
        .restore_component_instance(&mut serde_json::Deserializer::from_str(&stored))
        .unwrap();
    let rendered = second
        .dispatch_component_actions(&restored, &[], &options())
        .unwrap()
        .rendered;
    assert_eq!(rendered, initialized.rendered);
    // A formula of another build is refused when the instance is restored, as a handler is
    // (review RF36), with the same diagnostic as for any instance of another program.
    let fingerprint = match &properties["body"] {
        NxValue::Array(items) => match &items[0] {
            NxValue::Record { properties, .. } => properties["fingerprint"].clone(),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    };
    let NxValue::String(fingerprint) = fingerprint else {
        panic!("{fingerprint:?}");
    };
    let stale = stored.replacen(&format!("\"{fingerprint}\""), "\"1\"", 1);
    assert_ne!(stale, stored);
    let error = second
        .restore_component_instance(&mut serde_json::Deserializer::from_str(&stale))
        .unwrap_err();
    assert_eq!(error.diagnostics[0].code, "nx-ir-component", "{error}");
    assert!(error.to_string().contains("another build"), "{error}");
}

const KEPT_MARKUP_SOURCE: &str = r#"
external component <Panel content children?:object+ />
environment surface: string = "light"
let badge = <em tone={env.surface} />
let shown() = { <Panel>{badge}</Panel> }
let both(piece: object) = {
  provide env.surface="dark" { <Panel>{piece}</Panel> }
  provide env.surface="dim" { <Panel>{piece}</Panel> }
}
let twice() = { both(badge) }
"#;

#[test]
fn a_kept_top_level_value_holding_markup_runs_it_at_each_place_and_in_each_call() {
    let program = program(KEPT_MARKUP_SOURCE);
    let run = |function: &str, surface: &str| {
        let options = RuntimeOptions {
            environment: nx_ir_runtime::Environment::root([(
                "surface",
                NxValue::String(surface.to_string()),
            )]),
            ..RuntimeOptions::default()
        };
        program
            .evaluate_function(function, &[], &options)
            .unwrap()
            .to_json_string()
            .unwrap()
    };
    // The value is kept, its formula's run is not: each call places it in its own environment.
    assert!(run("shown", "a").contains(r#""tone":"a""#));
    assert!(run("shown", "b").contains(r#""tone":"b""#));
    // Within one call, each place runs it again.
    let twice = run("twice", "a");
    assert!(
        twice.contains(r#""tone":"dark""#) && twice.contains(r#""tone":"dim""#),
        "{twice}"
    );
}

const OVERRIDE_MARKUP_SOURCE: &str = r#"
external component <Panel content children?:object+ />
environment size: string = "s"
environment icon: object = <i />
component <Box /> = { <Panel>{env.icon}</Panel> }
let glyph = <b size={env.size} />
let wrap(piece: object) = { provide env.icon={piece} { <Box /> } }
let given() = { wrap(<b size={env.size} />) }
let placed() = { provide env.size="L" { provide env.icon={glyph} { <Panel>{env.icon}</Panel> } } }
"#;

#[test]
fn a_formula_in_an_overrides_value_is_written_in_host_form_and_runs_where_it_is_read() {
    let program = program(OVERRIDE_MARKUP_SOURCE);
    // The `$env` entry's value is a formula, in host form.
    let given = program.evaluate_function("given", &[], &options()).unwrap();
    let text = given.to_json_string().unwrap();
    assert!(
        text.contains(r#""$env""#) && text.contains(r#""$content""#),
        "{text}"
    );
    // The child reads it from its environment and places it under its own reads.
    let options = RuntimeOptions {
        environment: nx_ir_runtime::Environment::root([("size", NxValue::String("M".to_string()))])
            .enter(&given)
            .unwrap(),
        ..RuntimeOptions::default()
    };
    let rendered = program
        .initialize_component("Box", &BTreeMap::new(), &ComponentInit::default(), &options)
        .unwrap()
        .rendered
        .to_json_string()
        .unwrap();
    assert_eq!(
        rendered,
        r#"{"$type":"Panel","children":[{"$type":"b","size":"M"}]}"#
    );
    let placed = program
        .evaluate_function("placed", &[], &self::options())
        .unwrap();
    assert!(placed.to_json_string().unwrap().contains(r#""size":"L""#));
}

const SETTLED_STATE_SOURCE: &str = r#"
external component <Panel content children?:object+ />
environment surface: string = "light"
component <Box content body:object+ /> = { <Panel>{body}</Panel> }
component <Keeper /> = {
  state { seed:object = <b tone={env.surface} /> given?:object }
  <Panel>
    {provide env.surface="later" { <Panel>{seed}</Panel> }}
    {provide env.surface="later" { <Panel>{given}</Panel> }}
  </Panel>
}
let unrendered() = { <Box><b tone={env.surface} /></Box> }
"#;

/// Review RF30: state holds no formula. A default that is markup, and markup the host supplies as
/// initial state, are settled where the component starts, not where the state is later shown.
#[test]
fn a_state_default_and_host_initial_state_that_hold_markup_are_settled() {
    let program = program(SETTLED_STATE_SOURCE);
    let NxValue::Record { properties, .. } = program
        .evaluate_function("unrendered", &[], &options())
        .unwrap()
    else {
        panic!("a Box");
    };
    let state = BTreeMap::from([
        ("seed".to_string(), properties["body"].clone()),
        ("given".to_string(), properties["body"].clone()),
    ]);
    let options = RuntimeOptions {
        environment: nx_ir_runtime::Environment::root([(
            "surface",
            NxValue::String("start".to_string()),
        )]),
        ..RuntimeOptions::default()
    };
    let init = ComponentInit {
        parent: None,
        state: Some(&state),
    };
    let initialized = program
        .initialize_component("Keeper", &BTreeMap::new(), &init, &options)
        .unwrap();
    let rendered = initialized.rendered.to_json_string().unwrap();
    assert!(
        !rendered.contains("later") && !rendered.contains("$content"),
        "{rendered}"
    );
    assert_eq!(
        rendered.matches(r#""tone":"start""#).count(),
        2,
        "{rendered}"
    );
    let stored = NxValue::Record {
        type_name: None,
        properties: initialized.state.clone(),
    }
    .to_json_string()
    .unwrap();
    assert!(!stored.contains("$content"), "{stored}");
    // Without host state, the default is settled alike.
    let defaulted = program
        .initialize_component(
            "Keeper",
            &BTreeMap::new(),
            &ComponentInit::default(),
            &options,
        )
        .unwrap()
        .rendered
        .to_json_string()
        .unwrap();
    assert!(
        defaulted.contains(r#""tone":"start""#) && !defaulted.contains("later"),
        "{defaulted}"
    );
}
