//! Tests of `undo_flush`: a session started with `keep_undo` goes back past its last successful
//! flush or reset to what it held after the one before, with its tables, its marks and its
//! journal, and goes on from there as the rebuild model does.

use super::rollback::{assert_reads_as_the_model, dispatch, flush, realize, undoing};
use super::tests::{corpus_session, corpus_session_with, tap};
use super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};

/// A `Counter` started with `keep_undo`, tapped and flushed once so that the flush to undo is
/// not the session's first.
fn counter() -> (Session, HostMirror) {
    let arguments = [("start", NxValue::Int(3))];
    let (mut session, mut mirror) =
        corpus_session_with("session-updates", "Counter", &arguments, &undoing(true));
    dispatch(&mut session, &mirror, 0);
    flush(&mut session, &mut mirror).expect("a batch");
    (session, mirror)
}

/// The session holds what `before`, a clone taken at the flush it went back to, holds: the
/// tables and the marks, an empty journal, the tree's state and the numbering of what comes
/// next.
pub(super) fn assert_undone(session: &Session, before: &Session, case: &str) {
    assert!(session.tables == before.tables, "{case}: the tables");
    assert!(session.tables.marks().is_empty(), "{case}: the marks");
    assert_eq!(session.tables.position(), 0, "{case}: the journal");
    assert_eq!(session.tables.settled(), 0, "{case}: the journal");
    assert_eq!(session.states(), before.states(), "{case}");
    assert_eq!(session.next_sequence(), before.next_sequence(), "{case}");
    assert_eq!(session.next_node(), before.next_node(), "{case}");
    assert_eq!(session.live_nodes(), before.live_nodes(), "{case}");
    assert_eq!(session.realized_items(), before.realized_items(), "{case}");
    assert_eq!(session.item_failures(), before.item_failures(), "{case}");
    assert_eq!(session.epoch(), before.epoch(), "{case}");
    assert!(session.inputs.is_empty(), "{case}: no input is pending");
    assert!(session.undo.is_none(), "{case}: one flush is undone");
}

fn code(error: &crate::NxIrRuntimeError) -> &str {
    error.diagnostics[0].code
}

/// The player's case: a tap, a flush whose batch the host refuses, and an undo. The tap is
/// discarded, the next flush has nothing to say, and a token the host read before still runs,
/// its batch numbered as the refused one was.
#[test]
fn an_undone_flush_discards_the_tap() {
    let (mut session, mut mirror) = counter();
    let before = session.clone();
    dispatch(&mut session, &mirror, 0);
    let refused = session.flush().expect("the flush").expect("a batch");
    let discarded = session.undo_flush().expect("the undo");
    assert_eq!(discarded, [DiscardedInput::Dispatch(1)]);
    assert_undone(&session, &before, "flush");
    // The dispatch stays taken, as after a failed flush.
    assert_eq!(session.next_dispatch_sequence(), 2);
    assert_eq!(session.flush().expect("the flush"), None);
    assert_reads_as_the_model(&session, &mirror);
    // The host's mirror never applied the refused batch: its token is the session's.
    dispatch(&mut session, &mirror, 0);
    let batch = flush(&mut session, &mut mirror).expect("a batch");
    let header = |bytes: &[u8]| {
        nx_value_stream::wire::decode_batch(bytes)
            .expect("a batch")
            .header
            .sequence
    };
    assert_eq!(header(&batch), header(&refused));
    assert_reads_as_the_model(&session, &mirror);
}

/// A flush that wrote a realized item and released another is undone: the item realized since
/// is gone, the released one is held again, and both are listed.
#[test]
fn an_undone_flush_drops_the_items_it_wrote() {
    let (mut session, mut mirror) =
        corpus_session_with("realized-items", "Roster", &[], &undoing(true));
    let first = realize(&mut session, &mirror, 0).expect("the item is realized");
    flush(&mut session, &mut mirror).expect("a batch");
    let before = session.clone();
    let second = realize(&mut session, &mirror, 1).expect("the item is realized");
    session.release_item(first).expect("the release");
    session.flush().expect("the flush").expect("a batch");
    assert_eq!(session.realized_items(), [second]);
    let discarded = session.undo_flush().expect("the undo");
    assert_eq!(
        discarded,
        [
            DiscardedInput::Item(second),
            DiscardedInput::ItemReleased(first)
        ]
    );
    assert_undone(&session, &before, "items");
    assert_eq!(session.realized_items(), [first]);
    // The session goes on: the same item again, a tap, and a flush the old mirror applies.
    assert_eq!(realize(&mut session, &mirror, 1).expect("the item"), second);
    flush(&mut session, &mut mirror).expect("a batch");
    assert_reads_as_the_model(&session, &mirror);
    dispatch(&mut session, &mirror, 5);
    flush(&mut session, &mut mirror).expect("a batch");
    assert_reads_as_the_model(&session, &mirror);
}

/// An undone reset gives back the epoch and the dispatch sequence it changed, and the tables
/// the reset took out whole.
#[test]
fn an_undone_reset_gives_back_the_epoch() {
    let (mut session, mut mirror) = counter();
    let before = session.clone();
    dispatch(&mut session, &mirror, 0);
    session.reset().expect("the reset");
    assert_eq!((session.epoch(), session.next_dispatch_sequence()), (1, 0));
    let discarded = session.undo_flush().expect("the undo");
    assert_eq!(discarded, [DiscardedInput::Dispatch(1)]);
    assert_undone(&session, &before, "reset");
    // The dispatch the reset flushed stays taken.
    assert_eq!(session.next_dispatch_sequence(), 2);
    dispatch(&mut session, &mirror, 0);
    flush(&mut session, &mut mirror).expect("a batch");
    assert_reads_as_the_model(&session, &mirror);
}

/// Inputs taken after the flush are gone with it: a dispatch, a realized item and a released
/// one. The undo takes the journal back over both of its segments, the undone flush's and the
/// one the later inputs wrote, and lists every input since the flush before, in order.
#[test]
fn an_undone_flush_discards_the_inputs_taken_after_it() {
    let (mut session, mut mirror) =
        corpus_session_with("realized-items", "Roster", &[], &undoing(true));
    let first = realize(&mut session, &mirror, 0).expect("the item is realized");
    flush(&mut session, &mut mirror).expect("a batch");
    let before = session.clone();
    // `Extra` adds a label beside the list. The host refuses the batch and, before it undoes,
    // takes a second tap and realizes and releases an item.
    dispatch(&mut session, &mirror, 6);
    session.flush().expect("the flush").expect("a batch");
    dispatch(&mut session, &mirror, 6);
    let second = realize(&mut session, &mirror, 1).expect("the item is realized");
    session.release_item(first).expect("the release");
    assert!(session.tables.settled() > 0 && session.tables.position() > session.tables.settled());
    let discarded = session.undo_flush().expect("the undo");
    assert_eq!(
        discarded,
        [
            DiscardedInput::Dispatch(0),
            DiscardedInput::Dispatch(1),
            DiscardedInput::Item(second),
            DiscardedInput::ItemReleased(first)
        ]
    );
    assert_undone(&session, &before, "inputs after a flush");
    assert_eq!(session.realized_items(), [first]);
    assert_eq!(session.flush().expect("the flush"), None);
    assert_reads_as_the_model(&session, &mirror);
    dispatch(&mut session, &mirror, 6);
    flush(&mut session, &mut mirror).expect("a batch");
    assert_reads_as_the_model(&session, &mirror);
}

/// A dispatch taken in the epoch a reset opened is gone with the undone reset, after the one
/// the reset flushed.
#[test]
fn an_undone_reset_discards_the_inputs_taken_after_it() {
    let (mut session, mut mirror) = counter();
    let before = session.clone();
    dispatch(&mut session, &mirror, 0);
    let batch = session.reset().expect("the reset");
    let mut rebuilt = HostMirror::new();
    rebuilt.apply(&batch).expect("the reset batch");
    dispatch(&mut session, &rebuilt, 0);
    let discarded = session.undo_flush().expect("the undo");
    assert_eq!(
        discarded,
        [DiscardedInput::Dispatch(1), DiscardedInput::Dispatch(0)]
    );
    assert_undone(&session, &before, "inputs after a reset");
    assert_eq!(session.next_dispatch_sequence(), 2);
    dispatch(&mut session, &mirror, 0);
    flush(&mut session, &mut mirror).expect("a batch");
    assert_reads_as_the_model(&session, &mirror);
}

/// A failed flush leaves what can be undone: after it, the undo takes the session back past
/// the successful flush before, and lists the inputs of that flush.
#[test]
fn an_undo_after_a_failed_flush_undoes_the_flush_before() {
    let (mut session, mut mirror) = counter();
    let before = session.clone();
    dispatch(&mut session, &mirror, 0);
    let batch = session.flush().expect("the flush").expect("a batch");
    let mut applied = mirror.clone();
    applied.apply(&batch).expect("the mirror applies the flush");
    dispatch(&mut session, &applied, 0);
    let options = session.options.clone();
    // The flush writes one cell and makes no node: the fuel is what stops it.
    session.options.max_fuel = 0;
    let failure = session.flush().expect_err("the flush fails");
    assert_eq!(failure.discarded, [DiscardedInput::Dispatch(2)]);
    session.options = options;
    assert!(session.undo.is_some(), "the failed flush left the slot");
    let discarded = session.undo_flush().expect("the undo");
    assert_eq!(discarded, [DiscardedInput::Dispatch(1)]);
    assert_undone(&session, &before, "after a failed flush");
    dispatch(&mut session, &mirror, 0);
    flush(&mut session, &mut mirror).expect("a batch");
    assert_reads_as_the_model(&session, &mirror);
}

/// One flush is undone. A second undo fails and changes nothing, and so does an undo before
/// any flush and one after a flush that had no input.
#[test]
fn a_second_undo_fails_and_changes_nothing() {
    let (mut session, mut mirror) = counter();
    let before = session.clone();
    dispatch(&mut session, &mirror, 0);
    session.flush().expect("the flush").expect("a batch");
    session.undo_flush().expect("the undo");
    let error = session.undo_flush().expect_err("nothing to undo");
    assert_eq!(code(&error), "nx-session-undo");
    assert_undone(&session, &before, "twice");
    // A flush with no input is not a flush to undo.
    assert_eq!(session.flush().expect("the flush"), None);
    let error = session.undo_flush().expect_err("nothing to undo");
    assert_eq!(code(&error), "nx-session-undo");
    dispatch(&mut session, &mirror, 0);
    flush(&mut session, &mut mirror).expect("a batch");
    // And it leaves the flush before it to undo.
    assert_eq!(session.flush().expect("the flush"), None);
    assert!(session.undo.is_some());
    assert_reads_as_the_model(&session, &mirror);

    let (mut session, _) = corpus_session_with("session-updates", "Counter", &[], &undoing(true));
    let error = session.undo_flush().expect_err("a start is not undone");
    assert_eq!(code(&error), "nx-session-undo");
}

/// A panic at the start of an undo leaves the session as it was, with the flush still to undo.
#[test]
fn a_panic_in_an_undo_changes_nothing() {
    let (mut session, mut mirror) = counter();
    let before = session.clone();
    dispatch(&mut session, &mirror, 0);
    session.flush().expect("the flush").expect("a batch");
    let flushed = session.clone();
    probe::panic_next_call();
    let panicked = catch_unwind(AssertUnwindSafe(|| session.undo_flush())).is_err();
    assert!(panicked);
    assert!(session.tables == flushed.tables);
    assert_eq!(session.tables.position(), flushed.tables.position());
    assert_eq!(session.tables.settled(), flushed.tables.settled());
    assert_eq!(session.states(), flushed.states());
    assert!(session.undo.is_some());
    session.undo_flush().expect("the undo");
    assert_undone(&session, &before, "after a panic");
    dispatch(&mut session, &mirror, 0);
    flush(&mut session, &mut mirror).expect("a batch");
    assert_reads_as_the_model(&session, &mirror);
}

/// Without `keep_undo` a session keeps nothing to undo: the journal is empty after each flush
/// and reset, no slot is filled, and `undo_flush` fails and changes nothing.
#[test]
fn a_session_keeps_no_undo_by_default() {
    let (mut session, mut mirror) = corpus_session("session-updates", "Counter", &[]);
    assert!(!session.options().keep_undo);
    for _ in 0..2 {
        dispatch(&mut session, &mirror, 0);
        flush(&mut session, &mut mirror).expect("a batch");
        assert_eq!(session.tables.position(), 0);
        assert_eq!(session.tables.settled(), 0);
        assert!(session.undo.is_none());
    }
    let before = session.clone();
    let error = session.undo_flush().expect_err("no undo is kept");
    assert_eq!(code(&error), "nx-session-undo");
    assert!(session.tables == before.tables);
    assert_eq!(session.states(), before.states());
    assert_reads_as_the_model(&session, &mirror);
    session.reset().expect("the reset");
    assert_eq!(session.tables.position(), 0);
    assert!(session.undo.is_none());
}

/// A first build has no flush before it to go back to: `start` and the rebuild model leave an
/// empty journal, with `keep_undo` too.
#[test]
fn a_first_build_leaves_an_empty_journal() {
    let (mut session, mirror) = counter();
    for built in [
        corpus_session_with("session-updates", "Toggle", &[], &undoing(true)).0,
        session.rebuilt().expect("the rebuild").0,
    ] {
        assert_eq!(built.tables.position(), 0);
        assert_eq!(built.tables.settled(), 0);
        assert!(built.undo.is_none());
    }
    // A flush interval is kept from the first flush on, and replaced by the next.
    assert!(session.tables.settled() > 0);
    let kept = session.tables.settled();
    let bytes = tap(&session, &mirror, 0);
    session.dispatch(&bytes).expect("the dispatch");
    assert!(session.tables.position() > kept);
    session.flush().expect("the flush").expect("a batch");
    assert_eq!(session.tables.position(), session.tables.settled());
}

/// An item realized and then updated before one flush: the op that builds it names a handler
/// the update let go of, and a later op of the batch writes the one that took its place. The
/// host holds no handler the session does not.
#[test]
fn an_item_realized_and_updated_in_one_flush_holds_live_handlers() {
    let (mut session, mut mirror) =
        corpus_session_with("realized-items", "Roster", &[], &undoing(false));
    realize(&mut session, &mirror, 0).expect("the item is realized");
    flush(&mut session, &mut mirror);
    realize(&mut session, &mirror, 1).expect("the item is realized");
    // `Fix` changes the weight of the item just realized.
    dispatch(&mut session, &mirror, 5);
    flush(&mut session, &mut mirror);
    assert_reads_as_the_model(&session, &mirror);
    for handler in 0..mirror.handlers().len() {
        dispatch(&mut session, &mirror, handler);
    }
}
