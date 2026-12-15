/**
 * The template engine: what a program gives every build (the class of each node, the stream
 * template each template node derives to and how its holes are filled), and what one build holds
 * while it runs, as the Rust session's `engine.rs` has them.
 *
 * <para>The engine runs the evaluator with itself attached. A construction that is the root of a
 * stream template, or of an authored component, then yields a fragment and evaluates nothing.
 * Placing a fragment instantiates its template in the live tree (`live.ts`): one computation for
 * each hole, run over the frame of the scope that made the fragment and in the environment of the
 * place. An authored component is replaced by what its body places. What is placed is written as
 * symbolic ops, children before parents, which `encode.ts` turns into a batch. The build is in
 * `place.ts`.</para>
 */

import {
  capturedOverrides, derivedOf, enterKept, environmentByHostName, environmentIndex, environmentValueOf, inEnvironment, nodeChildren, placeSets, provideCells, pushedTouches,
  newTrack, resolvedVariant, slotsRead, stampEnvironment, withRunEnvironment, type DerivedSource, type EnvironmentTrack, type KeptInput, type NxEnvironment,
} from "../environment.js";
import {
  NxFragment, captureContent, evalNode, evalPlain, forcing, isFunctionReference, isObject, resolveReference, sameHandler, type EngineHooks,
  type EvalContext, type Evaluation,
} from "../evaluate.js";
import type { NxCanonicalValue } from "../host.js";
import {
  NX_IR_NONE, NxIrRuntimeError, fail, failLimit, nodeKinds, type NxIrImage, type NxIrReference, type NxPreparedModule,
  type PreparedDeclaration, type PreparedField, type PreparedType,
} from "../image.js";
import { isActionHandler } from "../lifecycle.js";
import { MAX_EXPRESSION_NESTING } from "../limits.js";
import type { LinkedModule, NxPreparedProgram } from "../link.js";
import type { Body, HoleBodies } from "./bodies.js";
import {
  HANDLER_FIELD, IrHoleKind, StreamHoleKind, derive, readIrTemplate, type Derived, type HoleSource, type IrTemplate,
  type StreamTemplate,
} from "./derive.js";
import type { SOp } from "./commit.js";
import {
  BODY, CellKind, LEVEL, Live, OWN as OWN_LEVEL, aroundOf, atId, atOf, atOwn, cellRef, environmentOf, environmentUnder, isLevel, levelAt, levelCount, sameScope, scopeAt, type At, type Cell, type CellRef,
  type Comp, type FieldRef, type Held, type Id, type LevelInfo, type Placed, type ScopeRef,
} from "./live.js";
import { Meter, NO_SITE, SiteKind, site, type Site } from "./meter.js";
import type { SessionLimits } from "./options.js";
import { Namespace, Schema, TypeKind, elementShapes, linkOrder, type Declared } from "./schema.js";
import { INEXACT, exactCondition, exactRead, type ExactCondition, type ExactRead } from "./static-reads.js";
import { Journaled, compSlot, type CompRef } from "./journal.js";
import type { Placing } from "./identity.js";
import { computationUser, type Validity, type VariantId } from "./kept.js";
import type { Build } from "./reload.js";

declare const METERED: boolean | undefined;
const metered: boolean = typeof METERED === "undefined" ? true : METERED;

const TEMPLATES = "nx-ir-templates";
/** The marks of a value or items hole's `extra` cell (`templates.ts`): bit 0 *scalar*, bit 1 *alias*. */
const SCALAR = 1;
const ALIAS = 2;

/** What a computation read: the cells, its direct inputs of the environment, and what it made that holds its place. */
export interface Reads {
  readonly cells: readonly CellRef[];
  readonly inputs: readonly KeptInput[];
  readonly overridden: boolean;
  readonly captured: boolean;
}

/**
 * The check of the values the engine makes with no run, against the run (`Engine.checked`), and
 * how often {@link Engine.heldFragment} took its branch under kept results: in the metered build,
 * for the package's tests, which turn `on` and read the counts. Process-wide.
 */
export const shortcutCheck = metered ? {
  /** Whether each value made with no run is made again by the run and compared. */
  on: false,
  /** Held fragments and exact props compared. */
  fragments: 0,
  props: 0,
  /** Exact props whose value normalizing to the prop's type made another value than the one read. */
  propsNormalized: 0,
  /** Held fragments made while kept results stood: of markup under `$env` entries, forgetting them, of data. */
  kept: 0,
  keptPlaced: 0,
  keptForgot: 0,
  keptData: 0,
  /** Appended reruns of a keyed loop (`appendRows` in `flush.ts`) onto at least one held row, and those that inserted no item. */
  appended: 0,
  appendedEmpty: 0,
  /**
   * Whether each appended rerun is held to the general path's plan when `on` is off: the stress
   * replay turns it on alone, as the plan is cheap beside the fragments' and props' runs again.
   */
  appendPlans: false,
  /** Appended reruns of a keyed loop onto no held rows: a build of a loop's first rows by a rerun. */
  appendedOntoNone: 0,
  /** Exact props whose record was written directly (`recordExact` in `place.ts`) and held to `Engine.record`'s. */
  exactRecords: 0,
} : undefined!;

/**
 * Fails a metered build's check of a shortcut against the path it stands in for. The error is a
 * plain `Error` named `NxShortcutCheckError`, by which the session runner tells it apart: no
 * `NxIrRuntimeError`, which a reload's speculative update, an item that fails alone or a check of
 * a kept variant would take for a failure of the program and recover from, and no `RangeError`,
 * which an item turns into the `engine` limit. So it leaves the call that met it, and the session
 * runner names the script and the step.
 */
export const shortcutFailed = metered ? function shortcutFailed(message: string): never {
  const error = new Error(message);
  error.name = "NxShortcutCheckError";
  throw error;
} : undefined!;

/**
 * Where `a` and `b`, two values or records of reads, differ, as a path, or `undefined`: the same
 * object or primitive (`Object.is`), or lists or objects of one prototype whose own fields do. In
 * the metered build alone, as {@link shortcutCheck}.
 */
export const differenceOf = metered ? function differenceOf(a: unknown, b: unknown, path: string): string | undefined {
  if (Object.is(a, b)) {
    return undefined;
  }
  if (typeof a !== "object" || typeof b !== "object" || a === null || b === null) {
    return path;
  }
  if (Array.isArray(a) || Array.isArray(b)) {
    if (!Array.isArray(a) || !Array.isArray(b) || a.length !== b.length) {
      return `${path}.length`;
    }
    for (let index = 0; index < a.length; index += 1) {
      const found = differenceOf(a[index], b[index], `${path}[${index}]`);
      if (found !== undefined) {
        return found;
      }
    }
    return undefined;
  }
  if (Object.getPrototypeOf(a) !== Object.getPrototypeOf(b)) {
    return `${path} (kind)`;
  }
  const keys = new Set([...Object.keys(a), ...Object.keys(b)]);
  for (const key of keys) {
    const found = differenceOf((a as Record<string, unknown>)[key], (b as Record<string, unknown>)[key], `${path}.${key}`);
    if (found !== undefined) {
      return found;
    }
  }
  return undefined;
} : undefined!;

/** The namespace contexts a node derives in: {@link Engine.streamOf} keeps its streams by node and context. */
const NAMESPACES = Object.keys(Namespace).length;

const NO_READS: Reads = { cells: [], inputs: [], overridden: false, captured: false };
const NO_ORIGINS: readonly (CellRef | undefined)[] = [];

export function internal(message: string): never {
  return fail(TEMPLATES, message);
}

// ------------------------------------------------------------------------------------------------
// What a program gives every build
// ------------------------------------------------------------------------------------------------

/** What the engine does with a node when the evaluator reaches it. */
export const Class = {
  /** Ordinary evaluation. */
  plain: 0,
  /** A construction that yields a fragment. */
  lazy: 1,
  /** The expression of a value or items hole on a stream node: one hole run at the hole's site. */
  hole: 2,
  /** A nested block position: one hole run at the node's own site. */
  block: 3,
} as const;

/** The class of every node of one module, and for a lazy node its template and template node. */
interface ClassTable {
  readonly kind: Uint8Array;
  readonly template: Uint32Array;
  readonly tnode: Uint32Array;
}

/** One entry of a content list as a template lays it out: one item, or the items of the stream hole with this index. */
export type Entry = number | "one";

/** Where a stream hole's value comes from. */
export type Src =
  /** A value or items hole: a block position at the IR hole's node. */
  | { readonly kind: "block"; readonly hole: number; readonly node: number }
  /** An authored component: template node `tnode`, whose construction is `node`. */
  | { readonly kind: "component"; readonly tnode: number; readonly node: number }
  /** An inline record that holds a hole, evaluated whole. */
  | { readonly kind: "inline"; readonly node: number }
  /** What one of the instance's plain computations gives: a default, or field `at` of a spread group. */
  | { readonly kind: "plain"; readonly plain: number; readonly at: number };

/** What the engine reads of one stream hole when it fills it. */
export interface HoleInfo {
  readonly hint: Declared;
  /** Whether the field is an element's content, whose value is always a list. */
  readonly wraps: boolean;
  /** Whether the hole gives the items of a content list. */
  readonly layout: boolean;
  /**
   * For an items hole, the entries of its content list in position order, each one item
   * (`undefined`) or the stream hole that gives its items, and which entry the hole is.
   */
  readonly list: { readonly entries: readonly (number | undefined)[]; readonly at: number } | undefined;
  /** The declared field the hole's value is normalized at, for a node that is not an element. */
  readonly field: FieldRef | undefined;
  readonly src: Src;
  /** Whether the compiler marked the hole scalar: a value entry of the instance, not a block. */
  readonly scalar: boolean;
}

/** One field a spread group gives. */
export interface GroupField {
  readonly name: string;
  readonly field: FieldRef | undefined;
  /** The conditional default, evaluated when no bag and no property set the field: its hole and its node. */
  readonly default: { readonly hole: number; readonly node: number | undefined } | undefined;
}

/** A computation of a stream node that is no block position. */
export type PlainInfo =
  /** A default hole: the declared default, evaluated in the declaration's frame. */
  | { readonly kind: "default"; readonly hole: number; readonly node: number | undefined; readonly field: FieldRef; readonly construction: number }
  /**
   * The spreads of one stream node, with the plain properties and conditional defaults of the
   * fields a bag can set, evaluated in the order the properties were written. Each entry is the
   * field of the group it sets, or `undefined` for a spread, and its node.
   */
  | { readonly kind: "group"; readonly hole: number; entries: (readonly [number | undefined, number])[]; readonly fields: GroupField[] };

/** A stream template with what the engine needs to instantiate it. */
export interface StreamInfo {
  readonly template: StreamTemplate;
  /** The namespace context each stream node gives the content placed in it. */
  readonly childNs: number[];
  readonly holes: HoleInfo[];
  readonly plain: PlainInfo[];
  /** The lowest IR hole each stream hole's source names. */
  readonly first: number[];
  readonly addressable: number;
  /** The id each stream node takes, as an offset from the instance's base, for a node that is addressable. */
  readonly offsets: readonly (number | undefined)[];
  /** The stream holes in the order of the IR template's hole list, which a flush visits them in. */
  readonly order: readonly number[];
}

/** What a lazy node derives to: a stream template, or an authored component whose body's output goes in its place. */
export type Stream = StreamInfo | "component";

/** The computations of a component's template node, when each prop is its own. */
export interface PropHoles {
  /** The node's first hole in the IR template's hole list. */
  readonly first: number;
  readonly holes: PropHole[];
  /** The nodes of the template node's static entries and of its child constructions. */
  readonly fixed: number[];
  /** What gives each prop its value, in content order: a hole by its offset, or a fixed node by its index. */
  readonly props: PropParts[];
  /** The hole that gives each emit its handler. */
  readonly emits: (number | undefined)[];
}

export interface PropHole {
  /** The hole's expression, or `NX_IR_NONE` for the default of a declaration in a linked module. */
  readonly node: number;
  readonly default: boolean;
  /** For a default, whether it reads a prop declared before it: it then runs over the props. */
  readonly reads: boolean;
  readonly target: { readonly prop: number } | { readonly emit: number };
  /** Whether the compiler marked the hole an alias of the cell its node reads. */
  readonly alias: boolean;
}

export interface PropParts {
  readonly parts: ({ readonly hole: number } | { readonly fixed: number })[];
  /** Whether the parts are the items of the construction's content. */
  readonly content: boolean;
}

/** The one hole whose computation gives a prop its whole value. */
export function onlyHole(parts: PropParts): number | undefined {
  const only = parts.parts.length === 1 ? parts.parts[0]! : undefined;
  return only !== undefined && "hole" in only ? only.hole : undefined;
}

/** A construction node's properties: each name, `undefined` for a spread, and its node. */
function propertiesOf(image: NxIrImage, node: number): { properties: (readonly [string | undefined, number])[]; content: number } | undefined {
  const entry = image.entry("nodes", node);
  let at: number;
  switch (entry[0]) {
    case nodeKinds.element:
    case nodeKinds.record:
    case nodeKinds.component:
      at = 3;
      break;
    case nodeKinds.unionCase:
      at = 4;
      break;
    default:
      return undefined;
  }
  const count = entry[at]!;
  const properties: (readonly [string | undefined, number])[] = [];
  for (let index = 0; index < count; index += 1) {
    const name = image.string(entry[at + 1 + 2 * index]!);
    properties.push([name === "$spread" ? undefined : name, entry[at + 2 + 2 * index]!]);
  }
  return { properties, content: entry[at + 1 + 2 * count]! };
}

/** The declaration a construction node names, and the fields it constructs. */
function constructed(linked: LinkedModule, node: number):
  { linked: LinkedModule; declaration: PreparedDeclaration; fields: readonly PreparedField[]; props: boolean } | undefined {
  const image = linked.module.artifact;
  const entry = image.entry("nodes", node);
  const kind = entry[0];
  if (kind !== nodeKinds.record && kind !== nodeKinds.unionCase && kind !== nodeKinds.component) {
    return undefined;
  }
  let found: { linked: LinkedModule; declaration: PreparedDeclaration };
  try {
    found = resolveReference(linked, entry[1]!, image.string(entry[2]!));
  } catch {
    return undefined;
  }
  const declared = found.declaration.kind;
  if (kind === nodeKinds.record && declared.tag === "record") {
    return { ...found, fields: declared.fields, props: false };
  }
  if (kind === nodeKinds.component && declared.tag === "component") {
    return { ...found, fields: declared.props, props: true };
  }
  if (kind === nodeKinds.unionCase && declared.tag === "union") {
    const name = image.string(entry[3]!);
    const unionCase = declared.cases.find((candidate) => candidate.name === name);
    return unionCase === undefined ? undefined : { ...found, fields: unionCase.fields, props: false };
  }
  return undefined;
}

/** The lowest IR hole a stream hole's source names: where the hole stands in the build's order. */
function firstHole(source: HoleSource, ir: IrTemplate): number {
  switch (source.kind) {
    case "hole":
    case "spreadField":
      return source.hole;
    case "component":
    case "inlineRecord":
      return ir.nodes[source.tnode]?.holeStart ?? 0xffffffff;
    case "merged":
      return source.sources.reduce((least, each) => Math.min(least, firstHole(each, ir)), 0xffffffff);
    case "static":
      return 0xffffffff;
  }
}

function streamInfo(linked: LinkedModule, schema: Schema, ir: IrTemplate, template: StreamTemplate): StreamInfo {
  const image = linked.module.artifact;
  const broken = (): never => internal(`Module '${linked.module.identity}': a derived template names a node out of range`);
  const nodes: number[] = [];
  const childNs: number[] = [];
  let addressable = 0;
  const offsets: (number | undefined)[] = [];
  for (const tnode of template.tnodes) {
    nodes.push((ir.nodes[tnode.irTnode] ?? broken()).node);
    const type = schema.get(tnode.type);
    const around = tnode.parent === undefined ? template.ns : (childNs[tnode.parent] ?? broken());
    childNs.push(
      type.kind !== TypeKind.element ? around : type.ns === Namespace.svg && type.name === "foreignObject" ? Namespace.html : type.ns,
    );
    if (tnode.addressable) {
      offsets.push(addressable);
      addressable += 1;
    } else {
      offsets.push(undefined);
    }
  }
  // The entries of each content list, by stream node and field, in position order.
  const lists = new Map<string, [number, number | undefined][]>();
  const listed = (tnode: number, field: number): [number, number | undefined][] => {
    const key = `${tnode},${field}`;
    let found = lists.get(key);
    if (found === undefined) {
      found = [];
      lists.set(key, found);
    }
    return found;
  };
  template.tnodes.forEach((tnode, index) => {
    for (const [field, position] of tnode.statics) {
      if (position !== undefined) {
        listed(index, field).push([position, undefined]);
      }
    }
    if (tnode.parent !== undefined && tnode.field !== undefined && tnode.position !== undefined) {
      listed(tnode.parent, tnode.field).push([tnode.position, undefined]);
    }
  });
  template.holes.forEach((hole, index) => {
    if (hole.position !== undefined) {
      listed(hole.tnode, hole.field).push([hole.position, index]);
    }
  });
  for (const entries of lists.values()) {
    // A stable sort, as Rust's.
    entries.sort((left, right) => left[0] - right[0]);
  }
  const plain: PlainInfo[] = [];
  // The group of each stream node that has a spread, by stream node.
  const groups = new Map<number, number>();
  const holes: HoleInfo[] = [];
  for (const hole of template.holes) {
    const tnode = template.tnodes[hole.tnode] ?? broken();
    const construction = nodes[hole.tnode]!;
    const type = schema.get(tnode.type);
    const field = type.fields[hole.field] ?? broken();
    const made = constructed(linked, construction);
    const at = made?.fields.findIndex((declared) => declared.name === field.name) ?? -1;
    const declared: FieldRef | undefined = made === undefined || at < 0 ? undefined : { ...made, field: at };
    let src: Src;
    let scalar = false;
    const source = hole.source;
    if (source.kind === "hole") {
      const found = ir.holes[source.hole] ?? broken();
      if (found.kind === IrHoleKind.default) {
        plain.push({
          kind: "default", hole: source.hole, node: found.node === NX_IR_NONE ? undefined : found.node, field: declared ?? broken(),
          construction,
        });
        src = { kind: "plain", plain: plain.length - 1, at: 0 };
      } else {
        scalar = (found.extra & SCALAR) !== 0 && (found.kind === IrHoleKind.value || found.kind === IrHoleKind.items) && found.node !== NX_IR_NONE;
        src = { kind: "block", hole: source.hole, node: found.node };
      }
    } else if (source.kind === "component") {
      src = { kind: "component", tnode: source.tnode, node: (ir.nodes[source.tnode] ?? broken()).node };
    } else if (source.kind === "inlineRecord") {
      src = { kind: "inline", node: (ir.nodes[source.tnode] ?? broken()).node };
    } else {
      const properties = (propertiesOf(image, construction) ?? broken()).properties;
      let group = groups.get(hole.tnode);
      if (group === undefined) {
        plain.push({
          kind: "group", hole: firstHole(source, ir),
          entries: properties.filter(([name]) => name === undefined).map(([, node]) => [undefined, node] as const),
          fields: [],
        });
        group = plain.length - 1;
        groups.set(hole.tnode, group);
      }
      const sources = source.kind === "merged" ? source.sources : [source];
      let conditional: GroupField["default"];
      for (const each of sources) {
        if (each.kind === "hole" && ir.holes[each.hole]?.kind === IrHoleKind.default) {
          const node = ir.holes[each.hole]!.node;
          conditional = { hole: each.hole, node: node === NX_IR_NONE ? undefined : node };
          break;
        }
      }
      const info = plain[group]!;
      if (info.kind !== "group") {
        return broken();
      }
      const index = info.fields.length;
      info.fields.push({ name: field.name, field: declared, default: conditional });
      // The plain property that sets the field, in its place among the spreads.
      const merged: (readonly [number | undefined, number])[] = [];
      for (const [name, node] of properties) {
        if (name === undefined) {
          merged.push([undefined, node]);
        } else if (name === field.name) {
          merged.push([index, node]);
        } else {
          const known = info.entries.find(([target, held]) => target !== undefined && held === node);
          if (known !== undefined) {
            merged.push(known);
          }
        }
      }
      info.entries = merged;
      src = { kind: "plain", plain: group, at: index };
    }
    holes.push({
      hint: field.declared,
      wraps: type.kind === TypeKind.element && field.content,
      layout: hole.position !== undefined && hole.kind === StreamHoleKind.items,
      list: hole.position !== undefined && hole.kind === StreamHoleKind.items ? listOf(lists, hole.tnode, hole.field, hole.position) : undefined,
      field: declared,
      src,
      scalar,
    });
  }
  const first = template.holes.map((hole) => firstHole(hole.source, ir));
  // A stable sort, as Rust's.
  const order = first.map((_, index) => index).sort((left, right) => first[left]! - first[right]!);
  return { template, childNs, offsets, holes, plain, order, first, addressable };
}

function listOf(
  lists: ReadonlyMap<string, [number, number | undefined][]>, tnode: number, field: number, position: number,
): { entries: (number | undefined)[]; at: number } | undefined {
  const found = lists.get(`${tnode},${field}`);
  const at = found?.findIndex(([held]) => held === position) ?? -1;
  return found === undefined || at < 0 ? undefined : { entries: found.map(([, entry]) => entry), at };
}

function componentSources(source: HoleSource, out: number[]): void {
  if (source.kind === "component") {
    out.push(source.tnode);
  } else if (source.kind === "merged") {
    for (const each of source.sources) {
      componentSources(each, out);
    }
  }
}

/** The key of a derivation: the module, the template, the template node at its root and the namespace context. */
export function streamKey(module: number, template: number, tnode: number, ns: number): string {
  return `${module},${template},${tnode},${ns}`;
}

/** Records what each node of one derivation of template `template` of module `module` in `ns` derives to. */
function register(
  streams: Map<string, Stream>,
  linked: LinkedModule,
  schema: Schema,
  module: number,
  template: number,
  ns: number,
  ir: IrTemplate,
  derived: Derived,
  tnode: number,
): void {
  const root = derived.root;
  if (root.kind === "template") {
    const components: number[] = [];
    for (const hole of root.template.holes) {
      componentSources(hole.source, components);
    }
    for (const component of components) {
      streams.set(streamKey(module, template, component, ns), "component");
    }
    streams.set(streamKey(module, template, tnode, ns), streamInfo(linked, schema, ir, root.template));
  } else if (root.kind === "componentBody") {
    streams.set(streamKey(module, template, tnode, ns), "component");
  }
  for (const [at, content] of derived.content) {
    register(streams, linked, schema, module, template, ns, ir, content, at);
  }
}

/** Whether a value of type `ty` can hold nothing that captures: text, a number, a boolean, an enumeration, or a list of those. */
function holdsNoCapture(linked: LinkedModule, ty: PreparedType): boolean {
  switch (ty.kind) {
    case "primitive":
      return ty.name !== "object";
    case "constrained":
      return true;
    case "seq":
      return holdsNoCapture(linked, ty.item);
    case "nominal":
      try {
        const kind = resolveReference(linked, ty.slot, ty.name).declaration.kind;
        return kind.tag === "union" && kind.bases.length === 0 && kind.cases.every((entry) => entry.isConstant);
      } catch {
        return false;
      }
    default:
      return false;
  }
}

/**
 * Whether evaluating node `node` of `linked`, or anything it holds, can capture the overrides
 * written around it: it holds a handler that reads the environment or a markup formula, uses a
 * declaration whose body or defaults do, reads an environment value that may hold one, or calls a
 * function it does not name. Anything the search cannot follow captures.
 */
function capturesAround(linked: LinkedModule, node: number): boolean {
  const seen = new Set<PreparedDeclaration>();
  const pending: [LinkedModule, number][] = [[linked, node]];
  const follow = (from: LinkedModule, slot: number, name: string): boolean => {
    const references: [LinkedModule, number, string][] = [[from, slot, name]];
    while (references.length > 0) {
      const [at, atSlot, atName] = references.pop()!;
      let found: { linked: LinkedModule; declaration: PreparedDeclaration };
      try {
        found = resolveReference(at, atSlot, atName);
      } catch {
        return false;
      }
      if (seen.has(found.declaration)) {
        continue;
      }
      seen.add(found.declaration);
      const target = found.linked;
      const defaults = (fields: readonly PreparedField[]): void => {
        for (const field of fields) {
          if (field.default >= 0) {
            pending.push([target, field.default]);
          }
        }
      };
      const bases = (list: readonly NxIrReference[]): void => {
        for (const base of list) {
          references.push([target, base.slot, base.name]);
        }
      };
      const kind = found.declaration.kind;
      switch (kind.tag) {
        case "function":
          pending.push([target, kind.body]);
          for (const param of kind.params) {
            if (param.default >= 0) {
              pending.push([target, param.default]);
            }
          }
          break;
        case "value":
          pending.push([target, kind.value]);
          break;
        case "record":
          defaults(kind.fields);
          bases(kind.bases);
          break;
        case "component":
          defaults(kind.props);
          break;
        case "union":
          for (const entry of kind.cases) {
            defaults(entry.fields);
          }
          bases(kind.bases);
          break;
        case "environment":
          if (!holdsNoCapture(target, kind.ty)) {
            return false;
          }
          break;
        default:
          break;
      }
    }
    return true;
  };
  while (pending.length > 0) {
    const [at, index] = pending.pop()!;
    const image = at.module.artifact;
    if (index >= image.entryCount("nodes")) {
      return true;
    }
    const entry = image.entry("nodes", index);
    let followed = true;
    switch (entry[0]) {
      case nodeKinds.actionHandler:
        if (entry.length > 10) {
          return true;
        }
        break;
      case nodeKinds.envContent:
        return true;
      case nodeKinds.call:
      case nodeKinds.namedCall:
        // A function that is a value: what it makes is not known here.
        if (image.entry("nodes", entry[1]!)[0] !== nodeKinds.reference) {
          return true;
        }
        break;
      case nodeKinds.reference:
      case nodeKinds.envRead:
      case nodeKinds.record:
      case nodeKinds.component:
      case nodeKinds.unionCase:
        followed = follow(at, entry[1]!, image.string(entry[2]!));
        break;
      default:
        break;
    }
    if (!followed) {
      return true;
    }
    for (const child of nodeChildren(image, index)) {
      pending.push([at, child]);
    }
  }
  return false;
}

/**
 * What a component declaration that folds (D10) holds for the per-slot bounds: the sums over its
 * walk, from the declaration on, of what its levels take.
 */
export interface Fold {
  /** The levels a chain that starts at the declaration adds. */
  readonly levels: number;
  /** The props every level's declaration declares: an upper bound of the level cells their prop entries take. */
  readonly props: number;
  /** The computations of every level after the first, counted from the body nodes their constructions are. */
  readonly comps: number;
}

/**
 * The per-slot bounds of a chain of levels (D10, *References to a level*): the most levels on one
 * slot, level cells and level computations. A chain past any keeps its outer slot.
 */
export interface FoldBounds {
  readonly levels: number;
  readonly cells: number;
  readonly comps: number;
}

/**
 * Whether a level whose chain has taken `taken` level cells before it, and whose `Made` captures
 * `captures` slots, fits the cell bound with the `props` its declaration and the declarations after
 * it declare: what the chain's level cells can still number (review RF86). Level 0 has taken none;
 * a later level counts what the levels before it took, captures included, so a later level whose
 * fragment a run made, which keeps its captures as level cells, is counted as level 0's are. Rust's
 * `FoldBounds::cells_fit` is this test.
 */
export function cellsFit(bounds: FoldBounds, taken: number, captures: number, props: number): boolean {
  return taken + captures + props <= bounds.cells;
}

/** The bounds of every build. */
export const FOLD_BOUNDS: FoldBounds = { levels: 0xff, cells: 0x10000, comps: LEVEL };

/** The bounds a test lowered for the sessions it starts from here on (`foldBounds`); `undefined` for none. */
let loweredBounds: FoldBounds | undefined;

/**
 * Lowers the fold bounds of the sessions started from here on, each one given, the others as in
 * every build; `undefined` puts them back. Only the session scripts' `foldBounds` reach it, through
 * the metered build's `$session`: no option of a session sets it.
 */
export function setFoldBounds(bounds: { levels?: number; cells?: number; comps?: number } | undefined): void {
  loweredBounds = bounds === undefined
    ? undefined
    : { levels: bounds.levels ?? FOLD_BOUNDS.levels, cells: bounds.cells ?? FOLD_BOUNDS.cells, comps: bounds.comps ?? FOLD_BOUNDS.comps };
}

/** One step of the fold walk from a declaration's body: the next declaration, or the end slot's own part and the computations it takes at most. */
type FoldStep =
  | { readonly next: true; readonly linked: LinkedModule; readonly declaration: PreparedDeclaration; readonly comps: number }
  | { readonly next: false; readonly comps: number };

/**
 * What the engine reads of a program whatever it renders: its modules in link order, its schema,
 * the class of every node and every template derived in the HTML namespace.
 */
export class Statics {
  /** Whether each component declaration folds (D10), found when it is first placed from a fragment. */
  readonly #folds = new Map<PreparedDeclaration, Fold | null>();
  /** What the levels of each component declaration share, by namespace. */
  readonly #levelInfos = new Map<PreparedDeclaration, LevelInfo[]>();
  readonly order: NxPreparedModule[];
  readonly linked: LinkedModule[];
  readonly schema: Schema;
  readonly #indexes = new Map<LinkedModule, number>();
  readonly #classes: ClassTable[] = [];
  readonly streams = new Map<string, Stream>();
  readonly #templates: (IrTemplate | undefined)[][] = [];
  readonly #shapes: [string, string[]][][] = [];
  /** Whether what each construction node makes can capture the overrides written around it. */
  readonly #captures = new Map<LinkedModule, Map<number, boolean>>();
  /** The exact read each node is, and the exact condition each `if` node has (`static-reads.ts`). */
  readonly #exact = new Map<LinkedModule, Map<number, ExactRead | undefined>>();
  readonly #conditions = new Map<LinkedModule, Map<number, ExactCondition | undefined>>();
  /** The slots each lazy node reads, in ascending order. */
  readonly #slots = new Map<LinkedModule, Map<number, readonly number[]>>();
  /** How each component template node gives its props. */
  readonly props = new Map<string, PropHoles | "whole">();
  /**
   * Whether a placement that starts a chain folds under {@link FOLD_BOUNDS}, by the construction's
   * module, template and node (which fix its declaration and level 0's computations) and its
   * captures: the last answer at each node (`folds` in `place.ts`; speed-up-lean-rows D4).
   */
  readonly chainStarts: ({ readonly captures: number; readonly folds: boolean } | undefined)[][][] = [];
  /** The props of each component template node that are aliases, with the slot each one's node reads (`aliasesOf` in `lean.ts`). */
  readonly aliasSlots = new Map<PropHoles, readonly (readonly [number, number])[]>();
  /** The authored component each name stands for: the entry module's, or the first linked module's that declares one. */
  readonly components = new Map<string, { linked: LinkedModule; declaration: PreparedDeclaration } | undefined>();

  constructor(readonly program: NxPreparedProgram) {
    this.order = linkOrder(program);
    this.linked = this.order.map((module) =>
      module === program.entry.module ? program.entry : program.modulesByIdentity.get(module.identity)!);
    this.linked.forEach((linked, index) => this.#indexes.set(linked, index));
    for (const module of this.order) {
      if (module.artifact.templatesSection === undefined) {
        fail(
          TEMPLATES,
          `Module '${module.identity}' has no templates section, so the program cannot be rendered by the template engine.`,
        );
      }
    }
    this.schema = Schema.fromModules(this.order);
    this.order.forEach((module, index) => {
      const linked = this.linked[index]!;
      const image = module.artifact;
      const count = image.entryCount("nodes");
      const table: ClassTable = { kind: new Uint8Array(count), template: new Uint32Array(count), tnode: new Uint32Array(count) };
      const shapes = elementShapes(module);
      this.#shapes.push(shapes);
      const templates: IrTemplate[] = [];
      this.#templates.push(templates);
      // Every lazy node first: a hole whose expression is itself a template's root is that root.
      const holes: [number, number, number, number][] = [];
      for (let template = 0; template < image.templateCount; template += 1) {
        const ir = readIrTemplate(module, template);
        templates.push(ir);
        const derived = derive(this.schema, module, shapes, ir, Namespace.html);
        classify(derived, 0, template, ir, table, holes);
        register(this.streams, linked, this.schema, index, template, Namespace.html, ir, derived, 0);
      }
      for (const [node, kind, template, hole] of holes) {
        setClass(table, node, kind, template, hole);
        if (kind === Class.hole) {
          blocks(image, node, table);
        }
      }
      this.#classes.push(table);
    });
  }

  /** The index of a linked module in link order. */
  index(linked: LinkedModule): number {
    const index = this.#indexes.get(linked);
    if (index !== undefined) {
      return index;
    }
    // A linked module reached through another module's table is the program's by its identity.
    const found = this.linked.findIndex((known) => known.module === linked.module);
    if (found < 0) {
      return internal(`Module '${linked.module.identity}' is not in the program.`);
    }
    this.#indexes.set(linked, found);
    return found;
  }

  classes(linked: LinkedModule): ClassTable {
    return this.#classes[this.index(linked)]!;
  }

  classOf(module: number, node: number): number {
    return this.#classes[module]?.kind[node] ?? Class.plain;
  }

  template(module: number, template: number): IrTemplate | undefined {
    return this.#templates[module]?.[template];
  }

  shapes(module: number): [string, string[]][] {
    return this.#shapes[module]!;
  }

  captures(linked: LinkedModule, node: number): boolean {
    let known = this.#captures.get(linked);
    if (known === undefined) {
      known = new Map();
      this.#captures.set(linked, known);
    }
    let found = known.get(node);
    if (found === undefined) {
      found = capturesAround(linked, node);
      known.set(node, found);
    }
    return found;
  }

  /** The exact read node `node` of `linked` is, if it is one: found from the image once. */
  exact(linked: LinkedModule, node: number): ExactRead | undefined {
    let known = this.#exact.get(linked);
    if (known === undefined) {
      known = new Map();
      this.#exact.set(linked, known);
    }
    if (!known.has(node)) {
      known.set(node, exactRead(linked, node));
    }
    return known.get(node);
  }

  /** The exact condition `if` node `node` of `linked` has, if it has one: found from the image once. */
  condition(linked: LinkedModule, node: number): ExactCondition | undefined {
    let known = this.#conditions.get(linked);
    if (known === undefined) {
      known = new Map();
      this.#conditions.set(linked, known);
    }
    if (!known.has(node)) {
      known.set(node, exactCondition(linked, node));
    }
    return known.get(node);
  }

  /** What every level of component declaration `declaration` of `linked` at namespace `ns` shares (D10). */
  levelInfo(linked: LinkedModule, declaration: PreparedDeclaration, ns: number): LevelInfo {
    let known = this.#levelInfos.get(declaration);
    if (known === undefined) {
      known = [];
      this.#levelInfos.set(declaration, known);
    }
    let found = known[ns];
    if (found === undefined) {
      const kind = declaration.kind;
      found = { linked, module: this.index(linked), declaration, ns, props: kind.tag === "component" ? kind.props.length : 0, body: undefined };
      known[ns] = found;
    }
    return found;
  }

  /**
   * The fold of component declaration `declaration` of `linked`, or `undefined` when its
   * placements keep their slots (D10, *Which placements fold*): its walk follows each body held
   * directly that constructs a stateless authored component with a body, and meets a declaration
   * already on the walk, or ends at an own part that takes {@link LEVEL} computations or more.
   */
  fold(linked: LinkedModule, declaration: PreparedDeclaration): Fold | undefined {
    let found = this.#folds.get(declaration);
    if (found === undefined) {
      found = this.#walkFold(linked, declaration) ?? null;
      this.#folds.set(declaration, found);
    }
    return found ?? undefined;
  }

  #walkFold(linked: LinkedModule, declaration: PreparedDeclaration): Fold | undefined {
    const seen = new Set<PreparedDeclaration>();
    let levels = 0;
    let props = 0;
    let comps = 0;
    let at = linked;
    let decl = declaration;
    for (;;) {
      if (seen.has(decl)) {
        return undefined;
      }
      seen.add(decl);
      const kind = decl.kind;
      // Only a component that declares no state folds.
      if (kind.tag !== "component" || kind.state.length > 0) {
        return undefined;
      }
      levels += 1;
      props += kind.props.length;
      if (kind.body < 0) {
        return undefined;
      }
      const step = this.#foldStep(at, kind.body);
      if (!step.next) {
        return step.comps < LEVEL ? { levels, props, comps } : undefined;
      }
      comps += step.comps;
      at = step.linked;
      decl = step.declaration;
    }
  }

  /** Where a component's body node `body` of `linked` leads the fold walk. */
  #foldStep(linked: LinkedModule, body: number): FoldStep {
    const module = this.index(linked);
    const table = this.#classes[module]!;
    const image = linked.module.artifact;
    const entry = image.entry("nodes", body);
    if (table.kind[body] !== Class.lazy) {
      // A block: its one computation, or one more for each override of a provide.
      return { next: false, comps: entry[0] === nodeKinds.envProvide ? provideCells(entry).overrides.length + 1 : 1 };
    }
    const template = table.template[body]!;
    const tnode = table.tnode[body]!;
    const ir = this.template(module, template);
    const holes = ir === undefined ? 0 : ir.holes.length;
    const levelComps = (ir?.nodes[tnode]?.holeCount ?? 0) + 2;
    const authored = this.streams.get(streamKey(module, template, tnode, Namespace.html)) === "component";
    if (entry[0] !== nodeKinds.component || !authored) {
      // A template instance: its plain computations and value entries, at most two for each hole, and its held record.
      return { next: false, comps: holes * 2 + 1 };
    }
    const target = linked.slots[entry[1]!];
    const found = target?.module.declarationsByName.get(image.string(entry[2]!));
    if (target === undefined || found === undefined) {
      return { next: false, comps: 0 };
    }
    const kind = found.kind;
    if (kind.tag === "component" && kind.body >= 0 && !kind.isAbstract) {
      return kind.state.length === 0 ? { next: true, linked: target, declaration: found, comps: levelComps } : { next: false, comps: levelComps };
    }
    return { next: false, comps: 0 };
  }

  slots(linked: LinkedModule, node: number): readonly number[] {
    let known = this.#slots.get(linked);
    if (known === undefined) {
      known = new Map();
      this.#slots.set(linked, known);
    }
    let found = known.get(node);
    if (found === undefined) {
      found = [...new Set(slotsRead(linked, node).map(([slot]) => slot))].sort((left, right) => left - right);
      known.set(node, found);
    }
    return found;
  }
}

const staticsOf = new WeakMap<NxPreparedProgram, Statics>();

/** The statics of a program, built on its first render. A program with an image that has no templates section is refused. */
export function statics(program: NxPreparedProgram): Statics {
  let found = staticsOf.get(program);
  if (found === undefined) {
    found = new Statics(program);
    staticsOf.set(program, found);
  }
  return found;
}

function setClass(table: ClassTable, node: number, kind: number, template: number, tnode: number): void {
  if (node < table.kind.length && table.kind[node] === Class.plain) {
    table.kind[node] = kind;
    table.template[node] = template;
    table.tnode[node] = tnode;
  }
}

/** Marks the lazy nodes of one derivation, and collects the classes of its holes' expressions. */
function classify(derived: Derived, root: number, index: number, ir: IrTemplate, table: ClassTable, holes: [number, number, number, number][]): void {
  const lazy = (tnode: number): void => {
    const node = ir.nodes[tnode]?.node;
    if (node !== undefined) {
      setClass(table, node, Class.lazy, index, tnode);
    }
  };
  const source = (from: HoleSource): void => {
    switch (from.kind) {
      case "hole": {
        const found = ir.holes[from.hole];
        if (found !== undefined && (found.kind === IrHoleKind.value || found.kind === IrHoleKind.items) && found.node !== NX_IR_NONE) {
          holes.push([found.node, Class.hole, index, from.hole]);
        }
        break;
      }
      case "merged":
        from.sources.forEach(source);
        break;
      case "component":
        lazy(from.tnode);
        break;
      case "inlineRecord": {
        const node = ir.nodes[from.tnode]?.node;
        if (node !== undefined) {
          holes.push([node, Class.block, 0, 0]);
        }
        break;
      }
      default:
        break;
    }
  };
  if (derived.root.kind === "template") {
    lazy(root);
    for (const tnode of derived.root.template.tnodes) {
      lazy(tnode.irTnode);
    }
    for (const hole of derived.root.template.holes) {
      source(hole.source);
    }
  } else if (derived.root.kind === "componentBody") {
    lazy(root);
  }
  for (const [tnode, content] of derived.content) {
    classify(content, tnode, index, ir, table, holes);
  }
}

/**
 * Marks the block positions nested in a hole's expression: the branches of an `if`, the body of a
 * loop or a provide, and the elements of a sequence, as deep as they nest.
 */
function blocks(image: NxIrImage, node: number, table: ClassTable): void {
  const stack = [node];
  while (stack.length > 0) {
    const index = stack.pop()!;
    for (const child of nested(image, index)) {
      // Deferred markup is no computation of its own: it is evaluated inside the one that reaches
      // it, as the construction it wraps was, and costs its capture alone.
      if (image.entry("nodes", child)[0] === nodeKinds.envContent) {
        continue;
      }
      setClass(table, child, Class.block, 0, 0);
      stack.push(child);
    }
  }
}

/** The block positions a node holds: its branches, its loop body, its elements or its provide body. */
export function nested(image: NxIrImage, index: number): number[] {
  const entry = image.entry("nodes", index);
  switch (entry[0]) {
    case nodeKinds.if:
      return entry[3] === NX_IR_NONE ? [entry[2]!] : [entry[2]!, entry[3]!];
    case nodeKinds.ifIs: {
      const out: number[] = [];
      let position = 3;
      for (let arm = 0; arm < entry[2]!; arm += 1) {
        const patterns = entry[position]!;
        out.push(entry[position + 1 + patterns]!);
        position += patterns + 2;
      }
      if (entry[position] !== NX_IR_NONE) {
        out.push(entry[position]!);
      }
      return out;
    }
    case nodeKinds.for:
    case nodeKinds.forRange:
      return [entry[6]!];
    case nodeKinds.array:
      return Array.from(entry.subarray(2, 2 + entry[1]!));
    case nodeKinds.envProvide:
      return [provideCells(entry).body];
    default:
      return [];
  }
}

// ------------------------------------------------------------------------------------------------
// One build
// ------------------------------------------------------------------------------------------------

interface Flags {
  captured: boolean;
  madeData: boolean;
  madeScoped: boolean;
}

const EMPTY: readonly NxCanonicalValue[] = [];
/** The cells a computation's fragments captured, of one that captured none: never written. */
const NO_EXTRA: CellRef[] = [];
const NO_CELLS: readonly CellRef[] = [];
const NO_INPUTS: readonly KeptInput[] = [];

/** The memo of a place where no kept variant was checked yet: never written. */
const NO_MEMO = new Map<VariantId, Validity>();

/** Whether two lists of `$env` entries name one place: one list, or two empty ones. */
const samePlace = (old: readonly NxCanonicalValue[], now: readonly NxCanonicalValue[]): boolean =>
  old === now || (old.length === 0 && now.length === 0);

/** What {@link Engine.noteCaches} notes: the schema in force, and how many derivations were made. */
export interface CachesMark {
  readonly schema: Schema;
  readonly streams: number;
  readonly derived: number;
}

/** Drops every entry of `held` after its first `size`, in insertion order. */
function truncate(held: Map<string, unknown> | Set<string>, size: number): void {
  if (held.size <= size) {
    return;
  }
  let at = 0;
  for (const key of [...held.keys()]) {
    if (at >= size) {
      held.delete(key);
    }
    at += 1;
  }
}

/** One render: the evaluator's hooks, and what the build writes. */
export class Engine implements EngineHooks {
  forcing = 0;
  readonly statics: Statics;
  readonly meter: Meter;
  /** The schema, which is the program's until the build meets an element type or field its templates did not name. */
  #schema: Schema;
  #ownSchema = false;
  /** The derivations made outside the HTML namespace, and the templates and namespaces they were made for. */
  readonly #streams = new Map<string, Stream>();
  readonly #derived = new Set<string>();
  /** The namespace context of the instantiation whose nodes are being evaluated. */
  keyNs: number = Namespace.html;
  /** The scope of the computation running. */
  current: ScopeRef | undefined;
  /** The cells the slots of the running computation's frame came from, and the cells it read besides. */
  #origins: readonly (CellRef | undefined)[] = [];
  #extra: CellRef[] = [];
  /** What the last computation to end read. */
  reads: Reads = NO_READS;
  /** The live tree the call works on. */
  live = new Live();
  /** The items of leaves being placed, innermost last: an instance made under one is numbered among those the item placed. */
  placing: Placing[] = [];
  /** The node id runs the call freed, which the next batch gives back. */
  released: (readonly [number, number])[] = [];
  /** The node id runs the call took, in order: each run's base and then its length. */
  taken: number[] = [];
  /** The runs taken for content that failed and was put back: no op names them, and they are released when the batch is written. */
  orphans: (readonly [number, number])[] = [];
  /** The `ITEM_INDEX` ops of the batch, in visit order, and the realized items it releases, each by its chain of ids. */
  itemIndex: SOp[] = [];
  itemRelease: (readonly number[])[] = [];
  /** The element fields whose value the call changed, by node and field, in the order they were first changed. */
  touched = new Set<number>();
  touchedLog: number[] = [];
  /** The realized items that failed in the flush, in visit order. */
  itemFailures: (readonly [number, NxIrRuntimeError])[] = [];
  /** The environment of the computation running, and how many entries of what a handler would capture now were captured before it started. */
  #scopePlace: readonly NxCanonicalValue[] = EMPTY;
  #scopeBefore = 0;
  /** Whether the evaluation under way made a fragment or a handler that captures the overrides around it, data, or anything that belongs to its scope. */
  readonly flags: Flags = { captured: false, madeData: false, madeScoped: false };
  tables = new Journaled();
  ops: SOp[] = [];
  /** Whether the call keeps derived results and takes the ones kept: a build or a flush does, a handler does not. */
  keeping = true;
  /** What the call found of each variant at the place it stands at. */
  #memo: Map<VariantId, Validity> = NO_MEMO;
  /** The revision at which the call found each variant valid, which the store takes when the call ends. */
  #verified = new Map<VariantId, number>();
  /** The records the call wrote or dropped: the computation, the inputs it held and the ones it holds now. */
  links: (readonly [CompRef, readonly KeptInput[], readonly KeptInput[]])[] = [];
  #place: readonly NxCanonicalValue[] = EMPTY;
  #around: readonly NxCanonicalValue[] = EMPTY;
  #lastLinked: LinkedModule | undefined;
  #lastTable: ClassTable | undefined;

  /**
   * How many holes and conditions answered as exact reads (`exact` below, an exact prop among
   * them), which the metered build alone counts, for the package's tests.
   */
  exactReads = 0;
  /** How many held constructions' fragments were made with no run ({@link heldFragment}), counted as {@link exactReads} is. */
  heldFragments = 0;
  /** How many runs a write deferred and a flush charged with none made (`chargeDeferred`), counted as {@link exactReads} is. */
  deferredRuns = 0;
  /**
   * The construction being placed to be held directly at a block position: its parent and what the
   * slot made for it keeps, which the first slot made under the parent takes (`place.ts`, `adopt`).
   */
  holding: { readonly parent: At; readonly held: Held } | undefined = undefined;
  /** The held records {@link shareHeld} gave last, by a round of four: most positions of one list are alike. */
  readonly #sharedHeld: (Held | undefined)[] = [undefined, undefined, undefined, undefined];
  #sharedNext = 0;

  /**
   * A held record with no fragment (D10) alike in every field to `held`: one given before, which is
   * shared, since a record is replaced whole and never changed; or `held`, kept to share from here.
   * So the positions of the rows of one list, which read nothing and keep no fragment, hold one record.
   */
  shareHeld(held: Held): Held {
    const shared = this.#sharedHeld;
    for (let index = 0; index < shared.length; index += 1) {
      const found = shared[index];
      if (
        found !== undefined && found.comp === held.comp && found.value === held.value && found.ctx === held.ctx && found.listed === held.listed
        && found.within === held.within && found.linked === held.linked && found.declaration === held.declaration
      ) {
        return found;
      }
    }
    shared[this.#sharedNext] = held;
    this.#sharedNext = (this.#sharedNext + 1) & 3;
    return held;
  }
  /** The per-slot bounds a chain of levels is held to (D10, *References to a level*): those of every build, or what a test lowered them to. */
  get foldBounds(): FoldBounds {
    return loweredBounds ?? FOLD_BOUNDS;
  }
  /** Whether the flush under way makes every run a write deferred, as a flush that failed is run again (`flush.ts`). */
  runDeferred = false;
  /** Whether a write has deferred a run since the session last cleared this: a call that fails after is run again. */
  owedRuns = false;

  constructor(
    readonly program: NxPreparedProgram,
    public limits: SessionLimits,
    public evaluation: Evaluation,
    readonly bodies: HoleBodies,
  ) {
    this.statics = statics(program);
    this.#schema = this.statics.schema;
    this.meter = new Meter(limits.maxFuel);
  }

  get schema(): Schema {
    return this.#schema;
  }

  /**
   * Counts `count` more live nodes, created at once: one for a node of data, a template instance's
   * nodes together. The count is checked each time it rises, so the call fails while creating what
   * takes it above `maxLiveNodes`, as the Rust runtime's does.
   */
  count(count: number): void {
    this.live.liveNodes += count;
    if (this.live.liveNodes > this.limits.maxLiveNodes) {
      pastLimit("maxLiveNodes", this.limits.maxLiveNodes, "live nodes");
    }
  }

  /** Counts `count` more live items, created at once: a row of a for block, or the items of a leaf. */
  countItems(count: number): void {
    this.live.liveItems += count;
    if (this.live.liveItems > this.limits.maxLiveItems) {
      pastLimit("maxLiveItems", this.limits.maxLiveItems, "live items");
    }
  }

  /** Adds an op to the batch. */
  emit(op: SOp): void {
    this.ops.push(op);
  }

  /** Starts the output of a call: no op, nothing freed, taken or released, and no item touched or failed. */
  beginOutput(): void {
    this.ops = [];
    this.frees = [];
    this.released = [];
    this.taken = [];
    this.orphans = [];
    this.itemIndex = [];
    this.itemRelease = [];
    this.touched = new Set();
    this.touchedLog = [];
    this.itemFailures = [];
    this.placing = [];
  }

  /** Notes that the call changed field `field` of node `node`. */
  touch(node: number, field: number): void {
    const key = node * 0x10000 + field;
    if (!this.touched.has(key)) {
      this.touched.add(key);
      this.touchedLog.push(key);
    }
  }

  /** Whether the call changed field `field` of node `node`. */
  isTouched(node: number, field: number): boolean {
    return this.touched.has(node * 0x10000 + field);
  }

  /** The schema as the build may add to it: a copy of the program's, made at the first addition. */
  #writable(): Schema {
    if (!this.#ownSchema) {
      this.#schema = this.#schema.clone();
      this.#ownSchema = true;
    }
    return this.#schema;
  }

  /**
   * Notes the schema and the derivations in force, for a call that may fail: Rust's session gives
   * each call a copy of its caches and takes them back only when the call succeeds. The schema is
   * no longer this engine's to write, so a call that extends it copies it first, and the noted one
   * stays as it was.
   */
  noteCaches(): CachesMark {
    this.#ownSchema = false;
    return { schema: this.#schema, streams: this.#streams.size, derived: this.#derived.size };
  }

  /** Puts back what {@link noteCaches} noted: a call that failed extended nothing. */
  restoreCaches(mark: CachesMark): void {
    this.#schema = mark.schema;
    this.#ownSchema = false;
    truncate(this.#streams, mark.streams);
    truncate(this.#derived, mark.derived);
  }

  /**
   * @internal What a dump says of the caches, in the metered build: each type the schema holds
   * beyond the program's, or with more fields than the program's has, and the derivations made; and
   * how a copy of a session takes another engine's caches.
   */
  static readonly internals = metered
    ? {
      /**
       * Gives `engine` the caches of `other`, for a copy of a session: the schema shared until
       * either extends it, the derivations copied, and the counts by site.
       */
      copyCaches(engine: Engine, other: Engine): void {
        other.#ownSchema = false;
        engine.#schema = other.#schema;
        engine.#ownSchema = false;
        for (const [key, stream] of other.#streams) {
          engine.#streams.set(key, stream);
        }
        for (const key of other.#derived) {
          engine.#derived.add(key);
        }
        engine.meter.restoreCounts(other.meter.saveCounts());
      },
      dump(engine: Engine): unknown {
        const program = engine.statics.schema.types;
        const extended: unknown[] = [];
        engine.#schema.types.forEach((type, key) => {
          const known = program[key];
          if (known === undefined || known.fields.length !== type.fields.length) {
            extended.push([key, type.ns, type.name, type.fields.map((field) => field.name)]);
          }
        });
        // Whether a reload's build is in the engine's slot, which no call outside the build leaves.
        return { extended, streams: [...engine.#streams.keys()].sort(), derived: [...engine.#derived].sort(), reloading: engine.reload !== undefined };
      },
    }
    : undefined;

  elementType(ns: number, tag: string): number {
    return this.#schema.findElementType(ns, tag) ?? this.#writable().elementType(ns, tag);
  }

  elementField(key: number, name: string): number {
    return this.#schema.fieldIndex(key, name) ?? this.#writable().elementField(key, name);
  }

  module(linked: LinkedModule): number {
    return this.statics.index(linked);
  }

  // ------------------------------------------------------------------------ the evaluator's side

  intercept(index: number, context: EvalContext): NxCanonicalValue | undefined {
    let table = this.#lastTable;
    if (context.linked !== this.#lastLinked) {
      table = this.statics.classes(context.linked);
      this.#lastLinked = context.linked;
      this.#lastTable = table;
    }
    return table!.kind[index] === Class.lazy ? this.#fragment(context, index, table!.template[index]!, table!.tnode[index]!) : undefined;
  }

  /**
   * The fragment a lazy node yields: what it constructs, the scope it is made in, the slots its
   * nodes read, as they stand, and the overrides written around it. A fragment that is data, a
   * record or a union case, also takes the whole environment it is made in.
   */
  #fragment(context: EvalContext, index: number, template: number, tnode: number): NxCanonicalValue {
    const image = context.linked.module.artifact;
    const entry = image.entry("nodes", index);
    let typeName: string;
    let isData = false;
    switch (entry[0]) {
      case nodeKinds.element:
      case nodeKinds.component:
        typeName = image.string(entry[2]!);
        break;
      case nodeKinds.record:
        typeName = image.string(entry[2]!);
        isData = true;
        break;
      case nodeKinds.unionCase:
        typeName = `${image.string(entry[2]!)}.${image.string(entry[3]!)}`;
        isData = true;
        break;
      default:
        return internal("A template node is not a construction.");
    }
    // What the fragment holds of the overrides around it is read only by a handler or a markup
    // formula made inside it: a construction that can make neither captures nothing.
    const around = capturedOverrides(context.evaluation.env);
    // The fragment belongs to the scope that made it, whatever it holds.
    this.flags.madeScoped = true;
    if (this.statics.captures(context.linked, index)) {
      this.flags.captured = true;
    }
    let environment = EMPTY;
    if (isData) {
      // Data holds the whole environment it was made in, which no input stands for.
      this.flags.madeData = true;
      const place = this.#scopePlace;
      const before = this.#scopeBefore;
      environment = around.length > before ? [...place, ...around.slice(before)] : place;
    }
    const frame: NxCanonicalValue[] = [];
    const held = context.frame;
    // In the computation's own frame a slot that is a cell of the scope is read from there when a
    // hole runs, and is no capture.
    const through = this.current !== undefined && held === context.evaluation.renderFrame;
    const origins = through ? this.#origins : NO_ORIGINS;
    for (const slot of this.statics.slots(context.linked, index)) {
      if (origins[slot] !== undefined) {
        continue;
      }
      if (slot < held.length && held[slot] !== undefined) {
        frame[slot] = held[slot]!;
      }
    }
    return new NxFragment(
      context.linked, context.declaration, context.depth, index, template, tnode, typeName, isData, frame, around, environment,
      EMPTY, tnode !== 0 ? this.keyNs : undefined, undefined, this.current, through,
    ).value;
  }

  /**
   * An `envContent` node: one hole run at the node's own site, and then its body, which is the
   * root of a template of its own and so yields a fragment. Inside a forced fragment it is what
   * ordinary evaluation makes of it, a markup formula, and no event.
   */
  content(context: EvalContext, nodeIndex: number, body: number): NxCanonicalValue {
    if (this.forcing > 0) {
      return captureContent(context, nodeIndex, body);
    }
    const module = this.module(context.linked);
    const value = this.body(
      { what: "content", module, node: body, sites: [metered ? site(module, SiteKind.node, nodeIndex) : NO_SITE] }, context,
    ) as NxCanonicalValue;
    // The fragment stands for the formula ordinary evaluation captures here.
    return value instanceof NxFragment ? value.with({ deferred: nodeIndex }).value : value;
  }

  call(_context: EvalContext, _nodeIndex: number, linked: LinkedModule, declaration: PreparedDeclaration): unknown {
    if (metered) {
      const at = site(this.module(linked), SiteKind.function, declaration.index);
      this.meter.call(at);
      return this.meter.enter(at);
    }
    this.meter.call(NO_SITE);
    return undefined;
  }

  leave(outer: unknown): void {
    if (metered) {
      this.meter.enter(outer as Site);
    }
  }

  iteration(_context: EvalContext, _nodeIndex: number): void {
    this.meter.iteration(metered ? this.meter.site : NO_SITE);
  }

  derived<T>(_context: EvalContext, linked: LinkedModule, declaration: PreparedDeclaration, work: () => T): T {
    if (!metered) {
      this.meter.derivedRun(NO_SITE);
      return work();
    }
    const at = site(this.module(linked), SiteKind.value, declaration.index);
    this.meter.derivedRun(at);
    const outer = this.meter.enter(at);
    try {
      return work();
    } finally {
      this.meter.enter(outer);
    }
  }

  madeHandler(capturesOverrides: boolean): unknown {
    this.flags.madeScoped = true;
    if (capturesOverrides) {
      this.flags.captured = true;
    }
    return this.current;
  }

  /**
   * A fragment evaluated as ordinary evaluation evaluates its construction. Markup is evaluated in
   * the environment of the operation that forces it, with the overrides stamped on it since
   * inside, as a markup formula is run; data is evaluated in the environment it was made in.
   * Either way the stamps go on the result, and a handler made on the way captures the overrides
   * the fragment was made under.
   */
  forced(context: EvalContext, fragment: NxFragment): NxCanonicalValue {
    const inner: EvalContext = {
      program: this.program, linked: fragment.linked, declaration: fragment.declaration, frame: this.fragmentFrame(fragment),
      evaluation: context.evaluation, depth: fragment.depth,
    };
    const result = forcing(context.evaluation, () =>
      fragment.isData
        ? this.inEnvironment(inner, fragment.node, fragment.environment, fragment.around, () => evalPlain(fragment.node, inner))
        : withRunEnvironment(inner, fragment.node, fragment.stamps, fragment.around, () => evalPlain(fragment.node, inner)));
    return stampEnvironment(inner, fragment.node, result, fragment.stamps, environmentIndex(this.program));
  }

  /**
   * The frame a fragment's nodes read: what it captured, and for the slots it left to its scope
   * the scope's cells as they stand, each a read of the computation running.
   */
  fragmentFrame(fragment: NxFragment): NxCanonicalValue[] {
    const frame = [...fragment.frame];
    const scope = fragment.scope as ScopeRef | undefined;
    if (scope === undefined || !fragment.through) {
      return frame;
    }
    if (!this.live.alive(scope)) {
      return internal("A fragment outlived the scope it was made in.");
    }
    const framed = frameOf(this.live, scope);
    for (const slot of this.statics.slots(fragment.linked, fragment.node)) {
      if (frame[slot] !== undefined) {
        continue;
      }
      const value = framed.frame[slot];
      if (value !== undefined) {
        frame[slot] = value;
        const cell = framed.origins[slot];
        if (cell !== undefined && this.current !== undefined) {
          if (this.#extra === NO_EXTRA) {
            this.#extra = [];
          }
          this.#extra.push(cell);
        }
      }
    }
    return frame;
  }

  /** The nodes the call detached, which its batch frees. */
  frees: number[] = [];
  /** Creates a data node; `place.ts` sets it. */
  create: (
    type: number | undefined, fields: readonly (readonly [number, Placed])[], named: readonly (readonly [string, Placed])[],
  ) => Placed = () => internal("No data node can be created.");

  /**
   * Adds the keys of the environment values `entries` set to `keys`, and returns whether every
   * entry was understood.
   */
  entryKeys(_entries: readonly NxCanonicalValue[], _keys: Set<string>): boolean {
    return false;
  }

  /**
   * The keys of the root values that differ between two environments of the host, or `undefined`
   * when the two are the same as written.
   */
  changedRoots(old: NxEnvironment, now: NxEnvironment): ReadonlySet<string> | undefined {
    const index = environmentIndex(this.program);
    const keys = new Set<string>();
    const held = new Map(old.roots);
    const given = new Map(now.roots);
    for (const [name, value] of given) {
      if (!held.has(name) || !sameWritten(held.get(name), value)) {
        keys.add(environmentByHostName(index, name).key);
      }
    }
    for (const name of held.keys()) {
      if (!given.has(name)) {
        keys.add(environmentByHostName(index, name).key);
      }
    }
    return keys.size === 0 ? undefined : keys;
  }

  /** Whether the record of a computation marked to be checked still holds in the environment of its place. */
  recordHolds(at: CompRef, comp: Comp): boolean {
    const live = this.live;
    const id = compSlot(at);
    const slot = live.get(id);
    const place = live.compPlace(at);
    let found: { linked: LinkedModule; declaration: PreparedDeclaration; node: number; own: boolean } | undefined;
    if (isLevel(place) || slot?.kind === "instance" || slot?.kind === "component") {
      // A held position's own computation stands where the leaf it replaces stood: above the
      // position, not inside what it holds, as it runs and as `Live.sources` walks it.
      const made = live.madeAt(place);
      const own = live.heldCompAt(place) !== at;
      found = made === undefined ? undefined : { linked: made.linked, declaration: made.declaration, node: made.node, own };
    } else if (slot?.kind === "block") {
      found = { linked: slot.linked, declaration: slot.declaration, node: slot.node, own: false };
    }
    if (found === undefined) {
      return false;
    }
    const evaluation = this.evaluation;
    const context: EvalContext = {
      program: this.program, linked: found.linked, declaration: found.declaration, frame: [], evaluation, depth: 0,
    };
    const environment = environmentOf(live, place, found.own);
    const around = aroundOf(live, place, found.own);
    return this.outside(() =>
      this.inEnvironment(context, found.node, environment, around, () =>
        comp.inputs.every((input) => this.#inputHolds(evaluation, input, comp.verified) === "valid")));
  }

  /** Writes a cell during a flush; the flush sets it. */
  write: (cell: CellRef, value: NxCanonicalValue) => void = () => internal("A cell was written outside a flush.");
  /** Marks the readers of the environment entries a slot or a level supplies; the flush sets it. */
  markEntries: (id: At, old: readonly NxCanonicalValue[], now: readonly NxCanonicalValue[], around: boolean) => void = () => undefined;
  /**
   * The build of a reload, while one runs on this engine: what the old tree held, by reload path.
   * Set and taken by `Session.reload` around its build only (add-typescript-hot-reload D2), since
   * this engine lives across calls and no later flush may seed an instance from the old tree.
   */
  reload: Build | undefined;
  /** The state a component instance starts from in place of its defaults: in a reload's build, what the old tree held for it. */
  seeded(id: At, state: readonly NxCanonicalValue[]): readonly NxCanonicalValue[] | undefined {
    return this.reload?.stateOf(this, id, state);
  }

  /** Records what the last computation to end read as the record of `at`, and clears its mark. */
  record(at: CompRef): void {
    const reads = this.reads;
    const old = this.live.compOf(at);
    if (old === undefined) {
      return;
    }
    if (old.inputs.length > 0 || reads.inputs.length > 0) {
      this.links.push([at, old.inputs, reads.inputs]);
    }
    this.tables.clearMark(at);
    this.live.record(at, reads.cells, reads.inputs, reads.overridden, reads.captured, this.live.kept.revision);
  }

  // ------------------------------------------------------------------------------- kept results

  /** Runs `work` in the environment `environment` names, with the kept results found valid for that place. */
  inEnvironment<T>(
    context: EvalContext,
    node: number,
    environment: readonly NxCanonicalValue[],
    around: readonly NxCanonicalValue[],
    work: (context: EvalContext) => T,
  ): T {
    const outerPlace = this.#place;
    const outerAround = this.#around;
    this.#moveTo(environment, around);
    try {
      return inEnvironment(context, node, environment, around, work);
    } finally {
      this.#moveTo(outerPlace, outerAround);
    }
  }

  /**
   * Moves the build to the place whose `$env` entries are `place` and whose computations capture
   * `around`. What it found valid at another place is forgotten.
   */
  #moveTo(place: readonly NxCanonicalValue[], around: readonly NxCanonicalValue[]): void {
    if (!samePlace(this.#place, place) || !samePlace(this.#around, around)) {
      // The memo of a place nothing was checked at is the shared empty one, which is never written.
      this.#memo = NO_MEMO;
    }
    this.#place = place;
    this.#around = around;
  }

  /** Notes what a kept variant was found to be at the place the build stands at. */
  #remember(id: VariantId, validity: Validity): void {
    if (this.#memo === NO_MEMO) {
      this.#memo = new Map();
    }
    this.#memo.set(id, validity);
  }

  /** Whether the call has pushed a provide of its own around where it stands. */
  #providesItsOwn(evaluation: Evaluation): boolean {
    return evaluation.env.provided.length > evaluation.env.providedBase;
  }

  /**
   * The kept variant of `key` this use may take, entered into the call's own reuse, or `undefined`
   * when the session keeps none valid here or the call keeps nothing.
   */
  takeKept(evaluation: Evaluation, key: unknown, start: number): { value: NxCanonicalValue } | undefined {
    if (!this.keeping) {
      return undefined;
    }
    const state = evaluation.env;
    // Validating a variant may keep another of the same result, so the list is read once.
    for (const id of this.live.kept.variantsOf(key).slice()) {
      const leaves = this.live.kept.leaves(id);
      if (pushedTouches(state, leaves, start)) {
        continue;
      }
      const found = this.live.kept.variant(id);
      const scope = found?.scope;
      if (scope !== undefined && !sameScope(scope, this.current)) {
        // Another scope's: a fragment or a handler in it belongs to that scope.
        continue;
      }
      // A result that holds overrides or a place is valid where a computation of the place stands,
      // and not under a provide the call pushed itself.
      const around = found?.inputs.some((input) => input.kind === "around") === true;
      const place = found?.inputs.some((input) => input.kind === "place") === true;
      if ((around || place) && this.#providesItsOwn(evaluation)) {
        continue;
      }
      if (this.#validityHere(evaluation, id) !== "valid") {
        continue;
      }
      const variant = this.live.kept.variant(id);
      if (variant === undefined) {
        continue;
      }
      // One that is this place's or this scope's alone is not taken by the call's own reuse, which
      // tells uses apart by what they read. What used it holds what it holds.
      const hold = !(around || place || scope !== undefined);
      enterKept(evaluation, key, start, variant.value, id, leaves, hold);
      if (!hold) {
        this.flags.captured ||= around;
        this.flags.madeData ||= place;
        this.flags.madeScoped ||= scope !== undefined;
      }
      return { value: variant.value };
    }
    return undefined;
  }

  /**
   * Whether variant `id` holds at the place the call stands at: found once per call and place, at
   * the place itself, with what is under way set aside when the call is in the middle of something.
   */
  #validityHere(evaluation: Evaluation, id: VariantId): Validity {
    const known = this.#memo.get(id);
    if (known !== undefined) {
      return known;
    }
    const state = evaluation.env;
    if (state.layers.length === state.base && state.tracks!.length === 0 && state.evaluating.length === 0) {
      return this.#validate(evaluation, id);
    }
    return this.#atPlace(evaluation, () => this.#validate(evaluation, id));
  }

  /**
   * Runs `work` at the place the call stands at, with nothing of the evaluation under way around
   * it: the layers the call pushed, the derived results it is evaluating, what tracks them, the
   * provides around it and the call's own reuse are set aside for the length of it, as Rust's
   * forked machine holds none of them. What `work` spends is the call's.
   */
  #atPlace<T>(evaluation: Evaluation, work: () => T): T {
    const state = evaluation.env;
    const layers = state.layers.splice(state.base);
    const evaluating = state.evaluating.splice(0);
    const tracks = state.tracks!.splice(0);
    const provided = state.provided;
    const providedBase = state.providedBase;
    const derived = state.derived;
    const flags: Flags = { ...this.flags };
    state.provided = [];
    state.providedBase = 0;
    state.derived = new Map();
    this.flags.captured = false;
    this.flags.madeData = false;
    this.flags.madeScoped = false;
    try {
      return work();
    } finally {
      state.layers.length = state.base;
      state.layers.push(...layers);
      state.evaluating.length = 0;
      state.evaluating.push(...evaluating);
      state.tracks!.length = 0;
      state.tracks!.push(...tracks);
      state.provided = provided;
      state.providedBase = providedBase;
      state.derived = derived;
      Object.assign(this.flags, flags);
    }
  }

  /**
   * Validates variant `id` here, at the place: its inputs in the order they were read, each
   * classified at the place first, stopping at the first that does not hold.
   */
  #validate(evaluation: Evaluation, id: VariantId): Validity {
    const known = this.#memo.get(id);
    if (known !== undefined) {
      return known;
    }
    const variant = this.live.kept.variant(id);
    if (variant === undefined) {
      return "other";
    }
    const verified = this.#verified.get(id) ?? variant.verified;
    const inputs = variant.inputs;
    let validity: Validity = "valid";
    for (let position = 0; position < inputs.length; position += 1) {
      validity = this.#inputHolds(evaluation, inputs[position]!, verified);
      if (validity === "stale") {
        // Replaceable here only if it is this place's: the reads after the one that changed are
        // classified too, which costs nothing.
        if (!inputs.slice(position + 1).every((input) => this.#classifiedAsRecorded(evaluation, input))) {
          validity = "other";
        }
      }
      if (validity !== "valid") {
        break;
      }
    }
    if (validity === "valid") {
      this.#verified.set(id, this.live.kept.revision);
    }
    this.#remember(id, validity);
    return validity;
  }

  /**
   * Whether a read is classified at the place as it was recorded: a root read where no layer of
   * the place sets the value, and an override-supplied read where one does. An edge and a read
   * beneath the call's own overrides are classified by what they lead to.
   */
  #classifiedAsRecorded(evaluation: Evaluation, input: KeptInput): boolean {
    switch (input.kind) {
      case "root":
        return !placeSets(evaluation.env, input.key);
      case "override":
        return placeSets(evaluation.env, input.key);
      default:
        return true;
    }
  }

  /** Whether one input of a record found valid at revision `verified` holds at the place the call stands at. */
  #inputHolds(evaluation: Evaluation, input: KeptInput, verified: number): Validity {
    const state = evaluation.env;
    switch (input.kind) {
      case "root": {
        if (placeSets(state, input.key)) {
          return "other";
        }
        if (this.live.kept.rootRevision(input.key) > verified) {
          return "stale";
        }
        for (const edge of input.edges) {
          const holds = this.#edgeHolds(evaluation, edge, verified);
          if (holds !== "valid") {
            return holds;
          }
        }
        return "valid";
      }
      case "edge":
        return this.#edgeHolds(evaluation, input.id, verified);
      case "override":
        if (!placeSets(state, input.key)) {
          return "other";
        }
        return this.#lookupEquals(evaluation, input.key, input.value) ? "valid" : "other";
      case "unchecked":
        return "stale";
      case "around":
        return input.value === this.#around || sameWritten(input.value, this.#around) ? "valid" : "other";
      case "place":
        return input.value === this.#place || sameWritten(input.value, this.#place) ? "valid" : "other";
    }
  }

  /**
   * Whether the edge to variant `edge` of a record found valid at revision `verified` holds: the
   * variant validated first, evaluated again here with the cutoff when it is stale, and then
   * changed no later than the record was found valid.
   */
  #edgeHolds(evaluation: Evaluation, edge: VariantId, verified: number): Validity {
    const unchanged = (): Validity => {
      const changed = this.live.kept.variant(edge)?.changed;
      return changed !== undefined && changed <= verified ? "valid" : "stale";
    };
    switch (this.#validate(evaluation, edge)) {
      case "valid":
        return unchanged();
      case "other":
        return "other";
      case "stale": {
        const variant = this.live.kept.variant(edge);
        if (variant === undefined) {
          return "other";
        }
        if (variant.scope !== undefined) {
          // What it makes belongs to a scope, and a check runs in none: the computation that used
          // it evaluates it again, in its own scope.
          return "stale";
        }
        const flags: Flags = { ...this.flags };
        try {
          derivedOf(this.program, evaluation, variant.key, variant.source, 0);
        } catch (error) {
          // A limit is the call's failure; any other failure is the computation's to meet when it runs.
          if (!(error instanceof NxIrRuntimeError) || error.diagnostics.some((each) => each.code === "nx-ir-resource-limit")) {
            throw error;
          }
          Object.assign(this.flags, flags);
          return "stale";
        }
        if (resolvedVariant(evaluation.env, variant.key) !== edge) {
          // Evaluated here, it is another variant than the one the edge names.
          return "other";
        }
        return unchanged();
      }
    }
  }

  /**
   * Keeps the result of `key` just evaluated, with the direct inputs it read, when the call keeps
   * results: in place of a stale variant for the same place, with the cutoff, or as a new variant.
   * Returns the variant.
   */
  #keep(key: unknown, source: DerivedSource | undefined, value: NxCanonicalValue, inputs: readonly KeptInput[], scope: ScopeRef | undefined): VariantId | undefined {
    // A formula is evaluated where its layer is read, and is never kept.
    if (!this.keeping || source === undefined) {
      return undefined;
    }
    const held = this.live.kept;
    const target = held.variantsOf(key).find((id) => {
      // A stale variant of another scope is that scope's to replace.
      const owner = held.variant(id)?.scope;
      return !(owner !== undefined && !sameScope(owner, scope)) && this.#memo.get(id) === "stale";
    });
    let id: VariantId;
    if (target === undefined) {
      id = this.live.keptMut().add(key, source, value, inputs, scope);
    } else {
      id = target;
      const old = held.variant(id);
      const same = old !== undefined && sameWritten(old.value, value);
      this.live.keptMut().replace(id, value, same, inputs, scope);
      this.#verified.delete(id);
    }
    this.#remember(id, "valid");
    return id;
  }

  /** Starts a call: what an earlier call found valid at its places is forgotten. */
  beginCall(keeping: boolean): void {
    this.keeping = keeping;
    this.#memo = NO_MEMO;
    this.#verified = new Map();
    this.links = [];
    this.#place = EMPTY;
    this.#around = EMPTY;
  }

  /**
   * Ends a call that keeps results: the store takes the revisions the call found variants valid at
   * and the records it wrote or dropped, and drops every variant nothing holds an edge to. A call
   * that fails does not come here, and its tree, with what it kept, is dropped.
   */
  endCall(): void {
    if (!this.keeping) {
      return;
    }
    if (this.#verified.size === 0 && this.links.length === 0 && this.live.kept.swept) {
      return;
    }
    const store = this.live.keptMut();
    for (const [id, verified] of this.#verified) {
      store.verify(id, verified);
    }
    for (const [at, old, now] of this.links) {
      const user = computationUser(at);
      store.unlink(user, old);
      store.link(user, now);
    }
    this.links = [];
    this.#verified = new Map();
    store.sweep();
  }

  /** A new revision of the environment, in which the root values of `keys` changed. */
  changeRoots(keys: ReadonlySet<string>): void {
    this.live.keptMut().changeRoots(keys);
  }

  /**
   * Whether what the lookup of `key` gives at the place is the same as `recorded` as a host would
   * see it written. A check stands at the place itself, so the lookup is the place's. A lookup that
   * fails is not the same.
   */
  #lookupEquals(evaluation: Evaluation, key: string, recorded: NxCanonicalValue): boolean {
    const flags: Flags = { ...this.flags };
    try {
      const context: EvalContext = {
        program: this.program, linked: this.program.entry, declaration: this.program.entry.module.declarations[0]!, frame: [],
        evaluation, depth: 0,
      };
      return sameWritten(environmentValueOf(context, key), recorded);
    } catch (error) {
      if (error instanceof NxIrRuntimeError && !error.diagnostics.some((each) => each.code === "nx-ir-resource-limit")) {
        Object.assign(this.flags, flags);
        return false;
      }
      throw error;
    }
  }

  beginDerived(): unknown {
    const outer: Flags = { ...this.flags };
    this.flags.captured = false;
    this.flags.madeData = false;
    this.flags.madeScoped = false;
    return outer;
  }

  endDerived(
    mark: unknown,
    evaluation: Evaluation,
    key: unknown,
    source: DerivedSource | undefined,
    value: NxCanonicalValue,
    track: EnvironmentTrack,
    passed: number | undefined,
  ): { readonly variant: VariantId | undefined; readonly reusable: boolean } {
    const outer = mark as Flags;
    const { captured, madeData: data, madeScoped: scoped } = this.flags;
    this.flags.captured ||= outer.captured;
    this.flags.madeData ||= outer.madeData;
    this.flags.madeScoped ||= outer.madeScoped;
    // A fragment or a handler made on the way belongs to the scope of the computation running, so
    // the result is kept for that scope alone, and outside any scope not at all.
    const scope = scoped ? this.current : undefined;
    // Under a provide the call pushed itself, what was captured is no place's.
    const placed = !((captured || data) && this.#providesItsOwn(evaluation)) && !(scoped && scope === undefined);
    // What the evaluation made may hold the overrides around the use, or the environment of the
    // use. No read stands for either, so each is an input of the result's record of its own.
    if (placed && captured) {
      track.inputs.push({ kind: "around", value: capturedOverrides(evaluation.env) });
    }
    if (placed && data) {
      track.inputs.push({ kind: "place", value: this.#place });
    }
    // Nothing the call pushed itself supplied what a kept result read.
    const variant = passed === undefined && placed ? this.#keep(key, source, value, track.inputs.slice(), scope) : undefined;
    return { variant, reusable: !captured && !data && !scoped };
  }

  // ----------------------------------------------------------------------------- derivations

  /**
   * The stream a node derives to and its key, as {@link stream} and {@link streamKey} give them,
   * the same objects each time for a stream of the program's own, so that a template placed many
   * times builds no key and looks up no string.
   */
  streamOf(module: number, template: number, tnode: number, ns: number): { readonly stream: Stream; readonly key: string } {
    const byTemplate = (this.#byNode[module] ??= []);
    const byNode = (byTemplate[template] ??= []);
    const at = tnode * NAMESPACES + ns;
    const known = byNode[at];
    if (known !== undefined) {
      return known;
    }
    const key = streamKey(module, template, tnode, ns);
    const stream = this.stream(module, template, tnode, ns);
    const found = { stream, key };
    // A stream a call derived may be taken back with the call; only the program's own are kept here.
    if (this.statics.streams.get(key) === stream) {
      byNode[at] = found;
    }
    return found;
  }

  /** {@link streamOf}'s streams, by module, template and node. */
  readonly #byNode: ({ readonly stream: Stream; readonly key: string } | undefined)[][][] = [];
  /** {@link propsOf}'s answers, by module, template and node. */
  readonly #propsByNode: (PropHoles | "whole" | undefined)[][][] = [];

  /** What the node `(template, tnode)` of module `module` derives to in the namespace context `ns`. */
  stream(module: number, template: number, tnode: number, ns: number): Stream {
    const key = streamKey(module, template, tnode, ns);
    const known = this.statics.streams.get(key) ?? this.#streams.get(key);
    if (known !== undefined) {
      return known;
    }
    const derivedKey = `${module},${template},${ns}`;
    if (ns !== Namespace.html && !this.#derived.has(derivedKey)) {
      this.#derived.add(derivedKey);
      const ir = this.statics.template(module, template);
      if (ir === undefined) {
        return internal(`Module '${this.statics.order[module]?.identity}': a fragment names no template`);
      }
      const schema = this.#writable();
      const derived = derive(schema, this.statics.order[module]!, this.statics.shapes(module), ir, ns);
      register(this.#streams, this.statics.linked[module]!, schema, module, template, ns, ir, derived, 0);
    }
    return this.#streams.get(key) ?? internal("A fragment was placed whose node derives to no stream template.");
  }

  /** How the component template node `tnode` of template `template`, whose construction is `node`, gives its props. */
  propsOf(linked: LinkedModule, template: number, tnode: number, node: number): PropHoles | "whole" {
    const module = this.module(linked);
    const byNode = ((this.#propsByNode[module] ??= [])[template] ??= []);
    const known = byNode[tnode];
    if (known !== undefined) {
      return known;
    }
    const key = `${module},${template},${tnode}`;
    let found = this.statics.props.get(key);
    if (found === undefined) {
      found = deriveProps(linked, this.statics.template(module, template), tnode, node) ?? "whole";
      this.statics.props.set(key, found);
    }
    byNode[tnode] = found;
    return found;
  }

  // --------------------------------------------------------------------------------- running

  /** Charges one hole run at each of a body's sites, and runs it. */
  body(body: Body, context: EvalContext): unknown {
    for (const at of body.sites) {
      this.meter.holeRun(at);
    }
    return this.bodies.run(body, context, this);
  }

  /**
   * Runs an exact read over the cells of `scope`, at the place of the block `block`, and leaves
   * its reads as {@link run} would: the cells of the slots it reads, known from the
   * image, and nothing else, since it reads no environment value and makes nothing. Returns
   * {@link INEXACT}, with nothing changed, wherever ordinary evaluation must decide; the caller
   * then runs the node with {@link run}.
   *
   * <para>It builds no frame and no context and holds no track of what is read, which is most of
   * what a computation costs a first build (the design's *As built (part C1)*).</para>
   */
  exact(read: ExactRead, scope: ScopeRef, block: At, own = false): NxCanonicalValue | typeof INEXACT {
    const evaluation = this.evaluation;
    // A session has no operation budget, so a node's operation is not counted; one that has is
    // counted node by node. The nesting limit is tested where each node is evaluated.
    if (evaluation.remaining !== Infinity || evaluation.nesting + read.depth > MAX_EXPRESSION_NESTING) {
      return INEXACT;
    }
    // The walk ends at the scope that binds the last slot the read names: a nearer cell is the
    // one a slot is bound from, so the scopes above bind nothing the read sees.
    const length = read.slots.length === 0 ? 0 : walkScopes(this.live, scope, read.slots);
    let value: NxCanonicalValue | typeof INEXACT;
    let cells: CellRef[] | undefined;
    try {
      value = read.run(scratchFrame);
      if (value !== INEXACT) {
        const slots = read.slots;
        // A list of exactly the cells where there are one or two: one grown by a push holds room
        // for sixteen more, and a session holds it for as long as the hole stands.
        const first = slots.length === 0 ? undefined : scratchOrigins[slots[0]!];
        if (slots.length === 1) {
          if (first !== undefined) {
            cells = [first];
          }
        } else if (slots.length === 2 && first !== undefined && scratchOrigins[slots[1]!] !== undefined) {
          cells = [first, scratchOrigins[slots[1]!]!];
        } else {
          for (let index = 0; index < slots.length; index += 1) {
            const cell = scratchOrigins[slots[index]!];
            if (cell !== undefined) {
              if (cells === undefined) {
                cells = [cell];
              } else {
                cells.push(cell);
              }
            }
          }
        }
      }
    } finally {
      clearScratch(length);
    }
    if (value === INEXACT) {
      return INEXACT;
    }
    // A run moves the build to its place and back, which forgets what was found valid at another.
    // Where nothing was found valid yet there is nothing to forget, and the place is not looked up.
    if (
      this.#memo !== NO_MEMO
      && (!samePlace(this.#place, environmentOf(this.live, block, own)) || !samePlace(this.#around, aroundOf(this.live, block, own)))
    ) {
      this.#memo = NO_MEMO;
    }
    this.reads = cells === undefined ? NO_READS : { cells, inputs: NO_INPUTS, overridden: false, captured: false };
    if (metered) {
      this.exactReads += 1;
    }
    return value;
  }

  /**
   * Whether the construction `node` of `linked`, held directly at the body position of a level
   * under `parent` whose content is `below`, can be placed from its derived `Made` with no fragment
   * (D10): where {@link heldFragment} would make its fragment with no run. Leaves the reads as that
   * would, and forgets the kept results as it would, so the position's record is the same.
   */
  heldBody(linked: LinkedModule, node: number, parent: At, below: At): boolean {
    const evaluation = this.evaluation;
    if (
      this.forcing !== 0 || evaluation.engine === undefined || evaluation.remaining !== Infinity
      || evaluation.nesting >= MAX_EXPRESSION_NESTING
    ) {
      return false;
    }
    if (this.#memo !== NO_MEMO) {
      // A body position starts from no around (`aroundUnder`), as its derived `Made` holds.
      const environment = environmentUnder(this.live, parent, below);
      if (!samePlace(this.#place, environment) || !samePlace(this.#around, EMPTY)) {
        this.#memo = NO_MEMO;
      }
    }
    this.reads = this.statics.captures(linked, node)
      ? { cells: NO_CELLS, inputs: NO_INPUTS, overridden: false, captured: true }
      : NO_READS;
    return true;
  }

  /**
   * The fragment the construction `node`, held directly at a block position under `parent` whose
   * content is `below`, makes in `scope`, with the overrides `around`, at namespace `ns`, made with no run,
   * and leaves its reads as {@link run} would: it reads no cell and no environment value, and it
   * captures no slot, since every slot it reads is a cell of the scope. Returns {@link INEXACT},
   * with nothing changed, where ordinary evaluation must decide (a forcing, an operation budget,
   * the nesting limit, a node that is no lazy construction); the caller then runs the node with
   * {@link run}.
   */
  heldFragment(
    scope: ScopeRef, linked: LinkedModule, declaration: PreparedDeclaration, node: number, parent: At, below: At,
    around: readonly NxCanonicalValue[], ns: number,
  ): NxCanonicalValue | typeof INEXACT {
    const evaluation = this.evaluation;
    if (
      this.forcing !== 0 || evaluation.engine === undefined || evaluation.remaining !== Infinity
      || evaluation.nesting >= MAX_EXPRESSION_NESTING
    ) {
      return INEXACT;
    }
    const table = this.statics.classes(linked);
    if (table.kind[node] !== Class.lazy) {
      return INEXACT;
    }
    const image = linked.module.artifact;
    const entry = image.entry("nodes", node);
    let typeName: string;
    let isData = false;
    switch (entry[0]) {
      case nodeKinds.element:
      case nodeKinds.component:
        typeName = image.string(entry[2]!);
        break;
      case nodeKinds.record:
        typeName = image.string(entry[2]!);
        isData = true;
        break;
      case nodeKinds.unionCase:
        typeName = `${image.string(entry[2]!)}.${image.string(entry[3]!)}`;
        isData = true;
        break;
      default:
        return INEXACT;
    }
    // A run moves the build to its place and back, which forgets what was found valid at another,
    // as `exact` does. The place is looked up only where it is needed.
    let environment: readonly NxCanonicalValue[] | undefined;
    if (this.#memo !== NO_MEMO) {
      environment = environmentUnder(this.live, parent, below);
      const forgets = !samePlace(this.#place, environment) || !samePlace(this.#around, around);
      if (forgets) {
        this.#memo = NO_MEMO;
      }
      if (metered) {
        shortcutCheck.kept += 1;
        shortcutCheck.keptPlaced += !isData && environment.length > 0 ? 1 : 0;
        shortcutCheck.keptForgot += forgets ? 1 : 0;
        shortcutCheck.keptData += isData ? 1 : 0;
      }
    }
    if (isData) {
      environment ??= environmentUnder(this.live, parent, below);
    }
    const tnode = table.tnode[node]!;
    // Data holds the whole environment it was made in, which is the place's: the run's overrides
    // are the ones it was given, so none is its own. Markup holds none, as the run's fragment
    // does (`#fragment`), even where the place was looked up for the kept results above.
    const fragment = new NxFragment(
      linked, declaration, 0, node, table.template[node]!, tnode, typeName, isData, EMPTY, around,
      isData ? environment! : EMPTY, EMPTY,
      tnode !== 0 ? ns : undefined, undefined, scope, true,
    ).value;
    this.reads = isData || this.statics.captures(linked, node)
      ? { cells: NO_CELLS, inputs: NO_INPUTS, overridden: isData, captured: this.statics.captures(linked, node) }
      : NO_READS;
    if (metered) {
      this.heldFragments += 1;
    }
    return fragment;
  }

  /**
   * In the metered build under {@link shortcutCheck}, the state a value made with no run begins
   * in, which {@link recheck} takes; elsewhere `undefined`.
   */
  checkMark(): { readonly memo: unknown; readonly reads: Reads } | undefined {
    return metered && shortcutCheck.on ? { memo: this.#memo, reads: this.reads } : undefined;
  }

  /**
   * Makes `made`, a value made with no run from the state `mark` holds, again by `run` from that
   * state and compares the two field by field, with the reads each leaves and whether each forgot
   * the kept results found at another place; a difference fails. The state the value made with no
   * run left stands after, even when the run throws, so that the check changes nothing the session
   * does. For an exact prop, `read` is the value read before it was normalized to the prop's type,
   * counted in `propsNormalized` where normalizing changed it.
   */
  recheck(
    mark: { readonly memo: unknown; readonly reads: Reads }, what: "fragments" | "props", made: unknown, run: () => unknown,
    read?: unknown,
  ): void {
    // The guarded build holds none of the check.
    if (!metered) {
      return;
    }
    const after = { memo: this.#memo, reads: this.reads };
    this.#memo = mark.memo as Map<VariantId, Validity>;
    this.reads = mark.reads;
    let differs: string | undefined;
    try {
      const ran = run();
      differs = differenceOf(made, ran, "value")
        ?? differenceOf(after.reads, this.reads, "reads")
        ?? (after.memo === this.#memo ? undefined : "the kept results found at another place");
    } finally {
      this.#memo = after.memo;
      this.reads = after.reads;
    }
    if (differs !== undefined) {
      shortcutFailed(`A value made with no run (${what}) is not the run's: ${differs} differs.`);
    }
    shortcutCheck[what] += 1;
    if (what === "props" && differenceOf(read, made, "value") !== undefined) {
      shortcutCheck.propsNormalized += 1;
    }
  }

  /**
   * Runs `work` as a computation of `scope` in `environment`, at `at`, over a copy of the scope's
   * frame.
   */
  run<T>(
    where: { readonly linked: LinkedModule; readonly declaration: PreparedDeclaration; readonly node: number },
    scope: ScopeRef,
    environment: readonly NxCanonicalValue[],
    around: readonly NxCanonicalValue[],
    at: Site | undefined,
    ns: number,
    work: (context: EvalContext) => T,
  ): T {
    const framed = frameOf(this.live, scope);
    const evaluation = this.evaluation;
    const context: EvalContext = {
      program: this.program, linked: where.linked, declaration: where.declaration, frame: framed.frame, evaluation, depth: 0,
    };
    const outerCurrent = this.current;
    const outerOrigins = this.#origins;
    const outerExtra = this.#extra;
    this.current = scope;
    this.#origins = framed.origins;
    this.#extra = NO_EXTRA;
    const outerSite = metered && at !== undefined ? this.meter.enter(at) : undefined;
    const outerNs = this.keyNs;
    this.keyNs = ns;
    const outerPlace = this.#scopePlace;
    const outerBefore = this.#scopeBefore;
    this.#scopePlace = environment;
    this.#scopeBefore = around.length;
    const flags = this.flags;
    const outerCaptured = flags.captured;
    const outerMadeData = flags.madeData;
    const outerMadeScoped = flags.madeScoped;
    flags.captured = false;
    flags.madeData = false;
    flags.madeScoped = false;
    const outerFrame = evaluation.renderFrame;
    const outerRead = evaluation.renderRead;
    const outerState = evaluation.renderState;
    evaluation.renderFrame = framed.frame;
    // One allocation of the frame's length: a slot past it, which a body binds, grows it.
    evaluation.renderRead = new Array<boolean>(framed.frame.length);
    evaluation.renderState = framed.state;
    const tracks = evaluation.env.tracks;
    const track = newTrack("render");
    tracks?.push(track);
    const depth = tracks?.length;
    try {
      const value = this.inEnvironment(context, where.node, environment, around, work);
      const read = evaluation.renderRead;
      let cells: CellRef[] | undefined;
      for (let slot = 0; slot < read.length; slot += 1) {
        if (read[slot] === true) {
          const cell = framed.origins[slot];
          if (cell !== undefined) {
            if (cells === undefined) {
              cells = [cell];
            } else {
              cells.push(cell);
            }
          }
        }
      }
      for (const cell of this.#extra) {
        if (cells === undefined || !cells.includes(cell)) {
          (cells ??= []).push(cell);
        }
      }
      // A computation that read nothing holds no list of its own.
      this.reads = {
        cells: cells ?? NO_CELLS, inputs: track.hasInputs ? track.inputs : NO_INPUTS,
        overridden: track.low !== undefined || flags.madeData, captured: flags.captured,
      };
      return value;
    } finally {
      if (tracks !== undefined && depth !== undefined) {
        tracks.length = depth - 1;
      }
      evaluation.renderFrame = outerFrame;
      evaluation.renderRead = outerRead;
      evaluation.renderState = outerState;
      flags.captured = outerCaptured;
      flags.madeData = outerMadeData;
      flags.madeScoped = outerMadeScoped;
      this.#scopePlace = outerPlace;
      this.#scopeBefore = outerBefore;
      this.keyNs = outerNs;
      if (outerSite !== undefined) {
        this.meter.enter(outerSite);
      }
      this.current = outerCurrent;
      this.#origins = outerOrigins;
      this.#extra = outerExtra;
    }
  }

  /** Runs `work` as no computation: what it makes belongs to no scope. */
  outside<T>(work: () => T): T {
    const outer = this.current;
    this.current = undefined;
    try {
      return work();
    } finally {
      this.current = outer;
    }
  }
}

/** The frame of a scope, the cell each of its slots came from, and which slots are the owner's state. */
export interface Framed {
  readonly frame: NxCanonicalValue[];
  readonly origins: (CellRef | undefined)[];
  readonly state: readonly [number, number];
}

/**
 * The frame of a scope: each slot the scope binds, from the cells along the scopes it is in, the
 * nearest first, as a frame a computation may write to.
 *
 * <para>The scopes are walked once, into two lists every walk shares, and the frame and its
 * origins are each one copy of the part bound. A computation runs over a frame of its own, and a
 * first build runs several for every row, so what this allocates was a large part of what a build
 * allocates (the design's *As built (part C1)*).</para>
 */
export function frameOf(live: Live, scope: ScopeRef): Framed {
  const length = walkScopes(live, scope);
  // A slot nothing bound stays a hole of the frame, as in a frame built slot by slot.
  const frame = new Array<NxCanonicalValue>(length);
  const origins = new Array<CellRef | undefined>(length);
  for (let slot = 0; slot < length; slot += 1) {
    const value = scratchFrame[slot];
    if (value !== undefined) {
      frame[slot] = value;
      scratchFrame[slot] = undefined;
    }
    const origin = scratchOrigins[slot];
    if (origin !== undefined) {
      origins[slot] = origin;
      scratchOrigins[slot] = undefined;
    }
  }
  return { frame, origins, state: walkedState };
}

const NO_STATE: readonly [number, number] = [0, 0];
/**
 * Clears the first `length` entries of the two lists {@link walkScopes} binds into. A loop: for the
 * few slots a scope binds, `fill` over a range costs several times more.
 */
function clearScratch(length: number): void {
  for (let slot = 0; slot < length; slot += 1) {
    scratchFrame[slot] = undefined;
    scratchOrigins[slot] = undefined;
  }
}

/** The state slots the last {@link walkScopes} found. */
let walkedState: readonly [number, number] = NO_STATE;
/**
 * Where {@link walkScopes} binds the slots: two lists every walk shares, which {@link frameOf}
 * copies the bound part of and clears. The walk calls nothing that walks.
 */
const scratchFrame: (NxCanonicalValue | undefined)[] = [];
const scratchOrigins: (CellRef | undefined)[] = [];

/**
 * Walks the scopes `scope` is in, the nearest first, and binds each slot from the first cell that
 * holds it, in {@link scratchFrame} and {@link scratchOrigins}. Returns the length of the frame,
 * and leaves the state slots in {@link walkedState}.
 *
 * <para>A row's scope goes on under the scope its loop is in. A slot is bound from there only by a
 * cell that holds a value, as it is from a nearer scope by any cell.</para>
 */
function walkScopes(live: Live, scope: ScopeRef, need?: readonly number[]): number {
  let length = 0;
  let under = false;
  let state = NO_STATE;
  let at: ScopeRef = scope;
  for (;;) {
    if (need !== undefined && length > 0) {
      // With `need`, only those slots are read, and the walk stops once each is bound.
      let bound = true;
      for (let index = 0; index < need.length; index += 1) {
        if (scratchFrame[need[index]!] === undefined) {
          bound = false;
          break;
        }
      }
      if (bound) {
        break;
      }
    }
    const id = at.id;
    const slot = live.get(id);
    if (slot === undefined) {
      clearScratch(length);
      return internal("A scope of the live tree is gone.");
    }
    if (at.level !== OWN_LEVEL) {
      // A level: its body binds its props, and its template node what its fragment captured,
      // then its creator's scope.
      const level = levelAt(slot, at.level);
      if (level === undefined) {
        clearScratch(length);
        return internal("A scope of the live tree is gone.");
      }
      const made = level.made;
      if (at.body) {
        const props = level.props;
        const aliases = level.aliases;
        // The level cells of its props follow its captures.
        const first = level.cells + (made === undefined ? 0 : made.captures.length);
        for (let index = 0; index < props.length; index += 1) {
          const source = aliases.length === 0 ? undefined : aliases[index];
          if (source === undefined) {
            length = bind(index, props[index]!, cellRef(CellKind.level, id, first + index), under, length);
          } else {
            length = bind(index, live.cell(source) ?? internal("An alias's cell is gone."), source, under, length);
          }
        }
        break;
      }
      if (made === undefined) {
        break;
      }
      const captures = made.captures;
      for (let position = 0; position < captures.length; position += 1) {
        const capture = captures[position]!;
        length = bind(capture[0], capture[1], cellRef(CellKind.level, id, level.cells + position), under, length);
      }
      if (!made.through) {
        break;
      }
      // A derived `Made` was made in the body of the level above, on the same slot.
      const creator = made.creator === BODY ? { id, generation: at.generation, body: true, level: at.level - 1 } : made.creator;
      if (creator === undefined) {
        break;
      }
      at = creator;
      continue;
    }
    if (slot.kind === "root" || slot.kind === "realized") {
      const kind = slot.kind === "root" ? CellKind.arg : CellKind.param;
      const args = slot.args;
      for (let position = 0; position < args.length; position += 1) {
        const arg = args[position]!;
        length = bind(arg[0], arg[1], cellRef(kind, slot.kind === "root" ? 0 : id, position), under, length);
      }
      break;
    }
    if (slot.kind === "row") {
      length = bind(slot.itemSlot, slot.item, cellRef(CellKind.item, id, 0), under, length);
      if (slot.indexSlot !== undefined) {
        length = bind(slot.indexSlot, slot.index, cellRef(CellKind.index, id, 0), under, length);
      }
      if (slot.parent === undefined) {
        break;
      }
      at = scopeAt(live, slot.parent);
      under = true;
      continue;
    }
    if (slot.kind === "component" && at.body) {
      const props = slot.props;
      const aliases = slot.aliases;
      for (let index = 0; index < props.length; index += 1) {
        // An alias reads the cell its hole's node reads.
        const source = aliases.length === 0 ? undefined : aliases[index];
        if (source === undefined) {
          length = bind(index, props[index]!, cellRef(CellKind.prop, id, index), under, length);
        } else {
          length = bind(index, live.cell(source) ?? internal("An alias's cell is gone."), source, under, length);
        }
      }
      const first = props.length;
      const held = slot.state;
      for (let index = 0; index < held.length; index += 1) {
        length = bind(first + index, held[index]!, cellRef(CellKind.state, id, index), under, length);
      }
      if (state[0] === state[1]) {
        state = [first, first + held.length];
      }
      break;
    }
    if (slot.kind === "block" || slot.kind === "reserved") {
      clearScratch(length);
      return internal("A block is no scope.");
    }
    const made = slot.made;
    if (made === undefined) {
      break;
    }
    const captures = made.captures;
    for (let position = 0; position < captures.length; position += 1) {
      const capture = captures[position]!;
      length = bind(capture[0], capture[1], cellRef(CellKind.capture, id, position), under, length);
    }
    if (!made.through) {
      break;
    }
    // A derived `Made` was made in the body of the slot's innermost level.
    const creator = made.creator === BODY ? { id, generation: at.generation, body: true, level: levelCount(slot) - 1 } : made.creator;
    if (creator === undefined) {
      break;
    }
    at = creator;
  }
  walkedState = state;
  return length;
}

/** Binds `slot` from `cell` unless a nearer cell bound it, and returns the frame's length with it. */
function bind(slot: number, cell: Cell, origin: CellRef, under: boolean, length: number): number {
  const value = cell.value;
  if (under && value === undefined) {
    return length;
  }
  if (scratchFrame[slot] === undefined) {
    scratchFrame[slot] = value;
    scratchOrigins[slot] = origin;
  }
  return slot >= length ? slot + 1 : length;
}

/**
 * Whether a value compared with itself is the same as written: it is no fragment and holds none,
 * and holds no NaN. A handler is the same as itself whatever it captured.
 *
 * <para>The walk is made on every such comparison, as the Rust session's `same_written` makes it,
 * and its answer is not remembered by object. The session holds only objects of its own (it
 * copies what a host passes, `ownHostValue`), so remembering would be sound; it was measured to
 * save nothing on small records (the design's notes on RF61), and the walk is Rust's cost.</para>
 */
function sameAsItself(value: unknown): boolean {
  if (typeof value !== "object" || value === null) {
    return value === value;
  }
  if (value instanceof NxFragment) {
    return false;
  }
  if (Array.isArray(value)) {
    for (let index = 0; index < value.length; index += 1) {
      const item: unknown = value[index];
      if (typeof item === "object" ? !sameAsItself(item) : item !== item) {
        return false;
      }
    }
    return true;
  }
  if (isFunctionReference(value) || isActionHandler(value)) {
    return true;
  }
  for (const key in value) {
    const part: unknown = (value as Record<string, unknown>)[key];
    if (typeof part === "object" ? !sameAsItself(part) : part !== part) {
      return false;
    }
  }
  return true;
}

/**
 * Whether two values are the same as a host would see them written: `-0` distinct from `0`, and a
 * NaN the same as nothing. A fragment is the same as nothing: see {@link sameData}.
 */
export function sameWritten(left: unknown, right: unknown): boolean {
  return sameValue(left, right, false);
}

/**
 * Whether two values the session compares, a cell's, an item's, a stamp's or an override's, are the
 * same: as {@link sameWritten}, with a fragment inside either compared with what the other holds
 * at the same place as *the same fragment* (review RF85): the same template of the same module, made
 * by the same construction in the same scope, with equal captures by slot, and equal stamped
 * overrides, around and data environment. Rust's `Engine::same` is this test.
 */
export function sameData(left: unknown, right: unknown): boolean {
  return sameValue(left, right, true);
}

/** Whether `left` and `right` are *the same fragment*, each part compared as {@link sameData} compares. */
function sameFragment(left: NxFragment, right: NxFragment): boolean {
  if (
    left.linked !== right.linked || left.declaration !== right.declaration || left.node !== right.node || left.template !== right.template
    || left.tnode !== right.tnode || left.ns !== right.ns || left.deferred !== right.deferred || left.through !== right.through
    || !sameScope(left.scope as ScopeRef | undefined, right.scope as ScopeRef | undefined)
  ) {
    return false;
  }
  const slots = Math.max(left.frame.length, right.frame.length);
  for (let slot = 0; slot < slots; slot += 1) {
    const was = left.frame[slot];
    const now = right.frame[slot];
    if (was === undefined ? now !== undefined : now === undefined || !sameValue(was, now, true)) {
      return false;
    }
  }
  return sameValue(left.stamps, right.stamps, true) && sameValue(left.around, right.around, true)
    && sameValue(left.environment, right.environment, true);
}

function sameValue(left: unknown, right: unknown, fragments: boolean): boolean {
  if (left === right) {
    if (typeof left !== "object" || left === null) {
      return typeof left !== "number" || left !== 0 || Object.is(left, right);
    }
    // One object is the same as itself unless it holds a fragment or a NaN, which are the same as
    // nothing, themselves included: the walk below finds those.
    if (sameAsItself(left)) {
      return true;
    }
  }
  if (Array.isArray(left) || Array.isArray(right)) {
    if (!Array.isArray(left) || !Array.isArray(right) || left.length !== right.length) {
      return false;
    }
    return left.every((item, index) => sameValue(item, right[index], fragments));
  }
  if (!isObject(left) || !isObject(right) || isFunctionReference(left) || isFunctionReference(right)) {
    return isFunctionReference(left) && isFunctionReference(right) && left.declaration === right.declaration;
  }
  if (isActionHandler(left) || isActionHandler(right)) {
    return isActionHandler(left) && isActionHandler(right) && sameHandler(left, right);
  }
  if (left instanceof NxFragment || right instanceof NxFragment) {
    return fragments && left instanceof NxFragment && right instanceof NxFragment && sameFragment(left, right);
  }
  const keys = Object.keys(left);
  if (keys.length !== Object.keys(right).length) {
    return false;
  }
  return keys.every((key) => Object.prototype.hasOwnProperty.call(right, key) && sameValue(left[key], right[key], fragments));
}

/**
 * The computations of a component's template node, or `undefined` when its props are one
 * evaluation: a node with a spread, a prop with several sources that is not the content, or a
 * default the template cannot run by itself.
 */
function deriveProps(linked: LinkedModule, ir: IrTemplate | undefined, tnode: number, node: number): PropHoles | undefined {
  const found = ir?.nodes[tnode];
  if (ir === undefined || found === undefined) {
    return undefined;
  }
  const image = linked.module.artifact;
  const entry = image.entry("nodes", node);
  if (entry[0] !== nodeKinds.component) {
    return internal("A component's template node is no component construction.");
  }
  const target = resolveReference(linked, entry[1]!, image.string(entry[2]!));
  const component = target.declaration.kind;
  if (component.tag !== "component") {
    return internal("A component construction names no component.");
  }
  const written = propertiesOf(image, node)!;
  const contentProp = written.content === 0 ? -1 : component.props.findIndex((field) => field.isContent);
  const parts: [number, { hole: number } | { fixed: number }][][] = component.props.map(() => []);
  const emits: (number | undefined)[] = component.emits.map(() => undefined);
  const holes: PropHole[] = [];
  for (let offset = 0; offset < found.holeCount; offset += 1) {
    const hole = ir.holes[found.holeStart + offset];
    if (hole === undefined) {
      break;
    }
    let reads = false;
    const handler = hole.field !== NX_IR_NONE && (hole.field & HANDLER_FIELD) !== 0;
    const index = (hole.field & ~HANDLER_FIELD) >>> 0;
    let targeted: PropHole["target"];
    if (hole.kind === IrHoleKind.value && handler) {
      if (index >= emits.length) {
        return undefined;
      }
      emits[index] = offset;
      targeted = { emit: index };
    } else if (!handler && (hole.kind === IrHoleKind.value || hole.kind === IrHoleKind.items || hole.kind === IrHoleKind.default)) {
      const field = component.props[index];
      const entries = parts[index];
      if (field === undefined || entries === undefined) {
        return undefined;
      }
      if (hole.kind === IrHoleKind.default) {
        // A default reads only props declared before it, and one a spread may set is evaluated
        // only when none did.
        const fallback = hole.node !== NX_IR_NONE ? hole.node : field.default >= 0 ? field.default : undefined;
        if (fallback === undefined) {
          return undefined;
        }
        const slots = slotsRead(target.linked, fallback);
        if (hole.extra !== 0 || slots.some(([slot]) => slot >= index)) {
          return undefined;
        }
        reads = slots.length > 0;
      }
      entries.push([hole.position, { hole: offset }]);
      targeted = { prop: index };
    } else {
      return undefined;
    }
    holes.push({
      node: hole.node, default: hole.kind === IrHoleKind.default, reads, target: targeted,
      alias: hole.kind === IrHoleKind.value && !handler && (hole.extra & ALIAS) !== 0,
    });
  }
  const fixed: number[] = [];
  const add = (field: number, position: number, at: number): boolean => {
    const entries = parts[field];
    if (entries === undefined) {
      return false;
    }
    entries.push([position, { fixed: fixed.length }]);
    fixed.push(at);
    return true;
  };
  for (let index = 0; index < found.staticCount; index += 1) {
    const held = ir.statics[found.staticStart + index];
    if (held !== undefined && !add(held.field, held.position, held.node)) {
      return undefined;
    }
  }
  for (const child of ir.nodes) {
    if (child.parent === tnode && !add(child.field, child.position, child.node)) {
      return undefined;
    }
  }
  const props: PropParts[] = [];
  for (let index = 0; index < parts.length; index += 1) {
    const entries = parts[index]!;
    const content = contentProp === index;
    if (entries.length > 1 && !content) {
      return undefined;
    }
    // A stable sort, as the Rust engine's: entries at one position keep the order they were found in.
    entries.sort((left, right) => left[0] - right[0]);
    props.push({ parts: entries.map(([, part]) => part), content });
  }
  return { first: found.holeStart, holes, fixed, props, emits };
}

export { evalNode };

/** Fails a call whose output holds more than a live limit allows. */
function pastLimit(name: "maxLiveNodes" | "maxLiveItems", value: number, what: string): never {
  failLimit({ name, value }, `The output holds more than the ${value} ${what} ${name} allows.`);
}
