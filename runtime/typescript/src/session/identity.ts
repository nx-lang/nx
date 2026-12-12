/**
 * Identity paths: where a component instance stands in the live tree, in terms a second build of
 * the same output gives the same instance. A build that starts over carries state from one tree to
 * the next by them. Ported from Rust's `session/identity.rs`.
 *
 * <para>Reload paths are here too: where a component instance stands among the instances of its
 * component, in terms that hold across two programs. A reload carries state from the old program's
 * tree to the new one's by them.</para>
 */

import { NxFragment, isFunctionReference, isObject } from "../evaluate.js";
import type { NxCanonicalValue } from "../host.js";
import { isActionHandler } from "../lifecycle.js";
import type { LinkedModule } from "../link.js";
import { placedSlots } from "./flush.js";
import { ROOT, type Id, type Live } from "./live.js";

/** One step of an identity path, from the root down. */
export type Step =
  /** A block, by its node: a branch, an element of a sequence, the body of a loop, a provide or a component. */
  | { readonly kind: "node"; readonly module: number; readonly node: number }
  /** A row, by its position, or by its key when the loop has one. */
  | { readonly kind: "row"; readonly index: number }
  | { readonly kind: "keyed"; readonly key: string }
  /** A hole of a template instance, by its stream index. */
  | { readonly kind: "hole"; readonly hole: number }
  /**
   * An item of a leaf, by its position; for something data holds, the data by value and which of
   * the things placed for it this is; for a fragment, the scope that made it, by that scope's own
   * path. A fragment of the same template made by another scope is another item, as it is to a
   * flush, which keeps an instance only for a fragment of its scope.
   */
  | {
      readonly kind: "item"; readonly index: number; readonly data: string | undefined; readonly ordinal: number;
      readonly creator: readonly Step[] | undefined;
    }
  /** A template instance, by its template node. */
  | { readonly kind: "instance"; readonly module: number; readonly template: number; readonly tnode: number }
  /** A component instance, by its declaration. */
  | { readonly kind: "component"; readonly module: number; readonly index: number }
  /** A realized item, by its element's stream node, its template field and its key. */
  | { readonly kind: "realized"; readonly tnode: number; readonly template: number; readonly key: string };

/** How many scopes a path follows from a fragment to the scope that made it, each through its own path. */
const MAX_CREATORS = 8;

/** The item of a leaf being placed: the leaf, the item's position and value, and how many instances it has placed so far. */
export interface Placing {
  readonly leaf: Id;
  readonly index: number;
  readonly value: NxCanonicalValue;
  next: number;
}

/** The index of a linked module in the program's link order, which a path names a module by. */
export type ModuleIndex = (linked: LinkedModule) => number;

/**
 * A string as Rust's `{:?}` writes it: in double quotes, with `"`, `\` and the common control
 * characters escaped by a letter and any other control character as `\u{hex}`.
 */
export function quoted(text: string): string {
  let out = "\"";
  for (const char of text) {
    const code = char.codePointAt(0)!;
    switch (char) {
      case "\"":
        out += "\\\"";
        break;
      case "\\":
        out += "\\\\";
        break;
      case "\n":
        out += "\\n";
        break;
      case "\r":
        out += "\\r";
        break;
      case "\t":
        out += "\\t";
        break;
      case "\0":
        out += "\\0";
        break;
      default:
        out += code < 0x20 || (code >= 0x7f && code < 0xa0) ? `\\u{${code.toString(16)}}` : char;
    }
  }
  return `${out}"`;
}

const floatBits = new DataView(new ArrayBuffer(8));

/**
 * A value as an identity path tells data apart: what a host would see written, with a fragment by
 * the template node it constructs and its captures.
 *
 * <para>A number that is an integer is written in decimal and any other by the bits of its
 * double, as Rust writes an `int` and a `float`. This runtime holds both as a number, so a float
 * that holds an integer is written as the integer is.</para>
 */
export function signature(value: NxCanonicalValue | undefined, moduleOf: ModuleIndex): string {
  if (value === null || value === undefined) {
    return "[]";
  }
  switch (typeof value) {
    case "boolean":
      return String(value);
    case "number": {
      if (Number.isInteger(value) && !Object.is(value, -0)) {
        return String(value);
      }
      floatBits.setFloat64(0, value);
      return `f${floatBits.getBigUint64(0).toString(16)}`;
    }
    case "string":
      return quoted(value);
    default:
  }
  if (Array.isArray(value)) {
    return `[${value.map((item) => `${signature(item, moduleOf)},`).join("")}]`;
  }
  const held: unknown = value;
  if (held instanceof NxFragment) {
    const captures = held.frame.filter((slot) => slot !== undefined).map((slot) => `${signature(slot, moduleOf)},`).join("");
    return `<${moduleOf(held.linked)}.${held.template}.${held.tnode}(${captures})>`;
  }
  if (isFunctionReference(held)) {
    return `fn ${held.linked.module.identity}::${held.declaration.name}`;
  }
  if (isActionHandler(held)) {
    return `h ${held.linked.module.identity}::${held.node}`;
  }
  const record = value as { readonly [key: string]: NxCanonicalValue };
  const type = typeof record.$type === "string" ? record.$type : "";
  const fields = Object.entries(record).filter(([name]) => name !== "$type").map(([name, field]) => `${name}=${signature(field, moduleOf)},`);
  return `${type}{${fields.join("")}}`;
}

/** Whether a value is a record a host would see: data, which an item's path tells apart by value. */
function isRecord(value: NxCanonicalValue): boolean {
  const held: unknown = value;
  return isObject(held) && !Array.isArray(held) && !(held instanceof NxFragment) && !isFunctionReference(held) && !isActionHandler(held);
}

/**
 * The identity path of slot `id`. `placing` is the items being placed, innermost last, for a slot
 * whose leaf does not hold its item yet.
 */
export function pathOf(live: Live, id: Id, placing: readonly Placing[], moduleOf: ModuleIndex): Step[] {
  return pathWithin(live, id, placing, moduleOf, 0);
}

/**
 * The path of the scope that made what slot `id` places, when a fragment did and its scope still
 * stands. A scope is made before what it makes, so the paths end; `depth` bounds them all the same.
 */
function creatorOf(live: Live, id: Id, placing: readonly Placing[], moduleOf: ModuleIndex, depth: number): Step[] | undefined {
  const scope = live.made(id)?.creator;
  if (scope === undefined || depth >= MAX_CREATORS || scope.id === id || !live.alive(scope)) {
    return undefined;
  }
  return pathWithin(live, scope.id, placing, moduleOf, depth + 1);
}

function pathWithin(live: Live, id: Id, placing: readonly Placing[], moduleOf: ModuleIndex, depth: number): Step[] {
  const steps: Step[] = [];
  let at = id;
  for (let slot = live.get(at); slot !== undefined; slot = live.get(at)) {
    switch (slot.kind) {
      case "instance":
        steps.push({ kind: "instance", module: slot.made.module, template: slot.made.template, tnode: slot.made.tnode });
        break;
      case "component":
        steps.push({ kind: "component", module: slot.module, index: slot.declaration.index });
        break;
      case "block":
        steps.push({ kind: "node", module: slot.module, node: slot.node });
        break;
      case "row": {
        const index = slot.index.value;
        steps.push(slot.key !== undefined
          ? { kind: "keyed", key: signature(slot.key, moduleOf) }
          : { kind: "row", index: typeof index === "number" ? index : 0 });
        break;
      }
      case "root":
        break;
      case "realized":
        steps.push({ kind: "realized", tnode: slot.tnode, template: slot.template, key: slot.key.text });
        break;
    }
    // A construction held directly at a block position is where the leaf it stands for held it:
    // the leaf's one item, at the position's node.
    const made = live.held(at) === undefined ? undefined : live.made(at);
    if (made !== undefined) {
      steps.push({ kind: "item", index: 0, data: undefined, ordinal: slot.ordinal, creator: creatorOf(live, at, placing, moduleOf, depth) });
      steps.push({ kind: "node", module: made.module, node: made.node });
    }
    const parent = slot.parent;
    if (parent === undefined) {
      break;
    }
    const above = live.get(parent);
    if (above?.kind === "instance") {
      const hole = above.holes.indexOf(at);
      if (hole >= 0) {
        steps.push({ kind: "hole", hole });
      }
    } else if (above?.kind === "block" && above.content.kind === "leaf") {
      let found: readonly [number, NxCanonicalValue] | undefined;
      for (let entry = placing.length - 1; entry >= 0 && found === undefined; entry -= 1) {
        if (placing[entry]!.leaf === parent) {
          found = [placing[entry]!.index, placing[entry]!.value];
        }
      }
      if (found === undefined) {
        const items = above.content.items;
        for (let index = 0; index < items.length && found === undefined; index += 1) {
          const inside: Id[] = [];
          placedSlots(items[index]!.placed, inside);
          if (inside.includes(at)) {
            found = [index, items[index]!.value];
          }
        }
      }
      if (found !== undefined) {
        // Data is told apart by value: a record that changes is another record, and what it held
        // is dropped with it.
        steps.push({
          kind: "item",
          index: found[0],
          data: isRecord(found[1]) ? signature(found[1], moduleOf) : undefined,
          ordinal: slot.ordinal,
          creator: creatorOf(live, at, placing, moduleOf, depth),
        });
      }
    }
    at = parent;
  }
  return steps.reverse();
}

/** One step as Rust's `{:?}` writes it. */
function writtenStep(step: Step): string {
  switch (step.kind) {
    case "node":
      return `Node(${step.module}, ${step.node})`;
    case "row":
      return `Row(${step.index})`;
    case "keyed":
      return `Keyed(${quoted(step.key)})`;
    case "hole":
      return `Hole(${step.hole})`;
    case "item": {
      const data = step.data === undefined ? "None" : `Some(${quoted(step.data)})`;
      const creator = step.creator === undefined ? "None" : `Some(${writtenPath(step.creator)})`;
      return `Item { index: ${step.index}, data: ${data}, ordinal: ${step.ordinal}, creator: ${creator} }`;
    }
    case "instance":
      return `Instance(${step.module}, ${step.template}, ${step.tnode})`;
    case "component":
      return `Component(${step.module}, ${step.index})`;
    case "realized":
      return `Realized(${step.tnode}, ${step.template}, ${quoted(step.key)})`;
  }
}

/** An identity path written out, as Rust's `{:?}` writes its steps: two paths are the same when their texts are. */
export function writtenPath(path: readonly Step[]): string {
  return `[${path.map(writtenStep).join(", ")}]`;
}

/** A component instance with its identity path and its state. */
export interface PathState {
  readonly id: Id;
  readonly path: readonly Step[];
  readonly state: readonly NxCanonicalValue[];
}

/** The state of every component instance, by its identity path written out. */
export function states(live: Live, moduleOf: ModuleIndex): Map<string, PathState> {
  const out = new Map<string, PathState>();
  for (const id of live.ids()) {
    const slot = live.get(id);
    if (slot?.kind === "component") {
      const path = pathOf(live, id, [], moduleOf);
      out.set(writtenPath(path), { id, path, state: slot.state.map((cell) => cell.value) });
    }
  }
  return out;
}

/**
 * The state of every component instance as the model tells instances apart: each identity path
 * written out, in the order of the texts, with the state values there as {@link signature} writes
 * them. Two sessions that hold the same instances with the same state give the same entries, and
 * so does the Rust session's `states`.
 */
export function statesWritten(live: Live, moduleOf: ModuleIndex): [string, string[]][] {
  return [...states(live, moduleOf)]
    .map(([path, held]): [string, string[]] => [path, held.state.map((value) => signature(value, moduleOf))])
    .sort(([left], [right]) => (left < right ? -1 : left > right ? 1 : 0));
}

/** One step of a reload path: a component instance among the instances of its component under the instance that encloses it. */
export interface ReloadStep {
  /** The identity of the module that declares the component, and its declared name. */
  readonly module: string;
  readonly name: string;
  /** The keys of every keyed row between the enclosing instance and this one, outermost first, each as {@link signature} writes it. */
  readonly keys: readonly string[];
  /** How many instances of the same component with the same keys come before it under the same enclosing instance, in tree order. */
  readonly ordinal: number;
}

/**
 * A reload path: from the root, one step for each component instance that encloses an instance,
 * and one for the instance itself. It names no program index, so it matches an instance of one
 * program with an instance of another.
 */
export type ReloadPath = readonly ReloadStep[];

/** The next ordinal of each kind of instance under one enclosing instance: a kind is a component, by its module's identity and its name, and the keys. */
export class Ordinals {
  readonly #next = new Map<string, number>();

  /** The step of the next instance of a component with these keys. */
  step(module: string, name: string, keys: readonly string[]): ReloadStep {
    const kind = JSON.stringify([module, name, keys]);
    const ordinal = this.#next.get(kind) ?? 0;
    this.#next.set(kind, ordinal + 1);
    return { module, name, keys, ordinal };
  }
}

/**
 * A reload path written out, as a reload's report gives it: each step as the component's name,
 * then its keys, if any, in brackets, comma-separated and outermost first, then `#` and the
 * ordinal, with the steps joined by `/`: `Page#0/TodoList["a"]#0`. A name is written
 * `module::Name` where `qualified` says more than one module declares it.
 */
export function writtenReloadPath(path: ReloadPath, qualified: (name: string) => boolean): string {
  return path
    .map((step) => {
      const name = qualified(step.name) ? `${step.module}::${step.name}` : step.name;
      const keys = step.keys.length === 0 ? "" : `[${step.keys.join(",")}]`;
      return `${name}${keys}#${step.ordinal}`;
    })
    .join("/");
}

/** A component instance as a reload finds it in the old tree: its reload path, its declaration, and its state in the declaration's order. */
export interface ReloadState {
  readonly id: Id;
  readonly path: ReloadPath;
  readonly module: number;
  readonly index: number;
  readonly state: readonly NxCanonicalValue[];
}

/** The instance a walk is under: its path, and the ordinals of the instances it encloses. */
interface Enclosing {
  readonly path: ReloadPath;
  readonly ordinals: Ordinals;
}

/** Every component instance, in tree order, with its reload path and its state. */
export function reloadStates(live: Live, moduleOf: ModuleIndex): ReloadState[] {
  const out: ReloadState[] = [];
  const walk = (id: Id | undefined, under: Enclosing, keys: string[]): void => {
    const slot = id === undefined ? undefined : live.get(id);
    switch (slot?.kind) {
      case undefined:
        return;
      case "root":
        walk(slot.child, under, keys);
        return;
      case "component": {
        const step = under.ordinals.step(slot.linked.module.identity, slot.declaration.name, keys.slice());
        const inside: Enclosing = { path: [...under.path, step], ordinals: new Ordinals() };
        out.push({ id: slot.id, path: inside.path, module: slot.module, index: slot.declaration.index, state: slot.state.map((cell) => cell.value) });
        walk(slot.body, inside, []);
        return;
      }
      // The realized items of an instance are not walked: they take no part in a reload.
      case "instance":
        for (const hole of slot.holes) {
          walk(hole, under, keys);
        }
        return;
      case "realized":
        return;
      case "block": {
        const content = slot.content;
        switch (content.kind) {
          case "leaf": {
            const placed: Id[] = [];
            for (const item of content.items) {
              placedSlots(item.placed, placed);
            }
            for (const inner of placed) {
              walk(inner, under, keys);
            }
            return;
          }
          case "if":
          case "provide":
            walk(content.body, under, keys);
            return;
          case "for":
            for (const row of content.rows) {
              walk(row, under, keys);
            }
            return;
          case "seq":
            for (const element of content.elements) {
              walk(element, under, keys);
            }
            return;
        }
        return;
      }
      case "row":
        if (slot.key !== undefined) {
          keys.push(signature(slot.key, moduleOf));
        }
        walk(slot.body, under, keys);
        if (slot.key !== undefined) {
          keys.pop();
        }
    }
  };
  walk(ROOT, { path: [], ordinals: new Ordinals() }, []);
  return out;
}

/**
 * The component instance that encloses slot `id`, if any, and the keys of every keyed row between
 * the two, outermost first.
 */
export function enclosingInstance(live: Live, id: Id, moduleOf: ModuleIndex): readonly [Id | undefined, string[]] {
  const keys: string[] = [];
  let found: Id | undefined;
  for (let at = live.get(id)?.parent; at !== undefined; ) {
    const slot = live.get(at);
    if (slot === undefined) {
      break;
    }
    if (slot.kind === "component") {
      found = at;
      break;
    }
    if (slot.kind === "row" && slot.key !== undefined) {
      keys.push(signature(slot.key, moduleOf));
    }
    at = slot.parent;
  }
  return [found, keys.reverse()];
}
