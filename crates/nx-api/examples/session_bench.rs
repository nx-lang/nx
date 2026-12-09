//! The session's performance harness: times the calls a host makes on a reactive session.
//!
//! <para>Four workloads. *rows* is the rows page of the conformance corpus (`rows`, root
//! `Page`): create, select, update every tenth, swap, append and clear. *corpus build* starts a
//! session for every session script of `specs/value-stream/runtime/`. *one cell* is a page of
//! many rows whose title changes: one hole runs and one `SET` is written, so what a call costs
//! beyond that is what the session pays for the size of its tree, which is the cost of copying
//! on write (`specs/future.md`, the session's copy-on-write rollback). *realized items* is a
//! list of 10,000 keyed items of which a host realized 20: an edit to one item and an insert
//! at `0`, each of which computes every item's key. It runs again with no item realized, which
//! is what the list alone costs, and on 2,000 items with 20, 1,000 and all of them realized,
//! which shows what a call costs for each realized item. *large tables* is a page that holds
//! thousands of strings and handlers and hundreds of types, where a tap changes one hole: what a
//! dispatch and its flush cost beyond that one hole is what the session pays for the size of its
//! id tables. *many marks* is a list with realized items that read a root environment value
//! beside many labels that read it too: `set_environment` marks every one of them, and the flush
//! runs each realized item as a guarded step. *undo* is a tap and its flush undone by
//! `undo_flush` in a session started with `keep_undo`, on the large-tables page and on a page
//! with many kept results: what the flush and the undo cost, and how much more memory the
//! session holds for being able to undo.</para>
//!
//! <para>Run it with `cargo run --release -p nx-api --example session_bench`. `--quick` takes
//! few samples of small pages, for a check that the harness still runs; `--rows <n>` sets the
//! rows page's size, and `--realized <items> <realized>` runs the realized-items workload alone
//! on a list of that length; `--tables <rows> [taps]`, `--marks <labels> <realized> [sets]` and
//! `--undo <rows> [taps]` run the large-tables, many-marks and undo workloads alone, the count at the end being how many times the
//! measured calls run, for a profiler. `--memory` gives the bytes a session holds for a live
//! node and for a live item, and what a whole start and `render_once` need at their peak on the
//! `rows` page at the worker profile, alone. Times are the median of the samples, on the machine it runs on: compare
//! runs of one machine only.</para>

use nx_api::codegen::{emit_nx_ir, NxIrEmitOptions};
use nx_api::ir_runtime::{
    Environment, LinkOptions, PreparedModule, Program, RealizeItem, Session, SessionOptions,
};
use nx_api::{build_program_artifact_from_source, ProgramBuildContext};
use nx_value::NxValue;
use nx_value_stream::{encode_dispatch, HostMirror, HostValue};
use std::alloc::{GlobalAlloc, Layout, System};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// The system allocator, counting the bytes that are live and the most that were: what the undo
/// workload reads to say how much a session holds, and `--memory` to say what a whole call needs.
struct Counting;

static LIVE_BYTES: AtomicUsize = AtomicUsize::new(0);
static PEAK_BYTES: AtomicUsize = AtomicUsize::new(0);

// SAFETY: every call goes to the system allocator with the layout it was given; the count
// beside it is not memory.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let live = LIVE_BYTES.fetch_add(layout.size(), Ordering::Relaxed) + layout.size();
        PEAK_BYTES.fetch_max(live, Ordering::Relaxed);
        // SAFETY: the caller's contract for `alloc` is the system allocator's.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        LIVE_BYTES.fetch_sub(layout.size(), Ordering::Relaxed);
        // SAFETY: `pointer` came from `alloc` or `realloc` here, with this layout.
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let live = LIVE_BYTES.fetch_add(size, Ordering::Relaxed) + size;
        PEAK_BYTES.fetch_max(live, Ordering::Relaxed);
        LIVE_BYTES.fetch_sub(layout.size(), Ordering::Relaxed);
        // SAFETY: `pointer` came from `alloc` or `realloc` here, with this layout.
        unsafe { System.realloc(pointer, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn live_bytes() -> usize {
    LIVE_BYTES.load(Ordering::Relaxed)
}

/// The most bytes that were live while `run` ran, above what was live before it, with its result.
fn peak_above<T>(run: impl FnOnce() -> T) -> (T, usize) {
    let before = live_bytes();
    PEAK_BYTES.store(before, Ordering::Relaxed);
    let result = run();
    (
        result,
        PEAK_BYTES.load(Ordering::Relaxed).saturating_sub(before),
    )
}

fn specs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../specs")
}

/// A corpus program linked from its recorded images, with `entry` as its entry module.
fn corpus_program(name: &str, entry: &str) -> Program {
    let dir = specs().join("ir-conformance").join(name);
    let manifest: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join("program.json")).expect("program.json"),
    )
    .expect("program.json");
    let modules: BTreeMap<String, PreparedModule> = manifest["emit"]
        .as_array()
        .expect("emit")
        .iter()
        .map(|identity| {
            let identity = identity.as_str().expect("an identity").to_string();
            let path = dir
                .join("expected")
                .join(format!("{}.nxir", identity.replace('/', "__")));
            let module =
                PreparedModule::prepare(std::fs::read(path).expect("an image")).expect("an image");
            (identity, module)
        })
        .collect();
    Program::link(
        &modules[entry],
        |identity| modules.get(identity).cloned(),
        &LinkOptions::default(),
    )
    .expect("the program links")
}

fn compiled(source: &str) -> Program {
    let artifact =
        build_program_artifact_from_source(source, "main.nx", &ProgramBuildContext::empty())
            .expect("the program builds");
    let images = emit_nx_ir(
        &artifact,
        &NxIrEmitOptions {
            modules: Some(Vec::new()),
            debug: false,
        },
    )
    .expect("nx ir");
    let modules: BTreeMap<String, PreparedModule> = images
        .into_iter()
        .map(|image| {
            let module = PreparedModule::prepare(image.bytes).expect("an image");
            (image.identity, module)
        })
        .collect();
    Program::link(
        &modules["main.nx"],
        |identity| modules.get(identity).cloned(),
        &LinkOptions::default(),
    )
    .expect("the program links")
}

fn median(mut samples: Vec<Duration>) -> Duration {
    samples.sort_unstable();
    samples[samples.len() / 2]
}

fn micros(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1e6
}

/// The session calls the workloads time, each in a function of its own that is never inlined, so
/// a profiler can count them alone: under callgrind, `--collect-atstart=no
/// --toggle-collect='session_bench::measured_*'` counts the instructions of these calls and
/// nothing of the harness or the mirror.
#[inline(never)]
fn measured_dispatch(session: &mut Session, bytes: &[u8]) {
    session.dispatch(bytes).expect("the dispatch runs");
}

#[inline(never)]
fn measured_flush(session: &mut Session) -> Option<Vec<u8>> {
    session.flush().expect("the flush succeeds")
}

#[inline(never)]
fn measured_undo_flush(session: &mut Session) {
    session.undo_flush().expect("the undo");
}

#[inline(never)]
fn measured_set_environment(session: &mut Session, environment: Environment) {
    session
        .set_environment(environment)
        .expect("the environment");
}

/// A session with the mirror of a host that applies its batches.
#[derive(Clone)]
struct Run {
    session: Session,
    mirror: HostMirror,
}

impl Run {
    fn start(
        program: &Program,
        root: &str,
        arguments: &BTreeMap<String, NxValue>,
        options: &SessionOptions,
    ) -> (Run, Duration, usize) {
        let started = Instant::now();
        let (session, batch) =
            Session::start(program, root, arguments, Environment::default(), options)
                .expect("the session starts");
        let time = started.elapsed();
        let mut mirror = HostMirror::new();
        mirror.apply(&batch).expect("the mirror applies the build");
        (Run { session, mirror }, time, batch.len() / 4)
    }

    /// Taps the `index`th handler of the output with an action of no fields and flushes. Gives
    /// the time of the dispatch and of the flush, and the cells the flush wrote.
    fn tap(&mut self, index: usize) -> (Duration, Duration, usize) {
        let (token, action) = self.mirror.handlers()[index];
        let action = HostValue::Record {
            ty: action,
            fields: Vec::new(),
        };
        let bytes = encode_dispatch(
            self.session.epoch(),
            self.session.next_dispatch_sequence(),
            &[(token, action)],
        )
        .expect("a dispatch batch");
        let started = Instant::now();
        measured_dispatch(&mut self.session, &bytes);
        let dispatched = started.elapsed();
        let (flushed, cells) = self.flush();
        (dispatched, flushed, cells)
    }

    fn flush(&mut self) -> (Duration, usize) {
        let started = Instant::now();
        let batch = measured_flush(&mut self.session);
        let time = started.elapsed();
        let cells = batch.as_ref().map_or(0, |batch| batch.len() / 4);
        if let Some(batch) = batch {
            self.mirror
                .apply(&batch)
                .expect("the mirror applies the batch");
        }
        (time, cells)
    }
}

fn arguments(values: &[(&str, NxValue)]) -> BTreeMap<String, NxValue> {
    values
        .iter()
        .map(|(name, value)| (name.to_string(), value.clone()))
        .collect()
}

/// The rows page: each step from the state the steps before it left, `samples` times over.
fn rows(count: i64, samples: usize) {
    let program = corpus_program("rows", "main.nx");
    let options = SessionOptions {
        max_live_nodes: u64::MAX,
        max_live_items: u64::MAX,
        max_batch_cells: u64::MAX,
        max_fuel: u64::MAX,
        ..SessionOptions::default()
    };
    let props = arguments(&[("count", NxValue::Int(count))]);
    // The page's commands, in the order its body writes them; a row's command follows them.
    const CREATE: usize = 0;
    const APPEND: usize = 1;
    const UPDATE: usize = 2;
    const SWAP: usize = 3;
    const CLEAR: usize = 4;
    const ROW: usize = 5;
    let steps: [(&str, usize); 7] = [
        ("select a row", ROW + 1),
        ("select another row", ROW + (count as usize) / 2),
        ("update every tenth row", UPDATE),
        ("swap two rows", SWAP),
        ("append as many rows", APPEND),
        ("clear", CLEAR),
        ("create again", CREATE),
    ];
    let mut times: Vec<Vec<(Duration, Duration, u64, usize)>> = vec![Vec::new(); steps.len()];
    let mut starts = Vec::new();
    let mut built = (0, 0);
    for _ in 0..samples {
        let (mut run, time, cells) = Run::start(&program, "Page", &props, &options);
        starts.push(time);
        built = (run.session.fuel_spent(), cells);
        for (index, (_, handler)) in steps.iter().enumerate() {
            let (dispatched, flushed, cells) = run.tap(*handler);
            times[index].push((dispatched, flushed, run.session.fuel_spent(), cells));
        }
    }
    println!("rows: the corpus rows page, {count} rows, median of {samples}");
    println!(
        "  {:<26} {:>12} {:>12} {:>10} {:>10}",
        "step", "dispatch µs", "flush µs", "fuel", "cells"
    );
    println!(
        "  {:<26} {:>12} {:>12.1} {:>10} {:>10}",
        "create (start)",
        "",
        micros(median(starts)),
        built.0,
        built.1
    );
    for ((name, _), samples) in steps.iter().zip(times) {
        let (_, _, fuel, cells) = samples[0];
        println!(
            "  {:<26} {:>12.1} {:>12.1} {:>10} {:>10}",
            name,
            micros(median(samples.iter().map(|sample| sample.0).collect())),
            micros(median(samples.iter().map(|sample| sample.1).collect())),
            fuel,
            cells
        );
    }
    println!();
}

/// Starts a session for every session script whose goldens record a first batch, and gives the
/// time of all of them together. A root that the goldens record as starting and that does not
/// start here ends the harness.
fn corpus_build(samples: usize) {
    let runtime = specs().join("value-stream/runtime");
    let mut scripts: Vec<PathBuf> = Vec::new();
    for program in std::fs::read_dir(&runtime)
        .expect("the runtime goldens")
        .filter_map(|entry| entry.ok())
        // The limit probes are no scripts.
        .filter(|entry| entry.path().is_dir() && entry.file_name() != "probes")
    {
        for file in std::fs::read_dir(program.path())
            .expect("a program's scripts")
            .filter_map(|entry| entry.ok())
        {
            let name = file.file_name().to_string_lossy().into_owned();
            if name.ends_with(".json") && !name.ends_with(".expected.json") {
                scripts.push(file.path());
            }
        }
    }
    scripts.sort();
    let recorded = scripts.len();
    // A script whose start the goldens record as a failure, a root past a limit, is no build.
    scripts.retain(|path| {
        let expected = path.with_extension("expected.json");
        let expected: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(expected).expect("the expectations"))
                .expect("the expectations");
        expected["start"]["batch"] == serde_json::Value::Bool(true)
    });
    let roots: Vec<(Program, String, BTreeMap<String, NxValue>, Environment)> = scripts
        .iter()
        .map(|path| {
            let script: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(path).expect("a script"))
                    .expect("a script");
            let values = |key: &str| -> BTreeMap<String, NxValue> {
                script[key]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .map(|(name, value)| {
                        let value =
                            NxValue::from_json_str(&value.to_string()).expect("a canonical value");
                        (name.clone(), value)
                    })
                    .collect()
            };
            (
                corpus_program(
                    script["program"].as_str().expect("program"),
                    script["module"].as_str().expect("module"),
                ),
                script["root"].as_str().expect("root").to_string(),
                values("arguments"),
                Environment::root(values("environment")),
            )
        })
        .collect();
    let options = SessionOptions::default();
    let (mut times, mut fuel) = (Vec::new(), 0);
    for _ in 0..samples {
        fuel = 0;
        let started = Instant::now();
        for (program, root, arguments, environment) in &roots {
            let (session, _) =
                Session::start(program, root, arguments, environment.clone(), &options)
                    .unwrap_or_else(|error| panic!("{root} does not start: {error:?}"));
            fuel += session.fuel_spent();
        }
        times.push(started.elapsed());
    }
    println!(
        "corpus build: the {} of {recorded} session scripts that start, median of {samples}",
        roots.len()
    );
    println!(
        "  {:.1} µs for all of them, {fuel} fuel\n",
        micros(median(times))
    );
}

const ONE_CELL: &str = r#"
let page(title: string, count: int) = {
  <div><h1>{title}</h1><ul>{for i in 0..count { <li class="row">{i}</li> }}</ul></div>
}
"#;

/// A page of `count` rows whose title changes: one hole run and one `SET`, whatever the size.
/// Returns the microseconds of one `set_arguments` and one `flush`, and of a flush with nothing
/// to do.
fn one_cell(program: &Program, count: i64, samples: usize) -> (f64, f64, f64) {
    let options = SessionOptions {
        max_live_nodes: u64::MAX,
        max_live_items: u64::MAX,
        max_batch_cells: u64::MAX,
        ..SessionOptions::default()
    };
    let titled = |title: &str| {
        arguments(&[
            ("title", NxValue::String(title.into())),
            ("count", NxValue::Int(count)),
        ])
    };
    let (mut run, _, _) = Run::start(program, "page", &titled("t"), &options);
    let (mut sets, mut flushes, mut idles) = (Vec::new(), Vec::new(), Vec::new());
    for sample in 0..samples {
        let next = titled(&format!("t{sample}"));
        let started = Instant::now();
        run.session.set_arguments(&next).expect("the arguments");
        sets.push(started.elapsed());
        let (time, cells) = run.flush();
        assert!(cells > 0, "the title's flush writes a batch");
        assert_eq!(run.session.fuel_spent(), 1, "one hole runs");
        flushes.push(time);
        let (time, cells) = run.flush();
        assert_eq!(cells, 0, "a flush with nothing to do writes nothing");
        idles.push(time);
    }
    (
        micros(median(sets)),
        micros(median(flushes)),
        micros(median(idles)),
    )
}

fn one_cell_report(sizes: &[i64], samples: usize) {
    let program = compiled(ONE_CELL);
    println!("one cell: a title changes on a page of n rows, median of {samples}");
    println!(
        "  {:>9} {:>18} {:>12} {:>16} {:>14}",
        "rows", "set_arguments µs", "flush µs", "idle flush µs", "flush ns/row"
    );
    for count in sizes {
        let (set, flush, idle) = one_cell(&program, *count, samples);
        println!(
            "  {:>9} {:>18.1} {:>12.1} {:>16.1} {:>14.2}",
            count,
            set,
            flush,
            idle,
            flush * 1000.0 / *count as f64
        );
    }
    println!();
}

const REALIZED_ITEMS: &str = r#"
abstract external component <Node />
external component <Label extends Node text:string />
external component <List extends Node TItem:type ItemsSource?:TItem+ ItemTemplate?:<function Item:TItem Index:int />: Node />

type Entry = {
  key id

  id: int
  text: string
}

let <Row Item:Entry Index:int />: Node = <Label text={Item.text + " #" + Index} />

let entries(count:int, edited:int, lead:int): Entry* = {
  for i in 0..lead { <Entry id={0 - 1 - i} text="new" /> }
  for i in 0..count { <Entry id={i} text={if i == edited { "edited" } else { "item" }} /> }
}

let page(count:int, edited:int, lead:int) =
  <List TItem=Entry ItemsSource={entries(count, edited, lead)} ItemTemplate={Row} />
"#;

/// A list of `count` keyed items with the first `realized` realized, as a virtualizing host
/// holds it. An edit changes the text of one realized item, and an insert puts an item at `0`.
/// Each changes the items field, so the flush computes every item's key to match the realized
/// items. Prints the median times of the input and the flush, and what the flush wrote.
fn realized_items(count: i64, realized: u32, samples: usize) {
    let options = SessionOptions {
        max_live_nodes: u64::MAX,
        max_live_items: u64::MAX,
        max_batch_cells: u64::MAX,
        ..SessionOptions::default()
    };
    let program = compiled(REALIZED_ITEMS);
    let page = |edited: i64, lead: i64| {
        arguments(&[
            ("count", NxValue::Int(count)),
            ("edited", NxValue::Int(edited)),
            ("lead", NxValue::Int(lead)),
        ])
    };
    let (mut run, build, _) = Run::start(&program, "page", &page(-1, 0), &options);
    let list = run.mirror.nodes_with_field("ItemTemplate")[0];
    let started = Instant::now();
    for index in 0..realized {
        run.session
            .realize_item(RealizeItem {
                node: list,
                template: "ItemTemplate",
                items: "ItemsSource",
                index,
                item: "Item",
                index_param: Some("Index"),
            })
            .expect("the item is realized");
    }
    let realize = started.elapsed();
    let (first, _) = run.flush();
    println!("realized items: {count} keyed items, {realized} realized, median of {samples}");
    println!(
        "  build {:.1} µs, realize {realized} items {:.1} µs, their flush {:.1} µs",
        micros(build),
        micros(realize),
        micros(first)
    );
    println!(
        "  {:<22} {:>18} {:>12} {:>8} {:>8}",
        "input", "set_arguments µs", "flush µs", "cells", "fuel"
    );
    let mut report = |name: &str, inputs: &dyn Fn(usize) -> BTreeMap<String, NxValue>| {
        let (mut sets, mut flushes, mut written, mut fuel) = (Vec::new(), Vec::new(), 0, 0);
        for sample in 0..samples {
            let next = inputs(sample);
            let started = Instant::now();
            run.session.set_arguments(&next).expect("the arguments");
            sets.push(started.elapsed());
            let (time, cells) = run.flush();
            assert!(cells > 0, "the flush writes a batch");
            flushes.push(time);
            written = cells;
            fuel = run.session.fuel_spent();
        }
        println!(
            "  {:<22} {:>18.1} {:>12.1} {:>8} {:>8}",
            name,
            micros(median(sets)),
            micros(median(flushes)),
            written,
            fuel
        );
    };
    // Each sample edits another of the first 20 items, and the one edited before goes back.
    report("edit one item", &|sample| page(sample as i64 % 20, 0));
    // Each sample puts one more item before the others: every realized item moves down one.
    report("insert at 0", &|sample| page(-1, sample as i64 + 1));
    println!();
}

/// A page of `rows` rows, each with a string and a handler of its own, and `kinds` element
/// types, each placed once. The first command's label reads the state every handler writes.
fn large_tables_source(kinds: usize) -> String {
    let mut source = String::from(
        "abstract external component <Node />\n\
         external component <Command extends Node label:string emits { Tapped { } } />\n\
         external component <Stack extends Node content children?:Node+ />\n",
    );
    for kind in 0..kinds {
        source.push_str(&format!(
            "external component <Kind{kind} extends Node name:string />\n"
        ));
    }
    source.push_str(
        "component <Page extends Node count:int = 3 /> = {\n  state { hits:int = 0 }\n  <Stack>\n\
         \x20   <Command label={\"hits \" + hits} onTapped=<State.Update hits={hits + 1} /> />\n",
    );
    for kind in 0..kinds {
        source.push_str(&format!("    <Kind{kind} name=\"kind {kind}\" />\n"));
    }
    source.push_str(
        "    {for i in 0..count { <Command label={\"row \" + i} onTapped=<State.Update hits={0 - i} /> /> }}\n\
         \x20 </Stack>\n}\n",
    );
    source
}

/// The large-tables workload: a tap that changes one hole of a page whose session holds `rows`
/// row strings and handlers and 200 element types. Prints the median times of the dispatch and
/// of the flush over `taps` taps.
fn large_tables(rows: i64, taps: usize) {
    let options = SessionOptions {
        max_live_nodes: u64::MAX,
        max_live_items: u64::MAX,
        max_batch_cells: u64::MAX,
        ..SessionOptions::default()
    };
    let program = compiled(&large_tables_source(200));
    let props = arguments(&[("count", NxValue::Int(rows))]);
    let (mut run, build, cells) = Run::start(&program, "Page", &props, &options);
    let (mut dispatches, mut flushes, mut written) = (Vec::new(), Vec::new(), 0);
    for _ in 0..taps {
        let (dispatched, flushed, cells) = run.tap(0);
        dispatches.push(dispatched);
        flushes.push(flushed);
        written = cells;
    }
    println!(
        "large tables: {rows} rows with a string and a handler each, 200 types, median of {taps}"
    );
    println!(
        "  build {:.1} µs, {cells} cells; one hole: dispatch {:.2} µs, flush {:.2} µs, {written} cells\n",
        micros(build),
        micros(median(dispatches)),
        micros(median(flushes)),
    );
}

const MANY_MARKS: &str = r#"
abstract external component <Node />
external component <Label extends Node text:string />
external component <Stack extends Node content children?:Node+ />
external component <List extends Node TItem:type ItemsSource?:TItem+ ItemTemplate?:<function Item:TItem Index:int />: Node />

environment locale: string = "en"

type Entry = {
  key id

  id: int
  text: string
}

component <Tag extends Node index:int /> = { <Label text={env.locale + " " + index} /> }

let <Row Item:Entry Index:int />: Node = <Label text={Item.text + " " + env.locale + " #" + Index} />

let entries(count:int): Entry* = { for i in 0..count { <Entry id={i} text="item" /> } }

let page(count:int, labels:int) =
  <Stack>
    <List TItem=Entry ItemsSource={entries(count)} ItemTemplate={Row} />
    {for i in 0..labels { <Tag index={i} /> }}
  </Stack>
"#;

/// The many-marks workload: `labels` labels and `realized` realized items that each read the
/// root environment value `locale`. A `set_environment` marks every one of them, and the flush
/// runs each label and, as a guarded step, each realized item. Prints the median times over
/// `sets` changes of the value.
fn many_marks(labels: i64, realized: u32, sets: usize) {
    let options = SessionOptions {
        max_live_nodes: u64::MAX,
        max_live_items: u64::MAX,
        max_batch_cells: u64::MAX,
        ..SessionOptions::default()
    };
    let program = compiled(MANY_MARKS);
    let props = arguments(&[
        ("count", NxValue::Int(i64::from(realized))),
        ("labels", NxValue::Int(labels)),
    ]);
    let (mut run, _, _) = Run::start(&program, "page", &props, &options);
    let list = run.mirror.nodes_with_field("ItemTemplate")[0];
    for index in 0..realized {
        run.session
            .realize_item(RealizeItem {
                node: list,
                template: "ItemTemplate",
                items: "ItemsSource",
                index,
                item: "Item",
                index_param: Some("Index"),
            })
            .expect("the item is realized");
    }
    run.flush();
    let (mut times, mut flushes, mut written, mut fuel) = (Vec::new(), Vec::new(), 0, 0);
    for sample in 0..sets {
        let environment =
            Environment::root([("locale".to_string(), NxValue::String(format!("l{sample}")))]);
        let started = Instant::now();
        measured_set_environment(&mut run.session, environment);
        times.push(started.elapsed());
        let (time, cells) = run.flush();
        assert!(cells > 0, "the flush writes a batch");
        flushes.push(time);
        written = cells;
        fuel = run.session.fuel_spent();
    }
    println!(
        "many marks: {labels} labels and {realized} realized items read `locale`, median of {sets}"
    );
    println!(
        "  set_environment {:.1} µs, flush {:.1} µs, {written} cells, {fuel} fuel\n",
        micros(median(times)),
        micros(median(flushes)),
    );
}

/// A page whose first command's label reads the state its handler writes, beside `values`
/// labels that each read a top-level value of their own: the session keeps a result for each.
fn kept_results_source(values: usize) -> String {
    let mut source = String::from(
        "abstract external component <Node />\n\
         external component <Label extends Node text:string />\n\
         external component <Command extends Node label:string emits { Tapped { } } />\n\
         external component <Stack extends Node content children?:Node+ />\n",
    );
    for value in 0..values {
        source.push_str(&format!(
            "let v{value}: string = {{ \"value \" + {value} }}\n"
        ));
    }
    source.push_str(
        "component <Page extends Node /> = {\n  state { hits:int = 0 }\n  <Stack>\n\
         \x20   <Command label={\"hits \" + hits} onTapped=<State.Update hits={hits + 1} /> />\n",
    );
    for value in 0..values {
        source.push_str(&format!("    <Label text={{v{value}}} />\n"));
    }
    source.push_str("  </Stack>\n}\n");
    source
}

/// One page of the undo workload: a tap that changes one hole, its flush, and the flush undone.
/// Prints the median times of the flush with `keep_undo` off and on and of the undo, and how
/// many more bytes the session holds after the flush for keeping what the undo needs: the
/// snapshot before the flush, with its kept-results store, free lists and node runs, and the
/// journal of the flush's interval.
fn undo_page(label: &str, program: &Program, props: &BTreeMap<String, NxValue>, taps: usize) {
    let options = |keep_undo: bool| SessionOptions {
        max_live_nodes: u64::MAX,
        max_live_items: u64::MAX,
        max_batch_cells: u64::MAX,
        keep_undo,
        ..SessionOptions::default()
    };
    // What a session holds after one tap and its flush, with the slot and without. The mirror
    // is the same in both, so the difference is the session's.
    let held = |keep_undo: bool| {
        let before = live_bytes();
        let (mut run, _, _) = Run::start(program, "Page", props, &options(keep_undo));
        run.tap(0);
        let bytes = live_bytes().saturating_sub(before);
        drop(run);
        bytes
    };
    // A first run fills what the program itself builds on first use, which is not the session's.
    held(false);
    let (without, with) = (held(false), held(true));
    let (mut plain, _, _) = Run::start(program, "Page", props, &options(false));
    let (mut run, _, _) = Run::start(program, "Page", props, &options(true));
    let (mut plain_flushes, mut flushes, mut undos) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..taps {
        plain_flushes.push(plain.tap(0).1);
        // The host refuses the batch: the mirror keeps its tree and its tokens.
        let (token, action) = run.mirror.handlers()[0];
        let action = HostValue::Record {
            ty: action,
            fields: Vec::new(),
        };
        let bytes = encode_dispatch(
            run.session.epoch(),
            run.session.next_dispatch_sequence(),
            &[(token, action)],
        )
        .expect("a dispatch batch");
        measured_dispatch(&mut run.session, &bytes);
        let started = Instant::now();
        let batch = measured_flush(&mut run.session);
        flushes.push(started.elapsed());
        assert!(batch.is_some(), "the tap's flush writes a batch");
        let started = Instant::now();
        measured_undo_flush(&mut run.session);
        undos.push(started.elapsed());
    }
    println!(
        "  {label}: flush {:.2} µs, with keep_undo {:.2} µs, undo_flush {:.2} µs; \
         session and mirror {without} bytes, with keep_undo {with} bytes ({:+} bytes, {:+.1}%)",
        micros(median(plain_flushes)),
        micros(median(flushes)),
        micros(median(undos)),
        with as i64 - without as i64,
        (with as f64 - without as f64) * 100.0 / without as f64,
    );
}

/// The undo workload: the large-tables page with `rows` rows, and a page with `rows` kept
/// results.
fn undo(rows: i64, taps: usize) {
    println!("undo: a tap, its flush and `undo_flush`, median of {taps}");
    undo_page(
        &format!("large tables, {rows} rows"),
        &compiled(&large_tables_source(200)),
        &arguments(&[("count", NxValue::Int(rows))]),
        taps,
    );
    undo_page(
        &format!("{rows} kept results"),
        &compiled(&kept_results_source(rows as usize)),
        &BTreeMap::new(),
        taps,
    );
    println!();
}

/// What a session holds for each live node and each live item: the bytes the session holds
/// after `start` on the rows page at two sizes, and on a loop whose rows make no node, so the
/// cost of a row of items and the cost of a node are told apart. The worker profile of the
/// README is computed from these.
fn memory() {
    println!("memory: the bytes a started session holds");
    let held = |program: &Program, root: &str, arguments: &BTreeMap<String, NxValue>| {
        let options = SessionOptions {
            max_live_nodes: u64::MAX,
            max_live_items: u64::MAX,
            max_range_length: u64::MAX,
            ..SessionOptions::default()
        };
        let before = live_bytes();
        let (session, batch) =
            Session::start(program, root, arguments, Environment::default(), &options)
                .expect("the session starts");
        drop(batch);
        let bytes = live_bytes().saturating_sub(before);
        let counts = (session.live_nodes(), session.live_items());
        drop(session);
        (bytes as f64, counts)
    };
    let items = compiled("let page(n: int) = <ul>{for i in 0..n { i }}</ul>");
    let measure = |label: &str, program: &Program, root: &str, name: &str, sizes: [i64; 2]| {
        let [small, large] =
            sizes.map(|size| held(program, root, &arguments(&[(name, NxValue::Int(size))])));
        let (nodes, items) = (
            large.1 .0.saturating_sub(small.1 .0) as f64,
            large.1 .1.saturating_sub(small.1 .1) as f64,
        );
        let bytes = large.0 - small.0;
        println!(
            "  {label}, {} to {}: {:.0} bytes held, {:.0} nodes and {:.0} items more: {:.0} bytes a node, {:.0} bytes an item",
            sizes[0],
            sizes[1],
            bytes,
            nodes,
            items,
            if nodes > 0.0 { bytes / nodes } else { 0.0 },
            if items > 0.0 { bytes / items } else { 0.0 },
        );
        (bytes, nodes, items)
    };
    let (item_bytes, _, item_count) =
        measure("rows of one item", &items, "page", "n", [10_000, 100_000]);
    let per_item = item_bytes / item_count;
    let rows = corpus_program("rows", "main.nx");
    let (row_bytes, row_nodes, row_items) =
        measure("rows page", &rows, "Page", "count", [1_000, 10_000]);
    println!(
        "  a live item: {per_item:.0} bytes; a live node, with the items of the rows page taken out: {:.0} bytes",
        (row_bytes - row_items * per_item) / row_nodes
    );
    // A whole call at the worker profile of the README: what the session holds after the start
    // is the live tree; while it runs, the call also holds its ops, the batch and the values it
    // builds.
    let profile = SessionOptions {
        max_live_nodes: 25_000,
        max_live_items: 50_000,
        ..SessionOptions::default()
    };
    let near_limits = arguments(&[("count", NxValue::Int(4_990))]);
    let ((started, held), peak) = peak_above(|| {
        let before = live_bytes();
        let (session, batch) = Session::start(
            &rows,
            "Page",
            &near_limits,
            Environment::default(),
            &profile,
        )
        .expect("the session starts within the profile");
        drop(batch);
        let held = live_bytes().saturating_sub(before);
        ((session.live_nodes(), session.live_items()), held)
    });
    let (_, once) = peak_above(|| {
        rows.render_once("Page", &near_limits, Environment::default(), &profile)
            .expect("render_once runs within the profile")
    });
    println!(
        "  rows page of 4,990 rows at the worker profile ({} nodes, {} items): the started session holds {:.1} MB, the start needs {:.1} MB at its peak, render_once {:.1} MB",
        started.0,
        started.1,
        held as f64 / 1e6,
        peak as f64 / 1e6,
        once as f64 / 1e6,
    );
    println!();
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let quick = args.iter().any(|argument| argument == "--quick");
    let count = args
        .iter()
        .position(|argument| argument == "--rows")
        .and_then(|index| args.get(index + 1))
        .map(|count| count.parse().expect("--rows takes a number"))
        .unwrap_or(if quick { 50 } else { 1_000 });
    let samples = if quick { 3 } else { 21 };
    // `--realized <items> <realized>` runs that one list alone.
    if let Some(index) = args.iter().position(|argument| argument == "--realized") {
        let number = |offset: usize| {
            args.get(index + offset)
                .and_then(|value| value.parse::<i64>().ok())
                .expect("--realized takes the list's length and how many items to realize")
        };
        realized_items(number(1), number(2) as u32, samples);
        return;
    }
    let number = |index: usize, offset: usize, default: Option<usize>| -> usize {
        args.get(index + offset)
            .map(|value| value.parse().expect("a number"))
            .or(default)
            .expect("a number")
    };
    if args.iter().any(|argument| argument == "--memory") {
        memory();
        return;
    }
    if let Some(index) = args.iter().position(|argument| argument == "--tables") {
        large_tables(number(index, 1, None) as i64, number(index, 2, Some(1_001)));
        return;
    }
    if let Some(index) = args.iter().position(|argument| argument == "--undo") {
        undo(number(index, 1, None) as i64, number(index, 2, Some(1_001)));
        return;
    }
    if let Some(index) = args.iter().position(|argument| argument == "--marks") {
        many_marks(
            number(index, 1, None) as i64,
            number(index, 2, None) as u32,
            number(index, 3, Some(samples)),
        );
        return;
    }
    rows(count, samples);
    corpus_build(samples);
    if quick {
        one_cell_report(&[100, 1_000], samples);
        realized_items(200, 20, samples);
        large_tables(100, 11);
        undo(100, 11);
        many_marks(100, 20, samples);
    } else {
        for rows in [1_000, 5_000, 20_000] {
            large_tables(rows, 1_001);
        }
        for rows in [1_000, 5_000] {
            undo(rows, 1_001);
        }
        many_marks(2_000, 200, samples);
        many_marks(10_000, 1_000, samples);
        one_cell_report(&[1_000, 10_000, 100_000], samples);
        // The cost of the list alone, then of realized items on it, then of many of them.
        realized_items(10_000, 0, samples);
        realized_items(10_000, 20, samples);
        for realized in [20, 1_000, 2_000] {
            realized_items(2_000, realized, samples);
        }
    }
}
