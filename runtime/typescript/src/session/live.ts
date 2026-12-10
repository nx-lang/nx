/**
 * The live tree a build makes: the root, blocks, rows, template instances and component
 * instances, each under the slot that placed it, as the Rust session's `live.rs` holds them.
 *
 * <para>A render builds the tree once and drops it, so a slot holds what the build reads again
 * while it runs: where a block's node is, the environment a provide scope or a stamped fragment
 * gives the positions under it, the frame a scope's computations run over, and what each block
 * placed, from which the ops name their values. The cells, revisions and records a session keeps
 * to update the tree are stage 2's.</para>
 */

import type { NxCanonicalValue } from "../host.js";
import type { PreparedDeclaration, PreparedField } from "../image.js";
import type { LinkedModule } from "../link.js";
import type { StreamInfo } from "./engine.js";
import type { Sv } from "./commit.js";
import type { Site } from "./meter.js";
import type { Declared } from "./schema.js";

/** A declared field a template names: a record's, a union case's or a component's prop. */
export interface FieldRef {
  readonly linked: LinkedModule;
  readonly declaration: PreparedDeclaration;
  readonly fields: readonly PreparedField[];
  readonly field: number;
  /** Whether the field is a component's prop, which a diagnostic names as one. */
  readonly props: boolean;
}

/** How the content of a block position is placed. */
export interface Ctx {
  /** The declared item type of the field the content goes to. */
  readonly hint: Declared;
  /** The namespace context of the position. */
  readonly ns: number;
  /** The declared field a leaf's value is normalized at. */
  readonly field: FieldRef | undefined;
  /** The function whose result the content is, normalized at its declared result type. */
  readonly result: { readonly linked: LinkedModule; readonly declaration: PreparedDeclaration } | undefined;
  /** Whether the position is under a loop or a sequence, so a value is some of the field's items. */
  readonly items: boolean;
}

/** What a fragment gave the instance it was placed as. */
export interface Made {
  readonly linked: LinkedModule;
  readonly module: number;
  readonly declaration: PreparedDeclaration;
  readonly node: number;
  readonly template: number;
  readonly tnode: number;
  readonly ns: number;
  /** The slots the fragment's nodes read, as it captured them. */
  readonly frame: readonly NxCanonicalValue[];
  readonly stamps: readonly NxCanonicalValue[];
  readonly around: readonly NxCanonicalValue[];
  readonly environment: readonly NxCanonicalValue[];
  readonly isData: boolean;
}

/** Something placed and kept: what an op names for it. */
export type Placed =
  | { readonly kind: "inline"; readonly value: Sv }
  /** A data node: its type (`undefined` for an open record) and what its fields and entries hold. */
  | {
      readonly kind: "data"; readonly node: number; readonly type: number | undefined;
      readonly fields: readonly (readonly [number, Placed])[]; readonly named: readonly (readonly [string, Placed])[];
    }
  | { readonly kind: "instance"; readonly slot: InstanceSlot }
  | { readonly kind: "component"; readonly slot: ComponentSlot }
  | { readonly kind: "list"; readonly items: Placed[] };

export interface RootSlot {
  readonly kind: "root";
  readonly parent: undefined;
  /** The root function's parameters, by slot. */
  frame: NxCanonicalValue[];
}

export type BlockContent =
  | { readonly kind: "leaf"; readonly items: Placed[] }
  | { readonly kind: "if"; readonly body: BlockSlot | undefined }
  | { readonly kind: "for"; readonly rows: RowSlot[] }
  | { readonly kind: "seq"; readonly elements: BlockSlot[] }
  /** A provide scope: the `$env` entries each override gave, and the body they are around. */
  | { readonly kind: "provide"; readonly entries: NxCanonicalValue[][]; body: BlockSlot | undefined };

/** A block position: where its node is, what its computation is charged at and how its content is placed. */
export interface BlockSlot {
  readonly kind: "block";
  readonly parent: Slot;
  readonly linked: LinkedModule;
  readonly module: number;
  readonly declaration: PreparedDeclaration;
  readonly node: number;
  readonly site: Site | undefined;
  readonly within: Site | undefined;
  /** Whether the block is a component's or the root function's body. */
  readonly body: boolean;
  readonly ctx: Ctx;
  content: BlockContent;
  /** How many items of the stream the content is. */
  len: number;
  /** Whether the content is a list, however many items it holds. */
  listed: boolean;
}

/** One row of a for block: the scope that binds the item and its index. */
export interface RowSlot {
  readonly kind: "row";
  readonly parent: BlockSlot;
  readonly itemSlot: number;
  readonly indexSlot: number | undefined;
  readonly item: NxCanonicalValue;
  readonly index: number;
  body: BlockSlot | undefined;
}

/** A template instance. */
export interface InstanceSlot {
  readonly kind: "instance";
  readonly parent: Slot;
  readonly made: Made;
  /** The derivation's key: module, template, template node and namespace. */
  readonly key: string;
  readonly info: StreamInfo;
  /** The first node id of the instance's run. */
  base: number;
  /** What each plain computation gave. */
  readonly plain: (NxCanonicalValue | undefined)[][];
  /** The block of each stream hole. */
  readonly holes: BlockSlot[];
}

/** A component instance, rendered in place. */
export interface ComponentSlot {
  readonly kind: "component";
  readonly parent: Slot;
  /** The fragment that constructed it; `undefined` for the root's and for one a descriptor in data named. */
  readonly made: Made | undefined;
  readonly linked: LinkedModule;
  readonly module: number;
  readonly declaration: PreparedDeclaration;
  readonly ns: number;
  props: NxCanonicalValue[];
  state: NxCanonicalValue[];
  /** What each computation of its template node gave. */
  plain: (NxCanonicalValue | undefined)[][];
  /** The `$env` entries its descriptor carried, which its body reads inside the place's. */
  carried: readonly NxCanonicalValue[];
  body: BlockSlot | undefined;
}

export type Slot = RootSlot | BlockSlot | RowSlot | InstanceSlot | ComponentSlot;

/**
 * A scope: the slot whose cells a computation's frame is read from. `body` tells a component
 * instance's body, over its props and state, from the computations of its template node, over what
 * its fragment captured.
 */
export interface ScopeRef {
  readonly slot: Slot;
  readonly body: boolean;
}

/** The scope a computation of the block or row `slot` runs in: the nearest row, instance or component body at or above it, or the root. */
export function scopeAt(slot: Slot): ScopeRef {
  let at: Slot | undefined = slot;
  while (at !== undefined) {
    switch (at.kind) {
      case "row":
      case "component":
      case "root":
        return { slot: at, body: true };
      case "instance":
        return { slot: at, body: false };
      case "block":
        break;
    }
    at = at.parent;
  }
  throw new Error("a slot of the live tree has no root");
}

/** Whether two scopes are one. */
export function sameScope(left: ScopeRef | undefined, right: ScopeRef | undefined): boolean {
  return left === right || (left !== undefined && right !== undefined && left.slot === right.slot && left.body === right.body);
}

/** How many slots of one kind are at or above `slot`. */
export function depthOf(slot: Slot, kind: "instance" | "component"): number {
  let depth = 0;
  for (let at: Slot | undefined = slot; at !== undefined; at = at.parent) {
    if (at.kind === kind) {
      depth += 1;
    }
  }
  return depth;
}

/**
 * The environment of the position of `child`, as `$env` entries, outermost first: the provide
 * scopes, the stamps of the template instances and the layers of the component instances above it.
 * `own` is whether the layers of `child` itself are among them, as they are for the holes of an
 * instance and the body of a component.
 */
export function environmentOf(child: Slot, own: boolean): NxCanonicalValue[] {
  // Innermost first, each layer's entries in order.
  const layers: (readonly NxCanonicalValue[])[] = [];
  let whole: readonly NxCanonicalValue[] | undefined;
  let below: Slot = child;
  let at: Slot | undefined = own ? child : child.parent;
  while (at !== undefined) {
    if (at.kind === "block") {
      const content = at.content;
      if (content.kind === "provide" && content.body === below) {
        for (let index = content.entries.length - 1; index >= 0; index -= 1) {
          layers.push(content.entries[index]!);
        }
      }
    } else if (at.kind === "instance") {
      layers.push(at.made.stamps);
      if (at.made.isData) {
        whole = at.made.environment;
        break;
      }
    } else if (at.kind === "component") {
      // The body reads the layers a descriptor carried; the computations of the component's own
      // template node do not.
      if (at.body === below) {
        layers.push(at.carried);
      }
      if (at.made !== undefined) {
        layers.push(at.made.stamps);
      }
    }
    below = at;
    at = at.parent;
  }
  const entries: NxCanonicalValue[] = whole === undefined ? [] : [...whole];
  for (let index = layers.length - 1; index >= 0; index -= 1) {
    entries.push(...layers[index]!);
  }
  return entries;
}

/**
 * The overrides written around the position of `child`, which a handler or a fragment made there
 * captures before the provides its own computation evaluates: the around of the fragment whose
 * instance the position is in, then the provide scopes between the two. A component's body starts
 * from nothing.
 */
export function aroundOf(child: Slot, own: boolean): readonly NxCanonicalValue[] {
  const layers: (readonly NxCanonicalValue[])[] = [];
  let base: readonly NxCanonicalValue[] | undefined;
  let below: Slot = child;
  let at: Slot | undefined = own ? child : child.parent;
  scan: while (at !== undefined) {
    switch (at.kind) {
      case "block": {
        const content = at.content;
        if (content.kind === "provide" && content.body === below) {
          for (let index = content.entries.length - 1; index >= 0; index -= 1) {
            layers.push(content.entries[index]!);
          }
        }
        break;
      }
      case "instance":
        base = at.made.around;
        break scan;
      case "component":
        if (at.body !== below) {
          base = at.made?.around;
        }
        break scan;
      case "root":
        break scan;
      case "row":
        break;
    }
    below = at;
    at = at.parent;
  }
  if (layers.length === 0) {
    return base ?? EMPTY;
  }
  const entries: NxCanonicalValue[] = base === undefined ? [] : [...base];
  for (let index = layers.length - 1; index >= 0; index -= 1) {
    entries.push(...layers[index]!);
  }
  return entries;
}

const EMPTY: readonly NxCanonicalValue[] = [];
