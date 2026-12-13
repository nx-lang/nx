/**
 * The session's API, its sink path, its rollback, its realized items and its undo
 * (add-typescript-session parts B1 to B3): what the session scripts do not pin. The Rust session's own tests that this runtime ports are here, each
 * named by the Rust test it follows; the change's design lists the ones left out, and why.
 */
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { setFlagsFromString } from "node:v8";
import { runInNewContext } from "node:vm";

import { HostMirror, decodeBatch, encodeDispatch } from "@nx-lang/value-stream";

import { callFunction, linkNxIrProgram, prepareNxIrModule } from "../dist/src/index.js";
import * as guarded from "../dist/src/session/index.js";
import { $session, startSession } from "../dist/src/session/metered.js";
import { commit } from "../dist/src/session/commit.js";
import { cellsFit, sameData, sameWritten } from "../dist/src/session/engine.js";
import { folds } from "../dist/src/session/place.js";
import { Journaled, Mark, compRef } from "../dist/src/session/journal.js";
import { Live, NO_COMP, NO_WATCHERS } from "../dist/src/session/live.js";
import * as identity from "../dist/src/session/identity.js";
import { firstDifference, nodesWithField } from "./session-runner.mjs";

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
  // Then each realized item's content, in ascending id.
  for (const [, item] of [...mirror.realizedItems].sort(([a], [b]) => a - b)) {
    walk(item.content);
  }
  return tokens;
}

const TAPPED = { $type: "Button.Tapped" };

/** A session over a corpus root with the mirror of its output. */
function open(name, root, args = {}, more = {}) {
  const session = startSession(program(name), { root, arguments: args, ...more });
  const mirror = new HostMirror();
  applyTo(mirror, session.firstBatch);
  return { session, mirror };
}

/** The batches each mirror applied through `applyTo`, so that a test can copy the mirror. */
const appliedTo = new WeakMap();

function applyTo(mirror, batch) {
  mirror.apply(batch);
  appliedTo.set(mirror, [...(appliedTo.get(mirror) ?? []), batch]);
}

/** Rust's `mirror.clone()`: a mirror that applied what `mirror` applied. */
function copyMirror(mirror) {
  const copy = new HostMirror();
  for (const batch of appliedTo.get(mirror) ?? []) {
    applyTo(copy, batch);
  }
  return copy;
}

/** A dispatch batch that taps the `index`-th handler of the mirror's value. */
function tap(session, mirror, index, sequence = session.nextDispatchSequence, epoch = mirror.epoch) {
  const handlers = handlersOf(mirror);
  return encodeDispatch({ epoch, sequence, dispatches: [{ token: handlers[index], value: { kind: "record", type: handlers.actions[index], fields: [] } }] });
}

function flushInto(session, mirror) {
  const batch = session.flush();
  if (batch !== undefined) {
    applyTo(mirror, batch);
  }
  return batch;
}

const hex = (bytes) => (bytes === undefined ? undefined : Buffer.from(bytes).toString("hex"));
const dump = (session) => stable($session.dump(session));
const tables = (session) => stable($session.dump(session).tables);

const LIST = { template: "ItemTemplate", items: "ItemsSource", item: "Item" };

/** Rust's `realize`: realizes the `index`-th item of the first list the mirror holds; `null` for a template that takes no index. */
function realize(session, mirror, index, indexParam = "Index") {
  const node = nodesWithField(mirror, LIST.template)[0];
  return session.realizeItem({ node, ...LIST, index, ...(indexParam === null ? {} : { indexParam }) });
}

/** The realized items a session holds, by id. */
const itemsOf = (session) => $session.dump(session).now.live.items.map(([item]) => item);

/**
 * Rust's `assert_reads_as_the_model`, by what this runtime has in place of the rebuild model: the
 * mirror reads what a reset of a copy of the session writes, and holds the realized items the
 * session holds. A reset releases the realized items, so the copy realizes each again and the
 * contents are compared by index; `state` leaves that out for a session whose items hold state a
 * new item would not start with.
 */
function reads(session, mirror, { state = false, indexParam = "Index" } = {}) {
  const built = $session.clone(session);
  const model = new HostMirror();
  model.apply(built.reset());
  equal(mirror.readTagged(), model.readTagged(), "the mirror against the session's own output");
  const held = [...mirror.realizedItems].sort(([a], [b]) => a - b);
  equal(held.map(([item]) => item), itemsOf(session), "the realized items the mirror holds against the session's");
  if (held.length > 0 && !state) {
    for (const [, item] of held) {
      realize(built, model, item.index, indexParam);
    }
    model.apply(built.flush());
    const contents = (from) => from.readItemsTagged().map(({ index, element, field, content }) => ({ index, element, field, content })).sort((a, b) => a.index - b.index);
    equal(contents(mirror), contents(model), "the realized items against the session's own output");
  }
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

// A sink's session undoes no flush.
const cutSteps = ["undoFlush"];

check("a recording sink sees the ops of the byte batches, in order, with the same ids, for the same fuel", () => {
  let scripts = 0;
  let outputs = 0;
  let itemSteps = 0;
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
      // The realized items, by the `realizeItem` step that realized each.
      const realized = [];
      same(`${at} start`, both[0].firstBatch, both[1].firstBatch, both);
      for (const [index, step] of script.steps.entries()) {
        const kind = Object.keys(step).find((key) => key !== "epoch" && key !== "census");
        if (cutSteps.includes(kind)) {
          break;
        }
        const where = `${at} step ${index} (${kind})`;
        const tokens = handlersOf(mirror.held);
        const results = both.map((session, path) => outcome(() => {
          switch (kind) {
            case "realizeItem": {
              const body = step.realizeItem;
              const held = itemsOf(session);
              const item = session.realizeItem({
                node: nodesWithField(mirror.held, body.template)[body.element], template: body.template, items: body.items, index: body.index,
                item: body.item, ...(body.indexParam === undefined ? {} : { indexParam: body.indexParam }),
              });
              if (path === 0 && !held.includes(item)) {
                realized.push(item);
              }
              return item;
            }
            case "releaseItem":
              return session.releaseItem(realized[step.releaseItem]);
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
            case "reload": {
              const body = typeof step.reload === "string" ? { program: step.reload } : step.reload;
              return session.reload(program(body.program, script.module), body.resetAll === true ? { resetAll: true } : undefined);
            }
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
        if (kind === "dispatch" || kind === "realizeItem") {
          equal(results[1].value, results[0].value, `${where}: the ${kind === "dispatch" ? "dispatch's outcome" : "item's id"}`);
          itemSteps += kind === "realizeItem" ? 1 : 0;
        } else if (kind === "flush" || kind === "reset" || kind === "reload") {
          if (kind === "reset" || kind === "reload") {
            mirror.held = new HostMirror();
            strings.length = 0;
          }
          if (kind === "reload") {
            equal(results[1].value.report, results[0].value.report, `${where}: the report`);
            same(where, results[0].value.batch, results[1].value.batch, both);
          } else {
            same(where, results[0].value, results[1].value, both);
          }
          equal(
            both[1].itemFailures().map((failed) => [failed.item, failed.diagnostics[0].code]),
            both[0].itemFailures().map((failed) => [failed.item, failed.diagnostics[0].code]),
            `${where}: the item failures`,
          );
        }
      }
    }
  }
  assert(scripts >= 70 && outputs >= 200, `only ${scripts} scripts and ${outputs} outputs were compared`);
  assert(itemSteps >= 30, `only ${itemSteps} items were realized on both paths`);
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

check("an instance whose template holds a static record naming a field its type lacks fails the commit on both paths", () => {
  // An op log no linked image gives (D13): the commit makes the encoder's checks whether it writes
  // bytes or only numbers for a sink, so a render through the value sink fails where a batch would.
  const types = {
    7: { name: "Card", kind: 0, flags: 0, module: undefined, ns: 0, union: undefined, case: undefined, cases: [], fields: [{ name: "at", valueKind: 0, occurrence: 0, flags: 0, action: undefined, declared: { kind: "any" } }] },
    8: { name: "Point", kind: 0, flags: 0, module: undefined, ns: 0, union: undefined, case: undefined, cases: [], fields: [{ name: "x", valueKind: 0, occurrence: 0, flags: 0, action: undefined, declared: { kind: "any" } }] },
  };
  const schema = {
    get: (key) => types[key],
    resolveType: (name) => (name === "Point" ? 8 : undefined),
    resolveCase: () => undefined,
    fieldIndex: (key, name) => { const index = types[key].fields.findIndex((field) => field.name === name); return index < 0 ? undefined : index; },
  };
  const template = (property) => ({
    ns: 0,
    tnodes: [{ type: 7, addressable: true, statics: [[0, undefined, { tag: "record", typeName: "Point", properties: [[property, { tag: "int", value: 1n }]] }]] }],
    holes: [],
  });
  const run = (property, asBytes, defining) => {
    const told = [];
    const sent = {
      typeId: (key) => (told.includes(key) ? told.indexOf(key) : undefined), addType: (key) => told.push(key) - 1, stringId: () => [0, true],
      nextString: 0, freeStrings: () => [], freeReleased: () => undefined, templateId: () => undefined, addTemplate: () => 0, sendHandler: () => 0,
    };
    return commit(schema, sent, [{ op: "instance", base: 0, key: "k", template: template(property), values: [] }], { reset: false, epoch: 0, sequence: 0 }, asBytes, defining);
  };
  // The field the type holds commits on each path: the byte path, a sink told of each definition,
  // and a render's value sink, which is told of none.
  assert(run("x", true, false).batch !== undefined, "the byte path wrote no batch for an instance it can write");
  const defs = run("x", false, true).defs;
  equal(defs.map((def) => (def.type !== undefined ? `type ${def.type.name}` : "template")), ["type Card", "type Point", "template"], "what the commit defined");
  equal(defs[2].template.tnodes[0].statics[0].value.tag, "record", "the static as a sink is told of it");
  equal(run("x", false, false).defs, [], "what a commit that defines nothing lists");
  const refused = [[true, false], [false, true], [false, false]].map(([asBytes, defining]) => failure(() => run("y", asBytes, defining)));
  equal(refused.map((found) => found.code), ["nx-ir-templates", "nx-ir-templates", "nx-ir-templates"]);
  assert(refused.every((found) => found.message.includes("Point has no field y")), `the refusals: ${refused.map((found) => found.message).join("; ")}`);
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
      // A session copies what it is given (RF65): a live one holds none of its host's objects, and holds its sink.
      assert(kept.refs.slice(0, 3).every((ref) => ref.deref() === undefined), "a live session holds an object its host passed");
      assert(kept.refs.slice(3).every((ref) => ref.deref() !== undefined), "a live session holds its sink");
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

check("a patch that nests component state past 256 levels fails naming maxValueNesting, as Rust's does (RF63)", () => {
  // Each tap wraps the chain four deep: 1 + 4n records after n taps, so the 64th is the first past 256.
  const { session, mirror } = open("hot-reload", "Nested");
  for (let taps = 0; taps < 63; taps += 1) {
    session.dispatch(tap(session, mirror, 0));
  }
  assert(flushInto(session, mirror) === undefined, "a chain no body reads writes no batch");
  const before = $session.dump(session);
  const found = failure(() => session.dispatch(tap(session, mirror, 0)));
  equal([found.code, found.limit], ["nx-ir-resource-limit", { name: "maxValueNesting", value: 256 }]);
  equal(found.message, "A value nests more than 256 levels deep.");
  const after = $session.dump(session);
  equal(after.inbound, before.inbound + 1, "the failed dispatch is taken");
  equal({ ...after, inbound: 0 }, { ...before, inbound: 0 }, "the session after the failed dispatch");
  // In process too, and the session goes on.
  equal(failure(() => session.dispatchActions([{ token: handlersOf(mirror)[0], action: TAPPED }])).limit.name, "maxValueNesting");
  session.flush();
});

check("an object compared with itself is walked each time: what a host's object held once is not remembered (RF61)", () => {
  // A value at an `object`-typed position is the host's own object, which it can change later.
  const held = { $type: "Pin", at: [1, 2], inner: { x: 1 } };
  assert(sameWritten(held, held), "an object that holds no NaN is the same as itself");
  held.at.push(Number.NaN);
  assert(!sameWritten(held, held), "the same object once it holds a NaN is the same as nothing, as in Rust");
  held.at.pop();
  held.inner.x = Number.NaN;
  assert(!sameWritten(held, held), "a NaN in a record it holds");
  held.inner.x = 2;
  assert(sameWritten(held, held), "and the same as itself again without it");
  assert(sameWritten([null, "a", -0, { list: [] }], [null, "a", -0, { list: [] }]) && !sameWritten([0], [-0]), "equal values, and the zeros apart");
});

check("a session holds copies of what it is given: a host that changes an object it passed changes nothing (RF65)", () => {
  // What the session's own output reads: a reset of a copy of it.
  const written = (session) => {
    const model = new HostMirror();
    model.apply($session.clone(session).reset());
    return stable(model.readTagged());
  };
  // An argument at an `object`-typed position, which no type copies.
  const piece = { $type: "b", tone: "one", kept: [1, { deep: "a" }] };
  const args = { piece };
  const { session, mirror } = open("environment-placed-content", "frame", args, { keepUndo: true });
  const first = written(session);
  equal(stable(mirror.readTagged()), first, "the first batch");
  piece.tone = "two";
  piece.kept[1].deep = "b";
  piece.kept.push(3);
  args.piece = { $type: "b", tone: "three" };
  equal(written(session), first, "the output written again after the host changed what it passed");
  // The same object, changed and passed again, is a changed value, as in Rust.
  session.setArguments({ piece });
  const batch = session.flush();
  assert(batch !== undefined, "the changed object passed again writes nothing");
  applyTo(mirror, batch);
  const second = written(session);
  assert(second !== first && second.includes("two"), "the flush did not write the changed value");
  equal(stable(mirror.readTagged()), second, "the mirror after the flush");
  // An undo puts back the value as it was passed, not as the host's object is now.
  piece.tone = "four";
  session.undoFlush();
  equal(written(session), first, "the output after the undo");
  // What was measured is what is held: growing the object later puts nothing past `maxInputSize`.
  const sized = startSession(program("environment-placed-content"), { root: "frame", arguments: args, limits: { maxInputSize: 64 } });
  const small = written(sized);
  for (let index = 0; index < 1000; index += 1) {
    args.piece[`more${index}`] = "x".repeat(100);
  }
  sized.setEnvironment({ surface: "dark" });
  sized.flush();
  equal(written(sized).replaceAll("dark", "light"), small, "the arguments bound again after the host's object grew");

  // An environment value.
  const icon = { $type: "b", tone: "one" };
  const boxed = startSession(program("environment-placed-content"), { root: "IconBox", environment: { icon } });
  const before = written(boxed);
  icon.tone = "two";
  equal(written(boxed), before, "the output after the host changed an environment value it passed");
  boxed.setEnvironment({ icon });
  assert(boxed.flush() !== undefined && written(boxed) !== before, "the changed environment value passed again writes nothing");

  // An in-process action, held by state.
  const holder = open("held-records", "Holder");
  const tokens = handlersOf(holder.mirror);
  // Holder's handlers in tree order: Count, Swap, Fresh and the chooser's.
  const chosen = tokens[3];
  const item = { $type: "Item", name: "picked" };
  const action = { $type: "Chooser.Chosen", item };
  holder.session.dispatchActions([{ token: chosen, action }]);
  item.name = "changed before the flush";
  action.item = { $type: "Item", name: "replaced" };
  applyTo(holder.mirror, holder.session.flush());
  const picked = written(holder.session);
  assert(picked.includes("picked") && !picked.includes("changed") && !picked.includes("replaced"), "the flush read the host's changed action");
  item.name = "changed after it";
  equal(written(holder.session), picked, "the output after the host changed an action it dispatched");

  // What cannot be read is refused as before, by the same path, and a handler or a function value is kept as it is.
  const cyclic = { $type: "b" };
  cyclic.self = cyclic;
  equal(
    failure(() => session.setArguments({ piece: cyclic })).message,
    "Expected piece.self to be a value of finite size, got an object that holds itself.",
    "a value that holds itself",
  );
  const refused = failure(() => session.setArguments({ piece: [new Map()] }));
  assert(refused.code === "nx-ir-boundary-type" && refused.message.startsWith("Expected piece[0] to be "), `a value that is no host value: ${refused.message}`);
});

// ----------------------------------------------------------------------------- the write barrier

check("no module outside live.ts writes a slot of the live tree but through the write barrier", () => {
  // The views a module reads the tree through are readonly types, so a write that skips
  // `writable(id)` does not compile. What would defeat that is a cast to a writable slot, a cast
  // that takes `readonly` off, or a suppressed error: none is in the session's source.
  const sessionRoot = resolve(testRoot, "../src/session");
  const barred = [
    [/\bas\s+(?:Writable|RootW|BlockW|RowW|InstanceW|ComponentW|RealizedW|ReservedW|LevelW|ComponentPartW|WritablePart)\b/, "a cast to a writable slot or part"],
    // A slot's own part and its levels have barriers of their own past the shell's (D10, *Copying
    // a written slot*): the shell `writable(id)` gives shares them with the tree it was copied from.
    [/\.writable\([^)]*\)\.(?:made|plain|holes|entries|props|state|emits|held|levels|aliases|carried)\b/, "a write of a part through the shell's barrier"],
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
  assert(
    /writableLevel\(at: At\)/.test(live) && /writableInstance\(id: Id\)/.test(live) && /writableComponent\(id: Id\)/.test(live) && /partCopy\(\)/.test(live),
    "live.ts has no part barriers that count their copies",
  );
  // The shared parts leave `live.ts` writable only through the accessors that copy them first.
  assert(/get kept\(\): KeptView \{/.test(live) && /keptMut\(\): KeptStore \{\s*if \(this\.#keptShared\)/.test(live), "Live.kept is not a read-only view, or keptMut() does not copy a shared store");
  assert(/get writableRuns\(\): NodeRuns \{\s*if \(this\.#runsShared\)/.test(live), "writableRuns does not copy shared runs");
  const handedOut = [...live.matchAll(/^  (?:get )?(\w+)\([^)]*\): (?:KeptStore|NodeRuns) \{/gm)].map((found) => found[1]);
  equal(handedOut, ["keptMut", "writableRuns"], "the members of Live that hand out the kept store or the runs");
  // The patterns above find what they are for.
  const samples = ["live.writable(id).plain[index] = plain;", "slot as LevelW", "engine.live.kept.sweep();", "this.live.kept.revision += 1;", "(live.kept as KeptStore).link(user, inputs)", "const runs = live.runs;", "held as unknown as NodeRuns"];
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

/**
 * Rust's `toggled`: a session with two taps pending, its mirror, and a copy from before the taps.
 * With `keepUndo` the session has flushed once before, so its journal holds that flush's interval
 * and the boundary a failed flush undoes back to is not the journal's start.
 */
function toggled(keepUndo = false) {
  const { session, mirror } = open("session-updates", "Toggle", {}, { keepUndo });
  if (keepUndo) {
    session.dispatch(tap(session, mirror, 1));
    assert(flushInto(session, mirror) !== undefined, "the flush writes a batch");
    assert($session.dump(session).tables.journal[1] > 0, "the flush's interval is kept");
  }
  const [records, settled] = $session.dump(session).tables.journal;
  equal(records, settled, "the journal after a flush");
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

check("rollback.rs: a_failed_flush_undoes_its_table_writes", () => {
  for (const keepUndo of [false, true]) {
    for (const limit of ["maxLiveNodes", "maxBatchCells"]) {
      const what = `${limit}${keepUndo ? ", keepUndo" : ""}`;
      const { session, mirror, flushed: twin } = toggled(keepUndo);
      const first = session.nextDispatchSequence - 2;
      const [records, settled] = $session.dump(session).tables.journal;
      assert(records > settled, "the dispatches wrote marks");
      $session.setLimits(session, { [limit]: 1 });
      $session.probe.tableWrites = 0;
      const thrown = failure(() => session.flush());
      equal(thrown.limit?.name, limit);
      equal(thrown.note, `Discarded inputs: dispatch ${first}, dispatch ${first + 1}.`, what);
      assert($session.probe.tableWrites > 0, `${what}: the flush wrote the tables`);
      equal(tables(session), tables(twin), `${what}: the tables and marks, and the journal`);
      equal($session.dump(session).tables.comps.length, 0, `${what}: the marks`);
      equal(session.nextDispatchSequence, first + 2, `${what}: the inbound sequence is kept`);
      equal($session.dump(session).undo === null, !keepUndo, `${what}: the failed flush left the undo slot`);
      $session.setLimits(session, { maxLiveNodes: 2_000_000, maxBatchCells: 16_777_216 });
      // The twin never took the two taps, so its next dispatch is numbered two lower.
      session.dispatch(tap(session, mirror, 1));
      twin.dispatch(tap(twin, mirror, 1));
      const batch = flushInto(session, mirror);
      equal(hex(batch), hex(twin.flush()), what);
      equal(tables(session), tables(twin), what);
      reads(session, mirror);
    }
  }
});

check("rollback.rs: a_failed_reset_puts_the_tables_back", () => {
  for (const keepUndo of [false, true]) {
    const what = keepUndo ? "keepUndo" : "no undo";
    const { session, mirror, flushed: twin } = toggled(keepUndo);
    $session.setLimits(session, { maxBatchCells: 1 });
    $session.probe.tableWrites = 0;
    equal(failure(() => session.reset()).limit?.name, "maxBatchCells");
    assert($session.probe.tableWrites > 0, `${what}: the reset wrote the tables`);
    equal(tables(session), tables(twin), `${what}: the tables and marks`);
    $session.setLimits(session, { maxBatchCells: 16_777_216 });
    session.dispatch(tap(session, mirror, 1));
    twin.dispatch(tap(twin, mirror, 1));
    equal(hex(flushInto(session, mirror)), hex(twin.flush()), what);
    reads(session, mirror);
    equal(hex(session.reset()), hex(twin.reset()), `${what}: the reset`);
    equal(tables(session), tables(twin), what);
  }
});

check("rollback.rs: a_clone_that_fails_a_flush_leaves_both_sessions_whole", () => {
  for (const keepUndo of [false, true]) {
    const what = keepUndo ? "keepUndo" : "no undo";
    const { session, mirror, flushed } = toggled(keepUndo);
    const clone = $session.clone(session);
    equal($session.dump(clone).tables.journal, $session.dump(session).tables.journal, what);
    $session.setLimits(clone, { maxLiveNodes: 1 });
    failure(() => clone.flush());
    equal(tables(clone), tables(flushed), `${what}: the clone`);
    $session.setLimits(clone, { maxLiveNodes: 2_000_000 });
    reads(clone, mirror);
    const other = copyMirror(mirror);
    flushInto(session, mirror);
    reads(session, mirror);
    // The clone goes on from the flush it went back to.
    clone.dispatch(tap(clone, other, 1));
    assert(flushInto(clone, other) !== undefined, `${what}: the clone's flush writes a batch`);
    reads(clone, other);
  }
});

check("rollback.rs: a_call_whose_result_is_discarded_leaves_the_tables", () => {
  // A `realizeItem` that finds the item realized.
  const { session, mirror } = open("realized-items", "Roster");
  const item = realize(session, mirror, 0);
  const before = tables(session);
  assert($session.dump(session).tables.journal[0] > 0, "the realized item wrote the tables");
  const held = dump(session);
  equal(realize(session, mirror, 0), item, "the same item");
  equal(tables(session), before, "realizeItem: the tables and the journal");
  equal(dump(session), held, "realizeItem: the session");
  assert(flushInto(session, mirror) !== undefined, "the flush writes a batch");
  reads(session, mirror);
  // A `setArguments` that changes nothing.
  const sized = open("session-updates", "sized", { count: 3 });
  sized.session.dispatch(tap(sized.session, sized.mirror, 1));
  const marked = tables(sized.session);
  sized.session.setArguments({ count: 3 });
  equal(tables(sized.session), marked, "setArguments: the tables and the journal");
  assert(flushInto(sized.session, sized.mirror) !== undefined, "the flush writes a batch");
  reads(sized.session, sized.mirror);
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

/**
 * Rust's `panics_leave_the_tables`: runs `call` on copies of `from`, with a fault planted at each
 * of its journaled writes in turn, and checks each time that the session is as before the call,
 * and that the call made again then gives what it gives on a session that never faulted. Returns
 * how many fault points were tried.
 */
function faultsLeaveTheTables(name, from, call) {
  const counted = $session.clone(from);
  $session.probe.tableWrites = 0;
  call(counted);
  const writes = $session.probe.tableWrites;
  assert(writes > 0, `${name}: the call writes the tables or the marks`);
  const direct = $session.clone(from);
  const wrote = hex(call(direct));
  const flushedDirect = hex(direct.flush());
  const wanted = new HostMirror();
  wanted.apply(direct.reset());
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
    // The session is whole: the same call goes through, and what it leads to is right.
    equal(hex(call(copy)), wrote, `${name}, write ${point} of ${writes}: what the call made again writes`);
    equal(hex(copy.flush()), flushedDirect, `${name}, write ${point} of ${writes}: the flush after the call is made again`);
    const model = new HostMirror();
    model.apply(copy.reset());
    equal(model.readTagged(), wanted.readTagged(), `${name}, write ${point} of ${writes}: the output after the call is made again`);
  }
  return writes;
}

check("rollback.rs: a_call_that_panics_after_writes_leaves_the_tables_and_the_marks", () => {
  let points = 0;
  for (const keepUndo of [false, true]) {
    const what = keepUndo ? ", keepUndo" : "";
    const { session, mirror } = open("realized-items", "Roster", {}, { keepUndo });
    realize(session, mirror, 0);
    assert(flushInto(session, mirror) !== undefined, "the flush writes a batch");
    points += faultsLeaveTheTables(`realizeItem${what}`, session, (target) => {
      realize(target, mirror, 1);
    });
    // `Fix` gives the second contact another weight, which the realized items' list reads. A
    // dispatch that faulted was not taken, so the same batch is in sequence again.
    const bytes = tap(session, mirror, 5);
    points += faultsLeaveTheTables(`dispatch${what}`, session, (target) => {
      target.dispatch(bytes);
    });
    // The flush and the reset follow a `realizeItem`, so the call's start is not the last
    // successful flush, and the tables come back to the call's start.
    realize(session, mirror, 1);
    const [records, settled] = $session.dump(session).tables.journal;
    assert(records > settled, "the realized item wrote the tables");
    equal(settled > 0, keepUndo, "the flush's interval is kept with keepUndo alone");
    points += faultsLeaveTheTables(`flush${what}`, session, (target) => target.flush());
    points += faultsLeaveTheTables(`reset${what}`, session, (target) => target.reset());
  }
  // The same over a session with no realized item, as part B1 ran it.
  const { session, mirror } = open("session-updates", "Toggle");
  const bytes = tap(session, mirror, 0);
  points += faultsLeaveTheTables("Toggle dispatch", session, (target) => {
    target.dispatch(bytes);
  });
  session.dispatch(bytes);
  session.dispatch(tap(session, mirror, 2));
  points += faultsLeaveTheTables("Toggle flush", session, (target) => target.flush());
  points += faultsLeaveTheTables("Toggle reset", session, (target) => target.reset());
  assert(points >= 60, `only ${points} fault points were tried`);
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

// ------------------------------------------------------------- part B2: realized items

check("rollback.rs: a_failed_call_leaves_the_marks_it_found", () => {
  // Rust fails the second `realize_item` by the stack budget, which this runtime does not have:
  // here the item is one node past the node cap.
  const { session, mirror } = open("realized-items", "Roster");
  realize(session, mirror, 0);
  session.dispatch(tap(session, mirror, 5));
  const before = dump(session);
  assert($session.dump(session).tables.comps.length > 0, "the dispatch left no mark");
  $session.setLimits(session, { maxLiveNodes: session.liveNodes });
  equal(failure(() => realize(session, mirror, 1)).limit?.name, "maxLiveNodes");
  $session.setLimits(session, { maxLiveNodes: 1_000_000 });
  equal(dump(session), before, "the failed call");
  // The item's content counts against the item limit too, as it is made.
  $session.setLimits(session, { maxLiveItems: $session.liveItems(session) });
  equal(failure(() => realize(session, mirror, 1)).limit?.name, "maxLiveItems");
  $session.setLimits(session, { maxLiveItems: 4_000_000 });
  equal(dump(session), before, "the call failed by the item limit");
  assert(flushInto(session, mirror) !== undefined, "the flush writes a batch");
  const held = $session.dump(session).tables;
  equal([held.comps.length, held.journal], [0, [0, 0]], "the marks and the journal after the flush: no undo is kept by default");
  reads(session, mirror, { state: true });
});

check("a realized item that overflows the engine's stack in a flush fails alone (RF62)", () => {
  const { session, mirror } = open("realized-items", "Roster");
  const items = [0, 1, 2].map((index) => realize(session, mirror, index));
  assert(flushInto(session, mirror) !== undefined, "the flush writes a batch");
  // `Fix` gives the second contact the weight 4, which its item's `Counter start={Item.weight}`
  // reads. The hole that evaluates to it then recurses until the engine's stack ends, as content
  // nested past it does: a real `RangeError`, thrown inside the item's step of the flush.
  const bodies = $session.bodies;
  const run = bodies.run;
  let overflowed = 0;
  bodies.run = function (...given) {
    const value = run.apply(this, given);
    if (value === 4) {
      overflowed += 1;
      const deeper = () => deeper() + 1;
      deeper();
    }
    return value;
  };
  let batch;
  try {
    equal(session.dispatch(tap(session, mirror, 5)).stale, []);
    batch = flushInto(session, mirror);
  } finally {
    bodies.run = run;
  }
  equal(overflowed, 1, "the holes that overflowed");
  assert(batch !== undefined, "the flush goes through and writes a batch");
  const failed = session.itemFailures();
  equal(failed.map((entry) => entry.item), [items[1]], "the items the flush emptied");
  equal([failed[0].diagnostics[0].code, failed[0].diagnostics[0].limit], ["nx-ir-resource-limit", { name: "engine" }]);
  equal(itemsOf(session), items, "every item stays realized");
  const contents = [...mirror.realizedItems].sort(([a], [b]) => a - b).map(([, item]) => stable(item.content));
  assert(contents[0] !== contents[1] && contents[2] !== contents[1], "only the failed item is emptied");
  reads(session, mirror, { state: true });
  // The item is built again when its item changes: `Break` gives the contact another weight.
  equal(session.dispatch(tap(session, mirror, 4)).stale, []);
  assert(flushInto(session, mirror) !== undefined, "the flush writes a batch");
  equal(session.itemFailures(), [], "the item failures after the item is built again");
  reads(session, mirror, { state: true });
});

check("mod.rs: a_flush_guards_the_items_it_works_in_and_not_each_kept_item", () => {
  const { session, mirror } = open("realized-items", "Roster");
  for (let index = 0; index < 3; index += 1) {
    realize(session, mirror, index);
  }
  assert(flushInto(session, mirror) !== undefined, "the flush writes a batch");
  // `Fix` gives the second contact another weight: three items are kept, one has work.
  equal(session.dispatch(tap(session, mirror, 5)).stale, []);
  $session.probe.guards = 0;
  assert(flushInto(session, mirror) !== undefined, "the flush writes a batch");
  equal(itemsOf(session).length, 3, "the realized items");
  equal($session.probe.guards, 1, "one guard for the one item with work");
});

/** The first record of a tagged value, in document order, that has an `ItemTemplate` field. */
function listOf(tagged) {
  if (Array.isArray(tagged?.list)) {
    return tagged.list.map(listOf).find((found) => found !== undefined);
  }
  if (tagged?.fields === undefined) {
    return undefined;
  }
  return tagged.fields.ItemTemplate !== undefined ? tagged.fields : Object.values(tagged.fields).map(listOf).find((found) => found !== undefined);
}

/** A tagged value of the realized-items lists as the canonical value it reads as. */
function untagged(tagged) {
  if (tagged.string !== undefined) {
    return tagged.string;
  }
  if (tagged.int !== undefined) {
    return Number(tagged.int);
  }
  if (tagged.bool !== undefined) {
    return tagged.bool;
  }
  if (tagged.list !== undefined) {
    return tagged.list.map(untagged);
  }
  if (tagged.function !== undefined) {
    return { $type: "Function", module: tagged.function.module, name: tagged.function.name };
  }
  const name = tagged.record ?? tagged.element;
  assert(name !== undefined, `no canonical form is written here for ${stable(tagged)}`);
  return { $type: name, ...Object.fromEntries(Object.entries(tagged.fields).map(([field, inner]) => [field, untagged(inner)])) };
}

/** A canonical value with its record fields in one order. */
const sorted = (value) => (Array.isArray(value)
  ? value.map(sorted)
  : typeof value === "object" && value !== null
    ? Object.fromEntries(Object.keys(value).sort().map((key) => [key, sorted(value[key])]))
    : value);

/** Rust's `realized`: starts `root`, realizes every item of its first list, and returns the mirror with the item ids in list order. */
function realizedAll(root, indexParam) {
  const { session, mirror } = open("realized-items", root);
  const sources = listOf(mirror.readTagged())?.ItemsSource;
  const count = sources?.list?.length ?? (sources === undefined ? 0 : 1);
  assert(count > 0, `${root}: the list holds no items`);
  const items = [];
  for (let index = 0; index < count; index += 1) {
    items.push(realize(session, mirror, index, indexParam));
  }
  assert(flushInto(session, mirror) !== undefined, `${root}: a batch for the items`);
  return { session, mirror, items };
}

check("session_items.rs: a_realized_item_is_what_calling_its_template_gives", () => {
  const linked = program("realized-items");
  let checked = 0;
  for (const [root, indexParam] of [["Notes", "Index"], ["Things", "Index"], ["Scaled", "Index"], ["Scraps", null]]) {
    const { mirror, items } = realizedAll(root, indexParam);
    const fields = listOf(mirror.readTagged());
    const template = untagged(fields.ItemTemplate);
    const sources = fields.ItemsSource.list ?? [fields.ItemsSource];
    const contents = new Map(mirror.readItemsTagged().map((held) => [held.item, held.content]));
    items.forEach((item, index) => {
      const args = { Item: untagged(sources[index]), ...(indexParam === null ? {} : { [indexParam]: index }) };
      const called = callFunction(linked, template, args);
      const content = contents.get(item);
      assert(content !== undefined, `${root} item ${index}: the item is not realized`);
      equal(sorted(untagged(content)), sorted(called), `${root} item ${index}: what the session built against what the call gives`);
      checked += 1;
    });
  }
  assert(checked >= 10, `${checked} items checked`);
});

check("session_items.rs: a_realized_item_reads_the_overrides_around_its_list", () => {
  // `Roster` places its list under `provide env.mode="dark"`, and `ContactRow` reads `env.mode`:
  // a realized item reads the override around its list, where a call of the template from the
  // host reads the root's "light".
  const { mirror, items } = realizedAll("Roster", "Index");
  const content = mirror.readItemsTagged().find((held) => held.item === items[1]).content;
  equal([content.record, content.fields.title], ["Panel", { string: "kai #1" }], "the row");
  const children = content.fields.children.list;
  // The counter the row holds is rendered, the label reads the override, and the button is the row's own.
  equal(children.map((child) => child.fields.title ?? child.fields.text ?? child.fields.label), [{ string: "count 1" }, { string: "dark" }, { string: "Log" }], "the row's children");
  const linked = program("realized-items");
  const fields = listOf(mirror.readTagged());
  const called = callFunction(linked, untagged(fields.ItemTemplate), { Item: untagged(fields.ItemsSource.list[1]), Index: 1 });
  assert(stable(called).includes('"light"') && !stable(called).includes('"dark"'), "a call of the template from the host reads the root's value");
});

check("spec: a sink that takes no items refuses a realization, and one that takes them is told them", () => {
  const linked = program("realized-items");
  const log = [];
  const none = { ...recordingSink(log), takesItems: false };
  const session = startSession(linked, { root: "Roster", sink: none });
  const model = open("realized-items", "Roster");
  const node = nodesWithField(model.mirror, LIST.template)[0];
  const before = dump(session);
  equal(codeOf(() => session.realizeItem({ node, ...LIST, index: 0, indexParam: "Index" })), "nx-session-item");
  equal(dump(session), before, "the session after the refusal");
  equal(session.flush(), undefined, "nothing is pending after the refusal");
  equal(log.length, 1, "the sink was told the first build alone");
  // A sink that takes items is told the realization, the index a later insert gives it, and the release.
  const told = [];
  const taking = startSession(linked, { root: "Roster", sink: recordingSink(told) });
  const item = taking.realizeItem({ node, ...LIST, index: 1, indexParam: "Index" });
  const realizedOps = taking.flush().ops;
  equal(realizedOps.filter((op) => op.op.startsWith("item")).map((op) => [op.op, op.item, op.index]), [["itemRealize", item, 1]], "the realization");
  // `Insert` puts a contact before it.
  taking.dispatchActions([{ token: handlersOf(model.mirror)[0], action: TAPPED }]);
  equal(taking.flush().ops.filter((op) => op.op.startsWith("item")), [{ op: "itemIndex", item, index: 2 }], "the item's new index");
  taking.releaseItem(item);
  equal(taking.flush().ops.filter((op) => op.op.startsWith("item")), [{ op: "itemRelease", item }], "the release");
  equal(itemsOf(taking), [], "the session holds no item");
});

// --------------------------------------------------- part B3: Rust's session tests, `undo.rs`

/** Rust's `counter`: a `Counter` started with `keepUndo`, tapped and flushed once, so that the flush to undo is not the session's first. */
function counter() {
  const { session, mirror } = open("session-updates", "Counter", { start: 3 }, { keepUndo: true });
  session.dispatch(tap(session, mirror, 0));
  assert(flushInto(session, mirror) !== undefined, "the flush writes a batch");
  return { session, mirror };
}

/**
 * Rust's `assert_undone`: the session holds what `before`, a copy taken at the flush it went back
 * to, holds: the tree, the tables and the marks, the numbering of what comes next, the realized
 * items and their failures and the epoch, with an empty journal, no input pending and no flush
 * left to undo. The inbound sequence is the undo's own to keep or to give back.
 */
function assertUndone(session, before, what) {
  const [found, wanted] = [session, before].map((held) => JSON.parse(stable($session.dump(held))));
  equal(found.tables.journal, [0, 0], `${what}: the journal`);
  equal(found.tables.comps.length, 0, `${what}: the marks`);
  equal([found.inputs, found.undo], [[], null], `${what}: no input is pending and one flush is undone`);
  equal(
    found,
    { ...wanted, undo: null, inbound: found.inbound, caches: found.caches, tables: { ...wanted.tables, journal: [0, 0] } },
    `${what}: the session against the one at the flush before`,
  );
}

const sequenceOf = (batch) => decodeBatch(batch).header.sequence;

check("undo.rs: an_undone_flush_discards_the_tap", () => {
  const { session, mirror } = counter();
  const before = $session.clone(session);
  session.dispatch(tap(session, mirror, 0));
  const refused = session.flush();
  assert(refused !== undefined, "the flush writes a batch");
  equal(session.undoFlush(), ["dispatch 1"], "the discarded inputs");
  assertUndone(session, before, "flush");
  // The dispatch stays taken, as after a failed flush.
  equal(session.nextDispatchSequence, 2);
  equal(session.flush(), undefined);
  reads(session, mirror);
  // The host's mirror never applied the refused batch: its token is the session's.
  session.dispatch(tap(session, mirror, 0));
  const batch = flushInto(session, mirror);
  equal(sequenceOf(batch), sequenceOf(refused), "the batch is numbered as the refused one was");
  reads(session, mirror);
});

check("undo.rs: an_undone_flush_drops_the_items_it_wrote", () => {
  const { session, mirror } = open("realized-items", "Roster", {}, { keepUndo: true });
  const first = realize(session, mirror, 0);
  assert(flushInto(session, mirror) !== undefined, "the flush writes a batch");
  const before = $session.clone(session);
  const second = realize(session, mirror, 1);
  session.releaseItem(first);
  assert(session.flush() !== undefined, "the flush writes a batch");
  equal(itemsOf(session), [second]);
  equal(session.undoFlush(), [`realizeItem ${second}`, `releaseItem ${first}`], "the discarded inputs");
  assertUndone(session, before, "items");
  equal(itemsOf(session), [first]);
  // The session goes on: the same item again, a tap, and a flush the old mirror applies.
  equal(realize(session, mirror, 1), second, "the item's id");
  assert(flushInto(session, mirror) !== undefined, "the flush writes a batch");
  reads(session, mirror);
  session.dispatch(tap(session, mirror, 5));
  assert(flushInto(session, mirror) !== undefined, "the flush writes a batch");
  reads(session, mirror, { state: true });
});

check("undo.rs: an_undone_reset_gives_back_the_epoch", () => {
  const { session, mirror } = counter();
  const before = $session.clone(session);
  session.dispatch(tap(session, mirror, 0));
  session.reset();
  equal([$session.dump(session).epoch, session.nextDispatchSequence], [1, 0]);
  equal(session.undoFlush(), ["dispatch 1"], "the discarded inputs");
  assertUndone(session, before, "reset");
  // The dispatch the reset flushed stays taken.
  equal([$session.dump(session).epoch, session.nextDispatchSequence], [0, 2]);
  session.dispatch(tap(session, mirror, 0));
  assert(flushInto(session, mirror) !== undefined, "the flush writes a batch");
  reads(session, mirror);
});

check("undo.rs: an_undone_flush_discards_the_inputs_taken_after_it", () => {
  const { session, mirror } = open("realized-items", "Roster", {}, { keepUndo: true });
  const first = realize(session, mirror, 0);
  assert(flushInto(session, mirror) !== undefined, "the flush writes a batch");
  const before = $session.clone(session);
  // `Extra` adds a label beside the list. The host refuses the batch and, before it undoes, takes
  // a second tap and realizes and releases an item.
  session.dispatch(tap(session, mirror, 6));
  assert(session.flush() !== undefined, "the flush writes a batch");
  session.dispatch(tap(session, mirror, 6));
  const second = realize(session, mirror, 1);
  session.releaseItem(first);
  const [records, settled] = $session.dump(session).tables.journal;
  assert(settled > 0 && records > settled, "the journal holds the flush's interval and the inputs since");
  equal(session.undoFlush(), ["dispatch 0", "dispatch 1", `realizeItem ${second}`, `releaseItem ${first}`], "the discarded inputs");
  assertUndone(session, before, "inputs after a flush");
  equal(itemsOf(session), [first]);
  equal(session.flush(), undefined);
  reads(session, mirror);
  session.dispatch(tap(session, mirror, 6));
  assert(flushInto(session, mirror) !== undefined, "the flush writes a batch");
  reads(session, mirror);
});

check("undo.rs: an_undone_reset_discards_the_inputs_taken_after_it", () => {
  const { session, mirror } = counter();
  const before = $session.clone(session);
  session.dispatch(tap(session, mirror, 0));
  const rebuilt = new HostMirror();
  rebuilt.apply(session.reset());
  session.dispatch(tap(session, rebuilt, 0));
  equal(session.undoFlush(), ["dispatch 1", "dispatch 0"], "the discarded inputs");
  assertUndone(session, before, "inputs after a reset");
  equal(session.nextDispatchSequence, 2);
  session.dispatch(tap(session, mirror, 0));
  assert(flushInto(session, mirror) !== undefined, "the flush writes a batch");
  reads(session, mirror);
});

check("undo.rs: an_undo_after_a_failed_flush_undoes_the_flush_before", () => {
  const { session, mirror } = counter();
  const before = $session.clone(session);
  session.dispatch(tap(session, mirror, 0));
  const applied = copyMirror(mirror);
  applied.apply(session.flush());
  session.dispatch(tap(session, applied, 0));
  // The flush writes one cell and makes no node: the fuel is what stops it.
  $session.setLimits(session, { maxFuel: 0 });
  equal(failure(() => session.flush()).note, "Discarded inputs: dispatch 2.");
  $session.setLimits(session, { maxFuel: 10_000_000 });
  assert($session.dump(session).undo !== null, "the failed flush left the slot");
  equal(session.undoFlush(), ["dispatch 1"], "the discarded inputs");
  assertUndone(session, before, "after a failed flush");
  session.dispatch(tap(session, mirror, 0));
  assert(flushInto(session, mirror) !== undefined, "the flush writes a batch");
  reads(session, mirror);
});

check("undo.rs: a_second_undo_fails_and_changes_nothing", () => {
  const { session, mirror } = counter();
  const before = $session.clone(session);
  session.dispatch(tap(session, mirror, 0));
  assert(session.flush() !== undefined, "the flush writes a batch");
  session.undoFlush();
  const undone = dump(session);
  equal(codeOf(() => session.undoFlush()), "nx-session-undo");
  equal(dump(session), undone, "the session after the second undo");
  assertUndone(session, before, "twice");
  // A flush with no input is not a flush to undo.
  equal(session.flush(), undefined);
  equal(codeOf(() => session.undoFlush()), "nx-session-undo");
  session.dispatch(tap(session, mirror, 0));
  assert(flushInto(session, mirror) !== undefined, "the flush writes a batch");
  // And it leaves the flush before it to undo.
  equal(session.flush(), undefined);
  assert($session.dump(session).undo !== null, "a flush with no input took the flush to undo");
  reads(session, mirror);
  const started = open("session-updates", "Counter", {}, { keepUndo: true }).session;
  equal(codeOf(() => started.undoFlush()), "nx-session-undo", "a start is not undone");
});

check("undo.rs: a_panic_in_an_undo_changes_nothing", () => {
  const { session, mirror } = counter();
  const before = $session.clone(session);
  session.dispatch(tap(session, mirror, 0));
  assert(session.flush() !== undefined, "the flush writes a batch");
  const flushed = dump(session);
  $session.probe.faultAtCall = true;
  let faulted = false;
  try {
    session.undoFlush();
  } catch (error) {
    faulted = error.diagnostics === undefined && error.name === "ProbeFault";
  }
  $session.probe.faultAtCall = false;
  assert(faulted, "the undo does not fault");
  equal(dump(session), flushed, "the session after the fault, with the flush still to undo");
  session.undoFlush();
  assertUndone(session, before, "after a fault");
  session.dispatch(tap(session, mirror, 0));
  assert(flushInto(session, mirror) !== undefined, "the flush writes a batch");
  reads(session, mirror);
});

check("a copy of a session owes no run of the session's after each undoes a flush (RF91)", () => {
  // An update leaves the id of each row it relabels owed a run, which the flush charges.
  const { session, mirror } = open("rows", "Page", { count: 12 }, { keepUndo: true });
  const before = $session.clone(session);
  const first = copyMirror(mirror);
  session.dispatch(tap(session, mirror, 2));
  assert(session.flush() !== undefined, "the flush writes a batch");
  const copy = $session.clone(session);
  session.undoFlush();
  assertUndone(session, before, "the session");
  // The session goes on: with twelve more rows its update owes a run the copy's did not.
  session.dispatch(tap(session, mirror, 1));
  assert(flushInto(session, mirror) !== undefined, "the flush writes a batch");
  session.dispatch(tap(session, mirror, 2));
  assert(flushInto(session, mirror) !== undefined, "the flush writes a batch");
  copy.undoFlush();
  assertUndone(copy, before, "the copy");
  // The copy's next flush is the one a session that never was copied makes.
  for (const held of [copy, before]) {
    held.dispatch(tap(held, first, 2));
  }
  equal(hex(copy.flush()), hex(before.flush()), "the copy's flush");
  equal([copy.fuelSpent, tables(copy)], [before.fuelSpent, tables(before)], "the fuel and the tables");
});

check("a copy of a session keeps its own noted strings after each undoes a flush (RF93)", () => {
  // An update notes the labels it replaces; the flush that checks them journals the noted list.
  const { session, mirror } = open("rows", "Page", { count: 12 }, { keepUndo: true });
  session.dispatch(tap(session, mirror, 2));
  assert(flushInto(session, mirror) !== undefined, "the flush writes a batch");
  const before = $session.clone(session);
  session.dispatch(tap(session, mirror, 2));
  assert(flushInto(session, mirror) !== undefined, "the flush writes a batch");
  const copy = $session.clone(session);
  session.undoFlush();
  session.dispatch(tap(session, mirror, 4));
  assert(session.flush() !== undefined, "the flush writes a batch");
  copy.undoFlush();
  assertUndone(copy, before, "the copy");
});

check("a copy of a session keeps its own tables after each undoes a reset (RF93)", () => {
  const { session, mirror } = open("rows", "Page", { count: 12 }, { keepUndo: true });
  session.dispatch(tap(session, mirror, 2));
  assert(flushInto(session, mirror) !== undefined, "the flush writes a batch");
  const before = $session.clone(session);
  const first = copyMirror(mirror);
  session.reset();
  const copy = $session.clone(session);
  session.undoFlush();
  copy.undoFlush();
  // The session goes on and gives new strings ids; the copy's tables must not see them.
  session.dispatch(tap(session, mirror, 2));
  assert(session.flush() !== undefined, "the flush writes a batch");
  assertUndone(copy, before, "the copy");
  for (const held of [copy, before]) {
    held.dispatch(tap(held, first, 2));
  }
  equal(hex(copy.flush()), hex(before.flush()), "the copy's flush");
});

check("undo.rs: a_session_keeps_no_undo_by_default", () => {
  const { session, mirror } = open("session-updates", "Counter");
  for (let round = 0; round < 2; round += 1) {
    session.dispatch(tap(session, mirror, 0));
    assert(flushInto(session, mirror) !== undefined, "the flush writes a batch");
    const held = $session.dump(session);
    equal([held.tables.journal, held.undo], [[0, 0], null], "the journal and the slot after a flush");
  }
  const before = dump(session);
  const thrown = failure(() => session.undoFlush());
  equal(thrown.code, "nx-session-undo");
  assert(thrown.message.includes("keepUndo"), thrown.message);
  equal(dump(session), before, "the session after the refusal");
  reads(session, mirror);
  session.reset();
  const held = $session.dump(session);
  equal([held.tables.journal, held.undo], [[0, 0], null], "the journal and the slot after a reset");
});

check("undo.rs: a_first_build_leaves_an_empty_journal", () => {
  // Rust's test also reads the journal of its rebuild model, which this runtime does not have.
  const built = $session.dump(open("session-updates", "Toggle", {}, { keepUndo: true }).session);
  equal([built.tables.journal, built.undo], [[0, 0], null], "the journal and the slot of a first build");
  // A flush interval is kept from the first flush on, and replaced by the next.
  const { session, mirror } = counter();
  const [, kept] = $session.dump(session).tables.journal;
  assert(kept > 0, "the flush's interval is kept");
  session.dispatch(tap(session, mirror, 0));
  assert($session.dump(session).tables.journal[0] > kept, "the dispatch wrote the journal");
  assert(session.flush() !== undefined, "the flush writes a batch");
  const [records, settled] = $session.dump(session).tables.journal;
  equal(records, settled, "the journal holds the last flush's interval alone");
});

check("undo.rs: an_item_realized_and_updated_in_one_flush_holds_live_handlers", () => {
  const { session, mirror } = open("realized-items", "Roster");
  realize(session, mirror, 0);
  flushInto(session, mirror);
  realize(session, mirror, 1);
  // `Fix` changes the weight of the item just realized.
  session.dispatch(tap(session, mirror, 5));
  flushInto(session, mirror);
  reads(session, mirror, { state: true });
  const handlers = handlersOf(mirror);
  assert(handlers.length > 8, "the mirror holds the items' handlers");
  for (let handler = 0; handler < handlers.length; handler += 1) {
    equal(session.dispatch(tap(session, mirror, handler)).stale, [], `handler ${handler} is held`);
  }
});

check("mod.rs: a one-hole dispatch and flush copy the same with keepUndo, and the undo copies nothing", () => {
  // The `keep_undo` half of Rust's `a_one_hole_dispatch_and_flush_copy_no_table`.
  const probe = $session.probe;
  const taken = () => {
    const counts = [probe.pageCopies, probe.slotCopies, probe.wholeCopies, probe.tableWrites];
    [probe.pageCopies, probe.slotCopies, probe.wholeCopies, probe.tableWrites] = [0, 0, 0, 0];
    return counts;
  };
  const run = (keepUndo) => {
    const { session, mirror } = open("session-updates", "sized", { count: 2000 }, { keepUndo });
    // A first tap, so that the measured one is not the session's first flush.
    for (const handler of [700, 701]) {
      session.dispatch(tap(session, mirror, handler));
      assert(flushInto(session, mirror) !== undefined, "the flush writes a batch");
    }
    const bytes = tap(session, mirror, 1200);
    taken();
    session.dispatch(bytes);
    const dispatched = taken();
    assert(session.flush() !== undefined, "the flush writes a batch");
    const flushed = taken();
    if (keepUndo) {
      // The host refuses the batch: the session goes back with no copy.
      session.undoFlush();
    }
    return { dispatched, flushed, undone: taken() };
  };
  const [plain, kept] = [run(false), run(true)];
  equal(kept.dispatched, plain.dispatched, "what the dispatch copies with keepUndo");
  equal(kept.flushed, plain.flushed, "what the flush copies with keepUndo");
  equal([plain.dispatched[0], plain.flushed[0]], [1, 1], "the pages the dispatch and the flush copied");
  equal(kept.undone.slice(0, 3), [0, 0, 0], "the undo copies no page, no slot and no part of the tree");
});

// ------------------------------------------------ stage 3: Rust's reload tests, `reloading.rs`

/** Rust's `started`: a session on a root of `hot-reload`. */
const started = (root, keepUndo = false, args = {}) => open("hot-reload", root, args, keepUndo ? { keepUndo: true } : {});
const edited = () => program("hot-reload.v2");

/** Rust's `taps`: taps the `handler`-th handler `times` times, flushing after each. */
function taps(session, mirror, handler, times) {
  for (let count = 0; count < times; count += 1) {
    session.dispatch(tap(session, mirror, handler));
    assert(flushInto(session, mirror) !== undefined, "the tap's flush writes a batch");
  }
}

/** Rust's `reload`: reloads, and gives the report and a fresh mirror that applied the batch, which reads as the session's own output. */
function reloaded(session, into, options) {
  const done = session.reload(into, options);
  const mirror = new HostMirror();
  applyTo(mirror, done.batch);
  reads(session, mirror);
  equal($session.dump(session).report, done.report, "the report the session keeps");
  return { report: done.report, mirror };
}

/** Rust's `titles`: the titles and texts of the output, in document order. */
function titles(mirror) {
  const out = [];
  const walk = (value) => {
    if (Array.isArray(value)) {
      value.forEach(walk);
    } else if (typeof value === "object" && value !== null) {
      const fields = value.fields;
      if (typeof fields === "object" && fields !== null && !Array.isArray(fields)) {
        for (const name of ["title", "text"]) {
          const text = fields[name]?.string;
          if (typeof text === "string") {
            out.push(text);
          }
        }
        for (const [name, held] of Object.entries(fields)) {
          if (name !== "title" && name !== "text") {
            walk(held);
          }
        }
      } else {
        Object.values(value).forEach(walk);
      }
    }
  };
  walk(mirror.readTagged());
  return out;
}

const paths = (entries) => entries.map((entry) => entry.path);
const NO_REPORT = { all: false, changed: [], below: [], unmatched: [] };

/** Rust's `assert_unchanged`: the session holds what it held before the call, and spent no fuel the host can see. */
function assertUnchanged(session, before, what) {
  equal(dump(session), before.dump, `${what}: the session`);
  equal([session.fuelSpent, session.nextDispatchSequence], [before.fuel, before.inbound], `${what}: the fuel and the inbound sequence`);
}
const held = (session) => ({ dump: dump(session), fuel: session.fuelSpent, inbound: session.nextDispatchSequence });

check("reloading.rs: a_label_edit_keeps_the_count", () => {
  const { session, mirror } = started("Labeled");
  taps(session, mirror, 0, 2);
  equal(titles(mirror), ["before", "count 5"]);
  const done = session.reload(edited());
  const header = decodeBatch(done.batch).header;
  equal([header.reset, header.epoch, header.sequence], [true, 1, 0], "the batch's frame");
  equal(done.report, NO_REPORT);
  const after = new HostMirror();
  applyTo(after, done.batch);
  equal(titles(after), ["after", "count 5"]);
  equal([$session.dump(session).epoch, session.nextDispatchSequence, $session.dump(session).now.live.sequence], [1, 0, 1]);
  equal(session.flush(), undefined, "nothing to flush");
  taps(session, after, 0, 1);
  equal(titles(after), ["after", "count 6"]);
  reads(session, after);
});

check("reloading.rs: a_reload_takes_the_pending_inputs", () => {
  const { session, mirror } = started("Labeled");
  session.dispatch(tap(session, mirror, 0));
  const { report, mirror: after } = reloaded(session, edited());
  equal(report, NO_REPORT);
  equal(titles(after), ["after", "count 4"]);
  equal(session.flush(), undefined, "nothing to flush");
});

check("reloading.rs: a_pending_input_that_removes_an_instance_is_seen", () => {
  const { session, mirror } = started("Gate");
  taps(session, mirror, 2, 2);
  equal(titles(mirror), ["gate", "first 0", "second 2"]);
  session.dispatch(tap(session, mirror, 0));
  const { report, mirror: after } = reloaded(session, edited());
  equal(report, NO_REPORT);
  equal(titles(after), ["gate v2", "second 2"]);
});

check("reloading.rs: a_token_from_before_a_reload_is_stale", () => {
  const { session, mirror } = started("Labeled");
  const old = tap(session, mirror, 0);
  const { mirror: after } = reloaded(session, edited());
  const outcome = session.dispatch(old);
  equal([outcome.stale.length, outcome.effects.length, session.nextDispatchSequence], [1, 0, 0]);
  equal(session.flush(), undefined, "nothing to flush");
  equal(titles(after), ["after", "count 3"]);
});

check("reloading.rs: a_reload_releases_the_realized_items", () => {
  const { session, mirror } = started("Listed");
  realize(session, mirror, 0);
  realize(session, mirror, 1);
  assert(flushInto(session, mirror) !== undefined, "the flush writes a batch");
  taps(session, mirror, 0, 1);
  equal(itemsOf(session), [0, 1]);
  const { report, mirror: after } = reloaded(session, edited());
  equal(report, NO_REPORT);
  equal(itemsOf(session), []);
  equal(after.readItemsTagged(), []);
  equal(titles(after), ["listed v2"]);
  equal(realize(session, after, 1), 0, "the first item after the reload");
});

check("reloading.rs: a_reload_leaves_the_tables_of_a_first_build", () => {
  for (const keepUndo of [false, true]) {
    const fresh = startSession(edited(), { root: "Labeled" });
    const { session } = started("Labeled", keepUndo);
    reloaded(session, edited());
    const [found, wanted] = [$session.dump(session).tables, $session.dump(fresh).tables];
    equal(found, wanted, `with keepUndo ${keepUndo}: the tables against a session started on the new program`);
    equal(found.journal, [0, 0], "no journal");
    equal($session.dump(session).undo !== null, keepUndo, "the undo slot");
    // The larger tree's tables shrink to what the new output uses.
    const { session: larger, mirror } = started("Fields", keepUndo);
    taps(larger, mirror, 0, 1);
    const strings = $session.dump(larger).tables.strings.length;
    reloaded(larger, edited());
    assert($session.dump(larger).tables.strings.length <= strings + 8, "the strings after the reload");
    equal($session.dump(larger).tables.journal, [0, 0], "no journal");
  }
});

check("reloading.rs: an_unchanged_component_keeps_its_state_beside_a_changed_one", () => {
  const { session, mirror } = started("Forms");
  taps(session, mirror, 0, 3);
  taps(session, mirror, 1, 2);
  equal(titles(mirror), ["forms", "count 3", "form xx"]);
  const { report, mirror: after } = reloaded(session, edited());
  equal(titles(after), ["forms", "count 3", "form ", "clean"]);
  equal(report, { all: false, changed: [{ component: "Form", module: "main.nx", path: "Forms#0/Form#0" }], below: [], unmatched: [] });
});

check("reloading.rs: a_union_case_held_in_an_object_is_data", () => {
  const { session, mirror } = started("Cases");
  for (let handler = 0; handler < 5; handler += 1) {
    taps(session, mirror, handler, 1);
  }
  const { report, mirror: after } = reloaded(session, edited());
  equal(report, NO_REPORT);
  equal(titles(after), ["cases after", "toned 1", "shaded 1", "moody 1", "tones 1", "kept 1"]);
});

check("reloading.rs: a_reset_parent_resets_its_children", () => {
  const { session, mirror } = started("Wizards");
  for (let handler = 0; handler < 3; handler += 1) {
    taps(session, mirror, handler, 2);
  }
  equal(titles(mirror), ["wizards", "step 2", "answer 2", "beside 2"]);
  const { report, mirror: after } = reloaded(session, edited());
  equal(titles(after), ["wizards", "step 0", "open", "answer 0", "beside 2"]);
  equal([paths(report.changed), paths(report.below), report.unmatched], [["Wizards#0/Wizard#0"], ["Wizards#0/Wizard#0/Counter#0"], []]);
});

check("reloading.rs: a_changed_child_under_a_changed_parent_is_changed", () => {
  const { session, mirror } = started("Layers");
  for (let handler = 0; handler < 3; handler += 1) {
    taps(session, mirror, handler, 1);
  }
  equal(titles(mirror), ["layers", "outer 1", "inner 1", "kept 1"]);
  const { report, mirror: after } = reloaded(session, edited());
  equal(titles(after), ["layers after", "outer 0", "inner ", "kept 0"]);
  equal([paths(report.changed), paths(report.below), report.unmatched], [
    ["Layers#0/Outer#0", "Layers#0/Outer#0/Inner#0"], ["Layers#0/Outer#0/Counter#0"], [],
  ]);
});

check("reloading.rs: a_changed_state_declaration_resets_and_a_reordered_one_keeps", () => {
  const { session, mirror } = started("Fields");
  for (let handler = 0; handler < handlersOf(mirror).length; handler += 1) {
    taps(session, mirror, handler, 1);
  }
  equal(titles(mirror), ["fields", "removed 2 2", "renamed 1", "retyped 1", "reordered 2 xx", "plotted 2 2", "aliased 1", "holder 2", "boxed 1"]);
  const { report, mirror: after } = reloaded(session, edited());
  equal(titles(after), ["fields", "removed 1", "renamed 0", "retyped ", "reordered 2 xx", "plotted 1 2", "aliased ", "holder 1", "boxed 0"]);
  equal(paths(report.changed), [
    "Fields#0/Removed#0", "Fields#0/Renamed#0", "Fields#0/Retyped#0", "Fields#0/Plotted#0", "Fields#0/Aliased#0", "Fields#0/Holder#0", "Fields#0/Boxed#0",
  ]);
  equal([report.below, report.unmatched], [[], []]);
  // Reloaded with itself, the new program keeps every one of them.
  for (let handler = 0; handler < handlersOf(after).length; handler += 1) {
    taps(session, after, handler, 1);
  }
  const before = titles(after);
  const again = reloaded(session, edited());
  equal(again.report, NO_REPORT);
  equal(titles(again.mirror), before);
});

check("reloading.rs: a_stateless_component_that_gains_state_resets_its_subtree", () => {
  const { session, mirror } = started("Shells");
  taps(session, mirror, 0, 3);
  taps(session, mirror, 1, 1);
  equal(titles(mirror), ["shells", "shell", "inside 3", "outside 1"]);
  const { report, mirror: after } = reloaded(session, edited());
  equal(titles(after), ["shells", "shell open", "inside 0", "outside 1"]);
  equal([paths(report.changed), paths(report.below), report.unmatched], [["Shells#0/Shell#0"], ["Shells#0/Shell#0/Counter#0"], []]);
});

check("reloading.rs: a_renamed_component_starts_over", () => {
  const { session, mirror } = started("Renames");
  taps(session, mirror, 0, 3);
  taps(session, mirror, 1, 1);
  equal(titles(mirror), ["renames", "tally 3", "count 1"]);
  const { report, mirror: after } = reloaded(session, edited());
  equal(titles(after), ["renames", "tally 0", "count 1"]);
  equal(report, { all: false, changed: [], below: [], unmatched: [{ component: "Old", module: "main.nx", path: "Renames#0/Old#0" }] });
});

check("reloading.rs: elements_do_not_count_and_the_order_of_instances_does", () => {
  const wrapped = started("Wrapped");
  taps(wrapped.session, wrapped.mirror, 0, 3);
  const first = reloaded(wrapped.session, edited());
  equal([first.report, titles(first.mirror)], [NO_REPORT, ["wrapped", "inner", "count 3"]]);
  const inserted = started("Inserted");
  taps(inserted.session, inserted.mirror, 0, 3);
  equal(titles(inserted.mirror), ["inserted", "b 3"]);
  const second = reloaded(inserted.session, edited());
  equal([second.report, titles(second.mirror)], [NO_REPORT, ["inserted", "a 3", "b 0"]]);
});

check("reloading.rs: keyed_rows_keep_their_state_by_key", () => {
  const keyed = started("Keyed");
  taps(keyed.session, keyed.mirror, 2, 2);
  taps(keyed.session, keyed.mirror, 0, 1);
  equal(titles(keyed.mirror), ["keyed", "row 4", "row 3", "row 1"]);
  const first = reloaded(keyed.session, edited());
  equal([first.report, titles(first.mirror)], [NO_REPORT, ["keyed rows", "row 4", "row 3", "row 1"]]);
  const grid = started("Grid");
  taps(grid.session, grid.mirror, 2, 5);
  taps(grid.session, grid.mirror, 6, 7);
  taps(grid.session, grid.mirror, 0, 1);
  const cells = ["cell 21", "cell 22", "cell 30", "cell 11", "cell 17", "cell 13"];
  equal(titles(grid.mirror).slice(1), cells);
  const second = reloaded(grid.session, edited());
  equal(second.report, NO_REPORT);
  equal(titles(second.mirror), ["grid cells", ...cells]);
});

check("reloading.rs: the_report_names_an_instance_by_its_path", () => {
  const { session, mirror } = started("Page");
  taps(session, mirror, 1, 2);
  const { report, mirror: after } = reloaded(session, edited());
  equal(titles(after), ["page", "a 0", "b 0"]);
  equal(JSON.stringify(report), "{\"all\":false,\"changed\":["
    + "{\"component\":\"TodoList\",\"module\":\"main.nx\",\"path\":\"Page#0/TodoList[\\\"a\\\"]#0\"},"
    + "{\"component\":\"TodoList\",\"module\":\"main.nx\",\"path\":\"Page#0/TodoList[\\\"b\\\"]#0\"}"
    + "],\"below\":[],\"unmatched\":[]}", "the report as JSON, as Rust's to_json writes it");
});

check("reloading.rs: reset_all_starts_every_instance_over", () => {
  const { session, mirror } = started("Labeled");
  taps(session, mirror, 0, 2);
  const same = program("hot-reload");
  const all = reloaded(session, same, { resetAll: true });
  equal(all.report, { all: true, changed: [], below: [], unmatched: [] });
  equal(titles(all.mirror), ["before", "count 3"]);
  taps(session, all.mirror, 0, 2);
  const kept = reloaded(session, same);
  equal([kept.report, titles(kept.mirror)], [NO_REPORT, ["before", "count 5"]]);
});

check("reloading.rs: a_failed_reload_changes_nothing", () => {
  for (const keepUndo of [false, true]) {
    // The new body divides by zero.
    const broken = started("Broken", keepUndo);
    taps(broken.session, broken.mirror, 0, 1);
    broken.session.dispatch(tap(broken.session, broken.mirror, 0));
    let before = held(broken.session);
    equal(codeOf(() => broken.session.reload(edited())), "nx-ir-division-by-zero");
    assertUnchanged(broken.session, before, "a body that fails");
    equal($session.dump(broken.session).inputs.length, 1, "the dispatch is still pending");
    assert(flushInto(broken.session, broken.mirror) !== undefined, "the old program's batch");
    equal(titles(broken.mirror), ["broken 3"]);
    reads(broken.session, broken.mirror);

    // The new root takes a string where the session holds an int.
    const sized = started("Sized", keepUndo, { size: 2 });
    taps(sized.session, sized.mirror, 0, 1);
    sized.session.dispatch(tap(sized.session, sized.mirror, 0));
    before = held(sized.session);
    equal(codeOf(() => sized.session.reload(edited())), "nx-ir-boundary-type");
    assertUnchanged(sized.session, before, "a refused argument");
    assert(flushInto(sized.session, sized.mirror) !== undefined, "the old program's batch");
    equal(titles(sized.mirror), ["sized 2", "count 2"]);

    // A root the new program lacks.
    const labeled = started("Labeled", keepUndo);
    before = held(labeled.session);
    assert(codeOf(() => labeled.session.reload(program("rows"))) !== undefined, "a root the program lacks fails");
    assertUnchanged(labeled.session, before, "a missing root");

    // The fuel, the live nodes and the batch's cells.
    for (const limit of ["maxFuel", "maxLiveNodes", "maxBatchCells"]) {
      const { session, mirror } = started("Wizards", keepUndo);
      taps(session, mirror, 0, 1);
      session.dispatch(tap(session, mirror, 1));
      before = held(session);
      $session.setLimits(session, { [limit]: limit === "maxFuel" ? 3 : 1 });
      equal(failure(() => session.reload(edited())).limit?.name, limit, `${limit}: the limit named`);
      $session.setLimits(session, {
        maxFuel: guarded.NX_DEFAULT_MAX_FUEL, maxLiveNodes: guarded.NX_DEFAULT_MAX_LIVE_NODES, maxBatchCells: guarded.NX_DEFAULT_MAX_BATCH_CELLS,
      });
      assertUnchanged(session, before, limit);
      assert(flushInto(session, mirror) !== undefined, "the old program's batch");
      reads(session, mirror);
    }
  }
});

/**
 * Runs `run` with `left` frames of a small recursion between it and the end of the stack: the
 * recursion goes down until the engine refuses another frame, and `run` is called on the way back
 * up. Gives what `run` returned or threw.
 */
function withFramesLeft(left, run) {
  let deepest = -1;
  let out;
  const overflowed = { error: new RangeError("the stack ran out as the call's error was caught") };
  // The frame that found the end calls nothing more: it only notes its depth.
  const down = (depth) => {
    try {
      down(depth + 1);
    } catch (error) {
      if (deepest < 0) {
        deepest = depth;
        return;
      }
      if (out !== undefined) {
        throw error;
      }
      // What `run` threw overflowed the stack again in the frame below, as it was caught.
      out = overflowed;
    }
    if (out === undefined && depth + left <= deepest) {
      try {
        out = { value: run() };
      } catch (error) {
        out = { error };
      }
    }
  };
  down(0);
  if (out === undefined) {
    try {
      out = { value: run() };
    } catch (error) {
      out = { error };
    }
  }
  return out;
}

/**
 * Rust's stack tests, by what this runtime has in place of a stack budget: the engine's own stack.
 * `session` is reloaded with `same` on copies at every depth of the stack, from none left to
 * plenty, and each reload either gives `expected` or fails and changes nothing. A failure inside
 * the evaluation names the `engine` limit; one past it, where no program runs, is the engine's
 * `RangeError`, a fault of the runtime. Neither is a verdict on a kept value: no depth makes a
 * reload start an instance over that a reload with stack to spare keeps. Returns how many reloads
 * went through and how many failed.
 */
function reloadsAtEveryDepth(session, same, expected) {
  const before = dump(session);
  let [done, failed] = [0, 0];
  for (let left = 0; left <= 3000; left += 5) {
    const tried = $session.clone(session);
    const outcome = withFramesLeft(left, () => tried.reload(same).report);
    if (outcome.error === undefined) {
      equal(outcome.value, expected, `with ${left} frames left: the report`);
      done += 1;
      continue;
    }
    const { error } = outcome;
    if (error?.diagnostics !== undefined) {
      equal(error.diagnostics[0].limit, { name: "engine" }, `with ${left} frames left: the limit`);
    } else {
      assert(error instanceof RangeError, `with ${left} frames left: ${error}`);
    }
    equal(dump(tried), before, `with ${left} frames left: the session`);
    failed += 1;
  }
  assert(done > 0 && failed > 0, `${done} reloaded, ${failed} failed`);
  return { done, failed };
}

check("reloading.rs: a_reload_out_of_stack_fails_and_resets_nothing", () => {
  const { session, mirror } = started("Fields");
  for (let handler = 0; handler < handlersOf(mirror).length; handler += 1) {
    taps(session, mirror, handler, 1);
  }
  const same = program("hot-reload");
  const expected = $session.clone(session).reload(same).report;
  equal(expected, NO_REPORT);
  reloadsAtEveryDepth(session, same, expected);
  // What a type refuses is: the error a boundary gives for a value of another type.
  const sized = started("Sized", false, { size: 2 }).session;
  equal(codeOf(() => sized.reload(edited())), "nx-ir-boundary-type");
});

check("reloading.rs: a_kept_value_too_deep_to_check_fails_the_reload", () => {
  // `Nested` holds a chain of a type that names itself, grown long: each tap wraps it four deep,
  // and fifty make two hundred links, near the depth a value may nest to. The chain is no part of
  // the output, so the flush writes nothing.
  const same = program("hot-reload");
  const { session, mirror } = started("Nested");
  for (let count = 0; count < 50; count += 1) {
    session.dispatch(tap(session, mirror, 0));
  }
  equal(session.flush(), undefined, "the chain is no part of the output");
  const before = held(session);
  const instances = stable($session.identity(session).instances);
  reloadsAtEveryDepth(session, same, NO_REPORT);
  assertUnchanged(session, before, "the session the copies were made of");
  // With the stack for it the same reload keeps the chain: nothing started over.
  const { report } = reloaded(session, same);
  equal(report, NO_REPORT);
  equal(stable($session.identity(session).instances), instances, "the state of every instance");
});

check("reloading.rs: a_reload_goes_on_when_the_old_program_fails_to_update", () => {
  const { session, mirror } = started("Fixed");
  session.dispatch(tap(session, mirror, 0));
  equal(codeOf(() => $session.clone(session).flush()), "nx-ir-division-by-zero");
  const { report, mirror: after } = reloaded(session, edited());
  equal(report, NO_REPORT);
  equal(titles(after), ["fixed 0"]);
  equal(session.flush(), undefined, "nothing to flush");
});

check("reloading.rs: a_reload_that_panics_changes_nothing", () => {
  for (const keepUndo of [false, true]) {
    const { session, mirror } = started("Wizards", keepUndo);
    taps(session, mirror, 0, 2);
    session.dispatch(tap(session, mirror, 1));
    const before = held(session);
    const into = edited();
    const faulted = (run) => {
      try {
        run();
      } catch (error) {
        return error.diagnostics === undefined && error.name === "ProbeFault";
      }
      return false;
    };
    $session.probe.faultAtCall = true;
    assert(faulted(() => session.reload(into)), "the call's entry faults");
    $session.probe.faultAtCall = false;
    assertUnchanged(session, before, "the entry");
    // The writes of the update under the old program, and those of the new build after them.
    $session.probe.tableWrites = 0;
    $session.clone(session).flush();
    const update = $session.probe.tableWrites;
    $session.probe.tableWrites = 0;
    $session.clone(session).reload(into);
    const build = $session.probe.tableWrites;
    assert(update > 0 && build > update, `${update} writes of the update, ${build} in all`);
    const points = [];
    for (let point = 1; point <= build; point += 3) {
      points.push(point);
    }
    points.push(update, build);
    for (const point of points) {
      const copy = $session.clone(session);
      $session.probe.faultAfterWrites = point;
      const hit = faulted(() => copy.reload(into));
      $session.probe.faultAfterWrites = undefined;
      assert(hit, `write ${point} of ${build} faults`);
      assertUnchanged(copy, before, `write ${point} of ${build}`);
      // The session is whole: its flush is the old program's, and it reloads.
      const flushed = $session.clone(copy);
      const applied = copyMirror(mirror);
      assert(flushInto(flushed, applied) !== undefined, "a batch");
      reads(flushed, applied);
      equal(paths(reloaded(copy, into).report.changed), ["Wizards#0/Wizard#0"], `write ${point}: the reload after`);
    }
    assert(points.length > 4, "the fault points");
  }
});

check("reloading.rs: an_undone_reload_brings_back_the_old_session", () => {
  const { session, mirror } = started("Labeled", true);
  taps(session, mirror, 0, 1);
  session.dispatch(tap(session, mirror, 0));
  const before = held(session);
  const old = tap(session, mirror, 0);
  const { report, mirror: after } = reloaded(session, edited());
  equal([report, titles(after)], [NO_REPORT, ["after", "count 5"]]);
  // An input taken since the reload is discarded with it.
  session.dispatch(tap(session, after, 0));
  equal(session.undoFlush(), ["dispatch 0"], "the discarded inputs");
  // The counts of the undone reload are named, for the next report: the dump holds them till then.
  session.takeMeterReport();
  const found = JSON.parse(dump(session));
  equal(found, { ...JSON.parse(before.dump), undo: null }, "the session the reload replaced");
  equal([found.epoch, session.nextDispatchSequence, found.report], [0, 2, null]);
  equal(codeOf(() => session.undoFlush()), "nx-session-undo", "one call is undone");
  // A token the host read before the reload runs, and the flush is the old program's.
  equal(session.dispatch(old).stale, []);
  assert(flushInto(session, mirror) !== undefined, "a batch");
  equal(titles(mirror), ["before", "count 6"]);
  reads(session, mirror);
  // A second reload's undo puts back the first one's report.
  const first = reloaded(session, program("hot-reload")).report;
  assert(session.reload(edited(), { resetAll: true }).report.all, "reset all");
  session.undoFlush();
  equal($session.dump(session).report, first, "the first reload's report");
});

check("reloading.rs: a_flush_after_an_undone_reload_is_undone", () => {
  const { session, mirror } = started("Labeled", true);
  taps(session, mirror, 0, 1);
  const before = $session.clone(session);
  session.dispatch(tap(session, mirror, 0));
  reloaded(session, edited());
  equal(session.undoFlush(), [], "nothing taken since the reload");
  const found = $session.dump(session);
  equal([found.undo, found.inputs], [null, ["dispatch 1"]]);
  assert(session.flush() !== undefined, "a batch");
  equal(session.undoFlush(), ["dispatch 1"], "the flush's input");
  session.takeMeterReport();
  assertUndone(session, before, "a flush after an undone reload");
  equal(session.flush(), undefined, "nothing to flush");
  reads(session, mirror);
  taps(session, mirror, 0, 1);
  equal(titles(mirror), ["before", "count 5"]);
  reads(session, mirror);
});

check("reloading.rs: a_reload_keeps_no_undo_by_default", () => {
  const { session } = started("Labeled");
  reloaded(session, edited());
  equal($session.dump(session).undo, null);
  equal(codeOf(() => session.undoFlush()), "nx-session-undo");
});

check("reloading.rs: counts_taken_after_a_reload_keep_their_names", () => {
  const { session, mirror } = started("Renames", true);
  session.takeMeterReport();
  // `Old` is not a component of the new program: its handler ran under the old one.
  taps(session, mirror, 0, 1);
  reloaded(session, edited());
  let report = session.takeMeterReport();
  equal(report.sites.find((line) => (line.handlerRun ?? 0) > 0)?.name, "Old", "the handler run's name");
  let named = report.sites.filter((line) => (line.component ?? 0) > 0).map((line) => line.name);
  assert(named.includes("New"), JSON.stringify(named));
  // The dispatch's flush, and the reload.
  equal(report.flushes.length, 2, "the flushes");
  equal(session.takeMeterReport().sites, [], "nothing left");
  // An undone reload's counts stay, named from the program that was undone.
  reloaded(session, program("hot-reload"));
  session.takeMeterReport();
  reloaded(session, edited());
  session.undoFlush();
  report = session.takeMeterReport();
  named = report.sites.filter((line) => (line.component ?? 0) > 0).map((line) => line.name);
  assert(named.includes("New"), JSON.stringify(named));
  equal(report.flushes.length, 1, "the reload's flush entry");
});

check("a reload leaves no build in its engine's slot, after a success or a failure (RF23)", () => {
  for (const into of [edited(), program("hot-reload")]) {
    const { session, mirror } = started("Wizards", true);
    taps(session, mirror, 0, 1);
    reloaded(session, into);
    equal($session.dump(session).caches.reloading, false, "the new engine after the reload");
    equal($session.dump(session).undo.reload.caches.reloading, false, "the old engine in the undo slot");
  }
  // A build that fails leaves it on no engine either: the next reload of the session seeds nothing stale.
  const { session, mirror } = started("Broken");
  taps(session, mirror, 0, 1);
  equal(codeOf(() => session.reload(edited())), "nx-ir-division-by-zero");
  equal($session.dump(session).caches.reloading, false, "the session's engine after a failed reload");
});

check("a reload's update under the old program puts back the schema it extended (RF25)", () => {
  // A pending argument places a record with a field the templates never name: the update extends
  // the schema. The reload runs that update on a fork, and the engine it leaves in the undo slot
  // holds the caches it had before.
  const wide = [{ $type: "b", zzz: 1 }, { $type: "b" }];
  const session = startSession(program("environment-placed-content"), { root: "frame", arguments: { piece: "x" }, keepUndo: true });
  session.setArguments({ piece: wide });
  const before = $session.dump(session);
  const flushed = $session.clone(session);
  flushed.flush();
  assert(stable($session.dump(flushed).caches) !== stable(before.caches), "the update extends the schema");
  session.reload(program("environment-placed-content"));
  const slot = $session.dump(session).undo.reload;
  equal(slot.caches, before.caches, "the old engine's caches in the undo slot");
  session.undoFlush();
  session.takeMeterReport();
  equal(dump(session), stable({ ...before, undo: null }), "the session the reload replaced");
});

check("a reload's slot is gone after its build: a new instance at an untaken seed's path starts from its defaults", () => {
  // `Gate` with the first counter removed by a pending tap: its seed is not taken by the build.
  const { session, mirror } = started("Gate");
  taps(session, mirror, 2, 2);
  session.dispatch(tap(session, mirror, 0));
  const { mirror: after } = reloaded(session, program("hot-reload"));
  equal(titles(after), ["gate", "second 2"]);
  // The gate opens again: the first counter is placed where its seed stood, and starts over.
  taps(session, after, 0, 1);
  equal(titles(after), ["gate", "first 0", "second 2"]);
});

check("reload options are read as sdk-wasm reads them, and a disposed session refuses", () => {
  for (const options of [{ resetAll: false, other: 1 }, "all", 1, null, [], { resetAll: "yes" }]) {
    const { session, mirror } = started("Labeled");
    taps(session, mirror, 0, 1);
    equal(reloaded(session, edited(), options).report, NO_REPORT, `${JSON.stringify(options)}: read as no options`);
  }
  const { session } = started("Labeled");
  session.dispose();
  equal(codeOf(() => session.reload(edited())), "nx-session-disposed");
});

check("a reload mends a session whose sink threw, and a sink session's reload is a reset frame", () => {
  const log = [];
  const failAt = { op: undefined };
  const session = startSession(program("hot-reload"), { root: "Labeled", sink: recordingSink(log, failAt) });
  const mirror = new HostMirror();
  const bytes = startSession(program("hot-reload"), { root: "Labeled" });
  applyTo(mirror, bytes.firstBatch);
  session.dispatchActions([{ token: handlersOf(mirror)[0], action: TAPPED }]);
  failAt.op = "set";
  equal(codeOf(() => session.flush()), "nx-session-sink");
  equal(codeOf(() => session.flush()), "nx-session-sink", "the broken session refuses a flush");
  failAt.op = undefined;
  const frames = log.length;
  const done = session.reload(edited());
  equal(done.report, NO_REPORT);
  const begin = log.slice(frames).find((entry) => entry.begin !== undefined)?.begin;
  equal([begin?.epoch, begin?.sequence, begin?.reset], [1, 0, true], "the reload's frame");
  equal(session.flush(), undefined, "the session is mended");
});

check("an exact read in another position of the running slot is deferred, as with deferral off (RF70)", () => {
  // `Deferring`: each `Picker` is one slot whose `Lit` level reads `on={id == sel}` of the outer
  // level's prop computation `sel + 0`; `sel` goes 0, 5, 10, 15, so the taps leave `on` as it was
  // in two rows, then one, then one. `Deep`: each row's own part (`tr`) reads `sel` of its `Deep3`
  // level, a prop computation; a pick of the second row leaves three rows' class as it was. With
  // deferral on those reads are deferred, though their slot is the one running; with it off they
  // are marked and run. The batches, the fuel and the meter are the same either way.
  for (const [root, taps, deferred] of [["Deferring", [0, 0, 0], 4], ["Deep", [5], 3]]) {
    const runs = [true, false].map((on) => {
      $session.setDeferral(on);
      try {
        const { session, mirror } = open("lean-live-tree-cases", root);
        session.takeMeterReport();
        const before = $session.deferredRuns(session);
        const batches = [];
        for (const handler of taps) {
          session.dispatch(tap(session, mirror, handler));
          batches.push(hex(flushInto(session, mirror)));
        }
        return { batches, fuel: session.fuelSpent, meter: session.takeMeterReport(), exact: $session.deferredRuns(session) - before };
      } finally {
        $session.setDeferral(true);
      }
    });
    equal(runs[0].batches, runs[1].batches, `${root}: the batches with deferral on and off`);
    equal(runs[0].fuel, runs[1].fuel, `${root}: the fuel with deferral on and off`);
    equal(runs[0].meter, runs[1].meter, `${root}: the meter with deferral on and off`);
    equal([runs[0].exact, runs[1].exact], [deferred, 0], `${root}: the runs deferred with deferral on and off`);
  }
});

// A slot with no levels numbers its own part's computations from 0 with no bound, so an index of
// `LEVEL` (0x80000) or more there is its own part's (review RF84): a provide block of 0x80000
// overrides holds computations 0 to 0x80000. Before the fix the lookup took every such index for a
// level's and found none, so a run's record was dropped and a mark was not taken.
check("a slot with no levels holds computations at LEVEL and past it as its own part's (RF84)", () => {
  const LEVEL = 0x80000;
  const live = new Live();
  const comps = Array.from({ length: LEVEL }, () => NO_COMP);
  const id = live.insert(undefined, {
    kind: "block", id: 0, generation: 0, parent: undefined, ordinal: 0, watchers: NO_WATCHERS, linked: undefined, module: 0,
    declaration: undefined, node: 0, site: undefined, within: undefined, body: false, ctx: undefined, comp: NO_COMP,
    content: { kind: "provide", entries: [], comps, body: undefined }, len: 0, listed: false,
  });
  equal(live.computations(id), LEVEL + 1, "the own part's computations");
  equal(live.levelComputations(id), 0, "the levels' computations");
  for (const index of [LEVEL - 1, LEVEL]) {
    const at = compRef(id, index);
    assert(live.compOf(at) !== undefined, `computation ${index.toString(16)} is found`);
    equal(live.compPlace(at), live.compPlace(compRef(id, 0)), `computation ${index.toString(16)}'s place`);
    live.record(at, [], [], false, false, 7);
    equal(live.compOf(at)?.verified, 7, `computation ${index.toString(16)}'s record`);
    const tables = new Journaled();
    tables.mark(live, at, Mark.run);
    equal(tables.markOf(at), Mark.run, `computation ${index.toString(16)}'s mark`);
    assert(tables.holdsMark(live, id), `the slot holds computation ${index.toString(16)}'s mark`);
  }
});

// The cell bound counts every level's captures (review RF86): the cases of Rust's
// `the_cell_bound_counts_a_later_levels_captures`.
check("the cell bound counts a later level's captures (RF86)", () => {
  const bounds = { levels: 0xff, cells: 8, comps: 0x80000 };
  const cases = [[0, 2, 6, true], [0, 3, 6, false], [4, 0, 4, true], [4, 1, 4, false], [5, 0, 3, true], [5, 1, 3, false]];
  for (const [taken, captures, props, fits] of cases) {
    equal(cellsFit(bounds, taken, captures, props), fits, `${taken} taken, ${captures} captures, ${props} props`);
  }
  const every = { levels: 0xff, cells: 0x10000, comps: 0x80000 };
  equal([cellsFit(every, 0, 0, 0x10000), cellsFit(every, 1, 0, 0x10000)], [true, false], "the bound of every build");
});

// `folds` asks the cell bound again of a placement under a reserved slot, with the cells the levels
// before it took and its own captures (review RF86, RF92). No program reaches a later level that
// does not fit (a later level's fragment is the body construction's, with no captures), so a
// reserved slot is made by hand here, with one level that took cells 3 to 4, under a declaration
// whose walk declares 2 props.
check("a placement under a reserved slot folds only when its cells fit (RF86)", () => {
  const fold = { levels: 1, props: 2, comps: 0 };
  const level = { cells: 3, cellCount: 2 };
  const engineWith = (cells, levels) => ({
    statics: { fold: () => fold },
    live: { get: () => ({ kind: "reserved", levels }) },
    foldBounds: { levels: 0xff, cells, comps: 0x80000 },
  });
  const cases = [[8, level, 1, true], [7, level, 1, false], [7, level, 0, true], [6, level, 0, false], [7, [level, { cells: 5, cellCount: 1 }], 0, false],
    [8, [level, { cells: 5, cellCount: 1 }], 0, true]];
  for (const [cells, levels, captures, fits] of cases) {
    const taken = Array.isArray(levels) ? levels.length : 1;
    equal(folds(engineWith(cells, levels), 0, undefined, undefined, undefined, captures), fits, `a bound of ${cells} cells, ${taken} level(s), ${captures} captures`);
  }
});

if (failures > 0) {
  console.log(`# ${failures} of ${failures + passed} session API checks fail`);
  process.exitCode = 1;
} else {
  console.log(`# ${passed} session API checks pass`);
}
void existsSync;
