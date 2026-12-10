// The journaled tables of a session (add-typescript-session task 5.3): `tables.rs`' own test,
// ported, and the allocator's.
//
// Run by `pnpm test`, after the build.

import { Journaled } from "../dist/src/session/journal.js";
import { probe } from "../dist/src/session/probe.js";
import { NodeRuns } from "../dist/src/session/tables.js";

let failures = 0;
function check(label, run) {
  try {
    run();
    console.log(`ok - ${label}`);
  } catch (error) {
    failures += 1;
    console.log(`not ok - ${label}\n  ${String(error?.stack ?? error).split("\n").join("\n  ")}`);
  }
}

function equal(found, expected, what) {
  const [left, right] = [JSON.stringify(found), JSON.stringify(expected)];
  if (left !== right) {
    throw new Error(`${what}: found ${left}, expected ${right}`);
  }
}

const dump = (tables) => JSON.stringify(Journaled.internals.dump(tables, () => null));

/** Runs `work` as a call does: what it wrote is undone when it throws. */
function guarded(tables, work) {
  const mark = tables.position;
  try {
    return work();
  } catch (error) {
    tables.undoTo(mark);
    throw error;
  }
}

// tables.rs: a_panic_inside_the_free_step_leaves_the_noted_strings
check("a fault inside the free step leaves the noted strings", () => {
  const tables = new Journaled();
  for (const text of ["one", "two", "three"]) {
    // Sent with no count and no pin: noted, and freed by the next free step.
    tables.stringId(text, false);
  }
  // Kept as the journal's first segment, as a session with `keepUndo` keeps a flush interval: the
  // call's guard then starts above it.
  tables.settle(true);
  equal(tables.settled, tables.position, "the settled position");
  if (tables.settled === 0) {
    throw new Error("the kept segment is empty");
  }
  const before = dump(tables);
  const counted = Journaled.internals.clone(tables);
  probe.tableWrites = 0;
  equal(guarded(counted, () => counted.freeStrings()).length, 3, "the strings freed");
  const writes = probe.tableWrites;
  // A record for each string removed, and one for the list.
  equal(writes, 4, "the writes of the free step");
  for (let point = 1; point <= writes; point += 1) {
    const copy = Journaled.internals.clone(tables);
    let thrown = false;
    try {
      guarded(copy, () => {
        probe.faultAfterWrites = point;
        copy.freeStrings();
      });
    } catch {
      thrown = true;
    }
    probe.faultAfterWrites = undefined;
    equal(thrown, true, `write ${point} of ${writes} throws`);
    equal(dump(copy), before, `the tables after a fault at write ${point} of ${writes}`);
    equal(copy.position, copy.settled, "the journal's position");
    // The free step then frees what it would have.
    equal(guarded(copy, () => copy.freeStrings()).length, 3, "the strings freed after");
  }
});

check("a call's writes are undone to its mark, and a flush's by undoFlush", () => {
  const tables = new Journaled();
  tables.holdString("kept");
  tables.stringId("kept", false);
  tables.addType(7);
  const handle = tables.hold("handler");
  tables.sendHandler(handle);
  tables.settle(false);
  const flushed = dump(tables);
  const mark = tables.position;
  tables.addTemplate("t");
  tables.release(handle);
  tables.releaseString("kept");
  tables.freeStrings();
  tables.freeReleased();
  tables.undoTo(mark);
  equal(dump(tables), flushed, "the tables after undoing a call");
  tables.addType(9);
  tables.undoAll();
  equal(dump(tables), flushed, "the tables after undoing every call since the flush");
});

check("a handler value written twice takes two tokens, and the handle answers to the last", () => {
  const tables = new Journaled();
  const handle = tables.hold("h");
  equal([tables.sendHandler(handle), tables.sendHandler(handle)], [0, 1], "the tokens");
  equal(tables.tokenOf(handle), 1, "the handle's token");
  equal([tables.handler(0) ?? null, tables.handler(1)], [null, "h"], "the handlers by token");
});

// nx_value_stream::alloc
check("a single node takes the lowest free id", () => {
  const runs = new NodeRuns();
  for (let expected = 0; expected < 10; expected += 1) {
    equal(runs.allocate(1), expected, "a fresh id");
  }
  runs.release(7, 1);
  runs.release(4, 1);
  equal([runs.allocate(1), runs.allocate(1), runs.allocate(1)], [4, 7, 10], "the ids taken");
});

check("an instance reuses a freed run of its own length", () => {
  const runs = new NodeRuns();
  for (let index = 0; index < 12; index += 1) {
    runs.allocate(1);
  }
  equal(runs.allocate(3), 12, "the run of three");
  for (let index = 15; index < 41; index += 1) {
    runs.allocate(1);
  }
  equal(runs.nextFresh, 41, "the next fresh id");
  runs.release(12, 3);
  runs.release(20, 1);
  equal([runs.allocate(3), runs.allocate(4), runs.allocate(1)], [12, 41, 20], "the runs taken");
  const copy = runs.clone();
  copy.release(0, 1);
  equal([runs.allocate(1), copy.allocate(1)], [45, 0], "a clone shares nothing");
});

if (failures > 0) {
  console.log(`${failures} check(s) failed`);
  process.exit(1);
}
