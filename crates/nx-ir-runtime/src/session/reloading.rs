//! Tests of `reload`: a session started on a root of the corpus program `hot-reload` is
//! reloaded with `hot-reload.v2`, the same program after an edit to each root's components.
//! Each component keeps its state where its state declaration is unchanged, a reload that
//! fails or panics changes nothing, and an undone reload puts the old session back.

use super::rollback::{assert_reads_as_the_model, dispatch, flush, realize, undoing};
use super::tests::{corpus_program, corpus_session_with, tap};
use super::*;
use serde_json::Value as Json;
use std::panic::{catch_unwind, AssertUnwindSafe};

fn started(root: &str, keep_undo: bool) -> (Session, HostMirror) {
    corpus_session_with("hot-reload", root, &[], &undoing(keep_undo))
}

fn edited() -> Program {
    corpus_program("hot-reload.v2")
}

/// Taps the `handler`th handler of the mirror's output `times` times, flushing after each.
fn taps(session: &mut Session, mirror: &mut HostMirror, handler: usize, times: usize) {
    for _ in 0..times {
        dispatch(session, mirror, handler);
        flush(session, mirror).expect("a batch");
    }
}

/// Reloads with `program`, and returns the report with a fresh mirror that applied the batch,
/// which reads as the rebuild model.
fn reload(session: &mut Session, program: &Program) -> (ReloadReport, HostMirror) {
    let reloaded = session
        .reload(program, ReloadOptions::default())
        .expect("the reload");
    let mut mirror = HostMirror::new();
    mirror
        .apply(&reloaded.batch)
        .expect("the mirror applies it");
    assert_reads_as_the_model(session, &mirror);
    assert_eq!(session.reload_report(), Some(&reloaded.report));
    (reloaded.report, mirror)
}

/// The titles and texts of the output, in document order.
fn titles(mirror: &HostMirror) -> Vec<String> {
    fn walk(value: &Json, out: &mut Vec<String>) {
        match value {
            Json::Object(object) => {
                if let Some(fields) = object.get("fields").and_then(Json::as_object) {
                    for name in ["title", "text"] {
                        if let Some(text) = fields.get(name).and_then(|value| value.get("string")) {
                            out.extend(text.as_str().map(str::to_string));
                        }
                    }
                    for (name, value) in fields {
                        if name != "title" && name != "text" {
                            walk(value, out);
                        }
                    }
                } else {
                    object.values().for_each(|value| walk(value, out));
                }
            }
            Json::Array(items) => items.iter().for_each(|item| walk(item, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(&mirror.read_tagged(), &mut out);
    out
}

fn paths(entries: &[ReloadEntry]) -> Vec<&str> {
    entries.iter().map(|entry| entry.path.as_str()).collect()
}

fn header(batch: &[u8]) -> nx_value_stream::wire::Header {
    nx_value_stream::wire::decode_batch(batch)
        .expect("a batch")
        .header
}

/// The session holds what `before`, a clone taken before a call, holds.
fn assert_unchanged(session: &Session, before: &Session, case: &str) {
    assert!(
        Arc::ptr_eq(&session.program.data, &before.program.data),
        "{case}: the program"
    );
    assert!(session.tables == before.tables, "{case}: the tables");
    assert_eq!(
        session.tables.position(),
        before.tables.position(),
        "{case}"
    );
    assert_eq!(session.tables.settled(), before.tables.settled(), "{case}");
    assert_eq!(session.states(), before.states(), "{case}");
    assert_eq!(session.inputs, before.inputs, "{case}: the pending inputs");
    assert_eq!(session.epoch(), before.epoch(), "{case}");
    assert_eq!(
        session.next_dispatch_sequence(),
        before.next_dispatch_sequence(),
        "{case}"
    );
    assert_eq!(session.next_sequence(), before.next_sequence(), "{case}");
    assert_eq!(session.next_node(), before.next_node(), "{case}");
    assert_eq!(session.realized_items(), before.realized_items(), "{case}");
    assert_eq!(session.reload_report(), before.reload_report(), "{case}");
    assert_eq!(session.undo.is_some(), before.undo.is_some(), "{case}");
    assert_eq!(
        matches!(session.undo, Some(Undo::Reload(_))),
        matches!(before.undo, Some(Undo::Reload(_))),
        "{case}: the slot"
    );
}

/// A label edit keeps the count, and the batch is a reset batch in the next epoch.
#[test]
fn a_label_edit_keeps_the_count() {
    let (mut session, mut mirror) = started("Labeled", false);
    taps(&mut session, &mut mirror, 0, 2);
    assert_eq!(titles(&mirror), ["before", "count 5"]);
    let reloaded = session
        .reload(&edited(), ReloadOptions::default())
        .expect("the reload");
    let found = header(&reloaded.batch);
    assert!(found.reset);
    assert_eq!((found.epoch, found.sequence), (1, 0));
    assert_eq!(reloaded.report, ReloadReport::default());
    let mut mirror = HostMirror::new();
    mirror
        .apply(&reloaded.batch)
        .expect("the mirror applies it");
    assert_eq!(titles(&mirror), ["after", "count 5"]);
    assert_eq!((session.epoch(), session.next_dispatch_sequence()), (1, 0));
    assert_eq!(session.next_sequence(), 1);
    assert_eq!(session.flush().expect("the flush"), None);
    // The session goes on under the new program.
    taps(&mut session, &mut mirror, 0, 1);
    assert_eq!(titles(&mirror), ["after", "count 6"]);
    assert_reads_as_the_model(&session, &mirror);
}

/// A reload takes the inputs that were not flushed, and leaves none to flush.
#[test]
fn a_reload_takes_the_pending_inputs() {
    let (mut session, mirror) = started("Labeled", false);
    dispatch(&mut session, &mirror, 0);
    let (report, mirror) = reload(&mut session, &edited());
    assert_eq!(report, ReloadReport::default());
    assert_eq!(titles(&mirror), ["after", "count 4"]);
    assert_eq!(session.flush().expect("the flush"), None);
}

/// A pending input removes the first of two counters. The counter of the new build is the
/// second, and holds its state: the tree is brought up to date before the instances are
/// counted.
#[test]
fn a_pending_input_that_removes_an_instance_is_seen() {
    let (mut session, mut mirror) = started("Gate", false);
    taps(&mut session, &mut mirror, 2, 2);
    assert_eq!(titles(&mirror), ["gate", "first 0", "second 2"]);
    dispatch(&mut session, &mirror, 0);
    let (report, mirror) = reload(&mut session, &edited());
    assert_eq!(report, ReloadReport::default());
    assert_eq!(titles(&mirror), ["gate v2", "second 2"]);
}

/// A dispatch batch of the epoch before the reload runs nothing and reports its tokens stale.
#[test]
fn a_token_from_before_a_reload_is_stale() {
    let (mut session, mirror) = started("Labeled", false);
    let old = tap(&session, &mirror, 0);
    let (_, mirror) = reload(&mut session, &edited());
    let outcome = session.dispatch(&old).expect("the batch is taken");
    assert_eq!(outcome.stale.len(), 1);
    assert!(outcome.effects.is_empty());
    assert_eq!(session.next_dispatch_sequence(), 0);
    assert_eq!(session.flush().expect("the flush"), None);
    assert_eq!(titles(&mirror), ["after", "count 3"]);
}

/// A reload releases every realized item, as a reset does, and reports none of the stateful
/// rows: instances under a realized item take no part in a reload.
#[test]
fn a_reload_releases_the_realized_items() {
    let (mut session, mut mirror) = started("Listed", false);
    realize(&mut session, &mirror, 0).expect("the item");
    realize(&mut session, &mirror, 1).expect("the item");
    flush(&mut session, &mut mirror).expect("a batch");
    taps(&mut session, &mut mirror, 0, 1);
    assert_eq!(session.realized_items(), [0, 1]);
    let (report, mirror) = reload(&mut session, &edited());
    assert_eq!(report, ReloadReport::default());
    assert!(session.realized_items().is_empty());
    assert_eq!(mirror.read_items_tagged(), serde_json::json!([]));
    assert_eq!(titles(&mirror), ["listed v2"]);
    assert_eq!(realize(&mut session, &mirror, 1).expect("the item"), 0);
}

/// The tables after a reload hold what a session started on the new program holds, and no
/// journal: nothing of the old program's types, templates, strings or tokens is left.
#[test]
fn a_reload_leaves_the_tables_of_a_first_build() {
    for keep_undo in [false, true] {
        let (mut session, mut mirror) = started("Fields", keep_undo);
        taps(&mut session, &mut mirror, 0, 1);
        let (fresh, _) = Session::start(
            &edited(),
            "Labeled",
            &BTreeMap::new(),
            Environment::default(),
            &SessionOptions::default(),
        )
        .expect("the session starts");
        // `Labeled` of the new program is a root of its own: reload a session on it.
        let (mut session_two, _) = started("Labeled", keep_undo);
        reload(&mut session_two, &edited());
        assert_eq!(
            session_two.tables.stream().sizes(),
            fresh.tables.stream().sizes()
        );
        assert_eq!(
            session_two.tables.handlers().sizes(),
            fresh.tables.handlers().sizes()
        );
        assert_eq!(session_two.tables.position(), 0);
        assert_eq!(session_two.tables.settled(), 0);
        assert_eq!(session_two.undo.is_some(), keep_undo);
        // And the larger tree's tables shrink to what the new output uses.
        let before = session.tables.stream().sizes();
        reload(&mut session, &edited());
        assert!(session.tables.stream().next_string() <= before.0 as u32 + 8);
        assert_eq!(session.tables.position(), 0);
    }
}

/// A component whose declaration gained a field starts over beside one that keeps its state.
#[test]
fn an_unchanged_component_keeps_its_state_beside_a_changed_one() {
    let (mut session, mut mirror) = started("Forms", false);
    taps(&mut session, &mut mirror, 0, 3);
    taps(&mut session, &mut mirror, 1, 2);
    assert_eq!(titles(&mirror), ["forms", "count 3", "form xx"]);
    let (report, mirror) = reload(&mut session, &edited());
    assert_eq!(titles(&mirror), ["forms", "count 3", "form ", "clean"]);
    assert!(!report.all);
    assert_eq!(
        report.changed,
        [ReloadEntry {
            component: "Form".to_string(),
            module: "main.nx".to_string(),
            path: "Forms#0/Form#0".to_string(),
        }]
    );
    assert!(report.below.is_empty() && report.unmatched.is_empty());
}

/// A union case held where no declared type names its union is data: the union may gain a
/// case, lose the held case or be removed, and the state is kept. The TypeScript runtime holds
/// a case as its bare string, so it could not tell one there from a string.
#[test]
fn a_union_case_held_in_an_object_is_data() {
    let (mut session, mut mirror) = started("Cases", false);
    for handler in 0..5 {
        taps(&mut session, &mut mirror, handler, 1);
    }
    let (report, mirror) = reload(&mut session, &edited());
    assert_eq!(report, ReloadReport::default());
    assert_eq!(
        titles(&mirror),
        [
            "cases after",
            "toned 1",
            "shaded 1",
            "moody 1",
            "tones 1",
            "kept 1"
        ]
    );
}

/// A parent whose declaration changed resets the child it places, whose own did not.
#[test]
fn a_reset_parent_resets_its_children() {
    let (mut session, mut mirror) = started("Wizards", false);
    for handler in 0..3 {
        taps(&mut session, &mut mirror, handler, 2);
    }
    assert_eq!(
        titles(&mirror),
        ["wizards", "step 2", "answer 2", "beside 2"]
    );
    let (report, mirror) = reload(&mut session, &edited());
    assert_eq!(
        titles(&mirror),
        ["wizards", "step 0", "open", "answer 0", "beside 2"]
    );
    assert_eq!(paths(&report.changed), ["Wizards#0/Wizard#0"]);
    assert_eq!(paths(&report.below), ["Wizards#0/Wizard#0/Counter#0"]);
    assert!(report.unmatched.is_empty());
}

/// Under a parent whose declaration changed, a child whose own declaration changed too is
/// listed as changed, not below: its declaration is compared under a reset parent as well.
#[test]
fn a_changed_child_under_a_changed_parent_is_changed() {
    let (mut session, mut mirror) = started("Layers", false);
    for handler in 0..3 {
        taps(&mut session, &mut mirror, handler, 1);
    }
    assert_eq!(titles(&mirror), ["layers", "outer 1", "inner 1", "kept 1"]);
    let (report, mirror) = reload(&mut session, &edited());
    assert_eq!(
        titles(&mirror),
        ["layers after", "outer 0", "inner ", "kept 0"]
    );
    assert_eq!(
        paths(&report.changed),
        ["Layers#0/Outer#0", "Layers#0/Outer#0/Inner#0"]
    );
    assert_eq!(paths(&report.below), ["Layers#0/Outer#0/Counter#0"]);
    assert!(report.unmatched.is_empty());
}

/// Each change to a state declaration resets its component: a field removed, renamed or
/// retyped, a record type that gained a field, an alias with another target, a derived record
/// of the field's abstract type that gained a field, and a record in an `object` field whose
/// declaration changed. Fields declared in another order keep their values, each by name.
#[test]
fn a_changed_state_declaration_resets_and_a_reordered_one_keeps() {
    let (mut session, mut mirror) = started("Fields", false);
    for handler in 0..mirror.handlers().len() {
        taps(&mut session, &mut mirror, handler, 1);
    }
    assert_eq!(
        titles(&mirror),
        [
            "fields",
            "removed 2 2",
            "renamed 1",
            "retyped 1",
            "reordered 2 xx",
            "plotted 2 2",
            "aliased 1",
            "holder 2",
            "boxed 1"
        ]
    );
    let (report, mirror) = reload(&mut session, &edited());
    assert_eq!(
        titles(&mirror),
        [
            "fields",
            "removed 1",
            "renamed 0",
            "retyped ",
            "reordered 2 xx",
            "plotted 1 2",
            "aliased ",
            "holder 1",
            "boxed 0"
        ]
    );
    assert_eq!(
        paths(&report.changed),
        [
            "Fields#0/Removed#0",
            "Fields#0/Renamed#0",
            "Fields#0/Retyped#0",
            "Fields#0/Plotted#0",
            "Fields#0/Aliased#0",
            "Fields#0/Holder#0",
            "Fields#0/Boxed#0"
        ]
    );
    assert!(report.below.is_empty() && report.unmatched.is_empty());
    // Reloaded with itself, the new program keeps every one of them.
    let mut mirror = mirror;
    for handler in 0..mirror.handlers().len() {
        taps(&mut session, &mut mirror, handler, 1);
    }
    let before = titles(&mirror);
    let (report, mirror) = reload(&mut session, &edited());
    assert_eq!(report, ReloadReport::default());
    assert_eq!(titles(&mirror), before);
}

/// A component with no state that gains a state field is the root of a reset: it is listed
/// as changed, and the stateful component it places as below it.
#[test]
fn a_stateless_component_that_gains_state_resets_its_subtree() {
    let (mut session, mut mirror) = started("Shells", false);
    taps(&mut session, &mut mirror, 0, 3);
    taps(&mut session, &mut mirror, 1, 1);
    assert_eq!(
        titles(&mirror),
        ["shells", "shell", "inside 3", "outside 1"]
    );
    let (report, mirror) = reload(&mut session, &edited());
    assert_eq!(
        titles(&mirror),
        ["shells", "shell open", "inside 0", "outside 1"]
    );
    assert_eq!(paths(&report.changed), ["Shells#0/Shell#0"]);
    assert_eq!(paths(&report.below), ["Shells#0/Shell#0/Counter#0"]);
    assert!(report.unmatched.is_empty());
}

/// A renamed component is another component: it starts over, and the old instance is listed
/// as unmatched.
#[test]
fn a_renamed_component_starts_over() {
    let (mut session, mut mirror) = started("Renames", false);
    taps(&mut session, &mut mirror, 0, 3);
    taps(&mut session, &mut mirror, 1, 1);
    assert_eq!(titles(&mirror), ["renames", "tally 3", "count 1"]);
    let (report, mirror) = reload(&mut session, &edited());
    assert_eq!(titles(&mirror), ["renames", "tally 0", "count 1"]);
    assert!(report.changed.is_empty() && report.below.is_empty());
    assert_eq!(
        report.unmatched,
        [ReloadEntry {
            component: "Old".to_string(),
            module: "main.nx".to_string(),
            path: "Renames#0/Old#0".to_string(),
        }]
    );
}

/// A component wrapped in a new element keeps its state, and a component placed before
/// another of its kind takes the state of the first.
#[test]
fn elements_do_not_count_and_the_order_of_instances_does() {
    let (mut session, mut mirror) = started("Wrapped", false);
    taps(&mut session, &mut mirror, 0, 3);
    let (report, mirror) = reload(&mut session, &edited());
    assert_eq!(report, ReloadReport::default());
    assert_eq!(titles(&mirror), ["wrapped", "inner", "count 3"]);

    let (mut session, mut mirror) = started("Inserted", false);
    taps(&mut session, &mut mirror, 0, 3);
    assert_eq!(titles(&mirror), ["inserted", "b 3"]);
    let (report, mirror) = reload(&mut session, &edited());
    assert_eq!(report, ReloadReport::default());
    assert_eq!(titles(&mirror), ["inserted", "a 3", "b 0"]);
}

/// Keyed rows keep their state after a move, and so do rows of keyed rows inside keyed rows
/// whose outer rows moved.
#[test]
fn keyed_rows_keep_their_state_by_key() {
    let (mut session, mut mirror) = started("Keyed", false);
    // The counters of rows 1, 2 and 3 start at their ids: tap the second twice.
    taps(&mut session, &mut mirror, 2, 2);
    taps(&mut session, &mut mirror, 0, 1);
    assert_eq!(titles(&mirror), ["keyed", "row 4", "row 3", "row 1"]);
    let (report, mirror) = reload(&mut session, &edited());
    assert_eq!(report, ReloadReport::default());
    assert_eq!(titles(&mirror), ["keyed rows", "row 4", "row 3", "row 1"]);

    let (mut session, mut mirror) = started("Grid", false);
    // The cell of outer row 1 and inner row 2, and the cell of outer 2 and inner 3.
    taps(&mut session, &mut mirror, 2, 5);
    taps(&mut session, &mut mirror, 6, 7);
    taps(&mut session, &mut mirror, 0, 1);
    let cells = [
        "cell 21", "cell 22", "cell 30", "cell 11", "cell 17", "cell 13",
    ];
    assert_eq!(titles(&mirror)[1..], cells);
    let (report, mirror) = reload(&mut session, &edited());
    assert_eq!(report, ReloadReport::default());
    assert_eq!(titles(&mirror)[0], "grid cells");
    assert_eq!(titles(&mirror)[1..], cells);
}

/// The report names a keyed instance under the root by its path, keys in brackets.
#[test]
fn the_report_names_an_instance_by_its_path() {
    let (mut session, mut mirror) = started("Page", false);
    taps(&mut session, &mut mirror, 1, 2);
    let (report, mirror) = reload(&mut session, &edited());
    assert_eq!(titles(&mirror), ["page", "a 0", "b 0"]);
    assert_eq!(
        paths(&report.changed),
        ["Page#0/TodoList[\"a\"]#0", "Page#0/TodoList[\"b\"]#0"]
    );
    assert_eq!(
        report.to_json(),
        "{\"all\":false,\"changed\":[\
         {\"component\":\"TodoList\",\"module\":\"main.nx\",\"path\":\"Page#0/TodoList[\\\"a\\\"]#0\"},\
         {\"component\":\"TodoList\",\"module\":\"main.nx\",\"path\":\"Page#0/TodoList[\\\"b\\\"]#0\"}\
         ],\"below\":[],\"unmatched\":[]}"
    );
}

/// With reset all every instance starts over, whatever the program, and the report says so
/// and lists nothing.
#[test]
fn reset_all_starts_every_instance_over() {
    let (mut session, mut mirror) = started("Labeled", false);
    taps(&mut session, &mut mirror, 0, 2);
    let same = session.program().clone();
    let reloaded = session
        .reload(&same, ReloadOptions { reset_all: true })
        .expect("the reload");
    assert_eq!(
        reloaded.report,
        ReloadReport {
            all: true,
            ..ReloadReport::default()
        }
    );
    let mut mirror = HostMirror::new();
    mirror
        .apply(&reloaded.batch)
        .expect("the mirror applies it");
    assert_eq!(titles(&mirror), ["before", "count 3"]);
    assert_reads_as_the_model(&session, &mirror);
    // Without it, the same program keeps every state.
    taps(&mut session, &mut mirror, 0, 2);
    let (report, mirror) = reload(&mut session, &same);
    assert_eq!(report, ReloadReport::default());
    assert_eq!(titles(&mirror), ["before", "count 5"]);
}

/// A reload that fails leaves the session as it was, pending inputs included: a body that
/// fails to render, a root argument the new program refuses, and each limit of the build and
/// of its batch. The next flush is the old program's.
#[test]
fn a_failed_reload_changes_nothing() {
    for keep_undo in [false, true] {
        // The new body divides by zero.
        let (mut session, mut mirror) = started("Broken", keep_undo);
        taps(&mut session, &mut mirror, 0, 1);
        dispatch(&mut session, &mirror, 0);
        let before = session.clone();
        let error = session
            .reload(&edited(), ReloadOptions::default())
            .expect_err("the new body fails");
        assert_eq!(error.diagnostics[0].code, "nx-ir-division-by-zero");
        assert_unchanged(&session, &before, "a body that fails");
        assert_eq!(session.inputs.len(), 1, "the dispatch is still pending");
        flush(&mut session, &mut mirror).expect("the old program's batch");
        assert_eq!(titles(&mirror), ["broken 3"]);
        assert_reads_as_the_model(&session, &mirror);

        // The new root takes a string where the session holds an int.
        let arguments = [("size", NxValue::Int(2))];
        let (mut session, mut mirror) =
            corpus_session_with("hot-reload", "Sized", &arguments, &undoing(keep_undo));
        taps(&mut session, &mut mirror, 0, 1);
        dispatch(&mut session, &mirror, 0);
        let before = session.clone();
        let error = session
            .reload(&edited(), ReloadOptions::default())
            .expect_err("the argument is refused");
        assert_eq!(error.diagnostics[0].code, "nx-ir-boundary-type");
        assert_unchanged(&session, &before, "a refused argument");
        flush(&mut session, &mut mirror).expect("the old program's batch");
        assert_eq!(titles(&mirror), ["sized 2", "count 2"]);

        // The fuel, the live nodes and the batch's cells.
        for limit in ["maxFuel", "maxLiveNodes", "maxBatchCells"] {
            let (mut session, mut mirror) = started("Wizards", keep_undo);
            taps(&mut session, &mut mirror, 0, 1);
            dispatch(&mut session, &mirror, 1);
            let before = session.clone();
            let options = session.options.clone();
            match limit {
                "maxFuel" => session.options.max_fuel = 3,
                "maxLiveNodes" => session.options.max_live_nodes = 1,
                _ => session.options.max_batch_cells = 1,
            }
            let error = session
                .reload(&edited(), ReloadOptions::default())
                .expect_err("the limit is reached");
            assert_eq!(
                error.diagnostics[0].limit.map(|limit| limit.name),
                Some(limit)
            );
            session.options = options;
            assert_unchanged(&session, &before, limit);
            flush(&mut session, &mut mirror).expect("the old program's batch");
            assert_reads_as_the_model(&session, &mirror);
        }
    }
}

/// A reload on a stack too small for it fails with the limit named and changes nothing,
/// whatever it was doing when the stack ran out, and one with enough stack keeps the state a
/// reload with stack to spare keeps. Only a value the new type refuses counts as one that no
/// longer fits: a limit reached while a kept value is checked fails the reload, and does not
/// start the instance over as if its declaration had changed.
#[test]
fn a_reload_out_of_stack_fails_and_resets_nothing() {
    let (mut session, mut mirror) = started("Fields", false);
    for handler in 0..mirror.handlers().len() {
        taps(&mut session, &mut mirror, handler, 1);
    }
    let same = corpus_program("hot-reload");
    let (expected, _) = reload(&mut session.clone(), &same);
    assert_eq!(paths(&expected.changed), [] as [&str; 0]);
    let budget = session.options.max_stack_bytes;
    let (mut reloaded, mut failed) = (0, 0);
    for bytes in (0..96 * 1024).step_by(64) {
        let mut tried = session.clone();
        tried.set_stack_budget(bytes);
        match tried.reload(&same, ReloadOptions::default()) {
            Ok(done) => {
                assert_eq!(done.report, expected, "with {bytes} bytes of stack");
                reloaded += 1;
            }
            Err(error) => {
                assert_eq!(
                    error.diagnostics[0].limit.map(|limit| limit.name),
                    Some("maxStackBytes"),
                    "with {bytes} bytes of stack: {error}"
                );
                // Such an error is no verdict on a kept value.
                assert!(!reload::refused_by_type(&error));
                tried.set_stack_budget(budget);
                assert_unchanged(&tried, &session, "a reload out of stack");
                failed += 1;
            }
        }
    }
    assert!(
        reloaded > 0 && failed > 0,
        "{reloaded} reloaded, {failed} failed"
    );

    // What a type refuses is: the error a boundary gives for a value of another type.
    let arguments = [("size", NxValue::Int(2))];
    let (mut session, _) = corpus_session_with("hot-reload", "Sized", &arguments, &undoing(false));
    let error = session
        .reload(&edited(), ReloadOptions::default())
        .expect_err("the argument is refused");
    assert!(reload::refused_by_type(&error));
}

/// The check of a kept state value runs out of stack where the rest of the reload does not:
/// `Nested` holds a chain of a type that names itself, grown long, and the reload is given
/// twice the stack a reload of the same page with a short chain needs. The reload fails with
/// the limit named and changes nothing. It does not take the value it could not check for one
/// that no longer fits, which would start `Nested` over and list it as changed.
#[test]
fn a_kept_value_too_deep_to_check_fails_the_reload() {
    let same = corpus_program("hot-reload");
    // The least stack a reload of the page needs with a chain one link long, to 256 bytes.
    let (short, _) = started("Nested", false);
    let enough = (0..)
        .map(|step| step * 256)
        .find(|bytes| {
            let mut tried = short.clone();
            tried.set_stack_budget(*bytes);
            tried.reload(&same, ReloadOptions::default()).is_ok()
        })
        .expect("a budget");
    let budget = 2 * enough;

    // Each tap wraps the chain four deep, so twelve make forty-eight links. The chain is no
    // part of the output, so the flush writes nothing.
    let (mut session, mirror) = started("Nested", false);
    for _ in 0..12 {
        dispatch(&mut session, &mirror, 0);
    }
    assert_eq!(session.flush().expect("the flush"), None);
    let before = session.clone();
    let default = session.options.max_stack_bytes;
    session.set_stack_budget(budget);
    let error = session
        .reload(&same, ReloadOptions::default())
        .expect_err("the chain is too deep to check on this stack");
    assert_eq!(
        error.diagnostics[0].limit.map(|limit| limit.name),
        Some("maxStackBytes")
    );
    session.set_stack_budget(default);
    assert_unchanged(&session, &before, "a kept value too deep to check");
    assert_eq!(session.reload_report(), None);

    // With the stack for it the same reload keeps the chain: nothing started over.
    let (report, _) = reload(&mut session, &same);
    assert_eq!(report, ReloadReport::default());
    assert_eq!(session.states(), before.states());
}

/// A reload whose update under the old program fails still reloads, from the tree as it
/// stands: the old program may hold the fault the new one fixes. `Fixed` divides by a state a
/// pending tap takes to zero, and the new body does not divide.
#[test]
fn a_reload_goes_on_when_the_old_program_fails_to_update() {
    let (mut session, mirror) = started("Fixed", false);
    dispatch(&mut session, &mirror, 0);
    let failure = session.clone().flush().expect_err("the update fails");
    assert_eq!(failure.error.diagnostics[0].code, "nx-ir-division-by-zero");
    let (report, mirror) = reload(&mut session, &edited());
    assert_eq!(report, ReloadReport::default());
    assert_eq!(titles(&mirror), ["fixed 0"]);
    assert_eq!(session.flush().expect("the flush"), None);
}

/// A reload that panics, at its start or after any journaled write of the update it runs
/// first or of the new build, leaves the session equal to a clone taken before, and the
/// session then reloads.
#[test]
fn a_reload_that_panics_changes_nothing() {
    for keep_undo in [false, true] {
        let (mut session, mut mirror) = started("Wizards", keep_undo);
        taps(&mut session, &mut mirror, 0, 2);
        dispatch(&mut session, &mirror, 1);
        let before = session.clone();
        let program = edited();

        probe::panic_next_call();
        let panicked = catch_unwind(AssertUnwindSafe(|| {
            session.reload(&program, ReloadOptions::default())
        }))
        .is_err();
        assert!(panicked);
        assert_unchanged(&session, &before, "the panic point");

        // The writes of the update under the old program, and those of the new build: the
        // last guard the reload opened is the build's.
        let update = {
            let mut counted = session.clone();
            counted.flush().expect("the flush");
            probe::writes()
        };
        let build = {
            let mut counted = session.clone();
            counted
                .reload(&program, ReloadOptions::default())
                .expect("the reload");
            probe::writes()
        };
        assert!(update > 0 && build > update);
        let mut reached = 0;
        for point in (1..=build).step_by(3).chain([update, build]) {
            let mut session = session.clone();
            probe::panic_after_writes(point);
            let panicked = catch_unwind(AssertUnwindSafe(|| {
                session.reload(&program, ReloadOptions::default())
            }))
            .is_err();
            probe::panic_never();
            assert!(panicked, "write {point} of {build} panics");
            reached += 1;
            assert_unchanged(&session, &before, &format!("write {point} of {build}"));
            // The session is whole: its flush is the old program's, and it reloads.
            let mut flushed = session.clone();
            let mut applied = mirror.clone();
            flush(&mut flushed, &mut applied).expect("a batch");
            assert_reads_as_the_model(&flushed, &applied);
            let (report, _) = reload(&mut session, &program);
            assert_eq!(paths(&report.changed), ["Wizards#0/Wizard#0"]);
        }
        assert!(reached > 4);
    }
}

/// An undone reload brings back the old program, its epoch, its tokens and its pending
/// inputs, and the report the session held before: none, for a session never reloaded.
#[test]
fn an_undone_reload_brings_back_the_old_session() {
    let (mut session, mut mirror) = started("Labeled", true);
    taps(&mut session, &mut mirror, 0, 1);
    dispatch(&mut session, &mirror, 0);
    let before = session.clone();
    let old = tap(&session, &mirror, 0);
    let (report, reloaded) = reload(&mut session, &edited());
    assert_eq!(report, ReloadReport::default());
    assert_eq!(titles(&reloaded), ["after", "count 5"]);
    // An input taken since the reload is discarded with it.
    dispatch(&mut session, &reloaded, 0);
    let discarded = session.undo_flush().expect("the undo");
    assert_eq!(discarded, [DiscardedInput::Dispatch(0)]);
    assert!(Arc::ptr_eq(&session.program.data, &before.program.data));
    assert!(session.tables == before.tables);
    assert_eq!(session.tables.position(), before.tables.position());
    assert_eq!(session.inputs, before.inputs);
    assert_eq!(session.states(), before.states());
    assert_eq!((session.epoch(), session.next_dispatch_sequence()), (0, 2));
    assert_eq!(session.reload_report(), None);
    assert!(session.undo.is_none());
    let error = session.undo_flush().expect_err("one call is undone");
    assert_eq!(error.diagnostics[0].code, "nx-session-undo");
    // A token the host read before the reload runs, and the flush is the old program's.
    let outcome = session.dispatch(&old).expect("the dispatch");
    assert!(outcome.stale.is_empty());
    flush(&mut session, &mut mirror).expect("a batch");
    assert_eq!(titles(&mirror), ["before", "count 6"]);
    assert_reads_as_the_model(&session, &mirror);

    // A second reload's undo puts back the first one's report.
    let (first, _) = reload(&mut session, &corpus_program("hot-reload"));
    let again = session
        .reload(&edited(), ReloadOptions { reset_all: true })
        .expect("the reload");
    assert!(again.report.all);
    session.undo_flush().expect("the undo");
    assert_eq!(session.reload_report(), Some(&first));
}

/// The session an undone reload puts back has a journal with its first segment and no slot.
/// It flushes the input it was given back, and that flush is undone as any other is: the
/// session is what a clone taken before the input holds.
#[test]
fn a_flush_after_an_undone_reload_is_undone() {
    let (mut session, mut mirror) = started("Labeled", true);
    taps(&mut session, &mut mirror, 0, 1);
    let before = session.clone();
    dispatch(&mut session, &mirror, 0);
    reload(&mut session, &edited());
    assert_eq!(session.undo_flush().expect("the undo"), []);
    assert!(session.undo.is_none());
    assert_eq!(session.inputs, [DiscardedInput::Dispatch(1)]);
    session.flush().expect("the flush").expect("a batch");
    let discarded = session.undo_flush().expect("the undo");
    assert_eq!(discarded, [DiscardedInput::Dispatch(1)]);
    super::undo::assert_undone(&session, &before, "a flush after an undone reload");
    assert_eq!(session.flush().expect("the flush"), None);
    assert_reads_as_the_model(&session, &mirror);
    dispatch(&mut session, &mirror, 0);
    flush(&mut session, &mut mirror).expect("a batch");
    assert_eq!(titles(&mirror), ["before", "count 5"]);
    assert_reads_as_the_model(&session, &mirror);
}

/// A session without `keep_undo` keeps nothing of the session a reload replaced.
#[test]
fn a_reload_keeps_no_undo_by_default() {
    let (mut session, _) = started("Labeled", false);
    reload(&mut session, &edited());
    assert!(session.undo.is_none());
    let error = session.undo_flush().expect_err("no undo is kept");
    assert_eq!(error.diagnostics[0].code, "nx-session-undo");
}

/// The counts a session took under a program it has since swapped out keep that program's
/// names, and a reload adds one flush entry.
#[cfg(feature = "metered")]
#[test]
fn counts_taken_after_a_reload_keep_their_names() {
    let (mut session, mut mirror) = started("Renames", true);
    session.take_meter_report();
    // `Old` is not a component of the new program: its handler ran under the old one.
    taps(&mut session, &mut mirror, 0, 1);
    reload(&mut session, &edited());
    let report = session.take_meter_report();
    let handler = report
        .sites
        .iter()
        .find(|line| line.event == Event::HandlerRun)
        .expect("the handler run");
    assert_eq!(handler.name.as_deref(), Some("Old"));
    let started = report
        .sites
        .iter()
        .filter(|line| line.event == Event::Component)
        .filter_map(|line| line.name.as_deref())
        .collect::<Vec<_>>();
    assert!(started.contains(&"New"), "{started:?}");
    // The dispatch's flush, and the reload.
    assert_eq!(report.flushes.len(), 2);
    assert!(session.take_meter_report().sites.is_empty());

    // An undone reload's counts stay, named from the program that was undone.
    reload(&mut session, &corpus_program("hot-reload"));
    session.take_meter_report();
    reload(&mut session, &edited());
    session.undo_flush().expect("the undo");
    let report = session.take_meter_report();
    let started = report
        .sites
        .iter()
        .filter(|line| line.event == Event::Component)
        .filter_map(|line| line.name.as_deref())
        .collect::<Vec<_>>();
    assert!(started.contains(&"New"), "{started:?}");
    assert_eq!(report.flushes.len(), 1);
}
