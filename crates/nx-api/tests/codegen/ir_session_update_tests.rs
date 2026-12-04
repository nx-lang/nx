//! The template engine's update path against NX source: each test compiles a small program,
//! starts a session over a root, taps handlers of its output and reads the batch a flush writes.
//!
//! <para>After every flush the host's mirror is compared with the session's rebuild model: the
//! first batch of a session started from the same arguments, environment and state.</para>

use crate::ir_runtime_tests::program;
use nx_ir_runtime::{Environment, FlushFailure, Program, Session, SessionOptions};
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
        let (session, batch) = Session::start(
            program,
            root,
            &BTreeMap::new(),
            Environment::default(),
            &SessionOptions::default(),
        )
        .expect("the session starts");
        let mut mirror = HostMirror::new();
        mirror.apply(&batch).expect("the mirror applies the build");
        let run = Run { session, mirror };
        run.check();
        run
    }

    /// The mirror reads what a session rebuilt from this one's state writes.
    fn check(&self) {
        let rebuilt = self.session.rebuild().expect("the session rebuilds");
        let mut model = HostMirror::new();
        model.apply(&rebuilt).expect("the mirror applies the model");
        assert_eq!(self.mirror.read_tagged(), model.read_tagged());
        assert_eq!(self.mirror.live_nodes() as u64, self.session.live_nodes());
    }

    /// Taps the handler that is `index`th in the output, in document order.
    fn tap(&mut self, index: usize) {
        let handlers = self.mirror.handlers();
        let (token, action) = *handlers
            .get(index)
            .unwrap_or_else(|| panic!("the output has no handler {index}"));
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
        self.session.dispatch(&bytes).expect("the dispatch runs");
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
        assert_eq!(failure.discarded.len(), 1);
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
