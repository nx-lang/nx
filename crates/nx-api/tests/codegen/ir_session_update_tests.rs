//! The template engine's update path against NX source: each test compiles a small program,
//! starts a session over a root, taps handlers of its output and reads the batch a flush writes.
//!
//! <para>After every flush the session is compared with its rebuild model, a session started
//! from the same arguments, environment and state: the host's mirror reads the value the model
//! builds, the two hold the same component state, and each handler of the output does in a
//! clone of the session what the handler at its place does in the model.</para>

use crate::ir_runtime_tests::program;
use nx_ir_runtime::{
    DiscardedInput, Dispatched, Environment, FlushFailure, Program, Session, SessionOptions,
};
use nx_value::NxValue;
use nx_value_stream::wire::Op;
use nx_value_stream::{decode_batch, encode_dispatch, HostMirror, HostValue};
use std::collections::BTreeMap;

/// A session and the mirror of a host that applies every batch it writes.
struct Run {
    session: Session,
    mirror: HostMirror,
}

impl Run {
    fn start(program: &Program, root: &str) -> Run {
        Run::start_under(program, root, &SessionOptions::default())
    }

    fn start_under(program: &Program, root: &str, options: &SessionOptions) -> Run {
        let (session, batch) = Session::start(
            program,
            root,
            &BTreeMap::new(),
            Environment::default(),
            options,
        )
        .expect("the session starts");
        let mut mirror = HostMirror::new();
        mirror.apply(&batch).expect("the mirror applies the build");
        let run = Run { session, mirror };
        run.check();
        run
    }

    /// The session agrees with a session rebuilt from its state: in what the mirror reads, in
    /// the state each component instance holds, and in what each handler of the output does.
    fn check(&self) {
        let (model, rebuilt) = self.session.rebuilt().expect("the session rebuilds");
        let mut built = HostMirror::new();
        built.apply(&rebuilt).expect("the mirror applies the model");
        assert_eq!(self.mirror.read_tagged(), built.read_tagged());
        assert_eq!(self.mirror.live_nodes() as u64, self.session.live_nodes());
        assert_eq!(self.session.states(), model.states());
        let (held, fresh) = (self.mirror.handlers(), built.handlers());
        assert_eq!(held.len(), fresh.len());
        for (index, (held, fresh)) in held.into_iter().zip(fresh).enumerate() {
            let (mut kept, mut made) = (self.session.clone(), model.clone());
            assert_eq!(
                dispatched(&mut kept, held),
                dispatched(&mut made, fresh),
                "handler {index} leaves other effects than the model's"
            );
            assert_eq!(
                kept.states(),
                made.states(),
                "handler {index} leaves other state than the model's"
            );
        }
    }

    /// Taps the handler that is `index`th in the output, in document order.
    fn tap(&mut self, index: usize) -> Dispatched {
        let handlers = self.mirror.handlers();
        let handler = *handlers
            .get(index)
            .unwrap_or_else(|| panic!("the output has no handler {index}"));
        dispatched(&mut self.session, handler).expect("the dispatch runs")
    }

    /// Flushes, applies the batch and gives its ops.
    fn flush(&mut self) -> Vec<Op> {
        let bytes = self
            .session
            .flush()
            .expect("the flush succeeds")
            .expect("the flush writes a batch");
        let ops = decode_batch(&bytes).expect("a batch").ops;
        self.mirror
            .apply(&bytes)
            .expect("the mirror applies the batch");
        self.check();
        ops
    }

    fn tap_and_flush(&mut self, index: usize) -> Vec<Op> {
        self.tap(index);
        self.flush()
    }

    fn failed_flush(&mut self) -> FlushFailure {
        let failure = self.session.flush().expect_err("the flush fails");
        self.check();
        failure
    }

    fn text(&self) -> String {
        self.mirror.read_tagged().to_string()
    }
}

/// Dispatches an action with no fields to one handler, by its token and its action's type.
/// Gives what the dispatch returns, or the code it fails with.
fn dispatched(session: &mut Session, (token, action): (u32, u32)) -> Result<Dispatched, String> {
    let action = HostValue::Record {
        ty: action,
        fields: Vec::new(),
    };
    let bytes = encode_dispatch(
        session.epoch(),
        session.next_dispatch_sequence(),
        &[(token, action)],
    )
    .expect("a dispatch batch");
    session
        .dispatch(&bytes)
        .map_err(|error| error.diagnostics[0].code.to_string())
}

fn moves(ops: &[Op]) -> Vec<(u32, u32)> {
    ops.iter()
        .filter_map(|op| match op {
            Op::ListMove { from, to, .. } => Some((*from, *to)),
            _ => None,
        })
        .collect()
}

fn count(ops: &[Op], test: impl Fn(&Op) -> bool) -> usize {
    ops.iter().filter(|op| test(op)).count()
}

fn creates(ops: &[Op]) -> usize {
    count(ops, |op| {
        matches!(op, Op::Instance { .. } | Op::Create { .. })
    })
}

fn frees(ops: &[Op]) -> usize {
    count(ops, |op| matches!(op, Op::Free(_)))
}

fn sets(ops: &[Op]) -> usize {
    count(ops, |op| {
        matches!(
            op,
            Op::Set { .. } | Op::SetNamed { .. } | Op::ListSet { .. }
        )
    })
}

/// A list of entries a host appends to, swaps, rotates, reverses and repeats, shown by `rows`.
/// The handlers of the five commands are the first five of the output.
fn listing(entry: &str, rows: &str) -> Program {
    program(&format!(
        r#"
external component <Button label:string emits {{ Tapped {{ }} }} />
external component <Label text:string />
external component <Panel content children?:object+ />
{entry}
type Model = {{ entries?:Entry+ }}
let entry(i:int): Entry = <Entry id={{i}} name={{"entry " + i}} />
let range(first:int, count:int): Entry* = {{ for i in first..(first + count) {{ entry(i) }} }}
let at(position:int, entries?:Entry+): Entry* = {{ for e, i in entries {{ if i == position {{ e }} }} }}
let swapped(a:int, b:int, entries?:Entry+): Entry* = {{
  for e, i in entries {{ if i == a {{ at(b, entries) }} else {{ if i == b {{ at(a, entries) }} else {{ e }} }} }}
}}
let rest(entries?:Entry+): Entry* = {{ for e, i in entries {{ if i > 0 {{ e }} }} }}
let reversed(n:int, entries?:Entry+): Entry* = {{ for i in 0..n {{ at(n - 1 - i, entries) }} }}
component <Counter start:int = 0 /> = {{
  state {{ count:int = {{start}} }}
  <Button label={{"row " + start + " count " + count}} onTapped=<State.Update count={{count + 1}} /> />
}}
component <List count:int = 4 /> = {{
  state {{ model:Model = <Model entries={{range(1, count)}} /> total:int = {{count}} }}
  <Panel>
    <Button label="Append" onTapped=<State.Update model=<Model entries={{model.entries range(total + 1, count)}} /> total={{total + count}} /> />
    <Button label="Swap" onTapped=<State.Update model=<Model entries={{swapped(1, total - 2, model.entries)}} /> /> />
    <Button label="Rotate" onTapped=<State.Update model=<Model entries={{rest(model.entries) at(0, model.entries)}} /> /> />
    <Button label="Reverse" onTapped=<State.Update model=<Model entries={{reversed(total, model.entries)}} /> /> />
    <Button label="Repeat" onTapped=<State.Update model=<Model entries={{model.entries at(0, model.entries)}} /> total={{total + 1}} /> />
    {rows}
  </Panel>
}}
let wide() = <List count=6 />
"#
    ))
}

const KEYED: &str = "type Entry = { key id  id:int name:string }";
const UNKEYED: &str = "type Entry = { id:int name:string }";
const COUNTERS: &str = "{for e in model.entries { <Counter start={e.id} /> }}";

const APPEND: usize = 0;
const SWAP: usize = 1;
const ROTATE: usize = 2;
const REVERSE: usize = 3;
const REPEAT: usize = 4;
const FIRST_ROW: usize = 5;

#[test]
fn appending_keyed_rows_is_one_splice() {
    let program = listing(KEYED, COUNTERS);
    let mut run = Run::start(&program, "List");
    let ops = run.tap_and_flush(APPEND);
    let splices: Vec<&Op> = ops
        .iter()
        .filter(|op| matches!(op, Op::ListSplice { .. }))
        .collect();
    let [Op::ListSplice {
        position,
        remove,
        values,
        ..
    }] = splices.as_slice()
    else {
        panic!("one splice, not {splices:?}");
    };
    assert_eq!((*position, *remove, values.len()), (9, 0, 4));
    assert_eq!(count(&ops, |op| matches!(op, Op::Instance { .. })), 4);
    assert!(moves(&ops).is_empty());
    assert_eq!(frees(&ops), 0);
}

#[test]
fn swapping_two_keyed_rows_is_two_moves_and_keeps_their_state() {
    let program = listing(KEYED, COUNTERS);
    let mut run = Run::start(&program, "wide");
    // The second row counts to three before it moves.
    run.tap(FIRST_ROW + 1);
    run.tap_and_flush(FIRST_ROW + 1);
    assert!(run.text().contains("row 2 count 4"));
    let ops = run.tap_and_flush(SWAP);
    // Rows 1 and 4 of six change places, after the five commands.
    assert_eq!(moves(&ops), vec![(9, 6), (7, 9)]);
    assert_eq!(creates(&ops), 0);
    assert_eq!(sets(&ops), 0);
    assert_eq!(frees(&ops), 0);
    assert!(run.text().contains("row 2 count 4"));
    // The row that moved is the fifth now, and still counts from where it was.
    run.tap_and_flush(FIRST_ROW + 4);
    assert!(run.text().contains("row 2 count 5"));
}

#[test]
fn rotating_the_first_keyed_row_to_the_end_is_one_move() {
    let program = listing(KEYED, COUNTERS);
    let mut run = Run::start(&program, "List");
    let ops = run.tap_and_flush(ROTATE);
    assert_eq!(moves(&ops), vec![(5, 8)]);
    assert_eq!(ops.len(), 1);
}

#[test]
fn reversing_keyed_rows_moves_all_but_one() {
    let program = listing(KEYED, COUNTERS);
    let mut run = Run::start(&program, "List");
    run.tap_and_flush(FIRST_ROW);
    let ops = run.tap_and_flush(REVERSE);
    assert_eq!(moves(&ops).len(), 3);
    assert_eq!(ops.len(), 3);
    // The first row, which counted once, is the last now.
    assert!(run.text().contains("row 1 count 2"));
    run.tap_and_flush(FIRST_ROW + 3);
    assert!(run.text().contains("row 1 count 3"));
}

#[test]
fn a_keyed_row_of_several_items_moves_item_by_item() {
    let program = listing(
        KEYED,
        r#"{for e in model.entries { <Label text={e.name} /> <Label text="-" /> }}"#,
    );
    let mut run = Run::start(&program, "List");
    let ops = run.tap_and_flush(ROTATE);
    // The row's two items go to the end, first item first.
    assert_eq!(moves(&ops), vec![(5, 12), (5, 12)]);
    assert_eq!(ops.len(), 2);
    // Two rows that are neighbours change places by moving one of them.
    let ops = run.tap_and_flush(SWAP);
    assert_eq!(moves(&ops), vec![(9, 7), (10, 8)]);
    assert_eq!(ops.len(), 2);
}

#[test]
fn a_key_that_is_the_index_matches_rows_as_position_does() {
    let by_index = listing(
        KEYED,
        "{for e, i in model.entries key i { <Counter start={e.id} /> }}",
    );
    let by_position = listing(
        UNKEYED,
        "{for e, i in model.entries { <Counter start={e.id} /> }}",
    );
    let (mut keyed, mut plain) = (
        Run::start(&by_index, "List"),
        Run::start(&by_position, "List"),
    );
    for command in [ROTATE, APPEND, SWAP, REVERSE] {
        let (left, right) = (keyed.tap_and_flush(command), plain.tap_and_flush(command));
        assert_eq!(left, right, "command {command}");
        assert!(moves(&left).is_empty());
    }
    assert_eq!(keyed.text(), plain.text());
}

#[test]
fn a_repeated_key_fails_the_flush_and_leaves_the_session_as_it_was() {
    let cases = [
        // The key of the items' type, one field.
        (KEYED, COUNTERS, "the key 1, the key of their type 'Entry'"),
        // Written on the loop: a scalar, a composite and a record.
        (
            UNKEYED,
            "{for e in model.entries key e.id { <Counter start={e.id} /> }}",
            "the key 1, which the loop wrote",
        ),
        (
            UNKEYED,
            "{for e in model.entries key { e.name e.id } { <Counter start={e.id} /> }}",
            r#"the key ["entry 1", 1], which the loop wrote"#,
        ),
        (
            UNKEYED,
            "{for e in model.entries key e { <Counter start={e.id} /> }}",
            r#"the key Entry { id=1 name="entry 1" }, which the loop wrote"#,
        ),
        // The key of the items' type, composite.
        (
            "type Entry = { key { name id }  id:int name:string }",
            COUNTERS,
            r#"the key ["entry 1", 1], the key of their type 'Entry'"#,
        ),
    ];
    for (entry, rows, expected) in cases {
        let program = listing(entry, rows);
        let mut run = Run::start(&program, "List");
        let before = run.text();
        run.tap(REPEAT);
        let failure = run.failed_flush();
        let diagnostic = &failure.error.diagnostics[0];
        assert_eq!(diagnostic.code, "nx-ir-duplicate-key", "{}", failure.error);
        assert!(
            diagnostic.message.contains(expected),
            "{} does not say: {expected}",
            diagnostic.message
        );
        assert!(
            diagnostic.message.contains("key i"),
            "{}",
            diagnostic.message
        );
        assert_eq!(failure.discarded, vec![DiscardedInput::Dispatch(0)]);
        // The session is as it was before the tap: its next flush writes nothing, and a tap
        // still reaches the list it showed.
        assert_eq!(run.text(), before);
        assert!(run.session.flush().expect("the flush succeeds").is_none());
        let ops = run.tap_and_flush(ROTATE);
        assert_eq!(moves(&ops).len(), 1);
    }
}

#[test]
fn a_repeated_key_fails_a_build() {
    let program = program(
        r#"
external component <Label text:string />
type Entry = { key id  id:int }
let pair(): Entry+ = { <Entry id=7 /> <Entry id=7 /> }
let twice() = <div>{for e in pair() { <Label text={"" + e.id} /> }}</div>
"#,
    );
    let error = Session::start(
        &program,
        "twice",
        &BTreeMap::new(),
        Environment::default(),
        &SessionOptions::default(),
    )
    .expect_err("the build fails");
    assert_eq!(error.diagnostics[0].code, "nx-ir-duplicate-key");
    assert!(error.diagnostics[0].message.contains("the key 7"));
    let once = program
        .render_once(
            "twice",
            &BTreeMap::new(),
            Environment::default(),
            &SessionOptions::default(),
        )
        .expect_err("the render fails");
    assert_eq!(once.to_string(), error.to_string());
}

#[test]
fn matching_a_key_costs_what_comparing_it_with_itself_does() {
    let fuel = |entry: &str, rows: &str| {
        let program = listing(entry, rows);
        Run::start(&program, "wide").session.fuel_spent()
    };
    let labels =
        |key: &str| format!("{{for e in model.entries {key} {{ <Label text={{e.name}} /> }}}}");
    let none = fuel(UNKEYED, &labels(""));
    // One unit for each of the six items: an integer.
    assert_eq!(fuel(UNKEYED, &labels("key e.id")), none + 6);
    assert_eq!(fuel(KEYED, &labels("")), none + 6);
    // A string shorter than 64 code units.
    assert_eq!(fuel(UNKEYED, &labels("key e.name")), none + 6);
    // A composite of two: the list and each item.
    assert_eq!(fuel(UNKEYED, &labels("key { e.id e.name }")), none + 18);
    // A record of two fields: the record and each field value.
    assert_eq!(fuel(UNKEYED, &labels("key e")), none + 18);
    // A key is no fuel in a loop that is not a for block: a function's value.
    let program = program(
        r#"
type Entry = { key id  id:int }
let ids(entries?:Entry+): int* = { for e in entries { e.id } }
let pair(): Entry+ = { <Entry id=7 /> <Entry id=7 /> }
let total() = <p>{ids(pair())}</p>
"#,
    );
    Run::start(&program, "total");
}

const PLACED: &str = r#"
external component <Button label:string emits { Tapped { } } />
external component <Label text:string />
external component <Panel content children?:object+ />
environment mode: string = "light"
component <Box content body:object+ /> = {
  state { dark:boolean = false }
  <Panel>
    <Button label="Dark" onTapped=<State.Update dark={dark == false} /> />
    {provide env.mode={if dark { "dark" } else { "box" }} { body }}
  </Panel>
}
component <Page /> = {
  state { saved:string = "none" taps:int = 0 }
  <Panel>
    {provide env.mode="page" {
      <Box>
        <Label text={"reads " + env.mode} />
        <Button label="Save" onTapped=<State.Update saved={env.mode} taps={taps + 1} /> />
      </Box>
    }}
    <Label text={"saved " + saved + " " + taps} />
  </Panel>
}
"#;

#[test]
fn markup_handed_to_a_component_reads_its_place_and_follows_it() {
    let program = program(PLACED);
    let mut run = Run::start(&program, "Page");
    assert!(run.text().contains("reads box"));
    // The override changes at the place: the placed hole runs, and nothing of the builder does.
    let ops = run.tap_and_flush(0);
    assert!(run.text().contains("reads dark"));
    assert!(matches!(ops.as_slice(), [Op::Set { .. }]), "{ops:?}");
    // The override's computation and the hole that reads it.
    assert_eq!(run.session.fuel_spent(), 2);
}

#[test]
fn a_handler_in_placed_markup_reads_where_it_was_written_and_runs_against_its_builder() {
    let program = program(PLACED);
    let mut run = Run::start(&program, "Page");
    run.tap_and_flush(0);
    // The handler was written under the page's override and updates the page's state.
    let ops = run.tap_and_flush(1);
    assert!(run.text().contains("saved page 1"));
    assert!(matches!(ops.as_slice(), [Op::Set { .. }]), "{ops:?}");
    run.tap(1);
    run.tap_and_flush(1);
    assert!(run.text().contains("saved page 3"));
    // The box that placed the markup is not the handler's owner: its state is as the first tap
    // left it, so its override still is.
    assert!(run.text().contains("reads dark"));
}

#[test]
fn a_flush_that_reaches_a_guard_writes_nothing_and_drops_its_inputs() {
    let program = listing(KEYED, COUNTERS);
    let options = SessionOptions {
        max_live_nodes: 12,
        ..SessionOptions::default()
    };
    let mut run = Run::start_under(&program, "List", &options);
    let before = run.text();
    run.tap(FIRST_ROW);
    run.tap(APPEND);
    let failure = run.failed_flush();
    let diagnostic = &failure.error.diagnostics[0];
    assert_eq!(diagnostic.code, "nx-ir-resource-limit");
    assert_eq!(diagnostic.limit.expect("a limit").name, "maxLiveNodes");
    assert_eq!(
        failure.discarded,
        vec![DiscardedInput::Dispatch(0), DiscardedInput::Dispatch(1)]
    );
    // Both taps are gone, the one that would have fitted too.
    assert_eq!(run.text(), before);
    assert!(run.session.flush().expect("the flush succeeds").is_none());
    let ops = run.tap_and_flush(ROTATE);
    assert_eq!(moves(&ops).len(), 1);
}

#[test]
fn a_dispatch_is_taken_in_sequence_and_a_dropped_handler_is_stale() {
    let program = listing(KEYED, COUNTERS);
    let mut run = Run::start(&program, "List");
    let handlers = run.mirror.handlers();
    let (last, action) = handlers[FIRST_ROW + 3];
    let tapped = |token: u32| {
        vec![(
            token,
            HostValue::Record {
                ty: action,
                fields: Vec::new(),
            },
        )]
    };
    // A batch ahead of its turn is refused, and the turn is still open.
    let sequence = run.session.next_dispatch_sequence();
    let early = encode_dispatch(run.session.epoch(), sequence + 1, &tapped(last)).expect("a batch");
    let error = run.session.dispatch(&early).expect_err("out of sequence");
    assert_eq!(error.diagnostics[0].code, "nx-ir-dispatch");
    assert_eq!(run.session.next_dispatch_sequence(), sequence);
    // A token the session never gave is stale and runs nothing.
    let unknown = encode_dispatch(run.session.epoch(), sequence, &tapped(9_999)).expect("a batch");
    let outcome = run.session.dispatch(&unknown).expect("the dispatch runs");
    assert_eq!(outcome.stale, vec![9_999]);
    assert!(outcome.effects.is_empty());
    assert!(run.session.flush().expect("the flush succeeds").is_none());
    // After a reset the batches of the epoch before are stale as a whole.
    let old_epoch = run.session.epoch();
    let rebuilt = run.session.reset().expect("the reset succeeds");
    run.mirror = HostMirror::new();
    run.mirror
        .apply(&rebuilt)
        .expect("the mirror applies the reset");
    run.check();
    let late = encode_dispatch(old_epoch, sequence + 1, &tapped(last)).expect("a batch");
    let outcome = run.session.dispatch(&late).expect("the dispatch runs");
    assert_eq!(outcome.stale, vec![last]);
    let ops = run.tap_and_flush(ROTATE);
    assert_eq!(moves(&ops).len(), 1);
}

#[test]
fn a_string_no_node_holds_any_longer_is_freed() {
    let program = listing(KEYED, COUNTERS);
    let mut run = Run::start(&program, "List");
    run.tap(FIRST_ROW);
    let bytes = run
        .session
        .flush()
        .expect("the flush succeeds")
        .expect("a batch");
    let batch = decode_batch(&bytes).expect("a batch");
    run.mirror
        .apply(&bytes)
        .expect("the mirror applies the batch");
    run.check();
    // The label the counter showed is held by nothing now; the new one is sent.
    assert_eq!(batch.strings.strings, vec!["row 1 count 2".to_string()]);
    assert_eq!(batch.frees.iter().map(|(_, count)| count).sum::<u32>(), 1);
    assert!(matches!(batch.ops.as_slice(), [Op::Set { .. }]));
}

#[test]
fn an_override_around_where_markup_was_written_does_not_run_its_placed_hole() {
    let program = program(
        r#"
external component <Button label:string emits { Tapped { } } />
external component <Label text:string />
external component <Panel content children?:object+ />
environment mode: string = "light"
component <Box content body:object+ /> = { <Panel>{provide env.mode="box" { body }}</Panel> }
component <Page /> = {
  state { tone:string = "page" }
  <Panel>
    <Button label="Tone" onTapped=<State.Update tone={tone + "!"} /> />
    {provide env.mode={tone} { <Box><Label text={"reads " + env.mode} /></Box> }}
    <Label text={"tone " + tone} />
  </Panel>
}
"#,
    );
    let mut run = Run::start(&program, "Page");
    let ops = run.tap_and_flush(0);
    assert!(run.text().contains("reads box"));
    assert!(run.text().contains("tone page!"));
    assert!(matches!(ops.as_slice(), [Op::Set { .. }]), "{ops:?}");
    // The page's override and the label that reads the state: the placed label finds its value
    // through the box's override, which did not change. Nothing in the box's content can
    // capture the page's override, so the content is not made again.
    assert_eq!(run.session.fuel_spent(), 2);
}

#[test]
fn a_top_level_value_placed_under_two_overrides_follows_each_across_a_flush() {
    let program = program(
        r#"
external component <Button label:string emits { Tapped { } } />
external component <Label text:string />
external component <Panel content children?:object+ />
environment mode: string = "light"
let suffix: string = { env.mode + "!" }
let badge = <Label text={"badge " + suffix} />
component <Page /> = {
  state { n:int = 0 }
  <Panel>
    <Button label="More" onTapped=<State.Update n={n + 1} /> />
    {provide env.mode="a" { badge }}
    {provide env.mode={"b" + n} { badge }}
    {badge}
  </Panel>
}
"#,
    );
    let mut run = Run::start(&program, "Page");
    let text = run.text();
    assert!(
        text.contains("badge a!") && text.contains("badge b0!") && text.contains("badge light!")
    );
    let ops = run.tap_and_flush(0);
    let text = run.text();
    assert!(
        text.contains("badge a!") && text.contains("badge b1!") && text.contains("badge light!")
    );
    assert!(matches!(ops.as_slice(), [Op::Set { .. }]), "{ops:?}");
}

#[test]
fn a_record_follows_the_override_where_it_was_written_and_its_markup_the_place() {
    let program = program(
        r#"
external component <Button label:string emits { Tapped { } } />
external component <Label text:string />
external component <Panel content children?:object+ />
type Card = { title:string body:object }
environment mode: string = "light"
component <Box content body:object+ /> = {
  state { tone:string = "box" }
  <Panel>
    <Button label="Box" onTapped=<State.Update tone={tone + "!"} /> />
    {provide env.mode={tone} { body }}
  </Panel>
}
component <Page /> = {
  state { tone:string = "page" }
  <Panel>
    <Button label="Page" onTapped=<State.Update tone={tone + "?"} /> />
    {provide env.mode={tone} {
      <Box><Card title={"title " + env.mode} body=<Label text={"body " + env.mode} /> /></Box>
    }}
  </Panel>
}
"#,
    );
    let mut run = Run::start(&program, "Page");
    let text = run.text();
    assert!(
        text.contains("title page") && text.contains("body box"),
        "{text}"
    );
    run.tap_and_flush(0);
    let text = run.text();
    assert!(
        text.contains("title page?") && text.contains("body box\""),
        "{text}"
    );
    run.tap_and_flush(1);
    let text = run.text();
    assert!(
        text.contains("title page?") && text.contains("body box!"),
        "{text}"
    );
}

/// A page whose two cards take their props from its state: a title and a count from two fields,
/// a default that reads the title, a handler, content of three parts, and, on the second card, a
/// spread, which makes that card's props one computation.
const CARDS: &str = r#"
external component <Button label:string emits { Tapped { } } />
external component <Label text:string />
external component <Panel content children?:object+ />
action Reset = { }
component <Card title:string count:int = 0 note:string = {title + "!"} tone:string = "plain"
    content body?:object+ emits { Reset } /> = {
  <Panel>
    <Label text={title + " " + count + " " + note + " " + tone} />
    <Button label="reset" onTapped=<Reset /> />
    {body}
  </Panel>
}
component <Page /> = {
  state { a:int = 0 b:int = 0 on:boolean = false }
  <Panel>
    <Button label="a" onTapped=<State.Update a={a + 1} /> />
    <Button label="b" onTapped=<State.Update b={b + 1} /> />
    <Button label="on" onTapped=<State.Update on={!on} /> />
    <Card title={"t" + a} count={b} onReset=<State.Update a=0 b=0 />>
      <Label text="fixed" />
      {if on { <Label text={"a is " + a} /> }}
      {for i in 0..b { <Label text={"item " + i} /> }}
    </Card>
    <Card title={"s" + a} if on { tone="warm" } />
  </Panel>
}
"#;

#[test]
fn a_components_props_run_hole_by_hole() {
    let program = program(CARDS);
    let mut run = Run::start(&program, "Page");
    assert!(run.text().contains("t0 0 t0! plain"), "{}", run.text());
    assert!(run.text().contains("s0 0 s0! plain"));
    // `b` changes: of the first card's holes its count and its loop run, and neither its title nor
    // the default that reads it, and nothing of the second card's does. The loop is its run and
    // its one row's iteration, the row's label being held at the row with no run of its own, and
    // the card's body runs its label and its content.
    run.tap_and_flush(1);
    let count = run.session.fuel_spent();
    assert!(run.text().contains("t0 1 t0! plain"));
    assert!(run.text().contains("item 0"));
    // `a` changes: the first card's title runs, the default that reads it, and its label. The
    // second card's four holes run together, and its label.
    run.tap_and_flush(0);
    let title = run.session.fuel_spent();
    assert!(run.text().contains("t1 1 t1! plain"), "{}", run.text());
    assert!(run.text().contains("s1 0 s1! plain"));
    // The spread sets the tone, and a part of the content appears between the others.
    run.tap_and_flush(2);
    assert!(run.text().contains("s1 0 s1! warm"), "{}", run.text());
    assert!(run.text().contains("a is 1"));
    run.tap_and_flush(0);
    assert!(run.text().contains("a is 2"));
    assert!(run.text().contains("s2 0 s2! warm"));
    // The card's handler runs against the page.
    run.tap_and_flush(3);
    assert!(run.text().contains("t0 0 t0! plain"), "{}", run.text());
    assert_eq!((count, title), (6, 8));
}

#[test]
fn a_host_record_out_of_its_types_order_is_placed_field_by_field() {
    // A host value in an untyped position keeps the order its host form gave its fields, here
    // by name, which is not the order `Entry` declares them in.
    let program = program(
        r#"
external component <Panel content children?:object+ />
type Entry = { name:string id:int }
let show(item:object) = <Panel>{item}</Panel>
"#,
    );
    let item = crate::ir_runtime_tests::json(r#"{ "$type": "Entry", "id": 7, "name": "seven" }"#);
    let arguments = BTreeMap::from([("item".to_string(), item.clone())]);
    let (_, batch) = Session::start(
        &program,
        "show",
        &arguments,
        Environment::default(),
        &SessionOptions::default(),
    )
    .expect("the session starts");
    let mut mirror = HostMirror::new();
    mirror.apply(&batch).expect("the mirror applies the build");
    let text = format!("{:?}", mirror.read_value());
    assert!(text.contains("seven") && text.contains("Int(7)"), "{text}");
}

/// An override computed from state, with a handler under it that reads the value it sets.
const CAPTURED: &str = r#"
external component <Button label:string emits { Tapped { } } />
external component <Label text:string />
external component <Panel content children?:object+ />
environment mode: string = "light"
action Seen = { mode:string }
let reader = <Button label="Read" onTapped=<Seen mode={env.mode} /> />
component <Box content body:object+ /> = { <Panel>{body}</Panel> }
component <Direct /> = {
  state { dark:boolean = false seen:string = "none" }
  <Panel>
    <Button label="Dark" onTapped=<State.Update dark={dark == false} /> />
    {provide env.mode={if dark { "dark" } else { "light" }} {
      <Button label="Read" onTapped=<State.Update seen={env.mode} /> />
    }}
    <Label text={"seen " + seen} />
  </Panel>
}
component <Placed /> = {
  state { tone:string = "a" saved:string = "none" }
  <Panel>
    <Button label="Tone" onTapped=<State.Update tone={tone + "!"} /> />
    {provide env.mode={tone} {
      <Box><Button label="Save" onTapped=<State.Update saved={env.mode} /> /></Box>
    }}
    <Label text={"saved " + saved} />
  </Panel>
}
let saver() = <Button label="Save" onTapped=<Seen mode={env.mode} /> />
component <Called /> = {
  state { tone:string = "a" }
  <Panel>
    <Button label="Tone" onTapped=<State.Update tone={tone + "!"} /> />
    {provide env.mode={tone} { <Box><Panel>{saver()}</Panel></Box> }}
  </Panel>
}
component <Header /> = { <Label text={"header " + env.mode} /> }
component <Body /> = { <Label text="body" /> }
component <Readers /> = {
  state { tone:string = "a" }
  <Panel>
    <Button label="Tone" onTapped=<State.Update tone={tone + "!"} /> />
    {provide env.mode={tone} { <Header /> <Body /> <Box><Label text="in the box" /></Box> }}
  </Panel>
}
let plain = <Label text={"plain " + env.mode} />
component <KeptPlain /> = {
  state { n:int = 0 }
  <Panel>
    <Button label="More" onTapped=<State.Update n={n + 1} /> />
    {provide env.mode={"b" + n} { plain }}
    {provide env.mode="fixed" { plain }}
    <Label text={"n " + n} />
  </Panel>
}
component <Kept /> = {
  state { n:int = 0 }
  <Panel>
    <Button label="More" onTapped=<State.Update n={n + 1} /> />
    {provide env.mode={"b" + n} { reader }}
    {provide env.mode="fixed" { reader }}
  </Panel>
}
"#;

#[test]
fn a_handler_under_an_override_that_changes_reads_the_new_value() {
    let program = program(CAPTURED);
    let mut run = Run::start(&program, "Direct");
    run.tap_and_flush(1);
    assert!(run.text().contains("seen light"));
    // The override changes: the handler written under it captures the new entry.
    run.tap_and_flush(0);
    run.tap_and_flush(1);
    assert!(run.text().contains("seen dark"), "{}", run.text());
}

#[test]
fn a_handler_in_placed_markup_follows_the_override_around_where_it_was_written() {
    let program = program(CAPTURED);
    let mut run = Run::start(&program, "Placed");
    // The builder's override changes: the markup it handed to the box is made again around it.
    run.tap_and_flush(0);
    run.tap_and_flush(1);
    assert!(run.text().contains("saved a!"), "{}", run.text());
    run.tap_and_flush(0);
    run.tap_and_flush(1);
    assert!(run.text().contains("saved a!!"), "{}", run.text());
}

#[test]
fn a_handler_a_function_makes_in_placed_markup_follows_the_override_around_the_markup() {
    // The handler is made by a hole of the content, through a call: the content's template
    // shows no handler, and the function's body does.
    let program = program(CAPTURED);
    let mut run = Run::start(&program, "Called");
    assert_eq!(seen(&run.tap(1)), ["a"]);
    run.tap_and_flush(0);
    assert_eq!(seen(&run.tap(1)), ["a!"]);
}

#[test]
fn an_override_that_changes_runs_only_its_readers() {
    let program = program(CAPTURED);
    let mut run = Run::start(&program, "Readers");
    let ops = run.tap_and_flush(0);
    assert!(run.text().contains("header a!"));
    assert!(matches!(ops.as_slice(), [Op::Set { .. }]), "{ops:?}");
    // The override's computation and the header's hole. The scope's body, the other
    // component and the content handed to the box hold nothing that captures the override,
    // so none of them is made again.
    assert_eq!(run.session.fuel_spent(), 2);
}

#[test]
fn a_top_level_value_that_holds_markup_is_kept_across_flushes() {
    let program = program(CAPTURED);
    let mut run = Run::start(&program, "KeptPlain");
    let ops = run.tap_and_flush(0);
    let text = run.text();
    assert!(text.contains("plain b1") && text.contains("plain fixed") && text.contains("n 1"));
    assert_eq!(sets(&ops), 2, "{ops:?}");
    // The override, the placed label that reads it, and the label that reads the state. The
    // top-level value is not evaluated again: nothing in it captures the override, so the
    // result kept at the build is the one both places hold.
    assert_eq!(run.session.fuel_spent(), 3);
}

fn seen(outcome: &Dispatched) -> Vec<String> {
    outcome
        .effects
        .iter()
        .map(|effect| match &effect.action {
            NxValue::Record { properties, .. } => match properties.get("mode") {
                Some(NxValue::String(mode)) => mode.clone(),
                other => panic!("an effect with no mode: {other:?}"),
            },
            other => panic!("an effect that is no record: {other:?}"),
        })
        .collect()
}

#[test]
fn a_kept_fragment_is_made_again_when_the_override_around_it_changes() {
    // The top-level value reads nothing of the environment itself, so only the overrides its
    // fragment captured tell the result kept under one override from the one under another:
    // they are a read of the result, and each place has its own.
    let program = program(CAPTURED);
    let mut run = Run::start(&program, "Kept");
    assert_eq!(seen(&run.tap(1)), ["b0"]);
    assert_eq!(seen(&run.tap(2)), ["fixed"]);
    run.tap_and_flush(0);
    let spent = run.session.fuel_spent();
    assert_eq!(seen(&run.tap(1)), ["b1"]);
    assert_eq!(seen(&run.tap(2)), ["fixed"]);
    assert_eq!(
        spent, 4,
        "the result under the override that did not change ran again"
    );
}

/// Handlers that reach markup through a default, and top-level values that hold a handler and
/// are used by more than one scope.
const OWNED: &str = r#"
external component <Button label:string emits { Tapped { } } />
external component <Label text:string />
external component <Panel content children?:object+ />
environment mode: string = "light"
action Seen = { mode:string }
environment saver: object = <Button label="Env" onTapped=<Seen mode={env.mode} /> />
component <Saver
  body:object = <Button label="Default" onTapped=<Saver.Saved mode={env.mode} /> />
  emits { Saved { mode:string } }
/> = {
  <Panel>{body}</Panel>
}
component <Defaulted /> = {
  state { tone:string = "a" }
  <Panel>
    <Button label="Tone" onTapped=<State.Update tone={tone + "!"} /> />
    {provide env.mode={tone} { <Saver /> }}
  </Panel>
}
component <FromEnvironment /> = {
  state { tone:string = "a" }
  <Panel>
    <Button label="Tone" onTapped=<State.Update tone={tone + "!"} /> />
    {provide env.mode={tone} { <Panel>{env.saver}</Panel> }}
  </Panel>
}
let save = <Button label="Save" onTapped=<Seen mode={env.mode} /> />
component <A /> = { <Panel>{save}</Panel> }
component <B /> = { <Panel>{save}</Panel> }
component <Both /> = { <Panel><A /><B /></Panel> }
component <Bodies /> = {
  state { n:int = 0 }
  <Panel>
    <Button label="More" onTapped=<State.Update n={n + 1} /> />
    {provide env.mode="a" { card.body }}
    {provide env.mode={"b" + n} { card.body }}
    {card.body}
    <Label text={"n " + n} />
  </Panel>
}
type Tab = { title:string body:object }
external component <TabView tab:Tab />
let card = <Tab title={env.mode} body=<Button label="Card" onTapped=<Seen mode={env.mode} /> /> />
component <Cards /> = {
  state { n:int = 0 }
  <Panel>
    <Button label="More" onTapped=<State.Update n={n + 1} /> />
    {provide env.mode="a" { <TabView tab={card} /> }}
    {provide env.mode={"b" + n} { <TabView tab={card} /> }}
    <TabView tab={card} />
  </Panel>
}
"#;

/// The reviewer's probe for RF62, as written: the record's button reads the root value in its
/// label, and the root component emits the action its handler returns.
const OWNED_PAGE: &str = r#"
external component <Button label:string emits { Tapped { } } />
external component <Label text:string />
external component <Panel content children?:object+ />
environment mode: string = "light"
action Saved = { mode:string }
type Tab = { title:string body:object }
external component <TabView tab:Tab />
let card = <Tab title={"t " + env.mode} body=<Button label={"b " + env.mode} onTapped=<Saved mode={env.mode} /> /> />
component <Page emits { Saved { mode:string } } /> = {
  state { n:int = 0 }
  <Panel>
    <Button label="More" onTapped=<State.Update n={n + 1} /> />
    {provide env.mode="a" { <TabView tab={card} /> }}
    {provide env.mode={"b" + n} { <TabView tab={card} /> }}
    <TabView tab={card} />
  </Panel>
}
"#;

fn owners(outcome: &Dispatched) -> Vec<Option<String>> {
    outcome
        .effects
        .iter()
        .map(|effect| effect.component.clone())
        .collect()
}

#[test]
fn a_handler_a_prop_default_makes_follows_the_override_around_the_use() {
    let program = program(OWNED);
    let mut run = Run::start(&program, "Defaulted");
    assert_eq!(seen(&run.tap(1)), ["a"]);
    run.tap_and_flush(0);
    assert_eq!(seen(&run.tap(1)), ["a!"]);
}

#[test]
fn a_handler_an_environment_default_makes_follows_the_override_around_the_read() {
    let program = program(OWNED);
    let mut run = Run::start(&program, "FromEnvironment");
    assert_eq!(seen(&run.tap(1)), ["a"]);
    run.tap_and_flush(0);
    assert_eq!(seen(&run.tap(1)), ["a!"]);
}

#[test]
fn a_top_level_handler_two_components_use_belongs_to_each() {
    // The value is one declaration, and the handler it makes is the component's that used it:
    // a result kept for the first is not handed to the second.
    let program = program(OWNED);
    let mut run = Run::start(&program, "Both");
    run.check();
    assert_eq!(owners(&run.tap(0)), [Some("A".to_string())]);
    assert_eq!(owners(&run.tap(1)), [Some("B".to_string())]);
}

#[test]
fn a_kept_record_that_holds_a_handler_keeps_its_owner_when_a_root_value_changes() {
    // `Cards` hands the record to a host component, and `Bodies` places the markup it holds,
    // where the root value is read by nothing the output shows.
    let program = program(OWNED);
    for root in ["Cards", "Bodies"] {
        let mut run = Run::start(&program, root);
        for _ in 0..3 {
            run.tap_and_flush(0);
        }
        run.session
            .set_environment(Environment::root([(
                "mode",
                NxValue::String("dk".to_string()),
            )]))
            .expect("the environment is set");
        if root == "Cards" {
            run.flush();
        } else {
            assert!(run.session.flush().expect("the flush succeeds").is_none());
            run.check();
        }
        assert_eq!(seen(&run.tap(1)), ["a"], "{root}");
        assert_eq!(seen(&run.tap(2)), ["b3"], "{root}");
        let uncovered = run.tap(3);
        assert_eq!(seen(&uncovered), ["dk"], "{root}");
        assert_eq!(owners(&uncovered), [Some(root.to_string())], "{root}");
    }
    // The reviewer's probe: after the root value changes, the uncovered use's handler is
    // still `Page`'s and reads the new value.
    let page = crate::ir_runtime_tests::program(OWNED_PAGE);
    let mut run = Run::start(&page, "Page");
    for _ in 0..3 {
        run.tap_and_flush(0);
    }
    run.session
        .set_environment(Environment::root([(
            "mode",
            NxValue::String("dk".to_string()),
        )]))
        .expect("the environment is set");
    run.flush();
    let uncovered = run.tap(3);
    assert_eq!(seen(&uncovered), ["dk"]);
    assert_eq!(owners(&uncovered), [Some("Page".to_string())]);
}

/// A root whose default reads the environment, as a function's parameter and a component's prop.
const DEFAULTED: &str = r#"
external component <Label text:string />
environment locale: string = "en"
let greeting: string = { "hello " + env.locale }
let page(label:string = {env.locale}, note:string = {greeting}) = <Label text={label + " " + note} />
component <Root label:string = {env.locale} /> = { <Label text={"root " + label} /> }
"#;

fn locale(value: &str) -> Environment {
    Environment::root([("locale", NxValue::String(value.to_string()))])
}

#[test]
fn a_root_default_that_reads_the_environment_follows_set_environment() {
    let program = program(DEFAULTED);
    for (root, before, after) in [
        ("page", "en hello en", "fr hello fr"),
        ("Root", "root en", "root fr"),
    ] {
        let mut run = Run::start(&program, root);
        assert!(run.text().contains(before), "{}", run.text());
        run.session
            .set_environment(locale("fr"))
            .expect("the environment is set");
        run.flush();
        assert!(run.text().contains(after), "{}", run.text());
        // An argument the host gives is not the default's to change.
        let given = BTreeMap::from([("label".to_string(), NxValue::String("mine".to_string()))]);
        run.session
            .set_arguments(&given)
            .expect("the arguments are set");
        run.flush();
        run.session
            .set_environment(locale("de"))
            .expect("the environment is set");
        if root == "page" {
            run.flush();
            assert!(run.text().contains("mine hello de"), "{}", run.text());
        } else {
            assert!(run.session.flush().expect("the flush succeeds").is_none());
            assert!(run.text().contains("root mine"), "{}", run.text());
        }
    }
}

#[test]
fn overrides_a_host_enters_reach_their_readers_when_only_they_change() {
    let program = program(
        r#"
external component <Label text:string />
external component <Panel content children?:object+ />
environment mode: string = "light"
environment locale: string = "en"
let suffix: string = { env.mode + "!" }
component <Page /> = {
  <Panel>
    <Label text={"mode " + env.mode} />
    <Label text={"kept " + suffix} />
    <Label text={"locale " + env.locale} />
    {provide env.mode="inner" { <Label text={"under " + env.mode} /> }}
  </Panel>
}
"#,
    );
    let entered = |mode: &str| {
        let descriptor = NxValue::from_json_str(&format!(
            r#"{{"$type":"Page","$env":[{{"value":"main.nx::mode","path":[],"to":"{mode}"}}]}}"#
        ))
        .expect("a descriptor");
        Environment::default()
            .enter(&descriptor)
            .expect("the overrides are entered")
    };
    let (session, batch) = Session::start(
        &program,
        "Page",
        &BTreeMap::new(),
        entered("one"),
        &SessionOptions::default(),
    )
    .expect("the session starts");
    let mut mirror = HostMirror::new();
    mirror.apply(&batch).expect("the mirror applies the build");
    let mut run = Run { session, mirror };
    run.check();
    let text = run.text();
    assert!(
        text.contains("mode one") && text.contains("kept one!"),
        "{text}"
    );
    // The root values are the same; only an override the host entered differs.
    run.session
        .set_environment(entered("two"))
        .expect("the environment is set");
    let ops = run.flush();
    let text = run.text();
    assert!(
        text.contains("mode two") && text.contains("kept two!"),
        "{text}"
    );
    assert!(
        text.contains("locale en") && text.contains("under inner"),
        "{text}"
    );
    // The two readers of the value the override sets, and nothing else.
    assert_eq!(sets(&ops), 2, "{ops:?}");
    // The same overrides again change nothing.
    run.session
        .set_environment(entered("two"))
        .expect("the environment is set");
    assert!(run.session.flush().expect("the flush succeeds").is_none());
}

#[test]
fn a_record_built_from_values_is_replaced_whole_and_one_written_inline_is_not() {
    // `built` takes its element through a hole, so the record is data: it is kept, with the
    // counter it holds, while it is equal as data, and replaced whole when its title changes.
    // `inline` is written with its element inline, so it is a template of its own: a new title
    // is one write to it, and its counter keeps its state.
    let program = program(
        r#"
external component <Button label:string emits { Tapped { } } />
external component <Label text:string />
external component <Panel content children?:object+ />
type Tab = { title:string body:object }
external component <TabView tab:Tab />
component <Counter start:int = 0 /> = {
  state { count:int = {start} }
  <Button label={"count " + count} onTapped=<State.Update count={count + 1} /> />
}
let built(title:string, body:object): Tab = <Tab title={title} body={body} />
let inline(title:string, start:int): Tab = <Tab title={title} body=<Counter start={start} /> />
component <Page /> = {
  state { heading:string = "h" name:string = "t" }
  <Panel>
    <Button label="Heading" onTapped=<State.Update heading={heading + "!"} /> />
    <Button label="Name" onTapped=<State.Update name={name + "?"} /> />
    <Label text={heading} />
    <TabView tab={built(name, <Counter start=5 />)} />
    <TabView tab={inline(name, 50)} />
  </Panel>
}
"#,
    );
    let mut run = Run::start(&program, "Page");
    run.tap(2);
    run.tap_and_flush(3);
    let text = run.text();
    assert!(
        text.contains("count 6") && text.contains("count 51"),
        "{text}"
    );
    // A sibling of the records changes: each is built again from arguments that did not
    // change and is equal, so nothing of either is written.
    let ops = run.tap_and_flush(0);
    let text = run.text();
    assert!(
        text.contains("count 6") && text.contains("count 51"),
        "{text}"
    );
    assert!(matches!(ops.as_slice(), [Op::Set { .. }]), "{ops:?}");
    // The title changes: the record built from values is another record, and its counter
    // starts again; the one written inline is written its title.
    let ops = run.tap_and_flush(1);
    let text = run.text();
    assert!(
        text.contains("count 5\"") && text.contains("count 51"),
        "{text}"
    );
    assert!(text.matches("t?").count() == 2, "{text}");
    assert!(creates(&ops) > 0 && frees(&ops) > 0, "{ops:?}");
}

/// One shape of RF64: `body` under an element under a provide whose value follows state. After
/// the value changes, every handler of the output does what the rebuild model's does.
fn nested_under_a_provide(name: &str, declarations: &str, body: &str) {
    let source = format!(
        r#"
external component <Button label:string emits {{ Tapped {{ }} }} />
external component <Panel content children?:object+ />
environment mode: string = "light"
action Saved = {{ mode:string }}
{declarations}
component <Host content body?:object+ /> = {{ <Panel>{{body}}</Panel> }}
component <Outer content body?:object+ /> = {{ <Panel><Host>{{body}}</Host></Panel> }}
component <Page emits {{ Saved {{ mode:string }} }} /> = {{
  state {{ tone:string = "a" }}
  <Panel>
    <Button label="tone" onTapped=<State.Update tone={{tone + "?"}} /> />
    {{provide env.mode={{tone}} {{ <Panel>{body}</Panel> }}}}
  </Panel>
}}
"#
    );
    let program = program(&source);
    let mut run = Run::start(&program, "Page");
    for round in 1..=2 {
        run.tap(0);
        if let Some(bytes) = run.session.flush().expect("the flush succeeds") {
            run.mirror
                .apply(&bytes)
                .expect("the mirror applies the batch");
        }
        run.check();
        let expected = format!("a{}", "?".repeat(round));
        let last = run.mirror.handlers().len() - 1;
        assert_eq!(seen(&run.tap(last)), [expected], "{name}");
    }
}

#[test]
fn a_handler_in_content_of_a_component_under_an_element_follows_the_override_above() {
    let save = r#"let save = <Button label="s" onTapped=<Saved mode={env.mode} /> />"#;
    let labelled = r#"let save = <Button label={env.mode} onTapped=<Saved mode={env.mode} /> />"#;
    let function = r#"let save(x:int) = <Button label="s" onTapped=<Saved mode={env.mode} /> />"#;
    let inline = r#"<Button label="s" onTapped=<Page.Saved mode={env.mode} /> />"#;
    let shapes = [
        ("a top-level value", save, "<Host>{save}</Host>".to_string()),
        (
            "one that reads the value",
            labelled,
            "<Host>{save}</Host>".to_string(),
        ),
        (
            "a function's result",
            function,
            "<Host>{save(1)}</Host>".to_string(),
        ),
        ("a named prop", save, "<Host body={save} />".to_string()),
        ("no component", save, "{save}".to_string()),
        ("written inline", "", format!("<Host>{inline}</Host>")),
        (
            "inline, reading the value",
            "",
            r#"<Host><Button label={env.mode} onTapped=<Page.Saved mode={env.mode} /> /></Host>"#
                .to_string(),
        ),
        (
            "two elements deep",
            "",
            format!("<Panel><Host>{inline}</Host></Panel>"),
        ),
        (
            "a component in a component",
            "",
            format!("<Host><Host>{inline}</Host></Host>"),
        ),
        (
            "a component whose body nests one",
            "",
            format!("<Outer>{inline}</Outer>"),
        ),
        (
            "under a branch",
            "",
            format!("{{if true {{ <Panel><Host>{inline}</Host></Panel> }}}}"),
        ),
        (
            "under a loop",
            "",
            format!("{{for i in 0..2 {{ <Panel><Host>{inline}</Host></Panel> }}}}"),
        ),
        (
            "under an inner provide of another value",
            "environment other: string = \"o\"",
            format!("{{provide env.other=\"p\" {{ <Panel><Host>{inline}</Host></Panel> }}}}"),
        ),
    ];
    for (name, declarations, body) in shapes {
        nested_under_a_provide(name, declarations, &body);
    }
}

/// A small generator for the shapes test: xorshift, so a seed names its program and its taps.
struct Shapes(u64);

impl Shapes {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit.max(1) as u64) as usize
    }

    /// An element that holds handlers which read the environment, under `depth` wrappers drawn
    /// from elements, components with and without state, content, provides, branches with and
    /// without an `else`, and loops by position and by a key whose order changes.
    fn element(&mut self, depth: usize) -> String {
        if depth == 0 {
            return match self.below(5) {
                0 => "<Panel>{save}</Panel>".to_string(),
                1 => "<Panel>{made(1)}</Panel>".to_string(),
                2 => "<Reader />".to_string(),
                3 => r#"<Button label={env.mode} onTapped=<Page.Saved mode={env.mode + env.other} /> />"#
                    .to_string(),
                _ => r#"<Button label="s" onTapped=<Page.Saved mode={env.mode + env.other} /> />"#
                    .to_string(),
            };
        }
        let inner = self.element(depth - 1);
        match self.below(16) {
            12 => format!("<Keep>{inner}</Keep>"),
            13 => format!(
                "<Panel>{{if flag {{ {inner} }} else {{ {} }}}}</Panel>",
                self.element(depth - 1)
            ),
            14 => format!("<Panel>{{for x in order(rev) key x {{ {inner} }}}}</Panel>"),
            15 => {
                format!("<Panel>{{for x in order(rev) key x {{ <Keep>{inner}</Keep> }}}}</Panel>")
            }
            0 | 1 => format!("<Panel>{inner}</Panel>"),
            2 => format!("<Panel>{inner}{}</Panel>", self.element(depth - 1)),
            3 | 4 => format!("<Host>{inner}</Host>"),
            5 => format!("<Host body={inner} />"),
            6 => format!("<Outer>{inner}</Outer>"),
            7 => format!("<Provider>{inner}</Provider>"),
            8 => format!("<Panel>{{provide env.mode={{tone}} {{ {inner} }}}}</Panel>"),
            9 => format!("<Panel>{{provide env.other={{other}} {{ {inner} }}}}</Panel>"),
            10 => format!("<Panel>{{if flag {{ {inner} }}}}</Panel>"),
            _ => format!("<Panel>{{for i in 0..n {{ {inner} }}}}</Panel>"),
        }
    }
}

#[test]
fn handlers_under_random_nestings_follow_the_overrides_around_them() {
    // Provides, elements, components, content, branches and loops nested at random around
    // handlers that read the environment, with random taps, root values and resets: after every flush each handler of
    // the output does what the rebuild model's does (RF64).
    let setting = |name: &str, default: u64| {
        std::env::var(name)
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(default)
    };
    let seeds = setting("NX_SESSION_SHAPE_SEEDS", 24);
    let base = setting("NX_SESSION_SHAPE_BASE_SEED", 1);
    for seed in base..base + seeds {
        let mut shapes = Shapes(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let depth = 1 + shapes.below(5);
        let body = shapes.element(depth);
        let source = format!(
            r#"
external component <Button label:string emits {{ Tapped {{ }} }} />
external component <Label text:string />
external component <Panel content children?:object+ />
environment mode: string = "light"
environment other: string = "o"
action Saved = {{ mode:string }}
let save = <Button label="save" onTapped=<Saved mode={{env.mode + env.other}} /> />
let made(x:int) = <Button label={{env.other}} onTapped=<Saved mode={{env.other + env.mode}} /> />
component <Reader emits {{ Saved {{ mode:string }} }} /> = {{
  <Button label="reader" onTapped=<Reader.Saved mode={{env.mode + env.other}} /> />
}}
component <Host content body?:object+ /> = {{ <Panel>{{body}}</Panel> }}
component <Outer content body?:object+ /> = {{ <Panel><Host>{{body}}</Host></Panel> }}
component <Keep content body?:object+ /> = {{
  state {{ c:int = 0 }}
  <Panel><Button label={{"c" + c}} onTapped=<State.Update c={{c + 1}} /> />{{body}}</Panel>
}}
let order(rev:boolean): int* = {{ if rev {{ 3 1 2 }} else {{ 1 2 3 }} }}
component <Provider content body?:object+ /> = {{
  state {{ own:string = "p" }}
  <Panel>
    <Button label="own" onTapped=<State.Update own={{own + "+"}} /> />
    {{provide env.other={{own}} {{ body }}}}
  </Panel>
}}
component <Page emits {{ Saved {{ mode:string }} }} /> = {{
  state {{ tone:string = "a" other:string = "b" flag:boolean = true n:int = 1 rev:boolean = false }}
  <Panel>
    <Button label="tone" onTapped=<State.Update tone={{tone + "?"}} /> />
    <Button label="other" onTapped=<State.Update other={{other + "!"}} /> />
    <Button label="flag" onTapped=<State.Update flag={{flag == false}} /> />
    <Button label="n" onTapped=<State.Update n={{if n > 1 {{ 1 }} else {{ 2 }}}} /> />
    <Button label="rev" onTapped=<State.Update rev={{rev == false}} /> />
    {{provide env.mode={{tone}} {{ {body} }}}}
    {body}
  </Panel>
}}
"#
        );
        let program = program(&source);
        let mut run = Run::start(&program, "Page");
        run.check();
        for step in 0..14 {
            // A root value the host sets or a reset now and then; otherwise a tap, of the
            // page's own five buttons half the time and of any handler the other half.
            let handlers = run.mirror.handlers().len();
            let mut index = usize::MAX;
            match shapes.below(10) {
                0 => {
                    let name = ["mode", "other"][shapes.below(2)];
                    let value = ["dim", "lit", "o"][shapes.below(3)];
                    run.session
                        .set_environment(Environment::root([(
                            name,
                            NxValue::String(value.to_string()),
                        )]))
                        .expect("the environment is set");
                }
                1 => {
                    let rebuilt = run.session.reset().expect("the reset succeeds");
                    run.mirror = HostMirror::new();
                    run.mirror
                        .apply(&rebuilt)
                        .expect("the mirror applies the reset");
                }
                draw => {
                    index = if draw < 6 {
                        shapes.below(5)
                    } else {
                        shapes.below(handlers)
                    };
                    run.tap(index);
                }
            }
            let flushed = run.session.flush();
            let bytes =
                flushed.unwrap_or_else(|error| panic!("seed {seed} step {step}: {error}\n{body}"));
            if let Some(bytes) = bytes {
                run.mirror
                    .apply(&bytes)
                    .unwrap_or_else(|error| panic!("seed {seed} step {step}: {error:?}\n{body}"));
            }
            let checked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run.check()));
            if let Err(panic) = checked {
                eprintln!("seed {seed} step {step} tapped {index}:\n{body}");
                std::panic::resume_unwind(panic);
            }
        }
    }
}

/// One shape of the round 4 probes: `body` under an element under a provide whose value follows
/// state, with a component that keeps a counter, tapped through a fixed walk of the output.
fn walked_under_a_provide(name: &str, body: &str, declarations: &str) {
    let source = format!(
        r#"
external component <Button label:string emits {{ Tapped {{ }} }} />
external component <Panel content children?:object+ />
environment mode: string = "light"
environment other: string = "o"
action Saved = {{ mode:string }}
component <Host content body?:object+ /> = {{ <Panel>{{body}}</Panel> }}
component <Keep content body?:object+ /> = {{
  state {{ c:int = 0 }}
  <Panel><Button label={{"c" + c}} onTapped=<State.Update c={{c + 1}} /> />{{body}}</Panel>
}}
let order(rev:boolean): int* = {{ if rev {{ 3 1 2 }} else {{ 1 2 3 }} }}
let short(rev:boolean): int* = {{ if rev {{ 3 1 }} else {{ 1 2 3 }} }}
{declarations}
component <Page emits {{ Saved {{ mode:string }} }} /> = {{
  state {{ tone:string = "a" rev:boolean = false flag:boolean = true other:string = "b" }}
  <Panel>
    <Button label="tone" onTapped=<State.Update tone={{tone + "?"}} /> />
    <Button label="rev" onTapped=<State.Update rev={{rev == false}} /> />
    <Button label="flag" onTapped=<State.Update flag={{flag == false}} /> />
    <Button label="other" onTapped=<State.Update other={{other + "!"}} /> />
    {{provide env.mode={{tone}} {{ <Panel>{body}</Panel> }}}}
  </Panel>
}}
"#
    );
    let program = program(&source);
    let mut run = Run::start(&program, "Page");
    for (step, tap) in [0usize, 1, 0, 4, 1, 0, 2, 0, 2, 3, 0, 1, 5, 0, 6, 1, 0]
        .into_iter()
        .enumerate()
    {
        let handlers = run.mirror.handlers().len();
        run.tap(tap % handlers);
        if let Some(bytes) = run.session.flush().expect("the flush succeeds") {
            run.mirror
                .apply(&bytes)
                .expect("the mirror applies the batch");
        }
        let checked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run.check()));
        if let Err(panic) = checked {
            eprintln!("{name}, step {step}");
            std::panic::resume_unwind(panic);
        }
    }
}

#[test]
fn handlers_under_kept_rows_branches_and_stateful_components_follow_the_override_above() {
    let button = r#"<Button label="s" onTapped=<Page.Saved mode={env.mode + env.other} /> />"#;
    let row = r#"<Button label={"r" + x} onTapped=<Page.Saved mode={env.mode + x} /> />"#;
    let wrap = r#"component <Wrap emits { Saved { mode:string } } /> = {
  <Panel><Panel><Host>
    <Button label="w" onTapped=<Wrap.Saved mode={env.mode + env.other} /> />
  </Host></Panel></Panel>
}"#;
    let shapes = [
        (
            "keyed rows that reorder",
            format!(
                "{{for x in order(rev) key x {{ <Panel><Keep><Panel><Host>{row}</Host></Panel></Keep></Panel> }}}}"
            ),
            "",
        ),
        (
            "keyed rows that are components",
            format!(
                "{{for x in order(rev) key x {{ <Keep><Panel><Host>{button}</Host></Panel></Keep> }}}}"
            ),
            "",
        ),
        (
            "rows by position that shorten",
            format!(
                "{{for x in short(rev) {{ <Panel><Keep><Panel><Host>{button}</Host></Panel></Keep></Panel> }}}}"
            ),
            "",
        ),
        (
            "deep",
            format!(
                "<Panel><Panel><Keep><Panel><Panel><Host><Panel><Host><Panel>{button}</Panel></Host></Panel></Host></Panel></Panel></Keep></Panel></Panel>"
            ),
            "",
        ),
        (
            "a branch with an else",
            format!(
                "{{if flag {{ <Panel><Keep><Host>{button}</Host></Keep></Panel> }} else {{ <Panel><Host><Keep>{button}</Keep></Host></Panel> }}}}"
            ),
            "",
        ),
        (
            "an inner provide",
            format!(
                "<Panel>{{provide env.other={{other}} {{ <Panel><Keep><Panel><Host>{button}</Host></Panel></Keep></Panel> }}}}</Panel>"
            ),
            "",
        ),
        (
            "a provide in a stateful component's content",
            format!(
                "<Keep><Panel>{{provide env.other={{other}} {{ <Panel><Host>{button}</Host></Panel> }}}}</Panel></Keep>"
            ),
            "",
        ),
        ("a component's own body", "<Wrap />".to_string(), wrap),
    ];
    for (name, body, declarations) in shapes {
        walked_under_a_provide(name, &body, declarations);
    }
}
