/**
 * Hot reload: what a build under a new program takes from the tree of the old one. Ported from
 * Rust's `session/reload.rs`, name for name (add-typescript-hot-reload D2).
 *
 * <para>A reload builds the root again under the new program, and each component instance of that
 * build is matched to at most one instance of the old tree by its reload path (`identity.ts`). A
 * matched instance keeps its whole state when its component's state declaration is unchanged and
 * every kept value fits the new program; otherwise it starts from its initial state, and so does
 * every instance below it. The build lists what started over, for the reload's report.</para>
 *
 * <para>Two declarations are compared by structure, across the two programs: a type names its
 * declarations by their module's identity and their name, never by an index, so nothing here
 * assumes the two programs number anything alike.</para>
 */

import { NxFragment, contentTypeName, isFunctionReference, normalizeValue, type EvalContext } from "../evaluate.js";
import type { NxCanonicalValue } from "../host.js";
import {
  NxIrRuntimeError, type NxIrReference, type PreparedDeclaration, type PreparedDeclarationKind, type PreparedField, type PreparedType,
} from "../image.js";
import { isActionHandler } from "../lifecycle.js";
import type { LinkedModule, NxPreparedProgram } from "../link.js";
import type { Engine } from "./engine.js";
import { Ordinals, enclosingInstance, writtenReloadPath, type ReloadPath, type ReloadState, type ReloadStep } from "./identity.js";
import type { At } from "./live.js";

/** How `reload` treats component state. */
export interface NxReloadOptions {
  /** Starts every component instance over, whatever its state declaration. */
  resetAll?: boolean;
}

/** A component instance a reload report names. */
export interface NxReloadEntry {
  /** The component's declared name. */
  component: string;
  /** The identity of the module that declares it. */
  module: string;
  /**
   * The instance's reload path written out: one step for each component instance that encloses
   * it and one for itself, from the root's component down, as `Page#0/TodoList["a"]#0`.
   */
  path: string;
}

/** What a reload started over, and why. */
export interface NxReloadReport {
  /** Whether the reload was asked to reset all: every instance started over, and the lists are empty. */
  all: boolean;
  /** The matched instances that held state and started over because their declaration changed or a value no longer fits. */
  changed: readonly NxReloadEntry[];
  /** The matched instances that held state and started over only because an instance above them did. */
  below: readonly NxReloadEntry[];
  /** The instances of the old tree whose component declares state and that no instance of the new tree took. */
  unmatched: readonly NxReloadEntry[];
}

/** What `reload` returns: the reset batch (or what the sink's `end` gave) and the report. */
export interface NxSessionReloaded<R = Uint8Array> {
  batch: R;
  report: NxReloadReport;
}

/** A declaration of one program: where it is and what it is. */
interface Found {
  readonly key: string;
  readonly linked: LinkedModule;
  readonly declaration: PreparedDeclaration;
}

/** The declaration a reference of `linked` names, with its key. */
function resolved(linked: LinkedModule, reference: NxIrReference): Found | undefined {
  const target = linked.slots[reference.slot];
  const declaration = target?.module.declarationsByName.get(reference.name);
  if (target === undefined || declaration === undefined) {
    return undefined;
  }
  return { key: `${target.module.identity}::${declaration.name}`, linked: target, declaration };
}

function byKey(left: Found, right: Found): number {
  return left.key < right.key ? -1 : left.key > right.key ? 1 : 0;
}

/** The declarations of one program that extend each declaration, by the base's key. */
type Derived = Map<string, Found[]>;

function derivedOf(program: NxPreparedProgram): Derived {
  const derived: Derived = new Map();
  for (const linked of program.modulesByIdentity.values()) {
    for (const declaration of linked.module.declarations) {
      const kind = declaration.kind;
      if (kind.tag !== "record" && kind.tag !== "union") {
        continue;
      }
      const key = `${linked.module.identity}::${declaration.name}`;
      for (const base of kind.bases) {
        const found = resolved(linked, base);
        if (found !== undefined) {
          let list = derived.get(found.key);
          if (list === undefined) {
            list = [];
            derived.set(found.key, list);
          }
          list.push({ key, linked, declaration });
        }
      }
    }
  }
  for (const list of derived.values()) {
    list.sort(byKey);
  }
  return derived;
}

/** Whether an authored component (one with a body) of any linked module is named `name`. */
function isComponentName(program: NxPreparedProgram, name: string): boolean {
  for (const linked of program.modulesByIdentity.values()) {
    const kind = linked.module.declarationsByName.get(name)?.kind;
    if (kind?.tag === "component" && kind.body >= 0) {
      return true;
    }
  }
  return false;
}

function sameInterval(left: object, right: object): boolean {
  const a = left as Record<string, unknown>;
  const b = right as Record<string, unknown>;
  const keys = new Set([...Object.keys(a), ...Object.keys(b)]);
  for (const key of keys) {
    if (!Object.is(a[key], b[key])) {
      return false;
    }
  }
  return true;
}

/** The comparison of declarations across the old program and the new one. */
export class Compare {
  /** What was found the same, by the declaration's key. While a declaration is compared it is held as the same, so a cycle of types ends. */
  readonly #same = new Map<string, boolean>();
  /** The keys added since the question being answered began. */
  readonly #visited: string[] = [];
  #derived: [Derived, Derived] | undefined;

  constructor(readonly old: NxPreparedProgram, readonly now: NxPreparedProgram) {}

  /** Answers one question, and forgets what it assumed on the way when the answer is no. */
  ask(question: () => boolean): boolean {
    const start = this.#visited.length;
    const answer = question();
    if (answer) {
      this.#visited.length = start;
    } else {
      for (const key of this.#visited.splice(start)) {
        this.#same.delete(key);
      }
    }
    return answer;
  }

  types(oldLinked: LinkedModule, old: PreparedType, newLinked: LinkedModule, found: PreparedType): boolean {
    switch (old.kind) {
      case "primitive":
        return found.kind === "primitive" && old.name === found.name;
      case "constrained":
        return found.kind === "constrained" && old.base === found.base && sameInterval(old.interval, found.interval);
      case "nominal":
        return found.kind === "nominal" && this.references(oldLinked, old, newLinked, found);
      case "seq":
        return found.kind === "seq" && old.mayBeEmpty === found.mayBeEmpty && old.mayBeMany === found.mayBeMany
          && this.types(oldLinked, old.item, newLinked, found.item);
      // A function type's result is not compared: Rust's runtime type holds none (open question 3).
      case "anyFunction":
        return found.kind === "anyFunction";
      case "function":
        return found.kind === "function" && old.params.length === found.params.length
          && old.params.every((param, index) => {
            const other = found.params[index]!;
            return param.name === other.name && param.isContent === other.isContent && param.isOptional === other.isOptional
              && this.types(oldLinked, param.ty, newLinked, other.ty);
          });
    }
  }

  /** Whether two references name the same declaration, by module identity and name, with the same structure. */
  references(oldLinked: LinkedModule, old: NxIrReference, newLinked: LinkedModule, found: NxIrReference): boolean {
    const a = resolved(oldLinked, old);
    const b = resolved(newLinked, found);
    return a !== undefined && b !== undefined && a.key === b.key && this.declared(a, b);
  }

  bases(oldLinked: LinkedModule, old: readonly NxIrReference[], newLinked: LinkedModule, found: readonly NxIrReference[]): boolean {
    return old.length === found.length && old.every((base, index) => this.references(oldLinked, base, newLinked, found[index]!));
  }

  /** Whether two field lists are the same: names, types and flags, in order, since a record is addressed by index. */
  fields(oldLinked: LinkedModule, old: readonly PreparedField[], newLinked: LinkedModule, found: readonly PreparedField[]): boolean {
    return old.length === found.length && old.every((field, index) => {
      const other = found[index]!;
      return field.name === other.name && field.isContent === other.isContent && field.isRequired === other.isRequired
        && this.types(oldLinked, field.ty, newLinked, other.ty);
    });
  }

  /** Whether the declaration `old.key` names has the same structure in both programs, with every declaration it reaches and every one that extends it. */
  declared(old: Found, found: Found): boolean {
    const key = old.key;
    const known = this.#same.get(key);
    if (known !== undefined) {
      return known;
    }
    this.#same.set(key, true);
    this.#visited.push(key);
    let same = this.#kinds(old.linked, old.declaration.kind, found.linked, found.declaration.kind);
    same = same && this.#extensions(key);
    this.#same.set(key, same);
    return same;
  }

  #kinds(oldLinked: LinkedModule, old: PreparedDeclarationKind, newLinked: LinkedModule, found: PreparedDeclarationKind): boolean {
    if (old.tag === "record" && found.tag === "record") {
      const target = old.updateTarget === undefined
        ? found.updateTarget === undefined
        : found.updateTarget !== undefined && this.references(oldLinked, old.updateTarget, newLinked, found.updateTarget);
      return target && old.isAbstract === found.isAbstract
        && old.keyFields.length === found.keyFields.length && old.keyFields.every((field, index) => field === found.keyFields[index])
        && this.fields(oldLinked, old.fields, newLinked, found.fields)
        && this.bases(oldLinked, old.bases, newLinked, found.bases);
    }
    if (old.tag === "union" && found.tag === "union") {
      return old.cases.length === found.cases.length
        && old.cases.every((item, index) => {
          const other = found.cases[index]!;
          return item.name === other.name && item.isConstant === other.isConstant && this.fields(oldLinked, item.fields, newLinked, other.fields);
        })
        && this.bases(oldLinked, old.bases, newLinked, found.bases);
    }
    if (old.tag === "component" && found.tag === "component") {
      return old.isAbstract === found.isAbstract
        && old.emits.length === found.emits.length
        && old.emits.every((emit, index) => {
          const other = found.emits[index]!;
          return emit.name === other.name && this.references(oldLinked, emit.action, newLinked, other.action);
        })
        && this.fields(oldLinked, old.props, newLinked, found.props)
        && this.fields(oldLinked, old.state, newLinked, found.state);
    }
    return old.tag === found.tag;
  }

  /** Whether the declarations that extend the declaration `key` names are the same ones in both programs, with the same structure. */
  #extensions(key: string): boolean {
    const [oldDerived, newDerived] = this.#derived ??= [derivedOf(this.old), derivedOf(this.now)];
    const old = oldDerived.get(key) ?? [];
    const found = newDerived.get(key) ?? [];
    return old.length === found.length && old.every((item, index) => item.key === found[index]!.key && this.declared(item, found[index]!));
  }

  /** Whether a component's state declaration is unchanged: the same field names, each with a type the same by structure, in any order. */
  state(oldLinked: LinkedModule, old: readonly PreparedField[], newLinked: LinkedModule, found: readonly PreparedField[]): boolean {
    return old.length === found.length && found.every((field) => {
      const before = old.find((item) => item.name === field.name);
      return before !== undefined && this.ask(() => this.types(oldLinked, before.ty, newLinked, field.ty));
    });
  }

  /** The declarations of a program that a value's `$type` may name: every record and union case shape of that name, and every component or union declared with it. */
  static named(program: NxPreparedProgram, name: string): Found[] {
    const found = new Map<string, Found>();
    for (const shape of program.nominalShapesFor(name)) {
      const own = shape.declaration.slice(shape.linked.module.identity.length + 2);
      const declaration = shape.linked.module.declarationsByName.get(own);
      if (declaration !== undefined) {
        found.set(shape.declaration, { key: shape.declaration, linked: shape.linked, declaration });
      }
    }
    for (const linked of program.modulesByIdentity.values()) {
      const declaration = linked.module.declarationsByName.get(name);
      if (declaration !== undefined && (declaration.kind.tag === "component" || declaration.kind.tag === "union")) {
        const key = `${linked.module.identity}::${declaration.name}`;
        found.set(key, { key, linked, declaration });
      }
    }
    return [...found.values()].sort(byKey);
  }

  /** Whether the declarations a `$type` stands for are the same in both programs. A name neither program declares is not the same. */
  name(name: string): boolean {
    const old = Compare.named(this.old, name);
    const found = Compare.named(this.now, name);
    return old.length > 0 && old.length === found.length
      && this.ask(() => old.every((item, index) => item.key === found[index]!.key && this.declared(item, found[index]!)));
  }

  /**
   * The part of the value check that needs no evaluation: a kept value holds no function, handler,
   * markup or component descriptor, which name the old program, and every record it holds is
   * declared the same in both programs. A union case is a string here, as it is to a host (D11).
   */
  value(value: NxCanonicalValue): boolean {
    if (value === null || typeof value !== "object") {
      return true;
    }
    if (Array.isArray(value)) {
      return value.every((item) => this.value(item));
    }
    const held: unknown = value;
    if (held instanceof NxFragment || isFunctionReference(held) || isActionHandler(held)) {
      return false;
    }
    const record = value as { readonly [key: string]: NxCanonicalValue };
    const type = record.$type;
    if (typeof type === "string") {
      if (type === contentTypeName || isComponentName(this.old, type) || isComponentName(this.now, type) || !this.name(type)) {
        return false;
      }
    }
    for (const [field, item] of Object.entries(record)) {
      if (field !== "$type" && !this.value(item)) {
        return false;
      }
    }
    return true;
  }
}

/** Whether `error` is a boundary's refusal of a value, which says the value no longer fits its field; any other error, a limit among them, says nothing of it. */
export function refusedByType(error: unknown): boolean {
  if (!(error instanceof NxIrRuntimeError)) {
    return false;
  }
  const first = error.diagnostics[0];
  return first !== undefined && first.limit === undefined
    && (first.code.startsWith("nx-ir-boundary-") || first.code === "nx-ir-function-value");
}

/** Whether more than one linked module of `program` declares a component named `name`. */
function declaredTwice(program: NxPreparedProgram, name: string): boolean {
  let count = 0;
  for (const linked of program.modulesByIdentity.values()) {
    if (linked.module.declarationsByName.get(name)?.kind.tag === "component") {
      count += 1;
    }
  }
  return count > 1;
}

function entryOf(program: NxPreparedProgram, path: ReloadPath): NxReloadEntry | undefined {
  const last = path[path.length - 1];
  if (last === undefined) {
    return undefined;
  }
  return { component: last.name, module: last.module, path: writtenReloadPath(path, (name) => declaredTwice(program, name)) };
}

function pathKey(path: readonly ReloadStep[]): string {
  return JSON.stringify(path.map((step) => [step.module, step.name, step.keys, step.ordinal]));
}

interface Seed {
  readonly linked: LinkedModule;
  readonly declaration: PreparedDeclaration;
  readonly state: readonly NxCanonicalValue[];
  taken: boolean;
}

interface Placed {
  readonly path: ReloadPath;
  readonly ordinals: Ordinals;
  /** Whether the instance or one above it started over. */
  readonly reset: boolean;
}

/** What the build of a reload holds: the state of the old tree by reload path, where each instance it has started stands, and what it found started over. */
export class Build {
  readonly compare: Compare;
  readonly #seeds = new Map<string, Seed>();
  /** The paths of the old tree's instances, in tree order. */
  readonly #order: ReloadPath[] = [];
  readonly #placed = new Map<At, Placed>();
  readonly #root = new Ordinals();
  readonly #changed: NxReloadEntry[] = [];
  readonly #below: NxReloadEntry[] = [];

  /** `linkedOf` gives the old program's linked module by its index, as the old engine numbers them. */
  constructor(old: NxPreparedProgram, now: NxPreparedProgram, states: readonly ReloadState[], linkedOf: (module: number) => LinkedModule) {
    this.compare = new Compare(old, now);
    for (const state of states) {
      const linked = linkedOf(state.module);
      const declaration = linked.module.declarations[state.index]!;
      this.#order.push(state.path);
      this.#seeds.set(pathKey(state.path), { linked, declaration, state: state.state, taken: false });
    }
  }

  /** The lists of the report, once the build is done. */
  report(): NxReloadReport {
    const old = this.compare.old;
    const unmatched: NxReloadEntry[] = [];
    for (const path of this.#order) {
      const seed = this.#seeds.get(pathKey(path))!;
      const kind = seed.declaration.kind;
      if (!seed.taken && kind.tag === "component" && kind.state.length > 0) {
        const entry = entryOf(old, path);
        if (entry !== undefined) {
          unmatched.push(entry);
        }
      }
    }
    return { all: false, changed: this.#changed, below: this.#below, unmatched };
  }

  /**
   * The state component instance or level `id` starts with: the old tree's instance's at its reload path
   * when its declaration is unchanged, its values fit the new program and no instance above it
   * started over, and `initial` otherwise. Throws when a kept value cannot be checked against its
   * new type for another reason than the type refusing it, as when the check reaches a limit.
   */
  stateOf(engine: Engine, id: At, initial: readonly NxCanonicalValue[]): readonly NxCanonicalValue[] {
    const slot = engine.live.componentAt(id);
    if (slot === undefined || slot.declaration.kind.tag !== "component") {
      return initial;
    }
    const declared = slot.declaration.kind;
    const name = slot.declaration.name;
    const module = slot.linked.module.identity;
    const [parent, keys] = enclosingInstance(engine.live, id, (linked) => engine.module(linked));
    const under = parent === undefined ? undefined : this.#placed.get(parent);
    const above = under?.reset ?? false;
    const step = (under?.ordinals ?? this.#root).step(module, name, keys);
    const path: ReloadPath = [...(under?.path ?? []), step];
    const seed = this.#seeds.get(pathKey(path));
    let held = false;
    let candidate: NxCanonicalValue[] | undefined;
    if (seed !== undefined) {
      seed.taken = true;
      const old = seed.declaration.kind;
      if (old.tag === "component") {
        held = old.state.length > 0 || declared.state.length > 0;
        // Asked under an instance that started over too: the report tells such an instance, which
        // would have started over by itself, from one that starts over only for what is above it.
        if (this.compare.state(seed.linked, old.state, slot.linked, declared.state)) {
          candidate = [];
          for (const field of declared.state) {
            const at = old.state.findIndex((item) => item.name === field.name);
            const value = at < 0 ? undefined : seed.state[at];
            if (value === undefined || !this.compare.ask(() => this.compare.value(value))) {
              candidate = undefined;
              break;
            }
            candidate.push(value);
          }
        }
      }
    }
    const wasMatched = seed !== undefined;
    // Each kept value is normalized against the new field's type, as a prop is at a component's boundary.
    let kept: NxCanonicalValue[] | undefined;
    if (candidate !== undefined) {
      const context: EvalContext = {
        program: engine.program, linked: slot.linked, declaration: slot.declaration, frame: [], evaluation: engine.evaluation, depth: 0,
      };
      kept = [];
      for (let index = 0; index < declared.state.length; index += 1) {
        const field = declared.state[index]!;
        try {
          kept.push(normalizeValue(context, field.ty, candidate[index]!, `${name} state.${field.name}`));
        } catch (error) {
          if (refusedByType(error)) {
            kept = undefined;
            break;
          }
          throw error;
        }
      }
    }
    const own = wasMatched && kept === undefined;
    if (held && wasMatched) {
      const entry = entryOf(this.compare.now, path);
      if (entry !== undefined) {
        if (own) {
          this.#changed.push(entry);
        } else if (above) {
          this.#below.push(entry);
        }
      }
    }
    const reset = above || own;
    this.#placed.set(id, { path, ordinals: new Ordinals(), reset });
    return kept !== undefined && !reset ? kept : initial;
  }
}
