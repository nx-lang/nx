/**
 * The append shortcut of a keyed loop's rerun (`appendRows` in `flush.ts`, design D2 of
 * `speed-up-lean-rows`), against the general path. Each case runs twice through the metered entry:
 * once with the shortcut on and `shortcutCheck` on, so that every appended rerun is also held to the
 * general path's plan, and once with the shortcut off (`$session.setAppendShortcut(false)`). The
 * batches, the fuel, the meter reports, the failures and the session's state after each step must
 * be the same, and the run with the shortcut must have taken it as often as the case says, or not
 * at all where the general path must be taken. The session scripts (`session-shortcuts.test.mjs`)
 * hold the shortcut to Rust's goldens; these cases reach what no script does.
 */
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { HostMirror, encodeDispatch } from "@nx-lang/value-stream";

import { prepareNxIrProgram } from "../dist/src/index.js";
import { $session, startSession } from "../dist/src/session/metered.js";
import { failureOf, handlersOf, nodesWithField } from "./session-runner.mjs";

const repoRoot = resolve(fileURLToPath(new URL(".", import.meta.url)), "../../..");
const shortcut = $session.shortcutCheck;

let failures = 0;
let passed = 0;
function check(label, run) {
  try {
    run();
    passed += 1;
    console.log(`ok - ${label}`);
  } catch (error) {
    failures += 1;
    console.log(`not ok - ${label}\n  ${String(error?.stack ?? error).split("\n").slice(0, 8).join("\n  ")}`);
  }
}

const stable = (value) => JSON.stringify(value, (_, held) => (typeof held === "bigint" ? `${held}n` : held));

function equal(found, wanted, what) {
  const [left, right] = [stable(found), stable(wanted)];
  if (left !== right) {
    throw new Error(`${what}: found ${left?.slice(0, 600)}, expected ${right?.slice(0, 600)}`);
  }
}

/** The image the compiler emits for `source`, prepared. */
function programOf(source) {
  const dir = mkdtempSync(join(tmpdir(), "nx-append-"));
  try {
    const path = join(dir, "test.nx");
    writeFileSync(path, source);
    const result = spawnSync("cargo", ["run", "-q", "--locked", "-p", "nx-cli", "--", "codegen", path, "--target", "nx-ir", "--output", join(dir, "ir")], {
      cwd: repoRoot, encoding: "utf8",
    });
    if (result.status !== 0) {
      throw new Error(`the compiler refused the source:\n${result.stdout}\n${result.stderr}`);
    }
    return prepareNxIrProgram(new Uint8Array(readFileSync(join(dir, "ir", "test.nxir"))));
  } finally {
    rmSync(dir, { force: true, recursive: true });
  }
}

const COMMON = `
abstract external component <Node />
external component <Label extends Node text:string />
external component <Button extends Node label:string emits { Tapped { } } />
external component <Panel extends Node title:string content children?:Node+ />
external component <List extends Node TItem:type ItemsSource?:TItem+ ItemTemplate?:<function Item:TItem Index:int />: Node />

type Row = { id:int label:string }
type Table = { rows?:Row+ }
type Pair = { a:int b:int }
type Group = {
  key name

  name: string
  ids?: int+
}
type Shelf = { groups?: Group+ }

let make(first:int, count:int): Row* = { for i in first..(first + count) { <Row id={i} label="row" /> } }
let relabeled(rows?:Row+): Row* = { for row, i in rows { if i == 0 { <Row id={row.id} label="changed" /> } else { row } } }

component <Flat count:int /> = { for i in 0..count key i { <b>{i}</b> } }
component <Bare count:int /> = { for i in 0..count key i { if i < 0 { <b /> } } }
component <ByRecord count:int /> = { for i in 0..count key <Pair a={i} b={i} /> { <b>{i}</b> } }
component <Keys ks?:int+ /> = { for k in ks key k { <b>{k}</b> } }

let <GroupRow Item:Group Index:int />: Node =
  <Panel title={Item.name}>{for id in Item.ids key id { if id < 0 { <Label text="never" /> } }}</Panel>

let <FullRow Item:Group Index:int />: Node =
  <Panel title={Item.name}>{for id in Item.ids key id { <Label text={"id " + id} /> }}</Panel>

component <FullGroups extends Node /> = {
  state { shelf:Shelf = <Shelf groups={<Group name="g1" ids={1 2} /> <Group name="g2" ids={3} />} /> }
  <Panel title="groups">
    <Button label="Grow" onTapped=<State.Update shelf=<Shelf groups={for g, i in shelf.groups { if i == 0 { <Group name={g.name} ids={g.ids 10 11} /> } else { g } }} /> /> />
    <List TItem=Group ItemsSource={shelf.groups} ItemTemplate={FullRow} />
  </Panel>
}

component <Groups extends Node /> = {
  state { shelf:Shelf = <Shelf groups={<Group name="g1" ids={1 2} /> <Group name="g2" ids={3} />} /> }
  <Panel title="groups">
    <Button label="Grow" onTapped=<State.Update shelf=<Shelf groups={for g, i in shelf.groups { if i == 0 { <Group name={g.name} ids={g.ids 10 11} /> } else { g } }} /> /> />
    <List TItem=Group ItemsSource={shelf.groups} ItemTemplate={GroupRow} />
  </Panel>
}
`;

/** `Page`'s handlers, in document order. */
const [APPEND, CHANGE, REPEAT_OLD, REPEAT_NEW, FAIL] = [0, 1, 2, 3, 4];
const page = (label) => `
component <Listing rows?:Row+ /> = { <ul>{for row in rows key row.id { <li>{row.label}</li> }}</ul> }

component <Page /> = {
  state { table:Table = <Table rows={make(1, 2)} /> total:int = 2 }
  <div>
    <Button label="Append" onTapped=<State.Update table=<Table rows={table.rows make(total + 1, 2)} /> total={total + 2} /> />
    <Button label="Change" onTapped=<State.Update table=<Table rows={relabeled(table.rows) make(total + 1, 2)} /> total={total + 2} /> />
    <Button label="RepeatOld" onTapped=<State.Update table=<Table rows={table.rows make(total, 2)} /> /> />
    <Button label="RepeatNew" onTapped=<State.Update table=<Table rows={table.rows make(total + 1, 1) make(total + 1, 1)} /> /> />
    <Button label="Fail" onTapped=<State.Update table=<Table rows={table.rows make(0, 1)} /> /> />
    <ul>{for row in table.rows key row.id { <li>{row.label}{" ${label} " + 10 / row.id}</li> }}</ul>
    <ol>{for row in table.rows key row.id { if row.id < 0 { <li /> } }}</ol>
    <Listing rows={table.rows} />
  </div>
}
`;

const program = programOf(COMMON + page("v1"));
const edited = programOf(COMMON + page("v2"));

const hex = (bytes) => (bytes === undefined ? undefined : Buffer.from(bytes).toString("hex"));

/** A step: what the host does, as a function of the session and the mirror it applies batches to. */
const tap = (handler) => (session, mirror) => {
  const tokens = handlersOf(mirror);
  const action = { kind: "record", type: mirror.types.findIndex((type) => type.name === "Button.Tapped"), fields: [] };
  session.dispatch(encodeDispatch({ epoch: mirror.epoch, sequence: session.nextDispatchSequence, dispatches: [{ token: tokens[handler], value: action }] }));
  return session.flush();
};
const setArguments = (values) => (session) => {
  session.setArguments(values);
  return session.flush();
};
const undo = () => (session) => {
  session.undoFlush();
  return session.reset();
};
const reload = (into) => Object.assign((session) => session.reload(into).batch, { fresh: true });
const realize = (index) => (session, mirror) => {
  session.realizeItem({ node: nodesWithField(mirror, "ItemTemplate")[0], template: "ItemTemplate", items: "ItemsSource", item: "Item", index, indexParam: "Index" });
  return session.flush();
};

/**
 * Runs `steps` on a session of `root`, once with the shortcut on and checked and once with it off,
 * and compares what each step wrote, charged and failed with, and the session it left. Returns the
 * appended reruns onto held rows, and those that inserted no item, of the run with the shortcut.
 */
function both(into, root, args, steps, options = {}) {
  const runs = [true, false].map((on) => {
    $session.setAppendShortcut(on);
    shortcut.on = on;
    const [appended, empty] = [shortcut.appended, shortcut.appendedEmpty];
    try {
      const session = startSession(into, { root, arguments: args, ...options });
      let mirror = new HostMirror();
      mirror.apply(session.firstBatch);
      const record = [{ batch: hex(session.firstBatch), fuel: session.fuelSpent, meter: $session.takeMeterReport(session) }];
      for (const step of steps) {
        let batch;
        let failed;
        try {
          batch = step(session, mirror);
        } catch (error) {
          failed = failureOf(error);
        }
        if (batch !== undefined) {
          if (step.fresh) {
            // A reload's batch is a reset frame, which a mirror of its own reads.
            mirror = new HostMirror();
          }
          mirror.apply(batch);
        }
        record.push({ batch: hex(batch), failed, fuel: session.fuelSpent, meter: $session.takeMeterReport(session), state: stable($session.dump(session)) });
      }
      return { record, appended: shortcut.appended - appended, empty: shortcut.appendedEmpty - empty };
    } finally {
      $session.setAppendShortcut(true);
      shortcut.on = false;
    }
  });
  runs[0].record.forEach((step, index) => {
    for (const what of ["batch", "failed", "fuel", "meter", "state"]) {
      equal(step[what], runs[1].record[index][what], `step ${index}'s ${what}, with the shortcut and without`);
    }
  });
  return { appended: runs[0].appended, empty: runs[0].empty, record: runs[0].record };
}

check("an append of plain keys in a hole, in rows that hold no items, and under a level", () => {
  // Each tap appends two rows to three keyed lists: `ul`'s rows hold items, `ol`'s hold none, and
  // `Listing`'s list is under the level `Listing` folds into.
  const { appended, empty, record } = both(program, "Page", {}, [tap(APPEND), tap(APPEND)]);
  equal([appended, empty], [6, 2], "the appended reruns onto held rows, and those that inserted no item");
  equal(record.every((step) => step.failed === undefined), true, "no step failed");
});

check("an append that also changes an old row's item", () => {
  const { appended, record } = both(program, "Page", {}, [tap(CHANGE)]);
  equal(appended, 3, "the appended reruns");
  equal(record[1].batch !== undefined, true, "the flush wrote a batch");
});

check("a key that repeats an old key, and one that repeats among the new keys, fail with no op", () => {
  const { appended, record } = both(program, "Page", {}, [tap(REPEAT_OLD), tap(REPEAT_NEW), tap(APPEND)]);
  equal(record[1].failed?.code, "nx-ir-duplicate-key", "a new key that an old row holds");
  equal(record[2].failed?.code, "nx-ir-duplicate-key", "two new rows of one key");
  equal([record[1].batch, record[2].batch], [undefined, undefined], "the failed flushes' batches");
  equal(appended, 3, "only the append after them took the shortcut");
});

check("a new row whose build fails fails at the same point, with the same fuel, meter and session", () => {
  const { record } = both(program, "Page", {}, [tap(FAIL), tap(APPEND)]);
  equal(record[1].failed !== undefined, true, "the flush failed");
  equal(record[2].failed, undefined, "the next append is written");
});

check("an undone append, then the same append again", () => {
  const { appended, record } = both(program, "Page", {}, [tap(APPEND), undo(), tap(APPEND)], { keepUndo: true });
  equal(appended, 6, "both appends took the shortcut");
  equal(record.every((step) => step.failed === undefined), true, "no step failed");
});

check("a reload whose build appends", () => {
  // The reload's build reruns the loops over the edited program: its rows are the ones held, and
  // the taps after it append.
  const { appended } = both(program, "Page", {}, [tap(APPEND), reload(edited), tap(APPEND)]);
  equal(appended >= 6, true, `the appended reruns (${appended})`);
});

check("an append at the root, onto no rows and onto rows, of rows with items and with none", () => {
  const flat = both(program, "Flat", { count: 0 }, [setArguments({ count: 3 }), setArguments({ count: 5 }), setArguments({ count: 4 })]);
  equal([flat.appended, flat.empty], [1, 0], "Flat: onto held rows, and inserting none (the first is onto no rows)");
  const bare = both(program, "Bare", { count: 2 }, [setArguments({ count: 5 }), setArguments({ count: 9 })]);
  equal([bare.appended, bare.empty], [2, 2], "Bare: onto held rows, and inserting none");
});

check("record keys and a -0 key take the general path", () => {
  equal(both(program, "ByRecord", { count: 2 }, [setArguments({ count: 4 })]).appended, 0, "record keys");
  // A row that holds the key 0 and is given -0: `sameKey` holds them apart, so the general path
  // matches the row by its key and writes the new one.
  equal(both(program, "Keys", { ks: [0, 1] }, [setArguments({ ks: [-0, 1, 2] })]).appended, 0, "a -0 key");
  equal(both(program, "Keys", { ks: [0, 1] }, [setArguments({ ks: [0, 1, 2] })]).appended, 1, "the same rows with a 0 key");
});

check("an append of rows that hold no items under a realized item", () => {
  const { appended, empty } = both(program, "Groups", {}, [realize(0), tap(0)]);
  equal([appended, empty], [1, 1], "the realized item's loop, onto held rows and inserting none");
});

check("an append of rows that hold items under a realized item", () => {
  // The item's content is written whole after the flush visits it: the shortcut marks it dirty
  // through `changedAt`, as the general path does (design D2, step 4; review RF17).
  const { appended, empty, record } = both(program, "FullGroups", {}, [realize(0), tap(0)]);
  equal([appended, empty], [1, 0], "the realized item's loop, onto held rows and inserting none");
  equal(record.slice(1).every((step) => step.failed === undefined && step.batch !== undefined), true, "each step wrote a batch");
  // The item's content is written again, with the labels of the new rows.
  equal(record[2].batch.includes(Buffer.from("id 11").toString("hex")), true, "the append's batch holds the new rows' labels");
});

console.log(`# append shortcut: ${passed} of ${passed + failures} cases`);
if (failures > 0) {
  process.exit(1);
}
