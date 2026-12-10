/**
 * The session's API, its sink path and its rollback (add-typescript-session part B1): what the
 * session scripts do not pin. The Rust session's own tests that this runtime ports are here, each
 * named by the Rust test it follows; the change's design lists the ones left out, and why.
 */
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { setFlagsFromString } from "node:v8";
import { runInNewContext } from "node:vm";

import { HostMirror, decodeBatch, encodeDispatch } from "@nx-lang/value-stream";

import { linkNxIrProgram, prepareNxIrModule } from "../dist/src/index.js";
import * as guarded from "../dist/src/session/index.js";
import { $session, startSession } from "../dist/src/session/metered.js";
import { commit } from "../dist/src/session/commit.js";
import { Journaled } from "../dist/src/session/journal.js";
import * as identity from "../dist/src/session/identity.js";

const testRoot = fileURLToPath(new URL(".", import.meta.url));
const corpusRoot = resolve(testRoot, "../../../specs/ir-conformance");
const scriptsRoot = resolve(testRoot, "../../../specs/value-stream/runtime");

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

function assert(condition, message) {
  if (!condition) {
    throw new Error(message);
  }
}

const stable = (value) => JSON.stringify(value, (_, held) => (typeof held === "bigint" ? `${held}n` : held));

function equal(found, wanted, what = "the value") {
  const [left, right] = [stable(found), stable(wanted)];
  if (left !== right) {
    throw new Error(`${what}: found ${left?.slice(0, 600)}, expected ${right?.slice(0, 600)}`);
  }
}

/** The first diagnostic of what `run` throws. */
function failure(run) {
  try {
    run();
  } catch (error) {
    if (error?.diagnostics === undefined) {
      throw error;
    }
    return error.diagnostics[0];
  }
  throw new Error("the call did not fail");
}

const codeOf = (run) => failure(run).code;

const programs = new Map();
function program(name, entry = "main.nx") {
  let modules = programs.get(name);
  if (modules === undefined) {
    const dir = join(corpusRoot, name, "expected");
    modules = new Map();
    for (const file of readdirSync(dir)) {
      if (file.endsWith(".nxir") && !file.endsWith(".stripped.nxir")) {
        const module = prepareNxIrModule(new Uint8Array(readFileSync(join(dir, file))));
        modules.set(module.identity, module);
      }
    }
    programs.set(name, modules);
  }
  return linkNxIrProgram(modules.get(entry), { resolve: (identity) => modules.get(identity) });
}

/** The token of each handler value a mirror holds, in document order, as Rust's `HostMirror::handlers` lists them. */
function handlersOf(mirror) {
  const tokens = [];
  tokens.actions = [];
  const walk = (value) => {
    switch (value.k) {
      case "node": {
        const node = mirror.node(value.key);
        const inner = node.type === null
          ? [...node.named.entries()].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))
          : [...node.fields.entries()].sort((a, b) => a[0] - b[0]);
        inner.forEach(([, held]) => walk(held));
        return;
      }
      case "list":
        value.items.forEach(walk);
        return;
      case "record":
        value.fields.forEach(([, held]) => walk(held));
        return;
      case "open":
        value.entries.forEach(([, held]) => walk(held));
        return;
      case "handler":
        tokens.push(value.token);
        tokens.actions.push(value.action);
        return;
      default:
    }
  };
  if (mirror.root !== null) {
    walk(mirror.root);
  }
  return tokens;
}

const TAPPED = { $type: "Button.Tapped" };

/** A session over a corpus root with the mirror of its output. */
function open(name, root, args = {}, more = {}) {
  const session = startSession(program(name), { root, arguments: args, ...more });
  const mirror = new HostMirror();
  mirror.apply(session.firstBatch);
  return { session, mirror };
}

/** A dispatch batch that taps the `index`-th handler of the mirror's value. */
function tap(session, mirror, index, sequence = session.nextDispatchSequence, epoch = mirror.epoch) {
  const handlers = handlersOf(mirror);
  return encodeDispatch({ epoch, sequence, dispatches: [{ token: handlers[index], value: { kind: "record", type: handlers.actions[index], fields: [] } }] });
}

function flushInto(session, mirror) {
  const batch = session.flush();
  if (batch !== undefined) {
    mirror.apply(batch);
  }
  return batch;
}

const hex = (bytes) => (bytes === undefined ? undefined : Buffer.from(bytes).toString("hex"));
const dump = (session) => stable($session.dump(session));
const tables = (session) => stable($session.dump(session).tables);

/** A mirror that holds what `mirror` holds: the batches applied again. */
function reads(session, mirror) {
  // The session's reset writes its whole output: a mirror of it reads what the flushed one reads.
  const model = new HostMirror();
  model.apply($session.clone(session).reset());
  equal(mirror.readTagged(), model.readTagged(), "the mirror against the session's own output");
}

// ------------------------------------------------------------------------------------ the sink

/** A sink that records each call, with the frame's ids in place of keys and handles. */
function recordingSink(log = [], failAt = { op: undefined }) {
  let frame;
  let calls;
  const value = (held) => {
    switch (held.tag) {
      case "case":
        return { tag: "case", type: frame.typeId(held.type), index: held.index };
      case "list":
        return { tag: "list", items: held.items.map(value) };
      case "record":
        return { tag: "record", type: frame.typeId(held.type), fields: held.fields.map(([field, inner]) => [field, value(inner)]) };
      case "open":
        return { tag: "open", entries: held.entries.map(([name, inner]) => [name, value(inner)]) };
      case "handler":
        return { tag: "handler", token: frame.token(held.handle), action: frame.typeId(held.action) };
      default:
        return held;
    }
  };
  const note = (op) => {
    if (failAt.op !== undefined && op.op === failAt.op) {
      failAt.op = undefined;
      throw new Error("the sink fails");
    }
    calls.push(op);
  };
  return {
    takesItems: true,
    begin(given) {
      frame = given;
      calls = [];
      log.push({ begin: { epoch: given.epoch, sequence: given.sequence, reset: given.reset }, types: [], templates: [], ops: calls });
    },
    type: (id, type) => log.at(-1).types.push(type.id === id ? id : `type ${id} told as ${type.id}`),
    template: (id, template) => log.at(-1).templates.push(template.id === id ? id : `template ${id} told as ${template.id}`),
    root: (held) => note({ op: "root", value: value(held) }),
    create: (node, type, fields) => note({ op: "create", node, type, fields: fields.map(([field, held]) => [field, value(held)]) }),
    createOpen: (node, entries) => note({ op: "createOpen", node, entries: entries.map(([name, held]) => [name, value(held)]) }),
    instance: (base, template, values) => note({ op: "instance", base, template, values: values.map(value) }),
    set: (node, field, held) => note({ op: "set", node, field, value: value(held) }),
    listSplice: (node, field, position, remove, values) => note({ op: "listSplice", node, field, position, remove, values: values.map(value) }),
    listSet: (node, field, position, held) => note({ op: "listSet", node, field, position, value: value(held) }),
    listMove: (node, field, from, to) => note({ op: "listMove", node, field, from, to }),
    itemRealize: (item, node, field, index, held) => note({ op: "itemRealize", item, node, field, index, value: value(held) }),
    itemIndex: (item, index) => note({ op: "itemIndex", item, index }),
    itemRelease: (item) => note({ op: "itemRelease", item }),
    free: (node) => note({ op: "free", node }),
    end: () => log.at(-1),
  };
}

/** The ops of a decoded batch in the sink's form: strings as text. The batch's string frees are the byte path's alone. */
function batchOps(batch, strings) {
  batch.strings.strings.forEach((text, index) => {
    strings[batch.strings.firstId + index] = text;
  });
  const value = (held) => {
    switch (held.tag) {
      case "string":
        return { tag: "string", value: strings[held.id] };
      case "list":
        return { tag: "list", items: held.items.map(value) };
      case "record":
        return { tag: "record", type: held.type, fields: held.fields.map(([field, inner]) => [field, value(inner)]) };
      case "open":
        return { tag: "open", entries: held.entries.map(([name, inner]) => [strings[name], value(inner)]) };
      case "handler":
        return { tag: "handler", token: held.token, action: held.action };
      case "function":
        return { tag: "function", module: strings[held.module], name: strings[held.name] };
      default:
        return held;
    }
  };
  const ops = batch.ops.map((op) => {
    switch (op.op) {
      case "root":
      case "set":
      case "listSet":
      case "itemRealize":
        return { ...op, value: value(op.value) };
      case "create":
        return op.type === null
          ? { op: "createOpen", node: op.node, entries: op.fields.map(([name, held]) => [strings[name], value(held)]) }
          : { op: "create", node: op.node, type: op.type, fields: op.fields.map(([field, held]) => [field, value(held)]) };
      case "instance":
      case "listSplice":
        return { ...op, values: op.values.map(value) };
      default:
        return op;
    }
  });
  return ops;
}

/** An op with its members in one order, so two forms of it compare. */
const ordered = (op) => stable(Object.fromEntries(Object.entries(op).sort(([a], [b]) => (a < b ? -1 : 1))));

const cutSteps = ["realizeItem", "releaseItem", "undoFlush", "reload"];

check("a recording sink sees the ops of the byte batches, in order, with the same ids, for the same fuel", () => {
  let scripts = 0;
  let outputs = 0;
  for (const name of readdirSync(scriptsRoot).sort()) {
    if (name === "probes") {
      continue;
    }
    for (const file of readdirSync(join(scriptsRoot, name)).sort()) {
      if (!file.endsWith(".json") || file.endsWith(".expected.json")) {
        continue;
      }
      const script = JSON.parse(readFileSync(join(scriptsRoot, name, file), "utf8"));
      const at = `${name}/${file}`;
      const options = { root: script.root, arguments: script.arguments ?? {}, environment: script.environment ?? {}, limits: script.options ?? {} };
      const linked = program(script.program, script.module);
      const strings = [];
      const mirror = { held: new HostMirror() };
      // What a call wrote on each path: the same ops, the same types and templates told, the same fuel.
      const same = (where, bytes, told, both) => {
        const decoded = bytes === undefined ? undefined : decodeBatch(bytes);
        if (decoded !== undefined) {
          mirror.held.apply(bytes);
        }
        const wanted = decoded === undefined ? [] : batchOps(decoded, strings);
        const found = told?.ops ?? [];
        equal(found.map(ordered), wanted.map(ordered), `${where}: the ops`);
        if (decoded !== undefined && told !== undefined) {
          equal(told.types, decoded.types.map((type) => type.id), `${where}: the types told`);
          equal(told.templates, decoded.templates.map((template) => template.id), `${where}: the templates told`);
          equal(
            [told.begin.epoch, told.begin.sequence, told.begin.reset], [decoded.header.epoch, decoded.header.sequence, decoded.header.reset],
            `${where}: the frame, its sequence included`,
          );
        }
        if (decoded !== undefined && told === undefined) {
          // A batch that holds string frees alone: the sink is told nothing, and the call takes its sequence number all the same.
          equal([decoded.ops.length, decoded.frees.length > 0], [0, true], `${where}: a batch the sink was told nothing of`);
        }
        equal(both[1].fuelSpent, both[0].fuelSpent, `${where}: the fuel`);
        // The sequence the next output takes, and the string table with its counts and ids, are the same on both paths.
        const held = both.map((session) => $session.dump(session));
        equal(held[1].now.live.sequence, held[0].now.live.sequence, `${where}: the sequence the next output takes`);
        equal(held[1].tables.strings, held[0].tables.strings, `${where}: the string table`);
        equal(both[1].takeMeterReport().flushes.map((flush) => flush.ops), both[0].takeMeterReport().flushes.map((flush) => flush.ops), `${where}: the ops the meter reports`);
        outputs += 1;
      };
      const outcome = (run) => {
        try {
          return { value: run() };
        } catch (error) {
          if (error?.diagnostics === undefined) {
            throw error;
          }
          return { failure: `${error.diagnostics[0].code}:${error.diagnostics[0].limit?.name ?? ""}` };
        }
      };
      const starts = [outcome(() => startSession(linked, options)), outcome(() => startSession(linked, { ...options, sink: recordingSink() }))];
      scripts += 1;
      if (starts[0].failure === "nx-ir-resource-limit:maxBatchCells") {
        // No host receives a batch from a sink's session, so the limit does not bind it.
        assert(starts[1].failure === undefined, `${at}: the sink's session is bound by maxBatchCells`);
        continue;
      }
      equal(starts[1].failure, starts[0].failure, `${at}: the start's outcome`);
      if (starts[0].failure !== undefined) {
        continue;
      }
      const both = [starts[0].value, starts[1].value];
      same(`${at} start`, both[0].firstBatch, both[1].firstBatch, both);
      for (const [index, step] of script.steps.entries()) {
        const kind = Object.keys(step).find((key) => key !== "epoch");
        if (cutSteps.includes(kind)) {
          break;
        }
        const where = `${at} step ${index} (${kind})`;
        const tokens = handlersOf(mirror.held);
        const results = both.map((session) => outcome(() => {
          switch (kind) {
            case "setArguments":
              return session.setArguments(step.setArguments);
            case "setEnvironment":
              return session.setEnvironment(step.setEnvironment);
            case "dispatch": {
              if (step.epoch !== undefined) {
                return undefined;
              }
              const actions = step.dispatch.map((dispatch) => ({ token: dispatch.token ?? tokens[dispatch.handler], action: hostValue(dispatch.action) }));
              return session.dispatchActions(actions);
            }
            case "flush":
              return session.flush();
            case "reset":
              return session.reset();
            default:
              throw new Error(`${where}: no such step`);
          }
        }));
        if (results[0].failure === "nx-ir-resource-limit:maxBatchCells") {
          // The sessions part here: the byte path's went back to its last flush.
          break;
        }
        equal(results[1].failure, results[0].failure, `${where}: the outcome`);
        if (results[0].failure !== undefined) {
          continue;
        }
        if (kind === "dispatch") {
          equal(results[1].value, results[0].value, `${where}: the dispatch's outcome`);
        } else if (kind === "flush" || kind === "reset") {
          if (kind === "reset") {
            mirror.held = new HostMirror();
            strings.length = 0;
          }
          same(where, results[0].value, results[1].value, both);
        }
      }
    }
  }
  assert(scripts >= 70 && outputs >= 200, `only ${scripts} scripts and ${outputs} outputs were compared`);
  // No script has a call whose batch holds string frees alone; the check below pins one at the commit.
});

check("a call whose batch holds string frees alone takes a sequence number on both paths (RF53)", () => {
  const header = { reset: false, epoch: 0, sequence: 1 };
  const outcomes = [true, false].map((asBytes) => {
    const sent = new Journaled();
    // A live value holds "gone", and a first call sends it.
    sent.holdString("gone");
    const first = commit({}, sent, [{ op: "root", value: { tag: "string", value: "gone" } }], { ...header, sequence: 0 }, asBytes);
    assert(first.says, "the first call says something");
    // The value is dropped by a call that writes no op: the byte path's batch frees the string.
    sent.releaseString("gone");
    const freed = commit({}, sent, [], header, asBytes);
    const nothing = commit({}, sent, [], header, asBytes);
    if (asBytes) {
      const decoded = decodeBatch(freed.batch);
      equal([decoded.ops.length, decoded.frees, decoded.header.sequence], [0, [[0, 1]], 1], "the batch of frees alone");
    } else {
      equal(freed.batch, undefined, "a sink's commit writes no bytes");
    }
    return { says: [first.says, freed.says, nothing.says], tables: Journaled.internals.dump(sent, () => null) };
  });
  equal(outcomes[0].says, [true, true, false], "the byte path");
  equal(outcomes[1], outcomes[0], "the sink's commit says what the byte path's does, over the same string table");
});

/** A script's action as the canonical host value `dispatchActions` takes. */
function hostValue(json) {
  if (typeof json.record === "string") {
    return { $type: json.record, ...Object.fromEntries(Object.entries(json.fields ?? {}).map(([field, value]) => [field, hostValue(value)])) };
  }
  const [key, value] = Object.entries(json)[0];
  switch (key) {
    case "empty":
      return [];
    case "int":
      return Number(value);
    case "float": {
      const view = new DataView(new ArrayBuffer(8));
      view.setBigUint64(0, BigInt(`0x${value}`));
      return view.getFloat64(0);
    }
    case "list":
      return value.map(hostValue);
    case "open":
      return Object.fromEntries(Object.entries(value).map(([name, inner]) => [name, hostValue(inner)]));
    default:
      return value;
  }
}

check("a call that fails writes nothing to the sink, and fails alike on both paths", () => {
  const log = [];
  const sunk = startSession(program("session-updates"), { root: "Toggle", sink: recordingSink(log) });
  const { session: bytes, mirror } = open("session-updates", "Toggle");
  equal(log.length, 1, "the start's output");
  const tokens = handlersOf(mirror);
  for (const session of [bytes, sunk]) {
    session.dispatchActions([{ token: tokens[0], action: TAPPED }]);
    $session.setLimits(session, { maxLiveNodes: 1 });
  }
  const failed = [bytes, sunk].map((session) => failure(() => session.flush()));
  equal(failed[1], failed[0], "the failure of the flush on the two paths");
  equal([failed[0].code, failed[0].limit.name, failed[0].note], ["nx-ir-resource-limit", "maxLiveNodes", "Discarded inputs: dispatch 0."]);
  equal(log.length, 1, "the sink was given nothing of the failed flush");
  // The byte path alone is bound by `maxBatchCells`: no host receives a batch from a sink's session.
  for (const session of [bytes, sunk]) {
    $session.setLimits(session, { maxLiveNodes: 100000, maxBatchCells: 1 });
    session.dispatchActions([{ token: tokens[0], action: TAPPED }]);
  }
  equal(failure(() => bytes.flush()).limit.name, "maxBatchCells");
  assert(sunk.flush() !== undefined && log.length === 2, "the sink's session flushes under maxBatchCells");
});

check("the commit refuses what the wire cannot carry on both paths, before any sink is told", () => {
  // An op log no linked image gives: a create of a type that names itself through its action type.
  const { session } = open("session-updates", "Toggle");
  void session;
  const schema = { get: () => ({ name: "Loop", kind: 0, flags: 0, module: undefined, ns: 0, union: undefined, case: undefined, cases: [], fields: [{ name: "f", valueKind: 0, occurrence: 0, flags: 0, action: 7 }] }) };
  const outcomes = [true, false].map((asBytes) => {
    const sent = {
      typeId: () => undefined, addType: () => 0, stringId: () => [0, true], nextString: 0, freeStrings: () => [], freeReleased: () => undefined,
      templateId: () => undefined, addTemplate: () => 0, sendHandler: () => 0,
    };
    return codeOf(() => commit(schema, sent, [{ op: "create", node: 0, type: 7, fields: [] }], { reset: false, epoch: 0, sequence: 0 }, asBytes));
  });
  equal(outcomes, ["nx-ir-templates", "nx-ir-templates"]);
});

check("a sink that throws breaks the session until reset", () => {
  const log = [];
  const failAt = { op: undefined };
  const session = startSession(program("session-updates"), { root: "Toggle", sink: recordingSink(log, failAt) });
  const { mirror } = open("session-updates", "Toggle");
  const tokens = handlersOf(mirror);
  session.dispatchActions([{ token: tokens[0], action: TAPPED }]);
  failAt.op = "set";
  const thrown = failure(() => session.flush());
  equal(thrown.code, "nx-session-sink");
  equal(thrown.note, "the sink fails", "the note is the sink's message");
  for (const [name, call] of Object.entries({
    flush: () => session.flush(),
    dispatch: () => session.dispatch(new Uint8Array(0)),
    dispatchActions: () => session.dispatchActions([]),
    setArguments: () => session.setArguments({}),
    setEnvironment: () => session.setEnvironment({}),
    nextDispatchSequence: () => session.nextDispatchSequence,
    liveNodes: () => session.liveNodes,
    fuelSpent: () => session.fuelSpent,
    itemFailures: () => session.itemFailures(),
  })) {
    equal(codeOf(call), "nx-session-sink", `${name} on a broken session`);
  }
  // The flush itself succeeded: the reset writes the output the session holds, the tap included.
  const again = session.reset();
  equal([again.begin.reset, again.begin.epoch, again.begin.sequence], [true, 1, 0], "the reset's frame");
  const whole = startSession(program("session-updates"), { root: "Toggle", sink: recordingSink() });
  whole.dispatchActions([{ token: tokens[0], action: TAPPED }]);
  whole.flush();
  equal(again.ops.map(ordered), whole.reset().ops.map(ordered), "the reset's ops against a session whose sink did not throw");
  equal(session.nextDispatchSequence, 0, "the session is mended");
  // A broken session may be disposed.
  failAt.op = "root";
  equal(codeOf(() => session.reset()), "nx-session-sink");
  session.dispose();
  equal(codeOf(() => session.reset()), "nx-session-disposed");
});

// ------------------------------------------------------------------------------------- the API

check("startSession checks its options, and a disposed session refuses every call", () => {
  const linked = program("session-updates");
  equal(codeOf(() => startSession(linked, { root: "Toggle", keepUndo: true, sink: recordingSink() })), "nx-ir-options");
  equal(codeOf(() => startSession(linked, { root: "Toggle", limits: { maxStackBytes: -1 } })), "nx-ir-options");
  equal(codeOf(() => startSession(linked, { root: "Toggle", limits: { maxFuel: 1.5 } })), "nx-ir-options");
  // `maxStackBytes` is checked and then ignored: this runtime has no stack budget.
  const small = startSession(linked, { root: "Toggle", limits: { maxStackBytes: 1 } });
  const { session } = open("session-updates", "Toggle");
  equal(hex(small.firstBatch), hex(session.firstBatch), "the first batch under a stack budget of one byte");
  equal(failure(() => startSession(linked, { root: "Toggle", limits: { maxFuel: 1 } })).limit.name, "maxFuel");
  assert(typeof session.takeMeterReport === "function", "the metered build's session has no takeMeterReport");
  const plain = guarded.startSession(linked, { root: "Toggle" });
  assert(plain.takeMeterReport === undefined, "the guarded build's session has a takeMeterReport");
  equal(Object.keys(guarded.$session).sort(), ["bodies", "metered", "render"], "the guarded build's $session");
  equal(hex(plain.firstBatch), hex(session.firstBatch), "the guarded build's first batch");
  session.dispose();
  session.dispose();
  session[Symbol.dispose]();
  for (const [name, call] of Object.entries({
    firstBatch: () => session.firstBatch,
    flush: () => session.flush(),
    reset: () => session.reset(),
    dispatch: () => session.dispatch(new Uint8Array(0)),
    dispatchActions: () => session.dispatchActions([]),
    setArguments: () => session.setArguments({}),
    setEnvironment: () => session.setEnvironment({}),
    realizeItem: () => session.realizeItem({ node: 0, template: "t", items: "i", index: 0, item: "x" }),
    releaseItem: () => session.releaseItem(0),
    itemFailures: () => session.itemFailures(),
    undoFlush: () => session.undoFlush(),
    nextDispatchSequence: () => session.nextDispatchSequence,
    liveNodes: () => session.liveNodes,
    fuelSpent: () => session.fuelSpent,
    takeMeterReport: () => session.takeMeterReport(),
  })) {
    equal(codeOf(call), "nx-session-disposed", `${name} on a disposed session`);
  }
  // What a test reads of a session is refused the same.
  for (const name of ["dump", "clone", "liveItems", "identity"]) {
    equal(codeOf(() => $session[name](session)), "nx-session-disposed", `$session.${name} of a disposed session`);
  }
  equal(codeOf(() => $session.setLimits(session, {})), "nx-session-disposed", "$session.setLimits of a disposed session");
  // No session is a program: neither build copies one it is given (RF54).
  for (const build of [guarded.startSession, startSession]) {
    equal(codeOf(() => build(plain, { root: "anything", keepUndo: true, limits: "junk" })), "nx-ir-options", "startSession over a session");
    equal(codeOf(() => build(undefined, { root: "Toggle" })), "nx-ir-options", "startSession over nothing");
  }
});

// A weak reference keeps its target until the job that made it ends, so the sessions are made in
// one job and what they hold is looked for in later ones.
{
  setFlagsFromString("--expose-gc");
  const collect = runInNewContext("gc");
  const linked = program("environment-placed-content");
  // What a session holds of what its host gave it: the arguments record, a host record the live
  // tree's cells and items hold, the environment's values, and the sink. Each is reachable from
  // here through the session alone.
  const started = (sunk) => {
    const piece = { $type: "b", held: "by the tree" };
    const args = { piece };
    const sink = sunk ? recordingSink() : undefined;
    const session = startSession(linked, { root: "frame", arguments: args, environment: {}, ...(sunk ? { sink } : {}) });
    // A later point of the tree, and a pending input, are held too.
    session.setArguments({ piece: { $type: "b", held: "by now" } });
    session.flush();
    const later = { $type: "b", held: "pending" };
    session.setArguments({ piece: later });
    return { session, refs: [new WeakRef(piece), new WeakRef(args), new WeakRef(later), ...(sunk ? [new WeakRef(sink)] : [])] };
  };
  const made = [false, true].map((sunk) => ({ sunk, kept: started(sunk), disposed: started(sunk) }));
  for (const { disposed } of made) {
    disposed.session.dispose();
  }
  await new Promise((done) => setTimeout(done, 0));
  collect();
  check("dispose releases the trees, the tables, the engine, the arguments and the sink (RF55)", () => {
    for (const { sunk, kept, disposed } of made) {
      // A live session's first arguments went with the flush; the pending ones and the sink are the session's.
      assert(kept.refs.slice(2).every((ref) => ref.deref() !== undefined), "a live session holds its pending arguments and its sink");
      assert(disposed.refs.every((ref) => ref.deref() === undefined), `a disposed session ${sunk ? "with a sink " : ""}still holds what it was given`);
      equal(codeOf(() => disposed.session.flush()), "nx-session-disposed");
      disposed.session.dispose();
      kept.session.dispose();
    }
  });
  await new Promise((done) => setTimeout(done, 0));
  collect();
  check("a session disposed later releases what it held as well", () => {
    for (const { kept } of made) {
      assert(kept.refs.every((ref) => ref.deref() === undefined), "the session still holds what it was given");
    }
  });
}


check("a dispatch batch is checked against the session's epoch and sequence, and bytes and actions mix", () => {
  const { session, mirror } = open("session-updates", "Tally");
  const twin = $session.clone(session);
  const tokens = handlersOf(mirror);
  const before = dump(session);
  // A batch that is no dispatch batch, one from a later epoch and one out of sequence change nothing.
  equal(codeOf(() => session.dispatch(new Uint8Array([1, 2, 3]))), "nx-ir-dispatch");
  equal(failure(() => session.dispatch(tap(session, mirror, 0, 0, 1))).message, "A dispatch from epoch 1, after the session's epoch 0.");
  equal(failure(() => session.dispatch(tap(session, mirror, 0, 3))).message, "Expected dispatch sequence 0, received 3.");
  // An action that is not the handler's type, in process and in bytes of a wrong shape.
  const unfit = failure(() => session.dispatchActions([{ token: tokens[0], action: { $type: "Counter.Changed", value: 1 } }]));
  equal([unfit.code, unfit.message], ["nx-ir-dispatch", `Dispatch 0: token ${tokens[0]} takes a Button.Tapped record.`]);
  equal(codeOf(() => session.dispatchActions([{ token: tokens[0], action: () => 1 }])), "nx-ir-dispatch");
  equal(codeOf(() => session.dispatchActions([{ token: -1, action: TAPPED }])), "nx-ir-dispatch");
  equal(codeOf(() => session.dispatchActions("no list")), "nx-ir-dispatch");
  equal(dump(session), before, "the session after the refused batches");
  equal(session.nextDispatchSequence, 0);
  // A byte batch, actions in process, and bytes again: one sequence, and what all-bytes gives.
  const first = session.dispatch(tap(session, mirror, 0));
  equal(session.nextDispatchSequence, 1);
  const second = session.dispatchActions([{ token: tokens[1], action: TAPPED }, { token: tokens[0], action: TAPPED }]);
  equal(session.nextDispatchSequence, 2);
  equal(codeOf(() => session.dispatch(tap(session, mirror, 0, 1))), "nx-ir-dispatch", "a batch that repeats a sequence number");
  session.dispatch(tap(session, mirror, 1));
  equal(session.nextDispatchSequence, 3);
  const type = mirror.types.findIndex((held) => held.name === "Button.Tapped");
  const tapped = { kind: "record", type, fields: [] };
  equal(twin.dispatch(tap(twin, mirror, 0)), first, "the first dispatch");
  equal(twin.dispatch(encodeDispatch({ epoch: 0, sequence: 1, dispatches: [{ token: tokens[1], value: tapped }, { token: tokens[0], value: tapped }] })), second, "the dispatch in process against the same in bytes");
  twin.dispatch(tap(twin, mirror, 1));
  equal(hex(session.flush()), hex(twin.flush()), "the flush after mixed dispatches against the flush after bytes");
  // A token the output does not hold is stale, and its batch still takes its number.
  equal(session.dispatchActions([{ token: 9999, action: TAPPED }]), { effects: [], stale: [9999] });
  equal(session.nextDispatchSequence, 4);
  // After a reset the host's old tokens are another epoch's: every one is stale, and no number is taken.
  const old = tap(session, mirror, 0, 0, 0);
  session.reset();
  equal(session.dispatch(old), { effects: [], stale: [tokens[0]] });
  equal(session.nextDispatchSequence, 0);
});

check("setArguments and setEnvironment are checked at the boundary and cut off what is the same", () => {
  // Rust's `a_call_whose_result_is_discarded_leaves_the_tables`, its arguments half.
  const { session, mirror } = open("session-updates", "sized", { count: 3 });
  session.dispatch(tap(session, mirror, 1));
  const before = tables(session);
  session.setArguments({ count: 3 });
  equal(tables(session), before, "the tables after the same arguments");
  const whole = dump(session);
  assert(failure(() => session.setArguments({ count: "three" })).code.startsWith("nx-ir-"), "arguments of the wrong type are refused");
  assert(failure(() => session.setArguments({})).code.startsWith("nx-ir-"), "arguments without one the root requires are refused");
  assert(failure(() => session.setEnvironment({ nothing: 1 })).code.startsWith("nx-ir-"), "an environment value the program does not declare is refused");
  equal(dump(session), whole, "the session after refused inputs");
  flushInto(session, mirror);
  reads(session, mirror);
  // With nothing but the same values given again there is nothing to flush.
  session.setArguments({ count: 3 });
  session.setEnvironment({});
  equal([session.flush(), session.fuelSpent], [undefined, 0], "a flush after inputs that changed nothing");
  session.setArguments({ count: 4 });
  assert(flushInto(session, mirror) !== undefined, "new arguments write a batch");
  reads(session, mirror);
  const themed = open("session-updates", "Themed");
  themed.session.setEnvironment({ locale: "fr" });
  assert(flushInto(themed.session, themed.mirror) !== undefined, "a new environment writes a batch");
  themed.session.setEnvironment({ locale: "fr" });
  equal(themed.session.flush(), undefined, "the same environment again");
  reads(themed.session, themed.mirror);
});

// ---------------------------------------------------------------- the scenarios of the spec

check("spec: two dispatches and one flush give one batch", () => {
  const { session, mirror } = open("session-updates", "Counter");
  session.dispatch(tap(session, mirror, 0));
  session.dispatch(tap(session, mirror, 0));
  const batch = session.flush();
  assert(batch instanceof Uint8Array, "the flush gives no batch");
  equal(session.flush(), undefined, "a second flush");
  const once = open("session-updates", "Counter");
  once.session.dispatch(tap(once.session, once.mirror, 0));
  flushInto(once.session, once.mirror);
  once.session.dispatch(tap(once.session, once.mirror, 0));
  flushInto(once.session, once.mirror);
  mirror.apply(batch);
  equal(mirror.readTagged(), once.mirror.readTagged(), "one flush of two taps against two flushes of one");
});

check("spec: an in-process dispatch is one batch, and a failed flush names what it discarded", () => {
  const { session, mirror } = open("session-updates", "sized", { count: 2 });
  const tokens = handlersOf(mirror);
  session.dispatchActions([{ token: tokens[0], action: TAPPED }]);
  $session.setLimits(session, { maxFuel: 0 });
  const thrown = failure(() => session.flush());
  equal([thrown.code, thrown.limit.name, thrown.note], ["nx-ir-resource-limit", "maxFuel", "Discarded inputs: dispatch 0."]);
  $session.setLimits(session, { maxFuel: 10_000_000 });
  equal(codeOf(() => session.dispatch(tap(session, mirror, 0, 0))), "nx-ir-dispatch", "a batch numbered 0 after dispatch 0 was taken");
  // The session goes on: a later dispatch and flush succeed.
  session.dispatch(tap(session, mirror, 0));
  assert(flushInto(session, mirror) !== undefined, "the flush after the failed one writes a batch");
  reads(session, mirror);
  // An argument and a dispatch, in the order they were given.
  session.setArguments({ count: 3 });
  session.dispatch(tap(session, mirror, 0));
  $session.setLimits(session, { maxFuel: 0 });
  assert(failure(() => session.flush()).note.endsWith("Discarded inputs: setArguments, dispatch 2."), "the note of an argument and a dispatch");
});

check("spec: a failed flush restores the last flushed state", () => {
  const { session, mirror } = open("session-updates", "Listing");
  session.dispatch(tap(session, mirror, 0));
  flushInto(session, mirror);
  const first = $session.dump(session);
  session.dispatch(tap(session, mirror, 0));
  session.dispatch(tap(session, mirror, 0));
  // The flush builds the new rows and fails part-way, at the node that passes the limit.
  $session.setLimits(session, { maxLiveNodes: session.liveNodes + 2 });
  const thrown = failure(() => session.flush());
  equal([thrown.limit.name, thrown.note], ["maxLiveNodes", "Discarded inputs: dispatch 1, dispatch 2."]);
  const second = $session.dump(session);
  equal(second.inbound, first.inbound + 2, "the inbound sequence");
  equal({ ...second, inbound: 0 }, { ...first, inbound: 0 }, "the session after the failed flush against the one after the last flush");
});

check("spec: a dispatch whose handler fails is still taken", () => {
  const { session, mirror } = open("session-updates", "Tally");
  const before = $session.dump(session);
  $session.setLimits(session, { maxFuel: 0 });
  equal(failure(() => session.dispatch(tap(session, mirror, 0))).limit.name, "maxFuel");
  const after = $session.dump(session);
  equal(after.inbound, before.inbound + 1, "the inbound sequence");
  equal({ ...after, inbound: 0 }, { ...before, inbound: 0 }, "the session after the failed dispatch");
  $session.setLimits(session, { maxFuel: 10_000_000 });
  equal(session.nextDispatchSequence, 1);
  session.dispatch(tap(session, mirror, 0));
  assert(flushInto(session, mirror) !== undefined, "the next dispatch runs");
});

// ----------------------------------------------------------------------------- the write barrier

check("no module outside live.ts writes a slot of the live tree but through the write barrier", () => {
  // The views a module reads the tree through are readonly types, so a write that skips
  // `writable(id)` does not compile. What would defeat that is a cast to a writable slot, a cast
  // that takes `readonly` off, or a suppressed error: none is in the session's source.
  const sessionRoot = resolve(testRoot, "../src/session");
  const barred = [
    [/\bas\s+(?:Writable|RootW|BlockW|RowW|InstanceW|ComponentW)\b/, "a cast to a writable slot"],
    [/-readonly\b/, "a mapped type that takes readonly off"],
    [/@ts-ignore|@ts-expect-error|@ts-nocheck/, "a suppressed type error"],
    [/\bas\s+any\b|:\s*any\b/, "an any"],
    [/\bas\s+unknown\s+as\s+(?:\{[^}]*\b(?:watchers|readers|content|holes|state|props|comp|plain)\b|Slot\b|Cell\b|Comp\b)/, "a cast of a slot, a cell or a record"],
    // The kept store and the node id runs are shared with the last flushed tree until
    // `keptMut()` and `writableRuns` copy them: `Live.kept` is a view with no member that
    // writes, and the runs have no other way out (RF58).
    [/\bas\s+(?:unknown\s+as\s+)?(?:KeptStore|NodeRuns)\b/, "a cast to the kept store or the node id runs"],
    [/\.kept\s*\.\s*(?:add|replace|link|unlink|sweep|verify|changeRoots)\s*\(/, "a write of the kept store that skips keptMut()"],
    [/\.kept\s*\.\s*revision\s*(?:[-+*]?=(?!=)|\+\+|--)/, "a write of the kept store's revision that skips keptMut()"],
    [/\blive\s*\.\s*runs\b/, "the node id runs read past writableRuns"],
  ];
  const found = [];
  let files = 0;
  for (const file of readdirSync(sessionRoot).sort()) {
    if (!file.endsWith(".ts") || file === "live.ts") {
      continue;
    }
    files += 1;
    readFileSync(join(sessionRoot, file), "utf8").split("\n").forEach((line, index) => {
      for (const [pattern, what] of barred) {
        if (pattern.test(line)) {
          found.push(`${file}:${index + 1}: ${what}: ${line.trim()}`);
        }
      }
    });
  }
  assert(files >= 15, `only ${files} modules were read`);
  equal(found, [], "what skips the write barrier");
  // And the barrier is the one way in: a slot a call did not write is the object the last call left.
  const live = readFileSync(join(sessionRoot, "live.ts"), "utf8");
  assert(/writable\(id: Id\)/.test(live) && /pageCopy\(\)/.test(live) && /slotCopy\(\)/.test(live), "live.ts has no write barrier that counts its copies");
  // The shared parts leave `live.ts` writable only through the accessors that copy them first.
  assert(/get kept\(\): KeptView \{/.test(live) && /keptMut\(\): KeptStore \{\s*if \(this\.#keptShared\)/.test(live), "Live.kept is not a read-only view, or keptMut() does not copy a shared store");
  assert(/get writableRuns\(\): NodeRuns \{\s*if \(this\.#runsShared\)/.test(live), "writableRuns does not copy shared runs");
  const handedOut = [...live.matchAll(/^  (?:get )?(\w+)\([^)]*\): (?:KeptStore|NodeRuns) \{/gm)].map((found) => found[1]);
  equal(handedOut, ["keptMut", "writableRuns"], "the members of Live that hand out the kept store or the runs");
  // The patterns above find what they are for.
  const samples = ["engine.live.kept.sweep();", "this.live.kept.revision += 1;", "(live.kept as KeptStore).link(user, inputs)", "const runs = live.runs;", "held as unknown as NodeRuns"];
  for (const sample of samples) {
    assert(barred.some(([pattern]) => pattern.test(sample)), `the lint does not find: ${sample}`);
  }
  assert(!barred.some(([pattern]) => pattern.test("if (this.live.kept.revision === verified && this.live.kept.swept) {")), "the lint bars a read");
});

// -------------------------------------------------------- Rust's session tests: `mod.rs`

check("mod.rs: a_handler_in_placed_markup_captures_the_overrides_where_it_was_written", () => {
  // `Page` writes its handlers under no provide: each captures an empty list of overrides.
  const { session } = open("environment-placed-handlers", "Page");
  const handlers = $session.dump(session).tables.held.filter((held) => held !== null);
  equal(handlers.length, 2, "the handlers");
  for (const [handler] of handlers) {
    equal(handler.overrides, 0, "the overrides a handler that reads the environment captured");
  }
});

check("mod.rs: a_handler_keeps_the_override_it_was_written_under_when_another_body_places_it", () => {
  // `Framed` writes a `Button` with a handler under `surface="page"` and gives it to `Box`, which
  // places it under `surface="box"`: the handler captures the one override it was written under.
  const { session } = open("environment-placed-handlers", "Framed");
  const handlers = $session.dump(session).tables.held.filter((held) => held !== null);
  equal(handlers.length, 1, "the handlers");
  const { overrides, written } = handlers[0][0];
  equal(overrides, 1, written);
  assert(written.includes('"page"') && !written.includes('"box"'), written);
});

check("mod.rs: a_flush_with_no_input_runs_nothing", () => {
  const { session, mirror } = open("rows", "Page", { count: 5 });
  equal(session.flush(), undefined);
  const action = { kind: "record", type: handlersOf(mirror).actions[0], fields: [] };
  equal(session.dispatch(encodeDispatch({ epoch: 0, sequence: 0, dispatches: [{ token: 9999, value: action }] })).stale, [9999]);
  equal(session.flush(), undefined);
  equal(session.fuelSpent, 0);
});

check("mod.rs: a_call_that_panics_leaves_the_session_as_it_was", () => {
  const { session, mirror } = open("session-updates", "Themed");
  const before = dump(session);
  const faults = (call) => {
    $session.probe.faultAtCall = true;
    try {
      call();
    } catch (error) {
      return error.diagnostics === undefined && error.name === "ProbeFault";
    }
    return false;
  };
  assert(faults(() => session.setEnvironment({ locale: "fr" })), "setEnvironment does not fault");
  const bytes = tap(session, mirror, 0);
  assert(faults(() => session.dispatch(bytes)), "dispatch does not fault");
  equal(session.nextDispatchSequence, 0);
  // Nothing was taken as an input, and the session is what it was.
  equal(session.flush(), undefined);
  equal(dump(session), before);
  // The same calls then go through.
  session.setEnvironment({ locale: "fr" });
  session.dispatch(bytes);
  assert(flushInto(session, mirror) !== undefined, "the flush writes a batch");
  reads(session, mirror);
});

check("mod.rs: a_failed_flush_or_reset_reports_nothing", () => {
  for (const limit of ["maxFuel", "maxBatchCells"]) {
    for (const resets of [false, true]) {
      const { session, mirror } = open("rows", "Page", { count: 10 });
      session.dispatch(tap(session, mirror, 5 + 7));
      session.takeMeterReport();
      $session.setLimits(session, { [limit]: 1 });
      const thrown = failure(() => (resets ? session.reset() : session.flush()));
      equal(thrown.limit?.name, limit);
      const report = session.takeMeterReport();
      equal([report.sites.length, report.flushes.length], [0, 0], `${limit}${resets ? ", a reset" : ""}`);
    }
  }
});

check("mod.rs: the_session_guards_default_as_the_capability_states", () => {
  equal(
    [guarded.NX_DEFAULT_MAX_FUEL, guarded.NX_DEFAULT_MAX_INSTANCE_DEPTH, guarded.NX_DEFAULT_MAX_COMPONENT_DEPTH, guarded.NX_DEFAULT_MAX_LIVE_NODES, guarded.NX_DEFAULT_MAX_LIVE_ITEMS, guarded.NX_DEFAULT_MAX_BATCH_CELLS],
    [10_000_000, 500, 100, 1_000_000, 4_000_000, 1 << 24],
  );
});

check("mod.rs: a one-hole dispatch and flush copy one page each and no table", () => {
  // Rust's `a_one_hole_dispatch_and_flush_copy_no_table`, by the counts this runtime has: pages
  // and slots of the live tree. Rust's cache-entry and string-visit counts measure Rust's maps.
  const { session, mirror } = open("session-updates", "sized", { count: 2000 });
  const probe = $session.probe;
  const bytes = tap(session, mirror, 1200);
  const taken = () => {
    const counts = [probe.pageCopies, probe.slotCopies];
    probe.pageCopies = 0;
    probe.slotCopies = 0;
    return counts;
  };
  taken();
  session.dispatch(bytes);
  const dispatched = taken();
  assert(session.flush() !== undefined, "the flush writes a batch");
  const flushed = taken();
  // A page copy is 256 references whatever the page holds, and a call copies each slot it writes once.
  equal(dispatched[0], 1, "the pages the dispatch copied: the one that holds the tapped counter's state cell");
  equal(flushed[0], 1, "the pages the flush copied: the one that holds the two computations it ran");
  assert(dispatched[1] <= 2 && flushed[1] <= 4, `the calls copied ${dispatched[1]} and ${flushed[1]} slots`);
});

// ---------------------------------------------------- Rust's session tests: `rollback.rs`

/** Rust's `toggled`: a session with two taps pending, its mirror, and a copy from before the taps. */
function toggled() {
  const { session, mirror } = open("session-updates", "Toggle");
  const flushed = $session.clone(session);
  session.dispatch(tap(session, mirror, 2));
  session.dispatch(tap(session, mirror, 0));
  const succeeds = $session.clone(session);
  assert(succeeds.flush() !== undefined, "the flush writes a batch");
  const [before, after] = [$session.dump(flushed).tables, $session.dump(succeeds).tables];
  assert(after.strings.length > before.strings.length, "the flush adds a string");
  assert(after.types.length > before.types.length, "the flush adds a type");
  assert(after.templates.length > before.templates.length, "the flush adds a template");
  return { session, mirror, flushed };
}

/** A mirror of what a session's host holds, by the reset of a copy of the session. */
const copyOf = (session) => {
  const copy = new HostMirror();
  copy.apply($session.clone(session).reset());
  return copy;
};

check("rollback.rs: a_failed_flush_undoes_its_table_writes", () => {
  for (const limit of ["maxLiveNodes", "maxBatchCells"]) {
    const { session, mirror, flushed: twin } = toggled();
    const [records, settled] = $session.dump(session).tables.journal;
    assert(records > settled, "the dispatches wrote marks");
    $session.setLimits(session, { [limit]: 1 });
    $session.probe.tableWrites = 0;
    const thrown = failure(() => session.flush());
    equal(thrown.limit?.name, limit);
    equal(thrown.note, "Discarded inputs: dispatch 0, dispatch 1.", limit);
    assert($session.probe.tableWrites > 0, `${limit}: the flush wrote the tables`);
    equal(tables(session), tables(twin), `${limit}: the tables and marks`);
    equal($session.dump(session).tables.comps.length, 0, `${limit}: the marks`);
    equal(session.nextDispatchSequence, 2, `${limit}: the inbound sequence is kept`);
    $session.setLimits(session, { maxLiveNodes: 2_000_000, maxBatchCells: 16_777_216 });
    // The twin never took the two taps, so its next batch carries sequence 0 where this one's carries 2.
    session.dispatch(tap(session, mirror, 1));
    twin.dispatch(tap(twin, mirror, 1));
    const batch = flushInto(session, mirror);
    equal(hex(batch), hex(twin.flush()), limit);
    equal(tables(session), tables(twin), limit);
    reads(session, mirror);
  }
});

check("rollback.rs: a_failed_reset_puts_the_tables_back", () => {
  const { session, mirror, flushed: twin } = toggled();
  $session.setLimits(session, { maxBatchCells: 1 });
  $session.probe.tableWrites = 0;
  equal(failure(() => session.reset()).limit?.name, "maxBatchCells");
  assert($session.probe.tableWrites > 0, "the reset wrote the tables");
  equal(tables(session), tables(twin), "the tables and marks");
  $session.setLimits(session, { maxBatchCells: 16_777_216 });
  session.dispatch(tap(session, mirror, 1));
  twin.dispatch(tap(twin, mirror, 1));
  equal(hex(flushInto(session, mirror)), hex(twin.flush()));
  reads(session, mirror);
  equal(hex(session.reset()), hex(twin.reset()), "the reset");
  equal(tables(session), tables(twin));
});

check("rollback.rs: a_clone_that_fails_a_flush_leaves_both_sessions_whole", () => {
  const { session, mirror, flushed } = toggled();
  const clone = $session.clone(session);
  equal($session.dump(clone).tables.journal, $session.dump(session).tables.journal);
  $session.setLimits(clone, { maxLiveNodes: 1 });
  failure(() => clone.flush());
  equal(tables(clone), tables(flushed), "the clone");
  $session.setLimits(clone, { maxLiveNodes: 2_000_000 });
  reads(clone, mirror);
  const other = copyOf(clone);
  flushInto(session, mirror);
  reads(session, mirror);
  clone.dispatch(tap(clone, other, 1, clone.nextDispatchSequence, 0));
  const batch = clone.flush();
  assert(batch !== undefined, "the clone's flush writes a batch");
  const applied = new HostMirror();
  applied.apply(flushed.firstBatch);
  applied.apply(batch);
  reads(clone, applied);
});

check("a failed flush takes back the element fields it added to the schema, on both paths (RF52)", () => {
  // `frame(piece: object)` places a host record as an element: a field its templates never name is
  // added to the schema when the record is placed. Rust's session drops a failed call's caches.
  const wide = [{ $type: "b", zzz: 1 }, { $type: "b" }, { $type: "b" }];
  const run = (failing, sunk) => {
    const told = [];
    const sink = recordingSink();
    sink.type = (_, type) => told.push([type.name, type.fields.map((field) => field.name)]);
    const session = startSession(program("environment-placed-content"), { root: "frame", arguments: { piece: "x" }, ...(sunk ? { sink } : {}) });
    const before = dump(session);
    if (failing !== undefined) {
      session.setArguments({ piece: wide });
      $session.setLimits(session, failing === "maxBatchCells" ? { maxBatchCells: 5 } : { maxLiveNodes: session.liveNodes + 1 });
      equal(failure(() => session.flush()).limit?.name, failing, "the failed flush");
      $session.setLimits(session, { maxBatchCells: 16_777_216, maxLiveNodes: 2_000_000 });
      equal(dump(session), before, `${failing}: the session after the failed flush, its schema included`);
    }
    session.setArguments({ piece: { $type: "b", yyy: 2 } });
    const out = session.flush();
    return { session, out, told };
  };
  for (const sunk of [false, true]) {
    const plain = run(undefined, sunk);
    for (const failing of sunk ? ["maxLiveNodes"] : ["maxLiveNodes", "maxBatchCells"]) {
      const failed = run(failing, sunk);
      if (sunk) {
        equal(failed.out.ops, plain.out.ops, `${failing}: the sink's ops`);
        equal(failed.told, plain.told, `${failing}: the types the sink was told`);
        assert(stable(plain.told).includes("yyy") && !stable(failed.told).includes("zzz"), "the type entry holds the fields of the call that succeeded");
      } else {
        equal(hex(failed.out), hex(plain.out), `${failing}: the batch after a failed flush is the batch with no failure`);
        const fields = decodeBatch(failed.out).types.find((type) => type.fields.length > 0)?.fields.length;
        equal(fields, decodeBatch(plain.out).types.find((type) => type.fields.length > 0)?.fields.length, "the type entry's fields");
      }
      equal(dump(failed.session), dump(plain.session), `${failing}: the two sessions`);
    }
  }
  // A fault that is no diagnostic takes the extension back too, and keeps the inputs.
  const { session } = run(undefined, false);
  const held = dump(session);
  session.setArguments({ piece: { $type: "b", www: 3 } });
  const pending = dump(session);
  $session.probe.faultAfterWrites = 1;
  let fault;
  try {
    session.flush();
  } catch (error) {
    fault = error;
  }
  $session.probe.faultAfterWrites = undefined;
  assert(fault !== undefined && fault.diagnostics === undefined, "the planted fault is no diagnostic");
  equal(dump(session), pending, "the session after the fault");
  assert(pending !== held, "the input is pending");
  // A copy of a session has its own schema: what it adds is not the original's.
  const copy = $session.clone(session);
  const flushedCopy = copy.flush();
  assert(flushedCopy !== undefined && stable($session.dump(copy).caches).includes("www"), "the copy's schema holds the field");
  equal(dump(session), pending, "the original after its copy's flush");
  equal(hex(session.flush()), hex(flushedCopy), "the original's batch");
});

check("rollback.rs: a_call_that_panics_after_writes_leaves_the_tables_and_the_marks", () => {
  // The dispatch, the flush and the reset of Rust's test; its realized items are a later part's.
  const { session, mirror } = open("session-updates", "Toggle");
  let points = 0;
  const faultsLeaveTheTables = (name, from, call) => {
    const counted = $session.clone(from);
    $session.probe.tableWrites = 0;
    call(counted);
    const writes = $session.probe.tableWrites;
    assert(writes > 0, `${name}: the call writes the tables or the marks`);
    for (let point = 1; point <= writes; point += 1) {
      const copy = $session.clone(from);
      const before = dump(copy);
      $session.probe.faultAfterWrites = point;
      let faulted = false;
      try {
        call(copy);
      } catch (error) {
        faulted = error.diagnostics === undefined && error.name === "ProbeFault";
      }
      $session.probe.faultAfterWrites = undefined;
      assert(faulted, `${name}: write ${point} of ${writes} does not fault`);
      equal(dump(copy), before, `${name}, write ${point} of ${writes}: the session`);
      // The call made again gives what it gives on a session that never faulted.
      call(copy);
      const again = $session.clone(copy);
      again.flush();
      const model = new HostMirror();
      model.apply(again.reset());
      const direct = $session.clone(from);
      call(direct);
      direct.flush();
      const wanted = new HostMirror();
      wanted.apply(direct.reset());
      equal(model.readTagged(), wanted.readTagged(), `${name}, write ${point} of ${writes}: the output after the call is made again`);
      points += 1;
    }
  };
  const bytes = tap(session, mirror, 0);
  faultsLeaveTheTables("dispatch", session, (target) => {
    target.dispatch(bytes);
  });
  session.dispatch(bytes);
  session.dispatch(tap(session, mirror, 2));
  faultsLeaveTheTables("flush", session, (target) => target.flush());
  faultsLeaveTheTables("reset", session, (target) => target.reset());
  assert(points >= 20, `only ${points} fault points were tried`);
});

check("rollback.rs: a_failed_dispatch_leaves_no_marks", () => {
  const { session, mirror } = open("session-updates", "Tally");
  session.dispatch(tap(session, mirror, 1));
  const before = tables(session);
  assert($session.dump(session).tables.comps.length > 0, "the first dispatch left no mark");
  const twin = $session.clone(session);
  const bytes = tap(session, mirror, 0);
  $session.setLimits(session, { maxCallDepth: 0 });
  $session.probe.tableWrites = 0;
  equal(failure(() => session.dispatch(bytes)).limit?.name, "maxCallDepth");
  assert($session.probe.tableWrites > 0, "the handler's write marked its readers");
  equal(tables(session), before, "the failed dispatch");
  // The batch was taken, so its number is spent, as Rust's is.
  equal(session.nextDispatchSequence, 2);
  $session.setLimits(session, { maxCallDepth: 256 });
  const batch = flushInto(session, mirror);
  equal(hex(batch), hex(twin.flush()));
  reads(session, mirror);
});

check("rollback.rs: a_computation_under_a_provide_that_sets_the_value_verifies_with_one_page", () => {
  const { session } = open("environment-placed-handlers", "Page");
  const probe = $session.probe;
  probe.pageCopies = 0;
  session.setEnvironment({ surface: "x" });
  equal(probe.pageCopies, 0, "marking copies no page");
  const marks = $session.dump(session).tables.comps;
  equal(marks.length, 1, "the marks");
  equal(session.flush(), undefined, "nothing ran");
  equal(session.fuelSpent, 0, "nothing ran");
  equal(probe.pageCopies, 1, "the verified record");
  equal($session.dump(session).tables.comps.length, 0, "the marks after the flush");
});

/** The record of the computation `at` in a dump, a block's own or one of an instance's or a component's: its cells, its inputs and the revision it was verified at. */
function recordOf(held, at) {
  const slot = held.now.live.slots.find((each) => each.id === Math.floor(at / 0x100000));
  const [cells, inputs, verified] = slot.kind === "block" ? slot.comp : slot.plain[at % 0x100000][0];
  return { slot: slot.id, cells, inputs, verified };
}

check("rollback.rs: a_computation_that_verifies_copies_only_its_own_page", () => {
  // `sized` places 2,000 counters and then a label that reads `locale`, so the label's slot is far
  // from the root's page and from every counter's. The value that changes is `mode`, which nothing
  // in the tree reads: the label is marked to be checked because its record holds an edge to a kept
  // result, `locale`'s default, and the flush finds the record holds.
  const { session } = open("session-updates", "sized", { count: 2000 });
  const probe = $session.probe;
  probe.pageCopies = 0;
  session.setEnvironment({ mode: "dark" });
  equal(probe.pageCopies, 0, "marking copies no page");
  const before = JSON.parse(dump(session));
  equal(before.tables.comps.length, 1, "the marks");
  const [at, mark] = before.tables.comps[0];
  equal(mark, 1, "the computation is marked to be checked");
  const was = recordOf(before, at);
  assert(was.slot > 512, `the label is on a page of its own: ${was.slot}`);
  equal(was.inputs.length, 1, "the record's inputs");
  assert(was.inputs[0].kind === "root" && was.inputs[0].edges.length > 0, `the record holds an edge to a kept result: ${stable(was.inputs)}`);
  equal(session.flush(), undefined, "nothing ran");
  equal(session.fuelSpent, 0, "nothing ran");
  equal(probe.pageCopies, 1, "the verified record");
  const after = JSON.parse(dump(session));
  assert(recordOf(after, at).verified > was.verified, "the record took the new revision");
  equal(after.tables.comps.length, 0, "the marks after the flush");
});

check("kept.rs: a root that changes under a kept result whose value is the same runs nothing that used it", () => {
  // `defaultTwice` reads `color`, whose default reads `colorMode`. The host sets `colorMode` to the
  // value its default gives: the root value changed, so the kept default is stale; it is evaluated
  // again, comes out the same as written, and keeps the revision it last changed at, so the edge
  // of the root's record holds and the root does not run.
  const { session, mirror } = open("environment-reuse", "defaultTwice");
  const kept = () => JSON.parse(dump(session)).now.live.kept;
  const of = (store, key) => {
    const users = store.readers.find(([read]) => read.endsWith(`::${key}`))?.[1] ?? [];
    return store.variants.filter((variant) => users.includes(-1 - variant.id));
  };
  const first = kept();
  equal(first.orphans, [], "every variant kept is held by a record");
  const [color] = of(first, "colorMode");
  assert(color !== undefined && of(first, "colorMode").length === 1, `one variant read colorMode: ${stable(first)}`);
  assert(first.users.some(([id, users]) => id === color.id && users.some((user) => user >= 0)), "the root's record holds an edge to it");

  session.setEnvironment({ colorMode: "light" });
  const marked = kept();
  equal(marked.revision, first.revision + 1, "the revision after a root value changed");
  equal(of(marked, "colorMode")[0].verified, color.verified, "a variant the change reaches is not carried to the new revision");
  assert(marked.variants.some((variant) => variant.verified === marked.revision), "a variant the change does not reach is");
  equal(session.flush(), undefined, "the value is the same, so nothing is written");
  equal(session.fuelSpent, 1, "one derived run, and no hole run");
  const same = of(kept(), "colorMode")[0];
  equal([same.id, same.changed, same.verified], [color.id, color.changed, marked.revision], "the variant kept its changed-at revision and was verified");

  session.setEnvironment({ colorMode: "dark" });
  const batch = session.flush();
  assert(batch !== undefined, "another value is written");
  mirror.apply(batch);
  const changed = of(kept(), "colorMode")[0];
  equal([changed.id, changed.changed], [color.id, marked.revision + 1], "the variant changed at the new revision, in place");

  // A flush that fails leaves the store as the last flush left it.
  const held = dump(session);
  session.setEnvironment({});
  $session.setLimits(session, { maxFuel: 0 });
  equal(failure(() => session.flush()).limit?.name, "maxFuel", "the flush fails at its first charge");
  $session.setLimits(session, { maxFuel: 1_000_000 });
  equal(stable(JSON.parse(dump(session)).flushed.live.kept), stable(JSON.parse(held).now.live.kept), "the kept results after a failed flush");
  equal(stable(JSON.parse(dump(session)).now.live.kept), stable(JSON.parse(held).now.live.kept), "the kept results the session goes on with");
});

check("kept.rs: a variant no record holds an edge to is dropped when the call ends", () => {
  // `Toggle` of `session-updates` holds nothing of the environment; `sized` holds a label that
  // reads `locale`. Setting the argument that drops every row but the label keeps its variant, and
  // a session whose output reads no environment keeps none.
  const { session, mirror } = open("session-updates", "sized", { count: 3 });
  const kept = () => JSON.parse(dump(session)).now.live.kept;
  const started = kept();
  equal(started.variants.length, 1, "the default of locale");
  equal(started.users.length, 1, "one variant is used");
  equal(started.orphans, [], "nothing waits for a sweep");
  session.setEnvironment({ locale: "fr" });
  mirror.apply(session.flush());
  const after = kept();
  equal(after.variants, [], "the default nothing reads any more is dropped");
  equal(after.users, [], "no edge is left");
  assert(after.readers.every(([, users]) => users.every((user) => user >= 0)), "only computations read the environment");
  session.setEnvironment({});
  mirror.apply(session.flush());
  equal(kept().variants.length, 1, "the default is kept again");
  equal(kept().orphans, [], "and its use is linked");
  reads(session, mirror);
});

check("identity.rs: a value, a path and a reload path are written as Rust writes them", () => {
  const moduleOf = () => 0;
  const written = (value) => identity.signature(value, moduleOf);
  equal(written(true), "true");
  equal(written(7), "7");
  equal(written(-3), "-3");
  equal(written(1.5), "f3ff8000000000000", "a float by the bits of its double");
  equal(written("a\"b\\c\nd\u0001"), "\"a\\\"b\\\\c\\nd\\u{1}\"", "a string as {:?} writes it");
  equal(written([]), "[]");
  equal(written([1, "x"]), "[1,\"x\",]");
  equal(written({ $type: "Entry", id: 1, name: "n" }), "Entry{id=1,name=\"n\",}");
  equal(written({ $type: "Model", entries: [{ $type: "Entry", id: 1, name: "n" }] }), "Model{entries=[Entry{id=1,name=\"n\",},],}");
  const path = [
    { kind: "component", module: 0, index: 1 }, { kind: "node", module: 0, node: 2 },
    { kind: "item", index: 0, data: "E{id=1,}", ordinal: 1, creator: [{ kind: "component", module: 0, index: 1 }] },
    { kind: "keyed", key: "\"a\"" }, { kind: "row", index: 3 }, { kind: "hole", hole: 0 }, { kind: "instance", module: 0, template: 1, tnode: 2 },
    { kind: "item", index: 2, data: undefined, ordinal: 0, creator: undefined },
  ];
  equal(
    identity.writtenPath(path),
    "[Component(0, 1), Node(0, 2), Item { index: 0, data: Some(\"E{id=1,}\"), ordinal: 1, creator: Some([Component(0, 1)]) }, "
      + "Keyed(\"\\\"a\\\"\"), Row(3), Hole(0), Instance(0, 1, 2), Item { index: 2, data: None, ordinal: 0, creator: None }]",
    "a path as {:?} writes its steps",
  );
  // The next ordinal of each kind under one enclosing instance: a component, by its module and its name, and the keys.
  const ordinals = new identity.Ordinals();
  const page = ordinals.step("main.nx", "Page", []);
  const todo = [ordinals.step("main.nx", "TodoList", ["\"a\""]), ordinals.step("main.nx", "TodoList", ["\"a\""]), ordinals.step("main.nx", "TodoList", ["\"b\""])];
  equal(todo.map((step) => step.ordinal), [0, 1, 0], "the ordinals of instances with the same keys and with others");
  equal(ordinals.step("other.nx", "Page", []).ordinal, 0, "a component of the same name in another module is another kind");
  equal(identity.writtenReloadPath([page, todo[0]], () => false), "Page#0/TodoList[\"a\"]#0");
  equal(identity.writtenReloadPath([page, todo[1]], (name) => name === "Page"), "main.nx::Page#0/TodoList[\"a\"]#1", "a name two modules declare is written with its module");
  equal(identity.writtenReloadPath([{ module: "m", name: "Cell", keys: ["1", "\"x\""], ordinal: 2 }], () => false), "Cell[1,\"x\"]#2", "the keys outermost first");
});

check("identity.rs: identity paths and reload paths tell the instances of a tree apart", () => {
  // `Listing` places a counter for each entry three ways: in rows keyed by the entry's id, in rows
  // keyed by position, and as labels. A path names an instance by where it stands, and a reload
  // path by its component, the keys around it and its number among the like.
  const { session, mirror } = open("session-updates", "Listing");
  const identity = () => $session.identity(session);
  const first = identity();
  equal(first.instances.map(([path]) => path), [
    "Listing#0", "Listing#0/Counter[1]#0", "Listing#0/Counter[2]#0", "Listing#0/Counter[3]#0",
    "Listing#0/Counter[0]#0", "Listing#0/Counter[1]#1", "Listing#0/Counter[2]#1",
  ], "the reload paths, in tree order");
  equal(first.states.length, 7, "one identity path for each instance");
  equal(new Set(first.states.map(([path]) => path)).size, 7, "no two instances share a path");
  assert(first.states.every(([path]) => path.startsWith("[Component(0, ")), "every path starts at the root's component");
  assert(first.states.some(([path]) => path.includes("Keyed(\"1\")")), "a keyed row is a step by its key");
  equal(first.states.map(([path]) => path), [...first.states.map(([path]) => path)].sort(), "the paths are in the order of their texts");
  // Rotating the entries moves the keyed rows: each counter keeps its path and its reload path,
  // and the rows keyed by position keep theirs with other state.
  const keyed = (held) => held.instances.filter(([path]) => /Counter\[\d\]#0$/.test(path) && !path.endsWith("[0]#0"));
  session.dispatch(tap(session, mirror, 2));
  mirror.apply(session.flush());
  const rotated = identity();
  equal(rotated.instances.map(([path]) => path).slice(1, 4), ["Listing#0/Counter[2]#0", "Listing#0/Counter[3]#0", "Listing#0/Counter[1]#0"], "the keyed rows in their new order");
  equal(stable(keyed(rotated).sort()), stable(keyed(first).sort()), "each keyed counter keeps its state under its path");
  const paths = (held) => held.states.map(([path]) => path);
  equal(paths(rotated), paths(first), "the identity paths after the rows moved");
  // An instance that is dropped takes its path with it.
  session.dispatch(tap(session, mirror, 1));
  mirror.apply(session.flush());
  equal(identity().states.length, 5, "the paths after an entry is dropped");
  reads(session, mirror);
});

check("rollback.rs: resent_handlers_keep_the_handler_table_bounded", () => {
  const { session, mirror } = open("session-updates", "sized", { count: 1 });
  let sizes;
  for (let round = 0; round < 3000; round += 1) {
    session.dispatch(tap(session, mirror, 0));
    assert(flushInto(session, mirror) !== undefined, "the flush writes a batch");
    const held = $session.dump(session).tables;
    const now = stable([held.held.length, held.tokens.length, held.strings.length, held.types.length, held.templates.length]);
    sizes ??= now;
    equal(now, sizes, `the table sizes at round ${round}`);
  }
  reads(session, mirror);
});

if (failures > 0) {
  console.log(`# ${failures} of ${failures + passed} session API checks fail`);
  process.exitCode = 1;
} else {
  console.log(`# ${passed} session API checks pass`);
}
void existsSync;
