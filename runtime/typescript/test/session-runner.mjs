/**
 * What the session conformance and the stress replay share: a session script run through one entry
 * of the package, step by step, against what the Rust session recorded for it. The header of
 * `session-scripts.test.mjs` says what is compared.
 */
import { readdirSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

import { HostMirror, encodeDispatch } from "@nx-lang/value-stream";

import { linkNxIrProgram, prepareNxIrModule } from "../dist/src/index.js";
import * as meteredEntry from "../dist/src/session/metered.js";
import * as guardedEntry from "../dist/src/session/index.js";

const testRoot = fileURLToPath(new URL(".", import.meta.url));
const corpusRoot = resolve(testRoot, "../../../specs/ir-conformance");

/** The kinds of step a later stage of the session runs: a script stops at its first one. None is left. */
export const cut = [];

/** What the runs counted: the steps run, and the comparisons of identity records. */
export const counts = { steps: 0, identities: 0 };
/** The scripts cut at a step a later stage runs, each with its step. */
export const cutAt = [];

const programs = new Map();
export function loadProgram(name) {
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

export function link(modules, entry) {
  return linkNxIrProgram(modules.get(entry), { resolve: (identity) => modules.get(identity) });
}

export function firstDifference(found, wanted, path = "") {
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

export function sameJson(found, wanted, what) {
  const difference = firstDifference(JSON.parse(JSON.stringify(found ?? null)), wanted ?? null);
  if (difference !== undefined) {
    throw new Error(`${what} differs at ${difference}`);
  }
}

/**
 * A parsed dump with each `{ $seen: n }` naming the path of the object it holds again in place of
 * its number (review RF91). `$session.dump` numbers every object in the order it walks them, so an
 * expected state spliced from two dumps, a failed flush's (the dump of the last settled state with
 * the caches and item failures of the dump before the step), would number the objects after a
 * spliced section as the other dump did. A path names the same object whatever was walked before
 * it. The walk is the dump's: an array, a map, a set, bytes and an object each take a number when
 * first met, a map's entries and a set's members are walked in order, and `{ $program: n }` takes
 * none.
 */
export function seenByPath(dump) {
  const paths = [];
  const walk = (value, path) => {
    if (typeof value !== "object" || value === null) {
      return value;
    }
    if (Array.isArray(value)) {
      paths.push(path);
      return value.map((inner, index) => walk(inner, `${path}/${index}`));
    }
    const keys = Object.keys(value);
    const only = keys.length === 1 ? keys[0] : undefined;
    if (only === "$seen") {
      const at = paths[value.$seen];
      if (at === undefined) {
        throw new Error(`a dump names object ${value.$seen} before it holds it`);
      }
      return { $seen: at };
    }
    if (only === "$program") {
      return value;
    }
    paths.push(path);
    if (only === "$map") {
      return { $map: value.$map.map(([key, held], index) => [walk(key, `${path}/$map/${index}/0`), walk(held, `${path}/$map/${index}/1`)]) };
    }
    if (only === "$set") {
      return { $set: value.$set.map((held, index) => walk(held, `${path}/$set/${index}`)) };
    }
    if (only === "$bytes") {
      return value;
    }
    return Object.fromEntries(keys.map((key) => [key, walk(value[key], `${path}/${key}`)]));
  };
  return walk(dump, "");
}

/**
 * The name of the error a metered shortcut check throws (`shortcutFailed` in `engine.ts`): no
 * `NxIrRuntimeError`, so that nothing in the session recovers from it.
 */
export const SHORTCUT_FAILED = "NxShortcutCheckError";

/** `error`, or for a shortcut check's failure an error that names the script and the step `at` it failed at. */
export function named(error, at) {
  if (error?.name !== SHORTCUT_FAILED) {
    return error;
  }
  const annotated = new Error(`${at}: ${error.message}`, { cause: error });
  annotated.name = SHORTCUT_FAILED;
  return annotated;
}

export function failureOf(error) {
  const diagnostic = error?.diagnostics?.[0];
  if (diagnostic === undefined) {
    throw error;
  }
  return diagnostic.limit === undefined ? { code: diagnostic.code } : { code: diagnostic.code, limit: diagnostic.limit.name };
}

/** The token of each handler value a mirror holds, in document order, as Rust's `HostMirror::handlers` lists them. */
export function handlersOf(mirror) {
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
export function nodesWithField(mirror, field) {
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
export function dispatchValue(mirror, json) {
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
export function hostValue(json) {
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
export function discardedName(input) {
  return typeof input === "string" ? input : Object.entries(input).map(([name, value]) => `${name} ${value}`)[0];
}

export function sameMeter(found, wanted, at) {
  if (wanted === undefined) {
    return;
  }
  sameJson(found.sites ?? [], wanted.sites ?? [], `${at}: the meter's sites`);
  sameJson(found.flushes ?? [], wanted.flushes ?? [], `${at}: the meter's flushes`);
}

export function sameBytes(found, wanted, at) {
  if (wanted === undefined) {
    throw new Error(`${at}: wrote a batch the recording does not hold`);
  }
  for (let offset = 0; offset < Math.max(found.length, wanted.length); offset += 1) {
    if (found[offset] !== wanted[offset]) {
      throw new Error(`${at}: the batch differs at byte ${offset} (cell ${Math.floor(offset / 4)}) of ${wanted.length}: found ${found[offset]}, expected ${wanted[offset]}; ${found.length} bytes written`);
    }
  }
}

/** The limits a script's options name: every option but the test-only `foldBounds`. */
function limitsOf(options) {
  if (options === undefined) {
    return {};
  }
  const { foldBounds: _, ...limits } = options;
  return limits;
}

/**
 * Runs one script on one entry. `inProcess` sends dispatches with `dispatchActions` in place of
 * bytes. `program`, when given, is the linked program the session starts from in place of one
 * linked for this run, so that a test can run several scripts on one prepared program. Returns what
 * a second run is compared with: the batches and the fuel of each call.
 */
export function runScript(entry, label, script, expected, batches, inProcess, identities, program) {
  // A script's `foldBounds` (test-only, as the Rust runner's `set_fold_bounds`) lowers the fold
  // bounds of the sessions the metered build starts while the script runs; the guarded build has
  // no switch, and its batches are the same either way.
  const bounds = script.options?.foldBounds;
  if (bounds !== undefined) {
    for (const name of Object.keys(bounds)) {
      if (!["levels", "levelCells", "levelComputations"].includes(name)) {
        throw new Error(`${label}: foldBounds names no bound '${name}'`);
      }
    }
    entry.$session.setFoldBounds?.({ levels: bounds.levels, cells: bounds.levelCells, comps: bounds.levelComputations });
  }
  try {
    return runScriptBody(entry, label, script, expected, batches, inProcess, identities, program);
  } finally {
    if (bounds !== undefined) {
      entry.$session.setFoldBounds?.(undefined);
    }
  }
}

function runScriptBody(entry, label, script, expected, batches, inProcess, identities, given) {
  const { startSession, $session } = entry;
  const metered = $session.metered;
  const program = given ?? link(loadProgram(script.program), script.module);
  const trace = [];
  let session;
  try {
    session = startSession(program, {
      root: script.root,
      arguments: script.arguments ?? {},
      environment: script.environment ?? {},
      limits: limitsOf(script.options),
      // A script that undoes a flush starts its session with the undo kept.
      ...(script.steps.some((step) => step.undoFlush !== undefined) ? { keepUndo: true } : {}),
    });
  } catch (error) {
    const failure = failureOf(named(error, `${label} start`));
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
  // What the run of a step whose call failed charged before it failed, which its meter report holds
  // nothing of: Rust records it as the step's `failedRun` (review RF92). A run that charged nothing
  // (a `setEnvironment` refused as its run began) is recorded as none.
  const failedRun = (at, recorded, failed) => {
    if (metered && recorded.meter !== undefined) {
      const found = $session.takeFailedCall(session);
      if (failed) {
        const charged = found !== undefined && (found.fuel > 0 || found.sites.length > 0) ? found : null;
        sameJson(charged, recorded.failedRun ?? null, `${at}: what the failed run charged`);
      }
    }
  };
  wrote(`${label} start`, session.firstBatch, expected.start);
  meter(`${label} start`, expected.start);

  // The identity record of the script: what the Rust session's instances are told apart by after
  // the start and after each step that changed it. An entry holds until the next one.
  let identityAt = -1;
  const sameIdentity = (at, step) => {
    // A stress script has no identity record.
    if (!metered || identities === null) {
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
    counts.identities += 1;
  };
  sameIdentity(`${label} start`, -1);
  // The counts a script's or a step's census names, against the session's census: a count left out is not checked.
  const sameCensus = (at, wanted) => {
    if (!metered || wanted === undefined) {
      return;
    }
    const found = $session.census(session);
    for (const [name, count] of Object.entries(wanted)) {
      if (!(name in found)) {
        throw new Error(`${at}: the census has no count named ${name}`);
      }
      if (found[name] !== count) {
        throw new Error(`${at}: census ${name} is ${found[name]}, expected ${count}, of ${JSON.stringify(found)}`);
      }
    }
  };
  sameCensus(`${label} start`, script.census);

  // The session's state now. `$session.dump` returns plain data that shares nothing with the
  // session, so a snapshot holds while the session goes on. `state()` is the dump with each
  // held-again object named by its path, so that states spliced from two dumps compare (RF91).
  // Most steps compare no state, so it is made when it is first asked for: made for every step, it
  // took most of a replay's time. Nothing may write to what `raw` or `state()` gives.
  const snapshot = () => {
    if (!metered) {
      return undefined;
    }
    const raw = $session.dump(session);
    let named;
    return { raw, state: () => (named ??= seenByPath(raw)) };
  };
  // The state the last call that settled one left: the start, a flush with an input, a reset or an
  // undo. A failed flush or reset goes back to it. A flush with no input settles nothing, and
  // neither does a call that takes no input, though it may hold another object for an equal value,
  // as a `setArguments` of the values held does: a dump names an object held twice, so only the
  // dump of a settled state has the form of the one a failed flush or an undo puts back.
  // It is a function that gives the state, as `undoable`'s are: few of them are ever asked for.
  let held = snapshot();
  let settled = held?.state;
  // What an undo puts back: the state settled before the last successful flush with an input, or
  // reset, with the item failures the session held then. An undo takes it, so a second has
  // nothing to put back.
  let undoable;
  for (let index = 0; index < script.steps.length; index += 1) {
    const step = script.steps[index];
    // A step's census is written beside the step, before it, as the Rust runner sorts a step's keys.
    const kind = Object.keys(step).find((name) => name !== "epoch" && name !== "census");
    const at = `${label} step ${index} (${kind})`;
    if (cut.includes(kind) || (process.env.NX_SCRIPT_CUT ?? "").split(",").includes(kind)) {
      cutAt.push(`${label} at step ${index} of ${script.steps.length} (${kind})`);
      break;
    }
    counts.steps += 1;
    const recorded = expected.steps[index];
    if (metered) {
      // What a run that failed before this step charged is no part of it.
      $session.takeFailedCall(session);
    }
    // Nothing ran on the session since the last step's snapshot, or the start's.
    const before = held;
    const fuelBefore = session.fuelSpent;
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
            const isNew = !before.raw.now.live.items.some(([held]) => held === item);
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
            const state = $session.dump(session);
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
        // A reload writes a reset batch under the new program, with the report of what started over.
        case "reload": {
          const body = typeof step.reload === "string" ? { program: step.reload } : step.reload;
          const reloaded = link(loadProgram(body.program), script.module);
          const fuel = session.fuelSpent;
          let result;
          try {
            result = session.reload(reloaded, body.resetAll === true ? { resetAll: true } : undefined);
          } catch (error) {
            if (session.fuelSpent !== fuel) {
              throw new Error(`${at}: a failed reload moved fuelSpent from ${fuel} to ${session.fuelSpent}`);
            }
            throw error;
          }
          const held = applied;
          mirror.held = new HostMirror();
          applied = [];
          wrote(at, result.batch, recorded);
          lastWrote = { step: index, applied: held };
          const { all, changed, below, unmatched } = result.report;
          sameJson({ all, below, changed, unmatched }, recorded.report, `${at}: the report`);
          break;
        }
        default:
          throw new Error(`${at}: a script has no step '${kind}'`);
      }
    } catch (error) {
      if (error?.diagnostics === undefined) {
        throw named(error, at);
      }
      failure = failureOf(error);
      if (recorded.failure === undefined) {
        throw new Error(`${at}: failed with ${JSON.stringify(failure)} (${error.diagnostics[0].message}), expected none`);
      }
      sameJson(failure, recorded.failure, `${at}: the failure (${error.diagnostics[0].message})`);
      const note = error.diagnostics[0].note;
      // A run that fails leaves the fuel where the last call that ended left it, in both runtimes
      // (review RF87); a batch refused for its size comes after a run that ended, and the fuel is
      // that run's, which Rust records (review RF92).
      if ((kind === "flush" || kind === "reset") && failure.limit === "maxBatchCells") {
        if (session.fuelSpent !== recorded.fuel) {
          throw new Error(`${at}: the fuel after a batch refused for its size is ${session.fuelSpent}, expected ${recorded.fuel}`);
        }
      } else if ((kind === "flush" || kind === "reset") && session.fuelSpent !== fuelBefore) {
        throw new Error(`${at}: the failed call moved fuelSpent from ${fuelBefore} to ${session.fuelSpent}`);
      }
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
    failedRun(at, recorded, failure !== undefined);
    // The inbound sequence is Rust's after every step, a failed one and an undo included: the
    // runner sends each dispatch with the session's own number, which would agree with itself.
    if (session.nextDispatchSequence !== recorded.nextDispatchSequence) {
      throw new Error(`${at}: the next dispatch sequence is ${session.nextDispatchSequence}, expected ${recorded.nextDispatchSequence}`);
    }
    if (metered) {
      const after = snapshot();
      held = after;
      if (failure !== undefined) {
        // What the design's D5 gives for each kind of failed call.
        let wanted;
        if (kind === "flush" || kind === "reset") {
          // The schema's extensions and the derivations are not part of what a failed flush puts
          // back to the last flush: Rust's `fail_flush` keeps the caches every successful input
          // since that flush filled (a `realizeItem` places content, and so can derive), and so
          // they are those the session held before this step (RF59).
          // A flush with no input since emptied the item failures, which a failed flush leaves.
          const { caches, itemFailures } = before.state();
          wanted = { ...settled(), inbound: after.raw.inbound, caches, itemFailures };
          if (after.raw.inbound !== inbound) {
            throw new Error(`${at}: a failed ${kind} moved the inbound sequence`);
          }
        } else {
          wanted = { ...before.state() };
          if (taken) {
            wanted.inbound += 1;
          }
        }
        const difference = firstDifference(after.state(), wanted);
        if (difference !== undefined) {
          throw new Error(`${at}: the state after the failure differs at ${difference}`);
        }
      }
      if (failure === undefined && kind === "undoFlush" && undoable?.reload !== undefined) {
        // What D6 gives for an undone reload: the session exactly as before the reload, its journal
        // with its first segment, and no undo left.
        const wanted = { ...undoable.reload(), undo: null, inbound: after.raw.inbound };
        const difference = firstDifference(after.state(), wanted);
        if (difference !== undefined) {
          throw new Error(`${at}: the state after the undone reload differs at ${difference}`);
        }
      } else if (failure === undefined && kind === "undoFlush") {
        // What D5 gives for an undo: the state before the undone call, with no undo left and an
        // empty journal. The inbound sequence is the undo's own to give back (a reset's) or keep
        // (a flush's), and is compared with Rust's above; the caches are not part of what a flush
        // settles.
        if (undoable === undefined) {
          throw new Error(`${at}: an undo succeeded with no flush to undo`);
        }
        const found = after.state();
        sameJson(found.tables.journal, [0, 0], `${at}: the journal after the undo`);
        const state = undoable.state();
        const wanted = { ...state, undo: null, inbound: found.inbound, caches: found.caches, tables: { ...state.tables, journal: [0, 0] } };
        const difference = firstDifference(found, wanted);
        if (difference !== undefined) {
          throw new Error(`${at}: the state after the undo differs at ${difference}`);
        }
      }
      if (failure === undefined && kind === "reload") {
        // An undo puts back the session the reload replaced, pending inputs and all, whose own
        // settled state, the one a failed flush or an undone flush after it goes back to, is the
        // one settled before the reload.
        undoable = after.raw.undo === null ? undefined : { reload: before.state, settled };
        settled = after.state;
      } else if (failure === undefined && kind === "undoFlush" && undoable?.reload !== undefined) {
        // The undo used the session's one undo: the state a failed flush goes back to is the one
        // settled before the reload, with no undo left (RF75 of add-lean-live-tree).
        const earlier = undoable.settled;
        settled = () => ({ ...earlier(), undo: null });
        undoable = undefined;
      } else if (failure === undefined && (kind === "reset" || kind === "undoFlush" || (kind === "flush" && before.raw.inputs.length > 0))) {
        const earlier = settled;
        undoable = kind === "undoFlush" || after.raw.undo === null ? undefined : { state: () => ({ ...earlier(), itemFailures: before.state().itemFailures }) };
        settled = after.state;
      }
    }
    sameIdentity(at, index);
    sameCensus(at, step.census);
  }
  session.dispose();
  session.dispose();
  return trace;
}


/**
 * Runs one script three times: on the metered entry, on the guarded bundle, and on the metered
 * entry with its dispatches sent in process. The three write the same batches for the same fuel.
 */
export function runThrice(label, script, expected, batches, identities) {
  const before = cutAt.length;
  const metered = runScript(meteredEntry, label, script, expected, batches, false, identities);
  for (const [what, entry, inProcess] of [["the guarded bundle", guardedEntry, false], ["dispatchActions", meteredEntry, true]]) {
    const again = runScript(entry, `${label} [${what}]`, script, expected, batches, inProcess, identities);
    // A cut is listed once, for the first run.
    cutAt.length = Math.min(cutAt.length, before + 1);
    if (again.length !== metered.length) {
      throw new Error(`${label}: ${what} wrote ${again.length / 2} batches, and the metered bundle ${metered.length / 2}`);
    }
  }
}
