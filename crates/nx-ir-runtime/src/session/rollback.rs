//! Tests of what a call that fails, panics or is discarded leaves of the session's tables and
//! marks: they are written in place and journaled, so each of these must undo exactly its own
//! writes, and a failed flush the writes of every call since the last successful one.

use super::live::{CompRef, Mark};
use super::tables::Journaled;
use super::tests::{corpus_session, corpus_session_with, tap};
use super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};

/// Taps the `handler`th handler of the mirror's output.
pub(super) fn dispatch(session: &mut Session, mirror: &HostMirror, handler: usize) {
    let bytes = tap(session, mirror, handler);
    let outcome = session.dispatch(&bytes).expect("the dispatch runs");
    assert!(outcome.stale.is_empty(), "the handler is held");
}

/// Flushes, and applies the batch to the mirror.
pub(super) fn flush(session: &mut Session, mirror: &mut HostMirror) -> Option<Vec<u8>> {
    let batch = session.flush().expect("the flush succeeds");
    if let Some(batch) = &batch {
        mirror.apply(batch).expect("the mirror applies the flush");
    }
    batch
}

/// The mirror reads what a build from the session's source cells alone gives: the same value
/// and the same realized items, with handlers told by their place and not by their tokens, and
/// the session holds the same component state.
pub(super) fn assert_reads_as_the_model(session: &Session, mirror: &HostMirror) {
    let (built, batch) = session.rebuilt().expect("the rebuild");
    let mut model = HostMirror::new();
    model.apply(&batch).expect("the model's build applies");
    assert_eq!(mirror.read_tagged(), model.read_tagged());
    assert_eq!(mirror.read_items_tagged(), model.read_items_tagged());
    assert_eq!(session.states(), built.states());
}

/// The tables and the marks of a session are `expected`, with a journal of `position` writes.
fn assert_tables(session: &Session, expected: &Journaled, position: usize, case: &str) {
    assert!(session.tables == *expected, "{case}: the tables and marks");
    assert_eq!(session.tables.position(), position, "{case}: the journal");
}

/// The default options, with `keep_undo` as given.
pub(super) fn undoing(keep_undo: bool) -> SessionOptions {
    SessionOptions {
        keep_undo,
        ..SessionOptions::default()
    }
}

pub(super) fn realize(session: &mut Session, mirror: &HostMirror, index: u32) -> Result<u32> {
    session.realize_item(RealizeItem {
        node: mirror.nodes_with_field("ItemTemplate")[0],
        template: "ItemTemplate",
        items: "ItemsSource",
        index,
        item: "Item",
        index_param: Some("Index"),
    })
}

/// `Toggle` with two taps taken and not flushed: `Show` places a `Label`, whose type, template
/// and string the stream has not seen, and `Flip` swaps the counter for another, with a string
/// and a handler of its own. Returns the session, its mirror, and the session as it was after
/// its last flush.
///
/// <para>With `keep_undo` the session has flushed once before, so its journal holds that
/// flush's interval as its first segment and the boundary a failed flush undoes back to is not
/// the journal's start.</para>
fn toggled(keep_undo: bool) -> (Session, HostMirror, Session) {
    let (mut session, mut mirror) =
        corpus_session_with("session-updates", "Toggle", &[], &undoing(keep_undo));
    if keep_undo {
        dispatch(&mut session, &mirror, 1);
        flush(&mut session, &mut mirror).expect("a batch");
        assert!(session.tables.settled() > 0, "the flush's interval is kept");
    }
    assert_eq!(session.tables.position(), session.tables.settled());
    let flushed = session.clone();
    dispatch(&mut session, &mirror, 2);
    dispatch(&mut session, &mirror, 0);
    // The flush these inputs lead to writes every kind of table entry.
    let mut succeeds = session.clone();
    succeeds.flush().expect("the flush").expect("a batch");
    let (before, after) = (&flushed.tables, &succeeds.tables);
    let (strings, types, templates) = before.stream().sizes();
    let (more_strings, more_types, more_templates) = after.stream().sizes();
    assert!(more_strings > strings, "the flush adds a string");
    assert!(more_types > types, "the flush adds a type");
    assert!(more_templates > templates, "the flush adds a template");
    assert!(
        after.handlers().sizes() != before.handlers().sizes(),
        "the flush holds a handler"
    );
    (session, mirror, flushed)
}

/// A flush that has counted strings, held handlers and, where its batch is refused, given ids
/// to strings, types, templates and tokens, and then fails, leaves the tables as they were
/// after the last successful flush, with no mark. The session then writes what a session that
/// was never given the discarded inputs writes.
#[test]
fn a_failed_flush_undoes_its_table_writes() {
    for keep_undo in [false, true] {
        a_failed_flush_undoes_its_table_writes_case(keep_undo);
    }
}

fn a_failed_flush_undoes_its_table_writes_case(keep_undo: bool) {
    // `maxLiveNodes` is checked when the engine has written everything, before the batch is
    // encoded; `maxBatchCells` after the encoder has written its ids.
    for limit in ["maxLiveNodes", "maxBatchCells"] {
        let (mut session, mirror, mut twin) = toggled(keep_undo);
        assert!(
            session.tables.position() > session.tables.settled(),
            "the dispatches wrote marks"
        );
        let options = session.options.clone();
        match limit {
            "maxLiveNodes" => session.options.max_live_nodes = 1,
            _ => session.options.max_batch_cells = 1,
        }
        let failure = session.flush().expect_err("the flush fails");
        let reached = failure.error.diagnostics[0].limit.map(|limit| limit.name);
        assert_eq!(reached, Some(limit));
        assert_eq!(failure.discarded.len(), 2, "{limit}");
        assert!(probe::writes() > 0, "{limit}: the flush wrote the tables");
        assert_tables(&session, &twin.tables, twin.tables.position(), limit);
        assert!(session.tables.marks().is_empty(), "{limit}");
        // The same input then leads both sessions to the same batch.
        session.options = options;
        let mut other = mirror.clone();
        for (session, mirror) in [(&mut session, &mirror), (&mut twin, &other.clone())] {
            dispatch(session, mirror, 1);
        }
        let mut mirror = mirror;
        let batch = flush(&mut session, &mut mirror).expect("a batch");
        assert_eq!(flush(&mut twin, &mut other), Some(batch), "{limit}");
        assert!(session.tables == twin.tables, "{limit}");
        assert_reads_as_the_model(&session, &mirror);
    }
}

/// A reset whose batch is refused has by then emptied the tables to teach the stream again
/// from id `0`. It puts them back as they were after the last successful flush.
#[test]
fn a_failed_reset_puts_the_tables_back() {
    for keep_undo in [false, true] {
        a_failed_reset_puts_the_tables_back_case(keep_undo);
    }
}

fn a_failed_reset_puts_the_tables_back_case(keep_undo: bool) {
    let (mut session, mirror, mut twin) = toggled(keep_undo);
    let options = session.options.clone();
    session.options.max_batch_cells = 1;
    let failure = session.reset().expect_err("the reset fails");
    let reached = failure.error.diagnostics[0].limit.map(|limit| limit.name);
    assert_eq!(reached, Some("maxBatchCells"));
    assert!(probe::writes() > 0, "the reset wrote the tables");
    assert_tables(&session, &twin.tables, twin.tables.position(), "reset");
    session.options = options;
    // Both sessions go on alike: the same tap, the same batch, and then the same reset.
    let mut other = mirror.clone();
    let mut mirror = mirror;
    dispatch(&mut session, &mirror, 1);
    dispatch(&mut twin, &other, 1);
    let batch = flush(&mut session, &mut mirror).expect("a batch");
    assert_eq!(flush(&mut twin, &mut other), Some(batch));
    assert_reads_as_the_model(&session, &mirror);
    let reset = session.reset().expect("the reset");
    assert_eq!(twin.reset().expect("the reset"), reset);
    assert!(session.tables == twin.tables);
}

/// A call that succeeds and whose tree the session does not take leaves the tables as it found
/// them: a `realize_item` that finds the item realized, and a `set_arguments` that changes
/// nothing.
#[test]
fn a_call_whose_result_is_discarded_leaves_the_tables() {
    let (mut session, mut mirror) = corpus_session("realized-items", "Roster", &[]);
    let item = realize(&mut session, &mirror, 0).expect("the item is realized");
    let before = session.tables.clone();
    assert!(before.position() > 0, "the realized item wrote the tables");
    assert_eq!(
        realize(&mut session, &mirror, 0).expect("the same item"),
        item
    );
    assert_tables(&session, &before, before.position(), "realize_item");
    flush(&mut session, &mut mirror).expect("a batch");
    assert_reads_as_the_model(&session, &mirror);

    let arguments = [("count", NxValue::Int(3))];
    let (mut session, mut mirror) = corpus_session("session-updates", "sized", &arguments);
    dispatch(&mut session, &mirror, 1);
    let before = session.tables.clone();
    session
        .set_arguments(&session.arguments().clone())
        .expect("the arguments");
    assert_tables(&session, &before, before.position(), "set_arguments");
    flush(&mut session, &mut mirror).expect("a batch");
    assert_reads_as_the_model(&session, &mirror);
}

/// A clone holds its own tables and its own journal: a flush that fails in the clone goes back
/// to the last successful flush there, and the session it was made from flushes as if no clone
/// had been made.
#[test]
fn a_clone_that_fails_a_flush_leaves_both_sessions_whole() {
    for keep_undo in [false, true] {
        a_clone_that_fails_a_flush_leaves_both_sessions_whole_case(keep_undo);
    }
}

fn a_clone_that_fails_a_flush_leaves_both_sessions_whole_case(keep_undo: bool) {
    let (mut session, mirror, flushed) = toggled(keep_undo);
    let mut clone = session.clone();
    assert_eq!(clone.tables.position(), session.tables.position());
    clone.options.max_live_nodes = 1;
    clone.flush().expect_err("the clone's flush fails");
    assert_tables(
        &clone,
        &flushed.tables,
        flushed.tables.position(),
        "the clone",
    );
    clone.options = session.options.clone();
    assert_reads_as_the_model(&clone, &mirror);
    let (mut mirror, mut other) = (mirror.clone(), mirror);
    flush(&mut session, &mut mirror).expect("a batch");
    assert_reads_as_the_model(&session, &mirror);
    // The clone goes on from the flush it went back to.
    dispatch(&mut clone, &other, 1);
    flush(&mut clone, &mut other).expect("a batch");
    assert_reads_as_the_model(&clone, &other);
}

/// Runs `call` on clones of `session`, panicking at each of its journaled writes in turn, and checks
/// each time that the tables, the marks and the journal are as before the call, and that the call
/// then goes through and its flush reads as the rebuild model.
fn panics_leave_the_tables(
    case: &str,
    session: &Session,
    mirror: &HostMirror,
    call: &dyn Fn(&mut Session) -> Option<Vec<u8>>,
    resets: bool,
) {
    let writes = {
        let mut counted = session.clone();
        call(&mut counted);
        probe::writes()
    };
    assert!(
        writes > 0,
        "{case}: the call writes the tables or the marks"
    );
    for point in 1..=writes {
        let mut session = session.clone();
        let before = session.tables.clone();
        probe::panic_after_writes(point);
        let panicked = catch_unwind(AssertUnwindSafe(|| call(&mut session))).is_err();
        probe::panic_never();
        assert!(panicked, "{case}: write {point} of {writes} panics");
        let case = format!("{case}, write {point} of {writes}");
        assert_tables(&session, &before, before.position(), &case);
        // The session is whole: the same call goes through, and what it leads to is right.
        let written = call(&mut session);
        let mut mirror = if resets {
            HostMirror::new()
        } else {
            mirror.clone()
        };
        if let Some(batch) = written {
            mirror.apply(&batch).expect("the mirror applies the batch");
        }
        flush(&mut session, &mut mirror);
        assert_reads_as_the_model(&session, &mirror);
    }
}

/// A call that panics after it has written the tables and the marks leaves both as they were
/// before the call, wherever the panic falls: in the engine's work or, for a flush and a reset,
/// in the encoding of the batch. The flush and the reset follow a `realize_item`, so the call
/// start is not the last successful flush, and the tables must come back to the call start.
#[test]
fn a_call_that_panics_after_writes_leaves_the_tables_and_the_marks() {
    for keep_undo in [false, true] {
        a_call_that_panics_after_writes_leaves_the_tables_and_the_marks_case(keep_undo);
    }
}

fn a_call_that_panics_after_writes_leaves_the_tables_and_the_marks_case(keep_undo: bool) {
    let (mut session, mut mirror) =
        corpus_session_with("realized-items", "Roster", &[], &undoing(keep_undo));
    realize(&mut session, &mirror, 0).expect("the item is realized");
    flush(&mut session, &mut mirror).expect("a batch");

    let realizes = |session: &mut Session| {
        realize(session, &mirror, 1).expect("the item is realized");
        None
    };
    panics_leave_the_tables("realize_item", &session, &mirror, &realizes, false);

    // `Fix` gives the second contact another weight, which the realized items' list reads.
    let bytes = tap(&session, &mirror, 5);
    let dispatches = |session: &mut Session| {
        // A dispatch that panicked was not taken, so the same batch is in sequence again.
        session.dispatch(&bytes).expect("the dispatch runs");
        None
    };
    panics_leave_the_tables("dispatch", &session, &mirror, &dispatches, false);

    realize(&mut session, &mirror, 1).expect("the item is realized");
    assert!(session.tables.position() > session.tables.settled());
    assert_eq!(session.tables.settled() > 0, keep_undo);
    let flushes = |session: &mut Session| session.flush().expect("the flush");
    panics_leave_the_tables("flush", &session, &mirror, &flushes, false);
    let resets = |session: &mut Session| Some(session.reset().expect("the reset"));
    panics_leave_the_tables("reset", &session, &mirror, &resets, true);
}

/// A dispatch whose handler writes a state cell, so that its readers are marked, and then
/// fails leaves the marks the session held before it, and the next flush runs what it would
/// have run had the handler not run. `Tally` binds its first counter's emit: with no call
/// depth to spend, the counter's handler writes its count and then fails to emit.
#[test]
fn a_failed_dispatch_leaves_no_marks() {
    let (mut session, mut mirror) = corpus_session("session-updates", "Tally", &[]);
    // A dispatch that succeeds first, so the marks to keep are not empty.
    dispatch(&mut session, &mirror, 1);
    let before = session.tables.clone();
    assert!(!before.marks().is_empty());
    let mut twin = session.clone();

    let bytes = tap(&session, &mirror, 0);
    session.options.max_call_depth = 0;
    let error = session.dispatch(&bytes).expect_err("the handler fails");
    assert_eq!(
        error.diagnostics[0].limit.map(|limit| limit.name),
        Some("maxCallDepth")
    );
    assert!(
        probe::writes() > 0,
        "the handler's write marked its readers"
    );
    assert_tables(&session, &before, before.position(), "the failed dispatch");
    session.options.max_call_depth = twin.options.max_call_depth;

    let mut other = mirror.clone();
    let batch = flush(&mut session, &mut mirror).expect("a batch");
    assert_eq!(flush(&mut twin, &mut other), Some(batch));
    assert_reads_as_the_model(&session, &mirror);
}

/// A call that fails after an earlier call marked computations leaves those marks, and what
/// the earlier call wrote to the tables.
#[test]
fn a_failed_call_leaves_the_marks_it_found() {
    let (mut session, mut mirror) = corpus_session("realized-items", "Roster", &[]);
    realize(&mut session, &mirror, 0).expect("the item is realized");
    dispatch(&mut session, &mirror, 5);
    let before = session.tables.clone();
    assert!(!before.marks().is_empty());
    let budget = session.options().max_stack_bytes;
    session.set_stack_budget(1);
    realize(&mut session, &mirror, 1).expect_err("no stack");
    assert_tables(&session, &before, before.position(), "the failed call");
    session.set_stack_budget(budget);
    flush(&mut session, &mut mirror).expect("a batch");
    assert!(session.tables.marks().is_empty());
    assert_eq!(session.tables.position(), session.tables.settled());
    assert_eq!(session.tables.settled(), 0, "no undo is kept by default");
    assert_reads_as_the_model(&session, &mirror);
}

/// The one computation `set_environment` marked to be checked, with what it was verified at.
fn checked(session: &Session) -> (CompRef, u64) {
    let marks = session.tables.marks().listed();
    assert_eq!(marks.len(), 1, "{marks:?}");
    let (at, mark) = marks[0];
    assert_eq!(mark, Mark::Check);
    let comp = session.now.live.comp(at).expect("the computation");
    (at, comp.verified)
}

/// `set_environment` changes a root value. A computation that did not read it, and holds an
/// edge to a kept result that did not read it either, is marked to be checked, and the flush
/// finds its record holds. Marking it and taking its mark copy no slot page; the one page
/// either call copies is the computation's own, which takes the revision it was verified at.
///
/// <para>`sized` places 2,000 counters and then a label that reads `locale`, so the label's
/// slot is far from the root's page and from every counter's. The value that changes is
/// `mode`, which nothing in the tree reads.</para>
#[test]
fn a_computation_that_verifies_copies_only_its_own_page() {
    let arguments = [("count", NxValue::Int(2_000))];
    let (mut session, _) = corpus_session("session-updates", "sized", &arguments);
    let environment = Environment::root([("mode".to_string(), NxValue::String("dark".into()))]);
    probe::take_copies();
    session
        .set_environment(environment)
        .expect("the environment");
    assert_eq!(probe::take_copies().slot_pages, 0, "marking copies no page");
    let (at, verified) = checked(&session);
    assert!(at.slot > 512, "the label is on a page of its own: {at:?}");
    let inputs = &session.now.live.comp(at).expect("the computation").inputs;
    assert!(
        matches!(&inputs[..], [crate::kept::Input::Root { edges, .. }] if !edges.is_empty()),
        "the record holds an edge to a kept result: {inputs:?}"
    );
    assert_eq!(session.flush().expect("the flush"), None, "nothing ran");
    assert_eq!(probe::take_copies().slot_pages, 1, "the verified record");
    let comp = session.now.live.comp(at).expect("the computation");
    assert!(comp.verified > verified, "the record took the new revision");
    assert!(session.tables.marks().is_empty());
}

/// The same for a computation that read the changed value only under a `provide` above it that
/// sets it: its record holds an override read, whose lookup still gives the same value. `Page`
/// of `environment-placed-handlers` places a button under `surface="page"`, and the host sets
/// the root's `surface`.
#[test]
fn a_computation_under_a_provide_that_sets_the_value_verifies_with_one_page() {
    let (mut session, _) = corpus_session("environment-placed-handlers", "Page", &[]);
    let environment = Environment::root([("surface".to_string(), NxValue::String("x".into()))]);
    probe::take_copies();
    session
        .set_environment(environment)
        .expect("the environment");
    assert_eq!(probe::take_copies().slot_pages, 0, "marking copies no page");
    let (at, verified) = checked(&session);
    let inputs = &session.now.live.comp(at).expect("the computation").inputs;
    assert!(
        matches!(&inputs[..], [crate::kept::Input::Override { .. }]),
        "the record holds an override read: {inputs:?}"
    );
    assert_eq!(session.flush().expect("the flush"), None, "nothing ran");
    assert_eq!(probe::take_copies().slot_pages, 1, "the verified record");
    let comp = session.now.live.comp(at).expect("the computation");
    assert!(comp.verified > verified, "the record took the new revision");
    assert!(session.tables.marks().is_empty());
}

/// A handler that reads the state it writes is written again by each flush, with a new token.
/// 10,000 such taps leave the handler table, the handle slab and the string table no larger
/// than the first left them: a token is retired when its handler is sent again, and a handle
/// is used again once the batch that released it is written.
#[test]
fn resent_handlers_keep_the_handler_table_bounded() {
    let arguments = [("count", NxValue::Int(1))];
    let (mut session, mut mirror) = corpus_session("session-updates", "sized", &arguments);
    let mut sizes = None;
    for _ in 0..10_000 {
        dispatch(&mut session, &mirror, 0);
        flush(&mut session, &mut mirror).expect("a batch");
        let now = (
            session.tables.handlers().sizes(),
            session.tables.stream().sizes(),
        );
        let first = *sizes.get_or_insert(now);
        assert_eq!(now, first);
    }
    assert_reads_as_the_model(&session, &mirror);
}
