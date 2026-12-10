/**
 * The session conformance (add-typescript-session D14): every session script of
 * `specs/value-stream/runtime/` run through `startSession` of the metered entry, step by step,
 * against what the Rust session recorded for it.
 *
 * At the start and after every step that wrote a batch: the batch's bytes, the value a mirror
 * reads, the fuel, the live nodes, the live items and the meter report. For a dispatch its effects
 * and how many tokens were stale; for a failure its code and limit, and for a failed flush the
 * inputs it discarded. After every failed step `$session.dump` is compared with the state the
 * design gives for its kind: the last flushed state with the inbound sequence kept after a failed
 * flush or reset, and the state before the step otherwise.
 *
 * `cut` names the kinds of step this runtime does not run yet; a script is run up to its first
 * such step, and the run prints which scripts were cut and where.
 */
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { HostMirror, encodeDispatch, splitBatches } from "@nx-lang/value-stream";

import { linkNxIrProgram, prepareNxIrModule } from "../dist/src/index.js";
import * as meteredEntry from "../dist/src/session/metered.js";
import * as guardedEntry from "../dist/src/session/index.js";

const testRoot = fileURLToPath(new URL(".", import.meta.url));
const corpusRoot = resolve(testRoot, "../../../specs/ir-conformance");
const scriptsRoot = resolve(testRoot, "../../../specs/value-stream/runtime");

/** The kinds of step a later part of the session runs: a script stops at its first one. */
const cut = ["reload"];

const only = process.env.NX_SCRIPT_ONLY;
let failures = 0;
let passed = 0;
let steps = 0;
let identitiesChecked = 0;
const cutAt = [];

const programs = new Map();
function loadProgram(name) {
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
  return modules;
}

function link(modules, entry) {
  return linkNxIrProgram(modules.get(entry), { resolve: (identity) => modules.get(identity) });
}

function firstDifference(found, wanted, path = "") {
  if (found === wanted) {
    return undefined;
  }
  const plain = (value) => typeof value === "object" && value !== null;
  if (!plain(found) || !plain(wanted) || Array.isArray(found) !== Array.isArray(wanted)) {
    return `${path || "/"}: found ${JSON.stringify(found)}, expected ${JSON.stringify(wanted)}`;
  }
  if (Array.isArray(found)) {
    for (let index = 0; index < Math.max(found.length, wanted.length); index += 1) {
      const inner = firstDifference(found[index], wanted[index], `${path}/${index}`);
      if (inner !== undefined) {
        return inner;
      }
    }
    return undefined;
  }
  for (const key of [...new Set([...Object.keys(found), ...Object.keys(wanted)])].sort()) {
    const inner = firstDifference(found[key], wanted[key], `${path}/${key}`);
    if (inner !== undefined) {
      return inner;
    }
  }
  return undefined;
}

function sameJson(found, wanted, what) {
  const difference = firstDifference(JSON.parse(JSON.stringify(found ?? null)), wanted ?? null);
  if (difference !== undefined) {
    throw new Error(`${what} differs at ${difference}`);
  }
}

/** A dump as plain data: maps, sets, bigints and functions written so that two dumps compare. */
function plain(value) {
  return JSON.stringify(value, (_, held) => {
    if (typeof held === "bigint") {
      return `${held}n`;
    }
    if (typeof held === "function") {
      return "<function>";
    }
    if (held instanceof Map) {
      return { $map: [...held] };
    }
    if (held instanceof Set) {
      return { $set: [...held] };
    }
    if (typeof held === "number" && !Number.isFinite(held)) {
      return String(held);
    }
    return held;
  });
}

function failureOf(error) {
  const diagnostic = error?.diagnostics?.[0];
  if (diagnostic === undefined) {
    throw error;
  }
  return diagnostic.limit === undefined ? { code: diagnostic.code } : { code: diagnostic.code, limit: diagnostic.limit.name };
}

/** The token of each handler value a mirror holds, in document order, as Rust's `HostMirror::handlers` lists them. */
function handlersOf(mirror) {
  const tokens = [];
  const walk = (value) => {
    switch (value.k) {
      case "node": {
        const node = mirror.node(value.key);
        if (node.type === null) {
          for (const [, inner] of [...node.named.entries()].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))) {
            walk(inner);
          }
        } else {
          for (const [, inner] of [...node.fields.entries()].sort((a, b) => a[0] - b[0])) {
            walk(inner);
          }
        }
        return;
      }
      case "list":
        value.items.forEach(walk);
        return;
      case "record":
        for (const [, inner] of value.fields) {
          walk(inner);
        }
        return;
      case "open":
        for (const [, inner] of value.entries) {
          walk(inner);
        }
        return;
      case "handler":
        tokens.push(value.token);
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

/**
 * The wire ids of the nodes whose type has a field named `field`, in document order, as Rust's
 * `HostMirror::nodes_with_field` lists them: the root first, then each realized item's content in
 * ascending id. A script names an element by its place in this list.
 */
function nodesWithField(mirror, field) {
  const out = [];
  const walk = (value) => {
    if (value.k === "list") {
      value.items.forEach(walk);
      return;
    }
    if (value.k !== "node") {
      return;
    }
    const node = mirror.node(value.key);
    if (node.type !== null && value.key < 2 ** 32 && mirror.types[node.type].fields.some((found) => found.name === field)) {
      out.push(value.key);
    }
    for (const [, inner] of [...node.fields.entries()].sort((a, b) => a[0] - b[0])) {
      walk(inner);
    }
    for (const [, inner] of [...node.named.entries()].sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0))) {
      walk(inner);
    }
  };
  if (mirror.root !== null) {
    walk(mirror.root);
  }
  for (const [, item] of [...mirror.realizedItems].sort(([a], [b]) => a - b)) {
    walk(item.content);
  }
  return out;
}

/** A script's action, in the tagged form, as the value a dispatch batch carries. */
function dispatchValue(mirror, json) {
  if (typeof json.record === "string") {
    const type = mirror.types.findIndex((held) => held.name === json.record);
    if (type < 0) {
      throw new Error(`the mirror holds no type '${json.record}'`);
    }
    const fields = Object.entries(json.fields ?? {}).map(([field, value]) => {
      const index = mirror.types[type].fields.findIndex((declared) => declared.name === field);
      if (index < 0) {
        throw new Error(`${json.record} has no field '${field}'`);
      }
      return [index, dispatchValue(mirror, value)];
    });
    return { kind: "record", type, fields };
  }
  const [key, value] = Object.entries(json)[0];
  switch (key) {
    case "empty":
      return { kind: "empty" };
    case "bool":
      return { kind: "bool", value };
    case "int":
      return { kind: "int", value: BigInt(value) };
    case "float": {
      const view = new DataView(new ArrayBuffer(8));
      view.setBigUint64(0, BigInt(`0x${value}`));
      return { kind: "float", value: view.getFloat64(0) };
    }
    case "string":
      return { kind: "string", value };
    case "list":
      return { kind: "list", items: value.map((item) => dispatchValue(mirror, item)) };
    case "open":
      return { kind: "open", entries: Object.entries(value).map(([name, inner]) => [name, dispatchValue(mirror, inner)]) };
    default:
      throw new Error(`a script's action holds no '${key}'`);
  }
}

/** A script's action as the canonical host value `dispatchActions` takes. */
function hostValue(json) {
  if (typeof json.record === "string") {
    const out = { $type: json.record };
    for (const [field, value] of Object.entries(json.fields ?? {})) {
      out[field] = hostValue(value);
    }
    return out;
  }
  const [key, value] = Object.entries(json)[0];
  switch (key) {
    case "empty":
      return [];
    case "bool":
    case "string":
      return value;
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
      throw new Error(`a script's action holds no '${key}'`);
  }
}

/** A discarded input of a recording, as the session names it. */
function discardedName(input) {
  return typeof input === "string" ? input : Object.entries(input).map(([name, value]) => `${name} ${value}`)[0];
}

function sameMeter(found, wanted, at) {
  if (wanted === undefined) {
    return;
  }
  sameJson(found.sites ?? [], wanted.sites ?? [], `${at}: the meter's sites`);
  sameJson(found.flushes ?? [], wanted.flushes ?? [], `${at}: the meter's flushes`);
}

function sameBytes(found, wanted, at) {
  if (wanted === undefined) {
    throw new Error(`${at}: wrote a batch the recording does not hold`);
  }
  for (let offset = 0; offset < Math.max(found.length, wanted.length); offset += 1) {
    if (found[offset] !== wanted[offset]) {
      throw new Error(`${at}: the batch differs at byte ${offset} (cell ${Math.floor(offset / 4)}) of ${wanted.length}: found ${found[offset]}, expected ${wanted[offset]}; ${found.length} bytes written`);
    }
  }
}

/**
 * Runs one script on one entry. `inProcess` sends dispatches with `dispatchActions` in place of
 * bytes. Returns what a second run is compared with: the batches and the fuel of each call.
 */
function runScript(entry, label, script, expected, batches, inProcess, identities) {
  const { startSession, $session } = entry;
  const metered = $session.metered;
  const program = link(loadProgram(script.program), script.module);
  const trace = [];
  let session;
  try {
    session = startSession(program, {
      root: script.root,
      arguments: script.arguments ?? {},
      environment: script.environment ?? {},
      limits: script.options ?? {},
      // A script that undoes a flush starts its session with the undo kept.
      ...(script.steps.some((step) => step.undoFlush !== undefined) ? { keepUndo: true } : {}),
    });
  } catch (error) {
    const failure = failureOf(error);
    sameJson(failure, expected.start.failure, `${label} start: the outcome (${error.diagnostics[0].message})`);
    return trace;
  }
  if (expected.start.failure !== undefined) {
    throw new Error(`${label} start: found a session, expected ${JSON.stringify(expected.start.failure)}`);
  }
  const mirror = { held: new HostMirror() };
  // The batches the mirror applied since its last reset, the realized items by the step that
  // realized them, and the last batch an undo could take back: its step, and the batches the mirror
  // held before it.
  let applied = [];
  const realized = [];
  let lastWrote;
  let next = 0;
  /** The realized items the mirror holds and the items the last flush emptied, against the recording. */
  const withItems = (at, recorded) => {
    sameJson(mirror.held.readItemsTagged(), recorded.items ?? [], `${at}: the realized items`);
    const failed = session.itemFailures().map((failure) => {
      const diagnostic = failure.diagnostics[0];
      return { item: failure.item, failure: diagnostic.limit === undefined ? { code: diagnostic.code } : { code: diagnostic.code, limit: diagnostic.limit.name } };
    });
    sameJson(failed, recorded.itemFailures ?? [], `${at}: the item failures`);
  };
  const wrote = (at, batch, recorded, index) => {
    if (recorded.batch !== true) {
      throw new Error(`${at}: wrote a batch of ${batch.length} bytes, and the recording wrote none`);
    }
    sameBytes(batch, batches[next], at);
    next += 1;
    if (index !== undefined) {
      lastWrote = { step: index, applied };
    }
    mirror.held.apply(batch);
    applied = [...applied, batch];
    withItems(at, recorded);
    trace.push(batch, session.fuelSpent);
    sameJson(mirror.held.readTagged(), recorded.value, `${at}: the value`);
    if (session.fuelSpent !== recorded.fuel) {
      throw new Error(`${at}: the fuel differs: found ${session.fuelSpent}, expected ${recorded.fuel}`);
    }
    if (session.liveNodes !== recorded.liveNodes) {
      throw new Error(`${at}: the live nodes differ: found ${session.liveNodes}, expected ${recorded.liveNodes}`);
    }
    if (mirror.held.liveNodes !== session.liveNodes) {
      throw new Error(`${at}: the mirror holds ${mirror.held.liveNodes} nodes and the session ${session.liveNodes}`);
    }
    if (metered && $session.liveItems(session) !== recorded.liveItems) {
      throw new Error(`${at}: the live items differ: found ${$session.liveItems(session)}, expected ${recorded.liveItems}`);
    }
  };
  const meter = (at, recorded) => {
    if (metered) {
      sameMeter($session.takeMeterReport(session), recorded.meter, at);
    }
  };
  wrote(`${label} start`, session.firstBatch, expected.start);
  meter(`${label} start`, expected.start);

  // The identity record of the script: what the Rust session's instances are told apart by after
  // the start and after each step that changed it. An entry holds until the next one.
  let identityAt = -1;
  const sameIdentity = (at, step) => {
    if (!metered) {
      return;
    }
    if (identities === undefined) {
      throw new Error(`${at}: the script has no identity record: run the Rust session scripts with NX_UPDATE_CORPUS=1`);
    }
    while (identityAt + 1 < identities.length && (identities[identityAt + 1].step ?? -1) <= step) {
      identityAt += 1;
    }
    const wanted = identities[identityAt];
    const found = $session.identity(session);
    sameJson(found.states, Object.entries(wanted.states).sort(([left], [right]) => (left < right ? -1 : left > right ? 1 : 0)), `${at}: the identity paths`);
    sameJson(found.instances, wanted.instances, `${at}: the reload paths`);
    // Each instance's reload path is the enclosing instance's and one step more, with the keys
    // between the two: what a reload reads of the new tree as it builds it.
    found.instances.forEach(([path], index) => {
      const [above, keys] = found.enclosing[index];
      const last = path.slice(path.lastIndexOf("/", path.lastIndexOf("#")) + 1);
      const prefix = `${above === null ? "" : `${above}/`}`;
      const between = keys.length === 0 ? "" : `[${keys.join(",")}]`;
      if (!path.startsWith(prefix) || path.slice(prefix.length) !== last || !last.replace(/#\d+$/, "").endsWith(between) || (between === "" && last.includes("["))) {
        throw new Error(`${at}: the instance ${path} is enclosed by ${above} under the keys ${JSON.stringify(keys)}`);
      }
    });
    identitiesChecked += 1;
  };
  sameIdentity(`${label} start`, -1);

  const dumpOf = () => (metered ? plain($session.dump(session)) : undefined);
  let flushed = metered ? JSON.parse(dumpOf()) : undefined;
  for (let index = 0; index < script.steps.length; index += 1) {
    const step = script.steps[index];
    const kind = Object.keys(step).find((name) => name !== "epoch");
    const at = `${label} step ${index} (${kind})`;
    if (cut.includes(kind) || (process.env.NX_SCRIPT_CUT ?? "").split(",").includes(kind)) {
      cutAt.push(`${label} at step ${index} of ${script.steps.length} (${kind})`);
      break;
    }
    steps += 1;
    const recorded = expected.steps[index];
    const before = dumpOf();
    const inbound = session.nextDispatchSequence;
    let failure;
    let discarded;
    let taken = false;
    try {
      switch (kind) {
        case "setArguments":
          session.setArguments(step.setArguments);
          break;
        case "setEnvironment":
          session.setEnvironment(step.setEnvironment);
          break;
        case "dispatch": {
          const handlers = handlersOf(mirror.held);
          const tokenOf = (dispatch) => {
            if (dispatch.token !== undefined) {
              return dispatch.token;
            }
            const token = handlers[dispatch.handler];
            if (token === undefined) {
              throw new Error(`${at}: the output has no handler ${dispatch.handler}`);
            }
            return token;
          };
          let outcome;
          if (inProcess && step.epoch === undefined) {
            outcome = session.dispatchActions(step.dispatch.map((dispatch) => ({ token: tokenOf(dispatch), action: hostValue(dispatch.action) })));
          } else {
            const epoch = step.epoch === "before" ? mirror.held.epoch - 1 : mirror.held.epoch;
            const bytes = encodeDispatch({
              epoch,
              sequence: session.nextDispatchSequence,
              dispatches: step.dispatch.map((dispatch) => ({ token: tokenOf(dispatch), value: dispatchValue(mirror.held, dispatch.action) })),
            });
            outcome = session.dispatch(bytes);
          }
          if (recorded.failure !== undefined) {
            throw new Error(`${at}: the dispatch ran, expected ${JSON.stringify(recorded.failure)}`);
          }
          sameJson(outcome.effects, recorded.effects, `${at}: the effects`);
          if (outcome.stale.length !== recorded.stale) {
            throw new Error(`${at}: ${outcome.stale.length} stale tokens, expected ${recorded.stale}`);
          }
          break;
        }
        // An element is named by its place among the nodes whose type has the template field.
        case "realizeItem": {
          const body = step.realizeItem;
          const node = nodesWithField(mirror.held, body.template)[body.element];
          if (node === undefined) {
            throw new Error(`${at}: the output has no element ${body.element}`);
          }
          const item = session.realizeItem({
            node, template: body.template, items: body.items, index: body.index, item: body.item,
            ...(body.indexParam === undefined ? {} : { indexParam: body.indexParam }),
          });
          if (recorded.failure !== undefined) {
            throw new Error(`${at}: realized item ${item}, expected ${JSON.stringify(recorded.failure)}`);
          }
          if (item !== recorded.item) {
            throw new Error(`${at}: realized item ${item}, expected ${recorded.item}`);
          }
          if (metered) {
            const isNew = !JSON.parse(before).now.live.items.some(([held]) => held === item);
            if (isNew !== recorded.new) {
              throw new Error(`${at}: the item is ${isNew ? "new" : "one the session held"}, expected ${recorded.new ? "a new one" : "one it held"}`);
            }
          }
          if (recorded.new) {
            realized.push(item);
          }
          break;
        }
        // An item is named by the `realizeItem` step that realized it, among those that did.
        case "releaseItem": {
          const item = realized[step.releaseItem];
          if (item === undefined) {
            throw new Error(`${at}: no step realized item ${step.releaseItem}`);
          }
          session.releaseItem(item);
          break;
        }
        case "undoFlush": {
          const inputs = session.undoFlush();
          if (recorded.failure !== undefined) {
            throw new Error(`${at}: undid a flush, expected ${JSON.stringify(recorded.failure)}`);
          }
          sameJson(inputs, (recorded.discarded ?? []).map(discardedName), `${at}: the discarded inputs`);
          // The mirror goes back to the one held before the batch the undone call wrote, as a host
          // that refused the batch holds it. The recording marks the step whose batch was undone.
          const undone = lastWrote;
          lastWrote = undefined;
          if (undone !== undefined && expected.steps[undone.step].undone === true) {
            applied = undone.applied;
            mirror.held = new HostMirror();
            for (const batch of applied) {
              mirror.held.apply(batch);
            }
          }
          if (metered) {
            // The session is back at the epoch and the sequence the mirror is at.
            const state = JSON.parse(dumpOf());
            if (state.epoch !== mirror.held.epoch || state.now.live.sequence !== mirror.held.nextSequence) {
              throw new Error(`${at}: after the undo the session is at epoch ${state.epoch}, sequence ${state.now.live.sequence}, and the mirror at ${mirror.held.epoch}, ${mirror.held.nextSequence}`);
            }
          }
          break;
        }
        case "flush": {
          const batch = session.flush();
          if (batch === undefined) {
            if (recorded.batch !== false || recorded.failure !== undefined) {
              throw new Error(`${at}: wrote nothing, expected ${recorded.failure === undefined ? "a batch" : JSON.stringify(recorded.failure)}`);
            }
            if (session.fuelSpent !== (recorded.fuel ?? session.fuelSpent)) {
              throw new Error(`${at}: the fuel differs: found ${session.fuelSpent}, expected ${recorded.fuel}`);
            }
            withItems(at, recorded);
          } else {
            wrote(at, batch, recorded, index);
          }
          break;
        }
        case "reset": {
          const batch = session.reset();
          const held = applied;
          mirror.held = new HostMirror();
          applied = [];
          wrote(at, batch, recorded);
          lastWrote = { step: index, applied: held };
          break;
        }
        default:
          throw new Error(`${at}: a script has no step '${kind}'`);
      }
    } catch (error) {
      if (error?.diagnostics === undefined) {
        throw error;
      }
      failure = failureOf(error);
      if (recorded.failure === undefined) {
        throw new Error(`${at}: failed with ${JSON.stringify(failure)} (${error.diagnostics[0].message}), expected none`);
      }
      sameJson(failure, recorded.failure, `${at}: the failure (${error.diagnostics[0].message})`);
      const note = error.diagnostics[0].note;
      if (kind === "flush" || kind === "reset") {
        discarded = (recorded.discarded ?? []).map(discardedName);
        const said = discarded.length === 0 ? undefined : `Discarded inputs: ${discarded.join(", ")}.`;
        if ((note ?? "").endsWith(said ?? "") === false || (said === undefined && note !== undefined && note.includes("Discarded inputs"))) {
          throw new Error(`${at}: the note is ${JSON.stringify(note)}, expected it to end with ${JSON.stringify(said)}`);
        }
      }
      taken = kind === "dispatch" && session.nextDispatchSequence === inbound + 1;
    }
    if (failure === undefined && recorded.failure !== undefined) {
      throw new Error(`${at}: succeeded, expected ${JSON.stringify(recorded.failure)}`);
    }
    meter(at, recorded);
    if (metered) {
      const after = JSON.parse(dumpOf());
      if (failure !== undefined) {
        // What the design's D5 gives for each kind of failed call.
        let wanted;
        if (kind === "flush" || kind === "reset") {
          // The schema's extensions and the derivations are not part of what a failed flush puts
          // back to the last flush: Rust's `fail_flush` keeps the caches every successful input
          // since that flush filled (a `realizeItem` places content, and so can derive), and so
          // they are those the session held before this step (RF59).
          wanted = { ...flushed, inbound: after.inbound, caches: JSON.parse(before).caches };
          if (after.inbound !== inbound) {
            throw new Error(`${at}: a failed ${kind} moved the inbound sequence`);
          }
        } else {
          wanted = JSON.parse(before);
          if (taken) {
            wanted.inbound += 1;
          }
        }
        const difference = firstDifference(after, wanted);
        if (difference !== undefined) {
          throw new Error(`${at}: the state after the failure differs at ${difference}`);
        }
      }
      if (after.inputs.length === 0) {
        flushed = after;
      }
    }
    sameIdentity(at, index);
  }
  session.dispose();
  session.dispose();
  return trace;
}

/** The identity records of a program's scripts (`specs/value-stream/identity`), by script. */
const identityRecords = new Map();
function identitiesOf(program) {
  if (!identityRecords.has(program)) {
    identityRecords.set(program, JSON.parse(readFileSync(join(scriptsRoot, "../identity", `${program}.json`), "utf8")));
  }
  return identityRecords.get(program);
}

let scripts = 0;
for (const name of readdirSync(scriptsRoot).sort()) {
  if (name === "probes") {
    continue;
  }
  const dir = join(scriptsRoot, name);
  for (const file of readdirSync(dir).sort()) {
    if (!file.endsWith(".json") || file.endsWith(".expected.json")) {
      continue;
    }
    const stem = file.replace(/\.json$/, "");
    const label = `${name}/${stem}`;
    if (only !== undefined && !label.includes(only)) {
      continue;
    }
    scripts += 1;
    try {
      const script = JSON.parse(readFileSync(join(dir, file), "utf8"));
      const expected = JSON.parse(readFileSync(join(dir, `${stem}.expected.json`), "utf8"));
      const path = join(dir, `${stem}.nxcs`);
      const batches = existsSync(path) ? splitBatches(new Uint8Array(readFileSync(path))) : [];
      const before = cutAt.length;
      const metered = runScript(meteredEntry, label, script, expected, batches, false, identitiesOf(name)[stem]);
      // The guarded bundle writes the same batches for the same fuel, and so does a run whose
      // dispatches are sent in process.
      for (const [what, entry, inProcess] of [["the guarded bundle", guardedEntry, false], ["dispatchActions", meteredEntry, true]]) {
        const again = runScript(entry, `${label} [${what}]`, script, expected, batches, inProcess, identitiesOf(name)[stem]);
        // A cut is listed once, for the first run.
        cutAt.length = Math.min(cutAt.length, before + 1);
        if (again.length !== metered.length) {
          throw new Error(`${label}: ${what} wrote ${again.length / 2} batches, and the metered bundle ${metered.length / 2}`);
        }
      }
      passed += 1;
    } catch (error) {
      failures += 1;
      const text = process.env.NX_SCRIPT_STACK ? String(error?.stack ?? error) : String(error?.message ?? error);
      console.log(`not ok - ${label}\n  ${text.split("\n").slice(0, 12).join("\n  ")}`);
    }
  }
}

// ---------------------------------------------------------------------------- the limit probes

/**
 * What each call of a script gives under its options, the start first: `ok`, or the failure's code
 * with `:` and the limit's name. The steps stop at the first one a later part runs.
 */
function outcomesOf(script) {
  const outcome = (run) => {
    try {
      run();
      return "ok";
    } catch (error) {
      const failure = failureOf(error);
      return failure.limit === undefined ? failure.code : `${failure.code}:${failure.limit}`;
    }
  };
  const program = link(loadProgram(script.program), script.module);
  let session;
  const found = [outcome(() => {
    session = meteredEntry.startSession(program, {
      root: script.root, arguments: script.arguments ?? {}, environment: script.environment ?? {}, limits: script.options ?? {},
    });
  })];
  if (session === undefined) {
    return found;
  }
  let mirror = new HostMirror();
  mirror.apply(session.firstBatch);
  const realized = [];
  for (const step of script.steps) {
    const kind = Object.keys(step).find((name) => name !== "epoch");
    if (cut.includes(kind)) {
      break;
    }
    found.push(outcome(() => {
      switch (kind) {
        case "setArguments":
          session.setArguments(step.setArguments);
          break;
        case "setEnvironment":
          session.setEnvironment(step.setEnvironment);
          break;
        case "dispatch": {
          const handlers = handlersOf(mirror);
          session.dispatch(encodeDispatch({
            epoch: step.epoch === "before" ? mirror.epoch - 1 : mirror.epoch,
            sequence: session.nextDispatchSequence,
            dispatches: step.dispatch.map((dispatch) => ({ token: dispatch.token ?? handlers[dispatch.handler], value: dispatchValue(mirror, dispatch.action) })),
          }));
          break;
        }
        case "realizeItem": {
          const body = step.realizeItem;
          const before = meteredEntry.$session.dump(session).now.live.items.map(([item]) => item);
          const item = session.realizeItem({
            node: nodesWithField(mirror, body.template)[body.element], template: body.template, items: body.items, index: body.index,
            item: body.item, ...(body.indexParam === undefined ? {} : { indexParam: body.indexParam }),
          });
          if (!before.includes(item)) {
            realized.push(item);
          }
          break;
        }
        case "releaseItem":
          session.releaseItem(realized[step.releaseItem]);
          break;
        case "flush": {
          const batch = session.flush();
          if (batch !== undefined) {
            mirror.apply(batch);
          }
          break;
        }
        case "reset": {
          const batch = session.reset();
          mirror = new HostMirror();
          mirror.apply(batch);
          break;
        }
        default:
          throw new Error(`a script has no step '${kind}'`);
      }
    }));
  }
  return found;
}

// Each probe lists, for a limit swept with others fixed, the values at which a call of its script
// changes its outcome, with the outcome of every call. The script is run at each listed value and
// at the value below it, which gives what the listed value before it gives.
let sweeps = 0;
let probed = 0;
const probesRoot = join(scriptsRoot, "probes");
for (const file of only === undefined && existsSync(probesRoot) ? readdirSync(probesRoot).sort() : []) {
  const probe = JSON.parse(readFileSync(join(probesRoot, file), "utf8"));
  const script = JSON.parse(readFileSync(join(scriptsRoot, probe.script), "utf8"));
  const all = [
    ...Object.entries(probe.limits).map(([swept, changes]) => ({ fixed: {}, swept, changes })),
    ...(probe.crossed ?? []),
  ];
  for (const { fixed, swept, changes } of all) {
    sweeps += 1;
    const under = Object.entries(fixed).map(([limit, value]) => `${limit} ${value}, `).join("");
    try {
      changes.forEach((change, index) => {
        const cases = [[change.value, change.outcomes]];
        if (index > 0 && change.value - 1 > changes[index - 1].value) {
          cases.push([change.value - 1, changes[index - 1].outcomes]);
        }
        for (const [value, wanted] of cases) {
          const found = outcomesOf({ ...script, options: { ...script.options, ...fixed, [swept]: value } });
          // A script cut at a later part's step is compared up to there.
          sameJson(found, wanted.slice(0, found.length), `with ${under}${swept} ${value} the outcomes of the calls`);
          probed += 1;
        }
      });
    } catch (error) {
      failures += 1;
      console.log(`not ok - probe ${probe.script} ${under}${swept}\n  ${String(error?.message ?? error).split("\n").slice(0, 6).join("\n  ")}`);
    }
  }
}
console.log(`# limit probes: ${sweeps} sweeps, ${probed} runs`);

console.log(`# session scripts: ${passed} of ${scripts} pass, ${steps} steps run on three runs`);
console.log(`# identity records: ${identitiesChecked} comparisons of the identity paths and the reload paths with Rust's`);
if (cutAt.length > 0) {
  console.log(`# ${cutAt.length} scripts cut at a step a later part runs:`);
  for (const line of cutAt) {
    console.log(`#   ${line}`);
  }
}
if (failures > 0) {
  console.log(`# ${failures} session scripts differ`);
  process.exit(1);
}
