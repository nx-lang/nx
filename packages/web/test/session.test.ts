/**
 * `@nx-lang/web/session` under jsdom: `DomSink` against `DomApplier` over the session scripts, the
 * template clones, text set in place, the delegation of `listen`, and `mountSession`'s flushing and
 * error reports (design D11 of add-typescript-session).
 */

import assert from "node:assert/strict";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { build } from "esbuild";
import { JSDOM } from "jsdom";
import {
  encodeDispatch,
  FIELD_FLAG_CONTENT,
  HoleKind,
  HostMirror,
  TypeKind,
  ValueKind,
  type DispatchValue
} from "@nx-lang/value-stream";
import { linkNxIrProgram, prepareNxIrModule, type NxPreparedModule } from "@nx-lang/ir-runtime";
import {
  $session,
  NX_DEFAULT_MAX_FUEL,
  startSession,
  type NxSession,
  type SinkFrame
} from "@nx-lang/ir-runtime/session/metered";

import { DomApplier } from "../src/dom.js";
import type { ExternalContext, ExternalFactory, HostField } from "../src/shared.js";
import { DomSink, mountSession } from "../src/session/index.js";
import { structure } from "./structure.js";

const specs = new URL("../../../../specs/", import.meta.url);
const scriptsDir = new URL("value-stream/runtime/", specs);
const corpusDir = new URL("ir-conformance/", specs);

function dom() {
  const { window } = new JSDOM("<!doctype html><body></body>");
  const document = window.document;
  const make = () => {
    const container = document.createElement("div");
    document.body.append(container);
    return container;
  };
  return { window, document, make };
}

// ------------------------------------------------------------------------------------------------
// Programs and scripts
// ------------------------------------------------------------------------------------------------

const programs = new Map<string, Map<string, NxPreparedModule>>();

function program(name: string, entry: string) {
  let modules = programs.get(name);
  if (modules === undefined) {
    modules = new Map();
    const dir = new URL(`${name}/expected/`, corpusDir);
    for (const file of readdirSync(dir)) {
      if (file.endsWith(".nxir") && !file.endsWith(".stripped.nxir")) {
        const module = prepareNxIrModule(new Uint8Array(readFileSync(new URL(file, dir))));
        modules.set(module.identity, module);
      }
    }
    programs.set(name, modules);
  }
  const held = modules;
  return linkNxIrProgram(held.get(entry)!, { resolve: (identity) => held.get(identity) });
}

interface Script {
  program: string;
  module: string;
  root: string;
  arguments?: Record<string, unknown>;
  environment?: Record<string, unknown>;
  options?: Record<string, unknown>;
  steps: Record<string, unknown>[];
}

/** Every session script with no realized item or undo step. */
function scripts(): [string, Script][] {
  const out: [string, Script][] = [];
  for (const name of readdirSync(scriptsDir).sort()) {
    if (name === "probes") {
      continue;
    }
    const dir = new URL(`${name}/`, scriptsDir);
    for (const file of readdirSync(dir).sort()) {
      if (!file.endsWith(".json") || file.endsWith(".expected.json")) {
        continue;
      }
      const script = JSON.parse(readFileSync(new URL(file, dir), "utf8")) as Script;
      const cut = ["realizeItem", "releaseItem", "undoFlush"];
      if (script.steps.some((step) => cut.some((kind) => kind in step))) {
        continue;
      }
      out.push([`${name}/${file}`, script]);
    }
  }
  return out;
}

/* eslint-disable @typescript-eslint/no-explicit-any */

/** The token of each handler a mirror holds, in document order, as the runtime's runner lists them. */
function handlersOf(mirror: any): number[] {
  const tokens: number[] = [];
  const byName = ([a]: [string, unknown], [b]: [string, unknown]) => (a < b ? -1 : a > b ? 1 : 0);
  const walk = (value: any): void => {
    switch (value.k) {
      case "node": {
        const node = mirror.node(value.key);
        const entries =
          node.type === null
            ? [...node.named.entries()].sort(byName)
            : [...node.fields.entries()].sort((a: any, b: any) => a[0] - b[0]);
        for (const [, inner] of entries) {
          walk(inner);
        }
        return;
      }
      case "list":
        value.items.forEach(walk);
        return;
      case "record":
        value.fields.forEach(([, inner]: any) => walk(inner));
        return;
      case "open":
        value.entries.forEach(([, inner]: any) => walk(inner));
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
  return tokens;
}

function float(hex: string): number {
  const view = new DataView(new ArrayBuffer(8));
  view.setBigUint64(0, BigInt(`0x${hex}`));
  return view.getFloat64(0);
}

/** A script's action as a dispatch batch's value. */
function dispatchValueOf(mirror: any, json: any): DispatchValue {
  if (typeof json.record === "string") {
    const type = mirror.types.findIndex((held: any) => held.name === json.record);
    const fields = Object.entries(json.fields ?? {}).map(([field, value]) => {
      const index = mirror.types[type].fields.findIndex((declared: any) => declared.name === field);
      return [index, dispatchValueOf(mirror, value)] as const;
    });
    return { kind: "record", type, fields };
  }
  const [key, value] = Object.entries(json)[0] as [string, any];
  switch (key) {
    case "empty":
      return { kind: "empty" };
    case "bool":
      return { kind: "bool", value };
    case "int":
      return { kind: "int", value: BigInt(value) };
    case "float":
      return { kind: "float", value: float(value) };
    case "string":
      return { kind: "string", value };
    case "list":
      return { kind: "list", items: value.map((item: any) => dispatchValueOf(mirror, item)) };
    case "open":
      return {
        kind: "open",
        entries: Object.entries(value).map(([name, inner]) => [name, dispatchValueOf(mirror, inner)] as const)
      };
    default:
      throw new Error(`a script's action holds no '${key}'`);
  }
}

/** A script's action as the host value `dispatchActions` takes. */
function hostValueOf(json: any): unknown {
  if (typeof json.record === "string") {
    const out: Record<string, unknown> = { $type: json.record };
    for (const [field, value] of Object.entries(json.fields ?? {})) {
      out[field] = hostValueOf(value);
    }
    return out;
  }
  const [key, value] = Object.entries(json)[0] as [string, any];
  switch (key) {
    case "empty":
      return [];
    case "bool":
    case "string":
      return value;
    case "int":
      return Number(value);
    case "float":
      return float(value);
    case "list":
      return value.map(hostValueOf);
    case "open":
      return Object.fromEntries(Object.entries(value).map(([name, inner]) => [name, hostValueOf(inner)]));
    default:
      throw new Error(`a script's action holds no '${key}'`);
  }
}

/* eslint-enable @typescript-eslint/no-explicit-any */

/** A field as text, for the generic factory's `fields` attribute. */
function fieldText(value: HostField): string {
  return JSON.stringify(value, (_, held: unknown) =>
    typeof held === "bigint" ? `${held}n` : typeof held === "object" && held !== null && "nodeType" in held ? "<node>" : held
  );
}

/**
 * One set of factories for every external type: an `nx-ext` element naming its type, with its
 * scalar fields as one attribute and its node fields as children, drawn again on each update.
 */
function genericFactories(document: Document, log?: string[]): Readonly<Record<string, ExternalFactory>> {
  const draw = (el: Element, fields: Readonly<Record<string, HostField>>): void => {
    el.textContent = "";
    const scalars: Record<string, HostField> = {};
    for (const name of Object.keys(fields).sort()) {
      const value = fields[name]!;
      const items = Array.isArray(value) ? value : [value];
      if (items.length > 0 && items.every((item) => typeof item === "object" && item !== null && "nodeType" in item)) {
        for (const item of items) {
          el.append(item as Node);
        }
      } else {
        scalars[name] = value;
      }
    }
    el.setAttribute("fields", fieldText(scalars));
  };
  return new Proxy(
    {},
    {
      get: (_, name) =>
        typeof name !== "string"
          ? undefined
          : (context: ExternalContext) => {
              const el = document.createElement("nx-ext");
              el.setAttribute("type", name);
              draw(el, context.fields);
              log?.push(`make ${name}`);
              return {
                node: el,
                update: (fields: Readonly<Record<string, HostField>>) => {
                  log?.push(`update ${name}`);
                  draw(el, fields);
                },
                dispose: () => log?.push(`dispose ${name}`)
              };
            }
    }
  );
}

function failureOf(error: unknown): string {
  const diagnostic = (error as { diagnostics?: { code: string }[] }).diagnostics?.[0];
  if (diagnostic === undefined) {
    throw error;
  }
  return diagnostic.code;
}

/**
 * Runs a script on the byte path with `DomApplier` and on a `DomSink`, with the same factories,
 * and compares the two containers after the start and after every step.
 */
function bothWays(label: string, script: Script): { compared: number; textsInPlace: number } {
  if (script.options?.maxBatchCells !== undefined) {
    // A sink session writes no batch, so `maxBatchCells` binds the byte path only: the two paths
    // part at the refused flush by design (`Growing.cap` of lean-live-tree-fixes).
    return { compared: 0, textsInPlace: 0 };
  }
  const { document, make } = dom();
  const viaApplier = make();
  const viaSink = make();
  const linked = program(script.program, script.module);
  const start = {
    root: script.root,
    arguments: script.arguments ?? {},
    environment: script.environment ?? {},
    limits: script.options ?? {}
  };
  let bytes: NxSession;
  try {
    bytes = startSession(linked, start);
  } catch (error) {
    failureOf(error);
    assert.throws(() => startSession(linked, { ...start, sink: new DomSink(viaSink) }), `${label}: the start`);
    return { compared: 0, textsInPlace: 0 };
  }
  const applier = new DomApplier(viaApplier, { components: genericFactories(document) });
  const sink = new DomSink(viaSink, { components: genericFactories(document) });
  const viaSession = startSession(linked, { ...start, sink });
  let mirror = new HostMirror();
  const applied = (batch: Uint8Array): void => {
    applier.apply(batch);
    mirror.apply(batch);
  };
  applied(bytes.firstBatch);
  let compared = 0;
  const same = (at: string): void => {
    assert.equal(structure(viaSink), structure(viaApplier), `${label} ${at}: the two containers differ`);
    compared++;
  };
  same("start");
  script.steps.forEach((step, index) => {
    const kind = Object.keys(step).find((name) => name !== "epoch" && name !== "census")!;
    const at = `step ${index} (${kind})`;
    const run = <T>(session: NxSession<T>): string | T | undefined => {
      try {
        switch (kind) {
          case "setArguments":
            session.setArguments(step.setArguments as Record<string, unknown>);
            return undefined;
          case "setEnvironment":
            session.setEnvironment(step.setEnvironment as Record<string, unknown>);
            return undefined;
          case "dispatch": {
            const handlers = handlersOf(mirror);
            const list = step.dispatch as { token?: number; handler?: number; action: unknown }[];
            const tokenOf = (d: { token?: number; handler?: number }) => d.token ?? handlers[d.handler!]!;
            if (step.epoch === undefined) {
              session.dispatchActions(
                list.map((d) => ({ token: tokenOf(d), action: hostValueOf(d.action) as Record<string, unknown> }))
              );
            } else {
              const epoch = step.epoch === "before" ? mirror.epoch - 1 : mirror.epoch;
              session.dispatch(
                encodeDispatch({
                  epoch,
                  sequence: session.nextDispatchSequence,
                  dispatches: list.map((d) => ({ token: tokenOf(d), value: dispatchValueOf(mirror, d.action) }))
                })
              );
            }
            return undefined;
          }
          case "flush":
            return session.flush();
          case "reset":
            return session.reset();
          case "reload": {
            const body = (typeof step.reload === "string" ? { program: step.reload } : step.reload) as {
              program: string;
              resetAll?: boolean;
            };
            const options = body.resetAll === true ? { resetAll: true } : undefined;
            return session.reload(program(body.program, script.module), options).batch;
          }
          default:
            throw new Error(`${label} ${at}: a script has no step '${kind}'`);
        }
      } catch (error) {
        return `failed ${failureOf(error)}`;
      }
    };
    const onBytes = run(bytes);
    const onSink = run(viaSession);
    if (typeof onBytes === "string") {
      assert.equal(onSink, onBytes, `${label} ${at}: the outcome`);
    } else {
      assert.equal(typeof onSink === "string" ? onSink : "ran", "ran", `${label} ${at}: the outcome`);
      if (onBytes instanceof Uint8Array) {
        if (kind === "reset" || kind === "reload") {
          mirror = new HostMirror();
        }
        applied(onBytes);
      }
    }
    same(at);
  });
  bytes.dispose();
  viaSession.dispose();
  return { compared, textsInPlace: sink.stats.textsInPlace };
}

// ------------------------------------------------------------------------------------------------
// Equivalence with DomApplier
// ------------------------------------------------------------------------------------------------

test("DomSink and DomApplier build the same DOM after every step of every script", () => {
  const all = scripts();
  assert.ok(all.length > 50, `only ${all.length} scripts`);
  let compared = 0;
  let texts = 0;
  for (const [label, script] of all) {
    const ran = bothWays(label, script);
    compared += ran.compared;
    texts += ran.textsInPlace;
  }
  assert.ok(compared > 500, `only ${compared} comparisons`);
  assert.ok(texts > 0, "no script set a text in place");
});

test("a thousand rows clone one template once built", () => {
  const { document, make } = dom();
  const linked = program("rows", "main.nx");
  const sink = new DomSink(make(), { components: genericFactories(document) });
  startSession(linked, { root: "Page", arguments: { count: 1000 }, sink }).dispose();
  const applier = new DomApplier(make(), { components: genericFactories(document) });
  applier.apply(startSession(linked, { root: "Page", arguments: { count: 1000 } }).firstBatch);
  // One template for the row, and a handful for the page: each built once.
  assert.ok(sink.stats.templatesBuilt < 10, `${sink.stats.templatesBuilt} templates built`);
  assert.ok(sink.stats.templateClones >= 1000 && sink.stats.templateClones < 1010, `${sink.stats.templateClones} clones`);
  assert.deepEqual(sink.stats.templatesBuilt, applier.stats.templatesBuilt);
  assert.deepEqual(sink.stats.templateClones, applier.stats.templateClones);
});

// ------------------------------------------------------------------------------------------------
// The sink driven op by op
// ------------------------------------------------------------------------------------------------

const ELEMENT = TypeKind.element;
const EXTERNAL = TypeKind.externalComponent;

function typeEntry(id: number, kind: number, name: string, fields: { name: string; kind?: number; content?: boolean }[]) {
  return {
    id,
    kind,
    flags: 0,
    module: null,
    name,
    ns: 0,
    union: null,
    case: null,
    cases: [],
    fields: fields.map((f) => ({
      name: f.name,
      valueKind: f.kind ?? ValueKind.string,
      occurrence: 0,
      flags: f.content === true ? FIELD_FLAG_CONTENT : 0,
      actionType: null
    }))
  };
}

/** A frame whose schema keys are the stream ids and whose handles are the tokens. */
function frame(sequence: number, reset = false): SinkFrame {
  return { epoch: 0, sequence, reset, typeId: (key) => key, token: (handle) => handle };
}

const str = (value: string) => ({ tag: "string", value }) as const;

test("a label edit sets the text node's data and makes and removes no node", () => {
  const { window, make } = dom();
  const container = make();
  const sink = new DomSink(container);
  // A row template: <tr class={hole 0}><td><a>{hole 1}</a></td></tr>.
  sink.begin(frame(0));
  sink.type(0, typeEntry(0, ELEMENT, "tr", [{ name: "class" }, { name: "content", content: true }]));
  sink.type(1, typeEntry(1, ELEMENT, "td", [{ name: "content", content: true }]));
  sink.type(2, typeEntry(2, ELEMENT, "a", [{ name: "content", content: true }]));
  sink.template(0, {
    id: 0,
    tnodes: [
      { type: 0, addressable: true, parent: null, field: null, position: null, statics: [] },
      { type: 1, addressable: false, parent: 0, field: 1, position: 0, statics: [] },
      { type: 2, addressable: true, parent: 1, field: 0, position: 0, statics: [] }
    ],
    holes: [
      { tnode: 0, field: 0, position: null, kind: HoleKind.value },
      { tnode: 2, field: 0, position: 0, kind: HoleKind.items }
    ]
  });
  sink.instance(10, 0, [str("danger"), str("first")]);
  // A second instance, whose items hole holds its text as a list of one, sets the template's text
  // node and creates none.
  const document = container.ownerDocument;
  const createText = document.createTextNode.bind(document);
  let texts = 0;
  document.createTextNode = (data: string) => {
    texts++;
    return createText(data);
  };
  sink.instance(12, 0, [str(""), { tag: "list", items: [str("other")] }]);
  document.createTextNode = createText;
  assert.equal(texts, 0);
  assert.equal((sink.domOf(12) as Element).outerHTML, '<tr class=""><td><a>other</a></td></tr>');
  sink.root({ tag: "node", id: 10 });
  sink.end();
  assert.equal(container.innerHTML, '<tr class="danger"><td><a>first</a></td></tr>');
  const text = container.querySelector("a")!.firstChild;
  const observer = new window.MutationObserver(() => {});
  observer.observe(container, { childList: true, subtree: true });
  sink.begin(frame(1));
  sink.listSet(11, 0, 0, str("second"));
  sink.end();
  sink.begin(frame(2));
  sink.set(11, 0, str("third"));
  sink.end();
  assert.equal(container.innerHTML, '<tr class="danger"><td><a>third</a></td></tr>');
  assert.equal(container.querySelector("a")!.firstChild, text);
  assert.equal(observer.takeRecords().length, 0);
  assert.equal(sink.stats.textsInPlace, 2);
  // The same edits through DomApplier's batches give the same DOM; free leaves the table.
  sink.begin(frame(3));
  sink.free(10);
  sink.root({ tag: "empty" });
  sink.end();
  assert.equal(container.innerHTML, "");
  assert.equal(sink.domOf(10), undefined);
  assert.equal(sink.domOf(11), undefined);
});

/** A sink with one external `Field` of a wrapper and an input, which `listen` as `setup` says. */
function listening(setup: (context: ExternalContext, wrapper: Element, input: HTMLInputElement) => void) {
  const { window, document, make } = dom();
  const container = make();
  const sent: { token: number; action: unknown }[] = [];
  const own: string[] = [];
  const realAdd = window.Element.prototype.addEventListener;
  window.Element.prototype.addEventListener = function (this: Element, type: string, ...rest: unknown[]) {
    own.push(`${this === container ? "container" : this.tagName.toLowerCase()} ${type}`);
    return (realAdd as (...args: unknown[]) => void).call(this, type, ...rest);
  } as typeof realAdd;
  const sink = new DomSink(container, {
    components: {
      Field(context) {
        const wrapper = document.createElement("section");
        const input = document.createElement("input");
        const inner = document.createElement("span");
        wrapper.append(input, inner);
        setup(context, wrapper, input);
        return wrapper;
      }
    }
  });
  sink.connect((dispatch) => sent.push(dispatch));
  sink.begin(frame(0));
  sink.type(0, typeEntry(0, ELEMENT, "div", [{ name: "content", content: true }]));
  sink.type(1, typeEntry(1, EXTERNAL, "Field", [{ name: "onChanged", kind: ValueKind.handler }]));
  sink.type(2, typeEntry(2, TypeKind.record, "Changed", [{ name: "text" }]));
  const fields: [number, { tag: "handler"; action: number; handle: number }][] = [
    [0, { tag: "handler", action: 2, handle: 7 }]
  ];
  for (let i = 0; i < 3; i++) {
    sink.create(20 + i, 1, fields);
  }
  sink.create(30, 0, [[0, { tag: "list", items: [0, 1, 2].map((i) => ({ tag: "node", id: 20 + i }) as const) }]]);
  sink.root({ tag: "node", id: 30 });
  sink.end();
  return { window, document, container, sink, sent, own };
}

test("listen adds one capture listener per event type and none to an element", () => {
  const { window, container, sent, own } = listening((context, wrapper, input) => {
    context.listen(input, "input", "onChanged", (event) => ({ text: (event.target as HTMLInputElement).value }));
    context.listen(wrapper, "click", "onChanged", () => ({ text: "clicked" }));
  });
  assert.deepEqual(own, ["container input", "container click"]);
  const input = container.querySelector("input")!;
  input.value = "a";
  input.dispatchEvent(new window.Event("input", { bubbles: true }));
  assert.deepEqual(sent, [{ token: 7, action: { $type: "Changed", text: "a" } }]);
  // A click on the inner span reaches the nearest listening ancestor, its wrapper.
  (container.querySelectorAll("span")[2] as HTMLElement).click();
  assert.deepEqual(sent[1], { token: 7, action: { $type: "Changed", text: "clicked" } });
  assert.equal(sent.length, 2);
});

test("an event that does not bubble goes to its target alone", () => {
  const { window, container, sent } = listening((context, wrapper) => {
    context.listen(wrapper, "focus", "onChanged", () => ({ text: "wrapper" }));
  });
  const input = container.querySelector("input")!;
  input.dispatchEvent(new window.FocusEvent("focus", { bubbles: false }));
  assert.equal(sent.length, 0, "a wrapper is not told of a descendant's focus");
  container.querySelector("section")!.dispatchEvent(new window.FocusEvent("focus", { bubbles: false }));
  assert.deepEqual(sent, [{ token: 7, action: { $type: "Changed", text: "wrapper" } }]);
});

test("args giving null sends nothing, and a freed or reset node's context sends nothing", () => {
  const contexts: ExternalContext[] = [];
  const { window, container, sink, sent } = listening((context, wrapper) => {
    contexts.push(context);
    context.listen(wrapper, "click", "onChanged", (event) =>
      (event.target as Element).tagName === "SPAN" ? null : { text: "label" }
    );
  });
  (container.querySelector("span") as HTMLElement).click();
  assert.equal(sent.length, 0);
  (container.querySelector("section") as HTMLElement).click();
  assert.equal(sent.length, 1);
  sink.begin(frame(1));
  sink.free(20);
  sink.end();
  assert.equal(contexts[0]!.dispatch("onChanged", { text: "x" }), false);
  assert.equal(contexts[1]!.dispatch("onChanged", { text: "x" }), true);
  sink.begin(frame(0, true));
  sink.end();
  assert.equal(contexts[1]!.dispatch("onChanged", { text: "x" }), false);
  container.querySelectorAll("section").forEach((label) => label.dispatchEvent(new window.MouseEvent("click", { bubbles: true })));
  assert.equal(sent.length, 2);
});

// ------------------------------------------------------------------------------------------------
// mountSession
// ------------------------------------------------------------------------------------------------

/** The rows page under `mountSession`, with a `Command` factory that renders a button per command. */
function mountedRows(options: Parameters<typeof mountSession>[3] = {}) {
  const { window, document, make } = dom();
  const container = make();
  const linked = program("rows", "main.nx");
  const buttons: ExternalContext[] = [];
  const disposed: string[] = [];
  const mount = mountSession(linked, { root: "Page", arguments: { count: 3 } }, container, {
    startSession: startSession as never,
    ...options,
    components: {
      Command(context) {
        const button = document.createElement("button");
        button.textContent = String(context.fields["label"]);
        buttons.push(context);
        context.listen(button, "click", "onTapped");
        return {
          node: button,
          update: (fields) => (button.textContent = String(fields["label"])),
          dispose: () => disposed.push(button.textContent ?? "")
        };
      }
    }
  });
  const button = (label: string) =>
    [...container.querySelectorAll("button")].find((b) => b.textContent === label) as HTMLButtonElement;
  return { window, container, mount, session: mount.session, button, buttons, disposed };
}

test("two dispatches in one event share one microtask flush", async () => {
  const dispatched: unknown[] = [];
  const { container, mount, session, button } = mountedRows({ onDispatched: (d) => dispatched.push(d) });
  let flushes = 0;
  const flush = session.flush.bind(session);
  session.flush = () => {
    flushes++;
    return flush();
  };
  assert.equal(container.querySelectorAll("tbody tr").length, 3);
  // Append twice before the microtask runs.
  button("Append").click();
  button("Append").click();
  assert.equal(flushes, 0);
  assert.equal(container.querySelectorAll("tbody tr").length, 3);
  await Promise.resolve();
  assert.equal(flushes, 1);
  assert.equal(container.querySelectorAll("tbody tr").length, 9);
  assert.equal(dispatched.length, 2);
  mount.unmount();
});

test("a sync mount flushes after each dispatch, and a freed row's context sends nothing", () => {
  const dispatched: { stale: readonly number[] }[] = [];
  const { container, mount, button, buttons } = mountedRows({ flush: "sync", onDispatched: (d) => dispatched.push(d) });
  button("Append").click();
  assert.equal(container.querySelectorAll("tbody tr").length, 6);
  button("Clear").click();
  assert.equal(container.querySelectorAll("tbody tr").length, 0);
  // A row's command was freed with its row: its context sends nothing.
  const freed = buttons.find((context) => context.fields["label"] === "pretty red table");
  assert.ok(freed !== undefined);
  assert.equal(freed.dispatch("onTapped"), false);
  assert.equal(dispatched.length, 2);
  mount.unmount();
});

test("a failed flush goes to onError, keeps the DOM, and the next click flushes", async () => {
  const errors: unknown[] = [];
  const { container, mount, session, button } = mountedRows({ onError: (error) => errors.push(error) });
  const before = container.innerHTML;
  $session.setLimits!(session as never, { maxFuel: 10 });
  button("Append").click();
  await Promise.resolve();
  assert.equal(errors.length, 1);
  assert.equal(failureOf(errors[0]), "nx-ir-resource-limit");
  assert.equal(container.innerHTML, before);
  $session.setLimits!(session as never, { maxFuel: NX_DEFAULT_MAX_FUEL });
  button("Append").click();
  await Promise.resolve();
  assert.deepEqual(errors.map(failureOf), ["nx-ir-resource-limit"]);
  // The failed flush discarded the first append (D5), so the second makes the only new rows.
  assert.equal(container.querySelectorAll("tbody tr").length, 6);
  mount.unmount();
});

test("with no onError and no reportError, a failure goes to console.error", async () => {
  assert.equal((globalThis as { reportError?: unknown }).reportError, undefined);
  const logged: unknown[] = [];
  const real = console.error;
  console.error = (error: unknown) => logged.push(error);
  try {
    const { mount, session, button } = mountedRows();
    $session.setLimits!(session as never, { maxFuel: 10 });
    button("Append").click();
    await Promise.resolve();
    mount.unmount();
  } finally {
    console.error = real;
  }
  assert.equal(logged.length, 1);
  assert.equal(failureOf(logged[0]), "nx-ir-resource-limit");
});

for (const flush of ["sync", "microtask"] as const) {
  test(`a dispatch from a factory's update is flushed after the running flush (${flush})`, async () => {
    const { document, make } = dom();
    const container = make();
    const errors: unknown[] = [];
    let append: ExternalContext | undefined;
    let updates = 0;
    const mount = mountSession(program("rows", "main.nx"), { root: "Page", arguments: { count: 3 } }, container, {
      startSession: startSession as never,
      flush,
      onError: (error) => errors.push(error),
      components: {
        Command(context) {
          const button = document.createElement("button");
          button.textContent = String(context.fields["label"]);
          if (context.fields["label"] === "Append") {
            append = context;
          }
          context.listen(button, "click", "onTapped");
          return {
            node: button,
            update: (fields) => {
              // A row's command whose label changed asks for an append, as a view reporting its
              // measured size would dispatch from `update`.
              updates++;
              button.textContent = String(fields["label"]);
              append!.dispatch("onTapped");
            }
          };
        }
      }
    });
    // No flush runs inside another.
    let depth = 0;
    let deepest = 0;
    const run = mount.session.flush.bind(mount.session);
    mount.session.flush = () => {
      deepest = Math.max(deepest, ++depth);
      try {
        return run();
      } finally {
        depth--;
      }
    };
    const update = [...container.querySelectorAll("button")].find((b) => b.textContent === "Update")!;
    update.click();
    await Promise.resolve();
    await Promise.resolve();
    assert.deepEqual(errors, []);
    assert.equal(deepest, 1);
    // One label changed: one `update`, one append, and no update of the appended rows.
    assert.equal(updates, 1);
    assert.equal(container.querySelectorAll("tbody tr").length, 6);
    assert.equal(container.querySelector("tbody tr button")!.textContent, "large blue chair !!!");
    mount.unmount();
  });
}

test("under sync, a dispatch during a flush or reset the host calls is flushed after it returns", async () => {
  const { document, make } = dom();
  const container = make();
  const errors: unknown[] = [];
  let append: ExternalContext | undefined;
  let updates = 0;
  let dispatchOnMake = false;
  const mount = mountSession(program("rows", "main.nx"), { root: "Page", arguments: { count: 3 } }, container, {
    startSession: startSession as never,
    flush: "sync",
    onError: (error) => errors.push(error),
    components: {
      Command(context) {
        const button = document.createElement("button");
        const label = String(context.fields["label"]);
        button.textContent = label;
        if (label === "Append") {
          append = context;
          // A view that dispatches while it is made, here during the host's reset.
          if (dispatchOnMake) {
            dispatchOnMake = false;
            context.dispatch("onTapped");
          }
        }
        context.listen(button, "click", "onTapped");
        return {
          node: button,
          update: (fields) => {
            updates++;
            button.textContent = String(fields["label"]);
            append!.dispatch("onTapped");
          }
        };
      }
    }
  });
  const session = mount.session;
  // No session call runs inside another.
  let depth = 0;
  let deepest = 0;
  const nest = <T>(call: () => T): T => {
    deepest = Math.max(deepest, ++depth);
    try {
      return call();
    } finally {
      depth--;
    }
  };
  const flush = session.flush.bind(session);
  const reset = session.reset.bind(session);
  session.flush = () => nest(flush);
  session.reset = () => nest(reset);
  // The Update click's action, taken without the mount's flush so the host can flush it.
  const dispatchActions = session.dispatchActions.bind(session);
  let taken: Parameters<typeof session.dispatchActions>[0] = [];
  session.dispatchActions = (actions) => {
    taken = actions;
    throw new Error("taken");
  };
  [...container.querySelectorAll("button")].find((b) => b.textContent === "Update")!.click();
  session.dispatchActions = dispatchActions;
  assert.deepEqual(errors.map((error) => (error as Error).message), ["taken"]);
  session.dispatchActions(taken);
  // The host's flush: the changed row's `update` dispatches an append, flushed in a microtask.
  session.flush();
  assert.equal(updates, 1);
  assert.equal(container.querySelectorAll("tbody tr").length, 3);
  await Promise.resolve();
  assert.equal(container.querySelectorAll("tbody tr").length, 6);
  // The host's reset: the Append view made in it dispatches, flushed once the reset returns.
  dispatchOnMake = true;
  session.reset();
  assert.equal(container.querySelectorAll("tbody tr").length, 6);
  await Promise.resolve();
  assert.equal(container.querySelectorAll("tbody tr").length, 9);
  assert.equal(deepest, 1);
  assert.equal(errors.length, 1);
  mount.unmount();
});

for (const flush of ["sync", "microtask"] as const) {
  test(`an unmount from a factory's update ends the flush and reports nothing (${flush})`, async () => {
    const { document, make } = dom();
    const container = make();
    const errors: unknown[] = [];
    const late: string[] = [];
    let updates = 0;
    let mount: ReturnType<typeof mountSession> | undefined;
    mount = mountSession(program("rows", "main.nx"), { root: "Page", arguments: { count: 30 } }, container, {
      startSession: startSession as never,
      flush,
      onError: (error) => errors.push(error),
      components: {
        Command(context) {
          const button = document.createElement("button");
          const label = String(context.fields["label"]);
          button.textContent = label;
          context.listen(button, "click", "onTapped");
          let disposed = false;
          return {
            node: button,
            update: () => {
              if (disposed) {
                late.push(label);
              }
              // A view that closes its page.
              updates++;
              mount!.unmount();
            },
            dispose: () => {
              disposed = true;
            }
          };
        }
      }
    });
    const update = [...container.querySelectorAll("button")].find((b) => b.textContent === "Update")!;
    update.click();
    await Promise.resolve();
    // Rows 0, 10 and 20 changed: the first `update` unmounts, and the other two are skipped.
    assert.equal(updates, 1);
    assert.deepEqual(late, []);
    assert.deepEqual(errors, []);
    assert.equal(container.childNodes.length, 0);
  });
}

for (const flush of ["sync", "microtask"] as const) {
  test(`an unmount from a factory's make during a flush reports nothing (${flush})`, async () => {
    const { document, make } = dom();
    const container = make();
    const errors: unknown[] = [];
    let armed = false;
    let mount: ReturnType<typeof mountSession> | undefined;
    mount = mountSession(program("rows", "main.nx"), { root: "Page", arguments: { count: 3 } }, container, {
      startSession: startSession as never,
      flush,
      onError: (error) => errors.push(error),
      components: {
        Command(context) {
          // A redirect-style view: the first one made after arming closes the page.
          if (armed) {
            armed = false;
            mount!.unmount();
          }
          const button = document.createElement("button");
          button.textContent = String(context.fields["label"]);
          context.listen(button, "click", "onTapped");
          return { node: button };
        }
      }
    });
    const append = [...container.querySelectorAll("button")].find((b) => b.textContent === "Append")!;
    armed = true;
    append.click();
    await Promise.resolve();
    await Promise.resolve();
    assert.deepEqual(errors, []);
    assert.equal(container.childNodes.length, 0);
  });
}

test("under DomApplier, a nested batch's freed views get no update after their dispose", () => {
  const { document, make } = dom();
  const container = make();
  const late: string[] = [];
  let updates = 0;
  let clear: ExternalContext | undefined;
  let applier: DomApplier | undefined;
  const linked = program("rows", "main.nx");
  const session = startSession(linked, { root: "Page", arguments: { count: 30 } });
  // A host that applies the reply inside `send`, as the benchmark's hosts do.
  applier = new DomApplier(container, {
    send: (bytes) => {
      session.dispatch(bytes);
      const batch = session.flush();
      if (batch !== undefined) {
        applier!.apply(batch);
      }
    },
    components: {
      Command(context) {
        const button = document.createElement("button");
        const label = String(context.fields["label"]);
        button.textContent = label;
        if (label === "Clear") {
          clear = context;
        }
        context.listen(button, "click", "onTapped");
        let disposed = false;
        return {
          node: button,
          update: () => {
            if (disposed) {
              late.push(label);
            }
            updates++;
            // The first changed row clears the table in a batch applied inside this one's loop.
            if (updates === 1) {
              clear!.dispatch("onTapped");
            }
          },
          dispose: () => {
            disposed = true;
          }
        };
      }
    }
  });
  applier.apply(session.firstBatch);
  assert.equal(container.querySelectorAll("tbody tr").length, 30);
  const update = [...container.querySelectorAll("button")].find((b) => b.textContent === "Update")!;
  update.click();
  assert.equal(applier.brokenReason, null);
  assert.equal(updates, 1);
  assert.deepEqual(late, []);
  assert.equal(container.querySelectorAll("tbody tr").length, 0);
});

test("unmount disposes every view, empties the container, removes its listeners, and is idempotent", async () => {
  const errors: unknown[] = [];
  const { container, mount, session, button, buttons, disposed } = mountedRows({ onError: (e) => errors.push(e) });
  const commands = container.querySelectorAll("button").length;
  assert.ok(commands > 3);
  const append = button("Append");
  // A flush queued before the unmount runs nothing after it.
  append.click();
  mount.unmount();
  assert.equal(disposed.length, commands);
  assert.equal(container.childNodes.length, 0);
  await Promise.resolve();
  // A listened element clicked after the unmount, and a kept context, send nothing and report nothing.
  container.append(append);
  append.click();
  assert.equal(buttons[0]!.dispatch("onTapped"), false);
  await Promise.resolve();
  assert.deepEqual(errors, []);
  assert.throws(() => session.flush(), /dispos/);
  mount.unmount();
  mount[Symbol.dispose]();
  assert.equal(disposed.length, commands);
});

test("unmount removes the container's listeners, so a second mount adds one set", () => {
  const { window, container, mount, buttons } = mountedRows();
  const added: string[] = [];
  const removed: string[] = [];
  const add = window.Element.prototype.addEventListener;
  const remove = window.Element.prototype.removeEventListener;
  container.addEventListener = function (this: Element, type: string, ...rest: never[]) {
    added.push(type);
    return add.call(this, type, ...(rest as [never, never]));
  } as typeof container.addEventListener;
  container.removeEventListener = function (this: Element, type: string, ...rest: never[]) {
    removed.push(type);
    return remove.call(this, type, ...(rest as [never, never]));
  } as typeof container.removeEventListener;
  mount.unmount();
  assert.deepEqual(removed, ["click"]);
  // A kept context's `listen` after the unmount (a late `load` or timer) adds no listener back.
  buttons[0]!.listen(window.document.createElement("input"), "keydown", "onTapped");
  assert.deepEqual(added, []);
  const again = mountSession(program("rows", "main.nx"), { root: "Page", arguments: { count: 1 } }, container, {
    startSession: startSession as never,
    components: {
      Command(context) {
        const button = window.document.createElement("button");
        context.listen(button, "click", "onTapped");
        return button;
      }
    }
  });
  assert.deepEqual(added, ["click"]);
  again.unmount();
});

test("a start that fails in a factory disposes the views it made and empties the container", () => {
  const { document, make } = dom();
  const container = make();
  const made: string[] = [];
  const disposed: string[] = [];
  assert.throws(
    () =>
      mountSession(program("rows", "main.nx"), { root: "Page", arguments: { count: 3 } }, container, {
        startSession: startSession as never,
        components: {
          Command(context) {
            const label = String(context.fields["label"]);
            if (made.length === 2) {
              throw new Error("the factory failed");
            }
            made.push(label);
            const button = document.createElement("button");
            context.listen(button, "click", "onTapped");
            return { node: button, dispose: () => disposed.push(label) };
          }
        }
      }),
    (error: unknown) => failureOf(error) === "nx-session-sink"
  );
  assert.deepEqual(disposed.sort(), made.sort());
  assert.equal(container.childNodes.length, 0);
});

test("a throwing factory breaks the session until reset", async () => {
  const { document, make } = dom();
  const container = make();
  const errors: unknown[] = [];
  let throwing = false;
  const linked = program("rows", "main.nx");
  const { session, unmount } = mountSession(linked, { root: "Page", arguments: { count: 2 } }, container, {
    startSession: startSession as never,
    onError: (error) => errors.push(error),
    components: {
      Command(context) {
        if (throwing && String(context.fields["label"]).length > 10) {
          throw new Error("the factory failed");
        }
        const button = document.createElement("button");
        button.textContent = String(context.fields["label"]);
        context.listen(button, "click", "onTapped");
        return button;
      }
    }
  });
  const append = () =>
    ([...container.querySelectorAll("button")].find((b) => b.textContent === "Append") as HTMLButtonElement).click();
  throwing = true;
  append();
  await Promise.resolve();
  assert.equal(errors.length, 1);
  assert.equal(failureOf(errors[0]), "nx-session-sink");
  assert.throws(() => session.flush());
  throwing = false;
  // The reset builds the container again from what the session holds, the append's rows with it.
  session.reset();
  assert.equal(container.querySelectorAll("tbody tr").length, 4);
  append();
  await Promise.resolve();
  assert.equal(errors.length, 1);
  assert.equal(container.querySelectorAll("tbody tr").length, 6);
  unmount();
});

test("a reload mends a broken mounted session, rebuilds the container with fresh views, and keeps the state", async () => {
  const { document, make } = dom();
  const container = make();
  const errors: unknown[] = [];
  const made: string[] = [];
  const disposed: string[] = [];
  let throwing = false;
  const linked = program("rows", "main.nx");
  const { session, unmount } = mountSession(linked, { root: "Page", arguments: { count: 2 } }, container, {
    startSession: startSession as never,
    onError: (error) => errors.push(error),
    components: {
      Command(context) {
        if (throwing && String(context.fields["label"]).length > 10) {
          throw new Error("the factory failed");
        }
        const label = String(context.fields["label"]);
        const button = document.createElement("button");
        button.textContent = label;
        context.listen(button, "click", "onTapped");
        made.push(label);
        return { node: button, dispose: () => disposed.push(label) };
      }
    }
  });
  const append = () =>
    ([...container.querySelectorAll("button")].find((b) => b.textContent === "Append") as HTMLButtonElement).click();
  throwing = true;
  append();
  await Promise.resolve();
  assert.equal(failureOf(errors[0]), "nx-session-sink");
  assert.throws(() => session.flush(), (error: unknown) => failureOf(error) === "nx-session-sink");
  throwing = false;
  // A reload of the same program keeps the page's state: the appended rows are built again.
  const before = made.length;
  const reloaded = session.reload(program("rows", "main.nx"));
  assert.deepEqual(reloaded.report, { all: false, changed: [], below: [], unmatched: [] });
  assert.equal(container.querySelectorAll("tbody tr").length, 4);
  assert.ok(made.length > before, "the reload made its views anew");
  assert.ok(disposed.length > 0, "the reload disposed the views it replaced");
  append();
  await Promise.resolve();
  assert.equal(errors.length, 1);
  assert.equal(container.querySelectorAll("tbody tr").length, 6);
  unmount();
});

test("a dispose that throws during a reset is reported after the reset, and no view is disposed twice", async () => {
  const errors: unknown[] = [];
  // The buttons the page holds when the report comes: the reset has built the new page by then.
  const shown: number[] = [];
  let page: Element | undefined;
  let throwOnce = true;
  const { container, mount, session, button, disposed } = mountedRows({
    onError: (error) => {
      errors.push(error);
      shown.push(page!.querySelectorAll("button").length);
    }
  });
  page = container;
  const labels = [...container.querySelectorAll("button")].map((b) => b.textContent ?? "");
  const commands = labels.length;
  const realDispose = disposed.push.bind(disposed);
  disposed.push = (label: string) => {
    realDispose(label);
    if (label === "Swap" && throwOnce) {
      throwOnce = false;
      throw new Error("the dispose failed");
    }
    return disposed.length;
  };
  session.reset();
  assert.deepEqual([...disposed].sort(), [...labels].sort());
  assert.deepEqual(errors.map((error) => (error as Error).message), ["the dispose failed"]);
  assert.deepEqual(shown, [commands]);
  // The reset finished: a new page whose controls work.
  assert.equal(container.querySelectorAll("button").length, commands);
  button("Append").click();
  await Promise.resolve();
  assert.equal(container.querySelectorAll("tbody tr").length, 6);
  session.reset();
  assert.equal(disposed.length, 2 * commands + 3);
  assert.equal(errors.length, 1);
  mount.unmount();
});

test("an onError that throws on a dispose's report fails neither the reset nor the unmount", () => {
  const logged: unknown[] = [];
  const real = console.error;
  console.error = (error: unknown) => logged.push(error);
  try {
    const { container, mount, session, disposed } = mountedRows({
      onError: () => {
        throw new Error("the handler failed");
      }
    });
    const commands = container.querySelectorAll("button").length;
    disposed.push = () => {
      throw new Error("the dispose failed");
    };
    session.reset();
    assert.equal(container.querySelectorAll("button").length, commands);
    mount.unmount();
    assert.equal(container.childNodes.length, 0);
  } finally {
    console.error = real;
  }
  // The handler's own errors go to the default report, one for the reset and one for the unmount.
  assert.deepEqual(
    logged.map((error) => (error as Error).message),
    ["the handler failed", "the handler failed"]
  );
});

// ------------------------------------------------------------------------------------------------
// The package's entries
// ------------------------------------------------------------------------------------------------

test("a bundle of the root entry holds no ir-runtime module", async () => {
  const root = fileURLToPath(new URL("../src/index.js", import.meta.url));
  assert.ok(existsSync(root));
  const result = await build({
    entryPoints: [root],
    bundle: true,
    write: false,
    format: "esm",
    platform: "browser",
    metafile: true,
    logLevel: "silent"
  });
  const inputs = Object.keys(result.metafile.inputs);
  assert.ok(inputs.some((input) => input.includes("value-stream")));
  assert.deepEqual(
    inputs.filter((input) => input.includes("ir-runtime") || input.includes("runtime/typescript")),
    []
  );
  // The session entry imports the runtime and bundles its own sink.
  const session = await build({
    entryPoints: [fileURLToPath(new URL("../src/session/index.js", import.meta.url))],
    bundle: true,
    write: false,
    format: "esm",
    platform: "browser",
    metafile: true,
    logLevel: "silent"
  });
  assert.ok(Object.keys(session.metafile.inputs).some((input) => input.includes("runtime/typescript")));
});
