//! A range a session iterates is read by position: a huge range costs nothing before its first
//! row, and what a loop holds grows with the iterations it has run, not with the range's length.
//!
//! <para>Before the engine read ranges by position, `for i in 0..n` made a list of the range's
//! `n` integers before its first row, which for a hundred million was gigabytes whatever the
//! output limit. The same holds for a rerun that grows a loop's range and matches its rows. This
//! binary counts the bytes its one test allocates, which is why the test is alone in it.</para>

use nx_api::codegen::{emit_nx_ir, NxIrEmitOptions};
use nx_api::ir_runtime::{
    Environment, LinkOptions, PreparedModule, Program, Session, SessionOptions,
};
use nx_api::{build_program_artifact_from_source, ProgramBuildContext};
use nx_value::NxValue;
use std::alloc::{GlobalAlloc, Layout, System};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The system allocator, counting every byte asked of it.
struct Counting;

static ALLOCATED: AtomicUsize = AtomicUsize::new(0);

// SAFETY: every call is forwarded to `System` unchanged; the counter is the only addition.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATED.fetch_add(layout.size(), Ordering::Relaxed);
        // SAFETY: the caller's contract for `alloc` is the system allocator's.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        // SAFETY: `pointer` came from `alloc` or `realloc` here, with this layout.
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        ALLOCATED.fetch_add(size, Ordering::Relaxed);
        // SAFETY: `pointer` came from `alloc` or `realloc` here, with this layout.
        unsafe { System.realloc(pointer, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The bytes `run` allocates.
fn allocated_by<T>(run: impl FnOnce() -> T) -> (T, usize) {
    let before = ALLOCATED.load(Ordering::Relaxed);
    let result = run();
    (result, ALLOCATED.load(Ordering::Relaxed) - before)
}

fn program(source: &str) -> Program {
    let artifact =
        build_program_artifact_from_source(source, "main.nx", &ProgramBuildContext::empty())
            .expect("program artifact");
    let images = emit_nx_ir(
        &artifact,
        &NxIrEmitOptions {
            modules: Some(Vec::new()),
            debug: true,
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
    let entry = modules.get("main.nx").expect("the entry");
    Program::link(
        entry,
        |identity| modules.get(identity).cloned(),
        &LinkOptions::default(),
    )
    .expect("links")
}

const MIB: usize = 1 << 20;

/// Asserts that `error` names `maxLiveNodes` at `1_000`, and that `allocated` stays under the
/// bound a list of the range's integers would pass many times over.
fn failed_at_the_output_limit(
    at: &str,
    error: &nx_api::ir_runtime::NxIrRuntimeError,
    allocated: usize,
) {
    let limit = error.diagnostics[0].limit.expect("a limit");
    assert_eq!(limit.name, "maxLiveNodes", "{at}");
    assert_eq!(limit.value, Some(1_000), "{at}");
    assert!(allocated < 16 * MIB, "{at} allocated {allocated} bytes");
}

/// One test, so that nothing else allocates while it counts: the first build of a huge range, and
/// a rerun that grows a small range to a huge one and matches its first rows.
#[test]
fn a_huge_range_costs_nothing_before_its_first_row() {
    let program = program("let page(n: int) = <ul>{for i in 0..n { <i /> }}</ul>");
    let sized = |n: i64| BTreeMap::from([("n".to_string(), NxValue::Int(n))]);
    let options = SessionOptions {
        max_range_length: 200_000_000,
        max_live_nodes: 1_000,
        ..SessionOptions::default()
    };
    let start = |n: i64| {
        Session::start(
            &program,
            "page",
            &sized(n),
            Environment::default(),
            &options,
        )
    };

    let (started, allocated) = allocated_by(|| start(100_000_000).map(|_| ()));
    let error = started.expect_err("the build passes the output limit");
    failed_at_the_output_limit("the start", &error, allocated);

    let (mut session, _) = start(3).expect("three rows start");
    session
        .set_arguments(&sized(100_000_000))
        .expect("the arguments are taken");
    let (flushed, allocated) = allocated_by(|| session.flush().map(|_| ()));
    let failure = flushed.expect_err("the rerun passes the output limit");
    failed_at_the_output_limit("the rerun", &failure.error, allocated);
}
