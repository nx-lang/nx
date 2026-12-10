/**
 * The environment: declarations, layers, overrides, formulas and provide scopes.
 */

import {
  Cursor, NX_IR_FLAGGED, NX_IR_NONE, NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V4, NxIrImage, Op, PreparedDeclaration,
  PreparedProvide, PreparedType, fail, layouts, nodeKinds,
} from "./image.js";
import { LinkedModule, NxPreparedProgram } from "./link.js";
import {
  NxCanonicalValue, NxHostRecord, NxHostValue, isPlainInput, readHostValue, requirePlainRecord,
} from "./host.js";
import {
  EvalContext, Evaluation, NxFragment, NxRecordObject, applyRecordUpdate, carryOrigin, charge, contentTypeName,
  declarationContext, describeValue, evalNode, holdsFragment, isObject, normalizeValue, originated, resolveReference,
} from "./evaluate.js";
import { isActionHandler } from "./lifecycle.js";

// ------------------------------------------------------------------------------------------------
// Environment values
// ------------------------------------------------------------------------------------------------

/** The prefix of an environment declaration's name in an image: `env.colorMode`. */
const environmentPrefix = "env.";
/** The `$type` of a bundle, the value an `envUpdate` node makes. */
const bundleTypeName = "env.Update";
/** The field of a bundle that holds its entries. */
const bundleEntriesField = "$entries";
/** The reserved field of a component descriptor that carries the overrides around it. */
export const environmentField = "$env";

/**
 * One entry a component descriptor's `$env` carries, outermost first: an override's value, a
 * formula computed where the value is read, or the entries of a bundle applied by
 * `provide env with`.
 */
export type NxEnvironmentEntry =
  | {
      /** The environment value: its module identity and name, `identity::name`. */
      readonly value: string;
      /** The field path the override sets; empty for the whole value. */
      readonly path: readonly string[];
      /** The value it sets. */
      readonly to: NxHostValue;
    }
  | {
      readonly value: string;
      readonly path: readonly string[];
      /**
       * `{module, declaration, node, fingerprint, locals}`. Only its shape is checked when it is
       * entered; a formula of another build is refused at the read that evaluates it.
       */
      readonly formula: NxHostValue;
    }
  | { readonly bundle: readonly NxEnvironmentEntry[] };

/**
 * The environment a call runs in: the root values a host gives, then the overrides of each
 * component descriptor down to an instance. Immutable: {@link NxEnvironment.enter} answers a new
 * one. Make one with {@link environment}.
 */
export class NxEnvironment {
  /** The root values, by the names the host gave them. */
  readonly roots: readonly (readonly [string, NxHostValue])[];
  /** The overrides entered, outermost first. */
  readonly entries: readonly NxEnvironmentEntry[];

  /** @internal Use {@link environment}. */
  constructor(roots: readonly (readonly [string, NxHostValue])[], entries: readonly NxEnvironmentEntry[]) {
    this.roots = Object.freeze(roots.slice());
    this.entries = Object.freeze(entries.slice());
    Object.freeze(this);
  }

  /**
   * This environment extended with the overrides a component descriptor's `$env` carries, inside
   * the ones it holds: the environment to initialize, render or dispatch the descriptor's
   * component in. A descriptor without `$env` answers this environment. A malformed `$env` is
   * refused with `nx-ir-boundary-type`. The values are checked when a call is given the result.
   */
  enter(descriptor: NxHostValue): NxEnvironment {
    if (!isPlainInput(descriptor)) {
      return this;
    }
    const entries = parseEnvironmentEntries((descriptor as Readonly<Record<string, unknown>>)[environmentField]);
    return entries.length === 0 ? this : new NxEnvironment(this.roots, [...this.entries, ...entries]);
  }
}

/** The environment with no root values, which a call given none runs in. */
export const rootEnvironment = new NxEnvironment([], []);

/**
 * An environment of root values, named as the program's environment values are: `colorMode`
 * when exactly one module of the program declares one of that name, and `identity::colorMode`
 * always. Each value is checked against its declared type when a call is given the environment;
 * an unknown name fails it with `nx-ir-environment-name`.
 */
export function environment(values: NxHostRecord = {}): NxEnvironment {
  requirePlainRecord(values, "the root environment values");
  return new NxEnvironment(
    Object.entries(values).filter((entry): entry is [string, NxHostValue] => entry[1] !== undefined),
    [],
  );
}

function malformedEnvironment(message: string): never {
  fail("nx-ir-boundary-type", `A component descriptor's '$env' is malformed: ${message}.`);
}

/** The entries of a `$env` value in host form. */
function parseEnvironmentEntries(carried: unknown): NxEnvironmentEntry[] {
  if (carried === undefined || carried === null) {
    return [];
  }
  if (!Array.isArray(carried)) {
    malformedEnvironment("it is not a list");
  }
  return carried.map(parseEnvironmentEntry);
}

function parseEnvironmentEntry(item: unknown): NxEnvironmentEntry {
  if (!isPlainInput(item)) {
    malformedEnvironment("an entry is not a record");
  }
  const entry = item as Readonly<Record<string, unknown>>;
  if ("bundle" in entry && entry.bundle !== undefined) {
    if (!Array.isArray(entry.bundle)) {
      malformedEnvironment("a 'bundle' entry is not a list");
    }
    return { bundle: entry.bundle.map(parseEnvironmentEntry) };
  }
  const value = entry.value;
  if (typeof value !== "string") {
    malformedEnvironment("an entry has no 'value' string");
  }
  const path = entry.path;
  let fields: string[];
  if (path === undefined || path === null) {
    fields = [];
  } else if (typeof path === "string") {
    fields = [path];
  } else if (Array.isArray(path)) {
    fields = path.map((field: unknown) => {
      if (typeof field !== "string") {
        malformedEnvironment("a 'path' entry is not a string");
      }
      return field;
    });
  } else {
    malformedEnvironment("an entry's 'path' is not a list");
  }
  if ("formula" in entry && entry.formula !== undefined) {
    checkFormulaShape(entry.formula);
    return { value, path: fields, formula: entry.formula as NxHostValue };
  }
  if (!("to" in entry) || entry.to === undefined) {
    malformedEnvironment("an entry has no 'to' and no 'formula'");
  }
  return { value, path: fields, to: entry.to as NxHostValue };
}

/** Checks that a `formula` is `{module, declaration, node, fingerprint, locals}`. */
function checkFormulaShape(formula: unknown): void {
  if (!isPlainInput(formula)) {
    malformedEnvironment("a 'formula' is not a record");
  }
  const record = formula as Readonly<Record<string, unknown>>;
  for (const name of ["module", "declaration", "fingerprint"]) {
    if (typeof record[name] !== "string") {
      malformedEnvironment(`a 'formula' has no '${name}' string`);
    }
  }
  if (typeof record.node !== "number" || !Number.isInteger(record.node) || record.node < 0) {
    malformedEnvironment("a 'formula' has no 'node' index");
  }
  if (record.locals !== undefined && record.locals !== null && !isPlainInput(record.locals)) {
    malformedEnvironment("a 'formula's 'locals' is not a record");
  }
}

/** Props without the reserved `$env` field, which is not a prop: a host may pass a descriptor's fields as they are. */
export function withoutEnvironment(props: Record<string, NxCanonicalValue>): Record<string, NxCanonicalValue> {
  if (!Object.hasOwn(props, environmentField)) {
    return props;
  }
  const { [environmentField]: _env, ...rest } = props;
  return rest;
}

/** An environment declaration of a linked program. */
interface EnvironmentDeclaration {
  /** Its qualified name, `identity::name`, which is also its key. */
  readonly key: string;
  readonly linked: LinkedModule;
  readonly declaration: PreparedDeclaration;
  readonly default: number;
  readonly ty: PreparedType;
}

/** Every environment declaration of a linked program, its entry module's provides and the names of its authored components. */
interface EnvironmentIndex {
  readonly qualified: ReadonlyMap<string, EnvironmentDeclaration>;
  readonly simple: ReadonlyMap<string, readonly EnvironmentDeclaration[]>;
  readonly componentNames: ReadonlySet<string>;
  readonly provides:
    | { readonly linked: LinkedModule; readonly declaration: PreparedDeclaration; readonly list: readonly PreparedProvide[] }
    | undefined;
  /** The value nodes of each module's formula overrides, the only nodes a formula may name. */
  readonly formulas: ReadonlyMap<LinkedModule, ReadonlySet<number>>;
  /** Whether any module can make markup formulas: without one, nothing is placed or settled. */
  readonly hasContent: boolean;
}

const environmentIndexes = new WeakMap<NxPreparedProgram, EnvironmentIndex>();

function environmentKey(linked: LinkedModule, declaration: PreparedDeclaration): string {
  return `${linked.module.identity}::${declaration.name.slice(environmentPrefix.length)}`;
}

/** The program's environment index, built on first use. */
export function environmentIndex(program: NxPreparedProgram): EnvironmentIndex {
  const known = environmentIndexes.get(program);
  if (known !== undefined) {
    return known;
  }
  const qualified = new Map<string, EnvironmentDeclaration>();
  const simple = new Map<string, EnvironmentDeclaration[]>();
  const componentNames = new Set<string>();
  const formulas = new Map<LinkedModule, Set<number>>();
  const modules = new Set<LinkedModule>([program.entry, ...program.modulesByIdentity.values()]);
  for (const linked of modules) {
    formulas.set(linked, formulaNodes(linked.module.artifact));
    for (const declaration of linked.module.declarations) {
      // An external component's descriptor is the host's to interpret, like an intrinsic element.
      if (declaration.kind.tag === "component" && declaration.kind.body >= 0) {
        componentNames.add(declaration.name);
      }
      if (declaration.kind.tag !== "environment" || !declaration.name.startsWith(environmentPrefix)) {
        continue;
      }
      const key = environmentKey(linked, declaration);
      const found: EnvironmentDeclaration = { key, linked, declaration, default: declaration.kind.default, ty: declaration.kind.ty };
      qualified.set(key, found);
      const name = declaration.name.slice(environmentPrefix.length);
      simple.set(name, [...(simple.get(name) ?? []), found]);
    }
  }
  const providesDeclaration = program.entry.module.declarationsByName.get("$provides");
  const provides =
    providesDeclaration?.kind.tag === "provides"
      ? { linked: program.entry, declaration: providesDeclaration, list: providesDeclaration.kind.provides }
      : undefined;
  const hasContent = [...modules].some((linked) =>
    linked.module.artifact.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V4)
  );
  const index: EnvironmentIndex = { qualified, simple, componentNames, provides, formulas, hasContent };
  environmentIndexes.set(program, index);
  return index;
}

/** The value nodes of an image's formula overrides. */
function formulaNodes(image: NxIrImage): Set<number> {
  const found = new Set<number>();
  for (let index = 0; index < image.entryCount("nodes"); index += 1) {
    const entry = image.entry("nodes", index);
    if (entry[0] !== nodeKinds.envProvide && entry[0] !== nodeKinds.envUpdate) {
      continue;
    }
    for (const override of readOverrideCells(entry, 1).overrides) {
      if (override.formula) {
        found.add(override.value);
      }
    }
  }
  return found;
}

/** The declaration a host names a root value by: a qualified name, or a simple name exactly one environment value has. */
export function environmentByHostName(index: EnvironmentIndex, name: string): EnvironmentDeclaration {
  const qualified = index.qualified.get(name);
  if (qualified !== undefined) {
    return qualified;
  }
  const candidates = index.simple.get(name) ?? [];
  if (candidates.length === 1) {
    return candidates[0]!;
  }
  if (candidates.length > 1) {
    const modules = candidates.map((candidate) => candidate.key).sort();
    fail(
      "nx-ir-environment-name",
      `Environment value '${name}' is declared more than once in the program (${modules.join(", ")}); name it as 'identity::${name}'.`,
    );
  }
  fail("nx-ir-environment-name", `The program declares no environment value named '${name}'.`);
}

/**
 * Where a read of a value continues while one of that value's sources is evaluated: the sources
 * after the one being evaluated.
 */
type EnvironmentBelow =
  /** The layers beneath this position, then the root value, the provides and the default. */
  | { readonly layer: number }
  /** The entry module's provides before this index, then the default. */
  | { readonly provide: number }
  /** Nothing: the default is being evaluated, so a read of the value is a cycle. */
  | { readonly exhausted: true };

/** A captured formula: the node of an override's value, in the declaration it was written in, with the locals it reads. */
interface EnvironmentFormula {
  readonly linked: LinkedModule | undefined;
  readonly declaration: PreparedDeclaration | undefined;
  readonly node: number;
  /** The locals the node reads from around it, by name, in name order. */
  readonly locals: readonly (readonly [string, NxCanonicalValue])[];
  /** Why the formula is not one of this program's: it is refused when it is evaluated. */
  readonly refused: string | undefined;
  /** The formula in canonical form, as `$env` and `$entries` carry it. */
  readonly data: NxCanonicalValue;
}

/** What an override or a bundle entry sets: a value, or a formula computed where the value is read. */
type EnvironmentSource = { readonly value: NxCanonicalValue } | { readonly formula: EnvironmentFormula };

/** One layer of the environment stack: an override, or a cap while a source of `key` is evaluated. */
type EnvironmentLayer = EnvironmentLayerContent & {
  /** The layer's identity: a number no other layer of the call has, given when it is pushed. */
  readonly id: number;
};

/** What a layer is, before it is pushed. */
export type EnvironmentLayerContent =
  | {
      readonly set: true;
      readonly key: string;
      readonly path: readonly string[];
      readonly source: EnvironmentSource;
      /** An entry of a bundle, whose update-record value patches the value rather than replacing it. */
      readonly bundle: boolean;
    }
  /** While a source of `key` is evaluated, a read of `key` sees only the sources `below` gives. */
  | { readonly set: false; readonly key: string; readonly below: EnvironmentBelow };

/** The environment state of one call. */
export interface EnvironmentState {
  readonly layers: EnvironmentLayer[];
  /** How many of `layers` came from the host's environment, below any `envProvide`. */
  base: number;
  readonly roots: Map<string, NxCanonicalValue>;
  /** The identity the next layer pushed gets. */
  nextId: number;
  /**
   * The last result of each derived result the call evaluated, with what it read: keyed by the
   * value declaration, the environment declaration of a default, `p<index>` for a targeted
   * entry-module provide, `b<index>:<key>` for a bundle provide read for a value, and the layer
   * that holds a formula.
   */
  derived: Map<unknown, KeptResult>;
  /** The derived results being evaluated, outermost first, with what each has read so far. */
  readonly evaluating: DerivedRecording[];
  /**
   * The `$env` entries of every `envProvide` being evaluated, outermost first, and of the overrides
   * a running handler captured, one level for each. A handler that reads the environment captures
   * the entries of the levels up to the top as one list, built when one first does and shared by
   * every handler that captures at that level after it.
   */
  provided: ProvidedLevel[];
  /** How many levels of `provided` the place gives, below any the computation running pushed itself. */
  providedBase: number;
  /**
   * In a call the template engine makes, what each derived evaluation and each environment read
   * under way has read, outermost first, for the results the engine keeps from one computation to
   * the next. `undefined` in every other call, which tracks nothing.
   */
  tracks: EnvironmentTrack[] | undefined;
}

/** One direct input of a kept result: how a value it read was supplied, or what it holds of its place. */
export type KeptInput =
  /** A read of a value no layer of the place sets, and the kept results that supplied it (a provide or the default). */
  | { readonly kind: "root"; readonly key: string; readonly edges: readonly number[] }
  /** A kept result used directly, by its variant: a top-level value. */
  | { readonly kind: "edge"; readonly id: number }
  /** A read a layer of the place sets, with the value found beneath the call's own layers and the values its lookup read. */
  | { readonly kind: "override"; readonly key: string; readonly value: NxCanonicalValue; readonly lookup: readonly string[] }
  /** A read a layer of the place sets, a source of which was evaluated under a layer the call pushed itself. */
  | { readonly kind: "unchecked"; readonly key: string }
  /** The overrides written around the use, which a fragment or a handler in the result captured. */
  | { readonly kind: "around"; readonly value: readonly NxCanonicalValue[] }
  /** The environment the result's data was made in. */
  | { readonly kind: "place"; readonly value: readonly NxCanonicalValue[] };

/** What a track is for: a computation's own run, a derived evaluation, or one environment read. */
export type TrackKind = "render" | "derived" | "read";

/** What one tracked part of a call has read so far. */
export interface EnvironmentTrack {
  readonly kind: TrackKind;
  /** The values read at any depth. */
  readonly leaves: Set<string>;
  /** The lowest layer the call pushed itself that a read under it met. */
  low: number | undefined;
  /**
   * The direct inputs, in the order they were read. A read's are those of what it evaluated on its
   * way that no kept result stands for, such as a formula entry of a bundle.
   */
  readonly inputs: KeptInput[];
  /** The variants a read used on its way to the value. */
  readonly edges: number[];
  /**
   * A read's direct inputs that came from the sources of layers the call pushed itself, which the
   * value found beneath those layers does not stand for.
   */
  readonly ownInputs: KeptInput[];
  /** Whether the track holds a direct input, asked without making the list. */
  readonly hasInputs: boolean;
}

/**
 * A track that makes each of its lists when it is first asked for: a computation that reads no
 * environment value, which is most, asks for none of them.
 */
class Track implements EnvironmentTrack {
  low: number | undefined = undefined;
  private heldLeaves: Set<string> | undefined = undefined;
  private heldInputs: KeptInput[] | undefined = undefined;
  private heldEdges: number[] | undefined = undefined;
  private heldOwn: KeptInput[] | undefined = undefined;

  constructor(readonly kind: TrackKind) {}

  get leaves(): Set<string> {
    return (this.heldLeaves ??= new Set());
  }

  get inputs(): KeptInput[] {
    return (this.heldInputs ??= []);
  }

  get edges(): number[] {
    return (this.heldEdges ??= []);
  }

  get ownInputs(): KeptInput[] {
    return (this.heldOwn ??= []);
  }

  get hasInputs(): boolean {
    return this.heldInputs !== undefined && this.heldInputs.length > 0;
  }
}

/** A new track of kind `kind`, with nothing read. */
export function newTrack(kind: TrackKind): EnvironmentTrack {
  return new Track(kind);
}

/** What a use of a derived result adds to what encloses it. */
export interface TrackedUse {
  /** The engine's variant of the result, when it was kept: the use is an edge to it. */
  readonly variant: number | undefined;
  /** The values the evaluation read at any depth, but for those a layer the call pushed supplied wholly. */
  readonly leaves: ReadonlySet<string>;
  /** The lowest layer the call pushed, below where the evaluation began, that a read in it met. */
  readonly passed: number | undefined;
  /** The direct inputs of a result that was not kept, which its use gives to what encloses it in place of an edge. */
  readonly inputs: readonly KeptInput[] | undefined;
}

/** Adds a direct input to a track, once: an edge by its variant, a read by its key, and what a result holds of its place by its kind. */
export function addInput(track: EnvironmentTrack, input: KeptInput): void {
  const keyed = (kind: string): boolean => kind === "root" || kind === "override" || kind === "unchecked";
  const known = track.inputs.some((held) => {
    if (held.kind === "edge" || input.kind === "edge") {
      return held.kind === "edge" && input.kind === "edge" && held.id === input.id;
    }
    return keyed(held.kind) && keyed(input.kind)
      ? (held as { key: string }).key === (input as { key: string }).key
      : held.kind === input.kind;
  });
  if (!known) {
    track.inputs.push(input);
  }
}

/** Adds a use of variant `variant` to a track: one of the variants a read used, or an edge of anything else. */
function addEdge(track: EnvironmentTrack, variant: number): void {
  if (track.kind === "read") {
    if (!track.edges.includes(variant)) {
      track.edges.push(variant);
    }
    return;
  }
  addInput(track, { kind: "edge", id: variant });
}

function lowest(left: number | undefined, right: number | undefined): number | undefined {
  return left === undefined ? right : right === undefined ? left : Math.min(left, right);
}

/**
 * Adds a use of a derived result to the track that encloses it: its variant as an edge or, for a
 * result that was not kept, its direct inputs; the lowest layer the call pushed that it met; and
 * the values it read.
 */
export function addUse(state: EnvironmentState, use: TrackedUse | undefined): void {
  const top = state.tracks?.[state.tracks.length - 1];
  if (top === undefined || use === undefined) {
    return;
  }
  for (const leaf of use.leaves) {
    top.leaves.add(leaf);
  }
  top.low = lowest(top.low, use.passed);
  if (use.variant !== undefined) {
    addEdge(top, use.variant);
    return;
  }
  for (const input of use.inputs ?? []) {
    addInput(top, input);
  }
}

/** How a read of an environment value found it. */
interface ReadInfo {
  /** The layer the call pushed itself that set the whole value, when one did. */
  ownWhole: boolean;
  /** The lowest layer the call pushed itself that the read met. */
  low: number | undefined;
  /** Whether a layer of the place set the value, wholly or at a path. */
  host: boolean;
  /** Whether the read was made inside a source of the value that is not a layer the call pushed. */
  capped: boolean;
  /** The value found beneath the call's own layers. */
  beneath: NxCanonicalValue | undefined;
}

/** How many direct inputs and edges the innermost track holds, for {@link takeOwnInputs}. */
function inputsMark(state: EnvironmentState): readonly [number, number] | undefined {
  const top = state.tracks?.[state.tracks.length - 1];
  return top === undefined ? undefined : [top.inputs.length, top.edges.length];
}

/**
 * Moves the direct inputs and edges the innermost track, a read's, recorded since `mark` among the
 * inputs of the sources of the call's own layers.
 */
function takeOwnInputs(state: EnvironmentState, mark: readonly [number, number] | undefined): void {
  const top = state.tracks?.[state.tracks.length - 1];
  if (mark === undefined || top === undefined) {
    return;
  }
  const [inputs, edges] = mark;
  if (inputs < top.inputs.length) {
    top.ownInputs.push(...top.inputs.splice(inputs));
  }
  if (edges < top.edges.length) {
    for (const id of top.edges.splice(edges)) {
      top.ownInputs.push({ kind: "edge", id });
    }
  }
}

/**
 * Ends the track of a read of `key` that found its value as `info` says, and adds the read to the
 * track around it.
 *
 * <para>A read no layer of the place sets is a root read, with the kept results that supplied it,
 * followed by the direct inputs of what it evaluated on its way that no kept result stands for. A
 * read a layer of the place sets is an override-supplied read, whose value stands for everything
 * beneath the call's own layers, followed by the direct inputs of the sources of those layers. When
 * a source of it was evaluated under a layer the call pushed itself, the value it found is not one
 * a lookup at the place gives, so the read counts as changed at every check. A read the call's own
 * layer sets wholly, and a read inside a source that is not one of the call's own layers, add only
 * what they evaluated.</para>
 */
function endRead(state: EnvironmentState, key: string, info: ReadInfo): void {
  const tracks = state.tracks!;
  const track = tracks.pop()!;
  const parent = tracks[tracks.length - 1];
  if (parent === undefined) {
    return;
  }
  if (!info.ownWhole) {
    track.leaves.add(key);
  }
  for (const leaf of track.leaves) {
    parent.leaves.add(leaf);
  }
  const nested = track.low;
  // What the read met on its way, nested evaluations included.
  parent.low = lowest(parent.low, lowest(nested, info.low));
  let forwardEdges = true;
  if (!info.ownWhole && !info.capped) {
    if (info.host) {
      if (nested === undefined) {
        // The value found beneath the call's own layers stands for the place's sources, but not
        // for the formulas of the call's own path overrides on top of it, whose direct inputs
        // alone follow it.
        if (info.beneath !== undefined) {
          addInput(parent, { kind: "override", key, value: info.beneath, lookup: [...track.leaves] });
        }
        for (const input of track.ownInputs) {
          addInput(parent, input);
        }
        return;
      }
      // A source was evaluated under a layer the call pushed itself: what it found there cannot
      // be compared with a lookup at the place.
      addInput(parent, { kind: "unchecked", key });
    } else {
      addInput(parent, { kind: "root", key, edges: [...track.edges] });
      forwardEdges = false;
    }
  }
  if (forwardEdges) {
    for (const edge of track.edges) {
      addEdge(parent, edge);
    }
  }
  for (const input of track.ownInputs) {
    addInput(parent, input);
  }
  for (const input of track.inputs) {
    addInput(parent, input);
  }
}

/**
 * One level of `EnvironmentState.provided`: the entries it adds, whether they are the whole list,
 * as a running handler's captured overrides are, and the list up to it once a handler has captured
 * there. Pushing a level copies no entries.
 */
interface ProvidedLevel {
  readonly own: readonly NxCanonicalValue[];
  readonly whole: boolean;
  around?: readonly NxCanonicalValue[];
}

/** The last result of a derived result, with each value its evaluation read and that value's token. */
interface KeptResult {
  readonly value: NxCanonicalValue;
  readonly reads: Map<string, number | undefined>;
  /** What a use of the result adds to what encloses it, in a call that tracks. */
  readonly tracked: TrackedUse | undefined;
}

/** A derived result being evaluated: the stack's height where it began, and what it has read. */
interface DerivedRecording {
  readonly start: number;
  readonly reads: Map<string, number | undefined>;
}

/** A new environment state, with no layers, roots or kept results. */
export function newEnvironmentState(): EnvironmentState {
  return {
    layers: [], base: 0, roots: new Map(), nextId: 0, derived: new Map(), evaluating: [], provided: [], providedBase: 0,
    tracks: undefined,
  };
}

/** The overrides a handler made now captures: the list on top of `provided`. Capturing costs nothing. */
export function capturedOverrides(state: EnvironmentState): readonly NxCanonicalValue[] {
  const levels = state.provided;
  const top = levels[levels.length - 1];
  if (top === undefined) {
    return [];
  }
  if (top.around === undefined) {
    // The levels from the nearest one that holds its list, or the whole list, up to the top, each
    // one's entries after those of the levels below it.
    let start = levels.length - 1;
    while (start > 0 && !levels[start]!.whole && levels[start]!.around === undefined) {
      start -= 1;
    }
    const first = levels[start]!;
    const below = first.around ?? first.own;
    top.around = start === levels.length - 1 ? below : [...below, ...levels.slice(start + 1).flatMap((level) => level.own)];
  }
  return top.around;
}

/**
 * Runs `work` with a handler's captured overrides inside the environment of the call, as the
 * overrides of `envProvide` nodes around it would be: the call's own layers, each with an identity
 * of its own, a bundle's entries one layer each. Applying them costs nothing, and a value is not
 * checked against its type again.
 */
export function withCapturedOverrides<T>(
  context: EvalContext,
  nodeIndex: number,
  captured: readonly NxCanonicalValue[] | undefined,
  work: () => T,
): T {
  if (captured === undefined || captured.length === 0) {
    return work();
  }
  const state = context.evaluation.env;
  const index = environmentIndex(context.program);
  const layers: EnvironmentLayerContent[] = [];
  for (const item of captured) {
    const bundle = isObject(item) && item.bundle !== undefined;
    const entries: EvaluatedOverride[] = [];
    bundleEntriesOf(context, nodeIndex, [item], index, entries);
    for (const { target, path, source } of entries) {
      layers.push({ set: true, key: target.key, path, source, bundle });
    }
  }
  const depth = state.layers.length;
  state.provided.push({ own: captured, whole: true });
  for (const layer of layers) {
    pushEnvironmentLayer(state, layer);
  }
  try {
    return work();
  } finally {
    state.layers.length = depth;
    state.provided.pop();
  }
}

/**
 * Runs `work` as a markup formula's run: its stamps, `$env` entries outermost first, are layers for
 * the run's reads, as the overrides of `envProvide` nodes around it would be, and `around` is the
 * whole list a handler made during the run captures. Applying them costs nothing.
 */
export function withRunEnvironment<T>(
  context: EvalContext,
  nodeIndex: number,
  stamps: readonly NxCanonicalValue[],
  around: readonly NxCanonicalValue[],
  work: () => T,
): T {
  const state = context.evaluation.env;
  const index = environmentIndex(context.program);
  const layers: EnvironmentLayerContent[] = [];
  for (const item of stamps) {
    const bundle = isObject(item) && item.bundle !== undefined;
    const entries: EvaluatedOverride[] = [];
    bundleEntriesOf(context, nodeIndex, [item], index, entries);
    for (const { target, path, source } of entries) {
      layers.push({ set: true, key: target.key, path, source, bundle });
    }
  }
  const depth = state.layers.length;
  state.provided.push({ own: around, whole: true });
  for (const layer of layers) {
    pushEnvironmentLayer(state, layer);
  }
  try {
    return work();
  } finally {
    state.layers.length = depth;
    state.provided.pop();
  }
}

/**
 * Runs `work` in the environment `environment` names and no other: the host's layers, then the
 * entries of `environment`, a list of `$env` entries, outermost first. The layers of the provides
 * being evaluated around the call are set aside for the length of it, and a handler made by `work`
 * captures `around`, then the provides `work` evaluates around it, and nothing of `environment`.
 * The template engine runs each computation this way, in the environment of its place.
 */
export function inEnvironment<T>(
  context: EvalContext,
  nodeIndex: number,
  environment: readonly NxCanonicalValue[],
  around: readonly NxCanonicalValue[],
  work: (context: EvalContext) => T,
): T {
  const state = context.evaluation.env;
  const base = Math.min(state.base, state.layers.length);
  // The usual place has no provide being evaluated around it, and nothing to set aside.
  const layers = state.layers.length > base ? state.layers.splice(base) : undefined;
  const provided = state.provided;
  const providedBase = state.providedBase;
  state.provided = [];
  try {
    // The environment's entries are layers of the place for the length of the work: a read of a
    // value one of them sets is a read of the place's value. This is `withRunEnvironment` with
    // the work written in place, for a place with no entry, which is most places.
    if (environment.length > 0) {
      const index = environmentIndex(context.program);
      const pushed: EnvironmentLayerContent[] = [];
      for (const item of environment) {
        const bundle = isObject(item) && item.bundle !== undefined;
        const entries: EvaluatedOverride[] = [];
        bundleEntriesOf(context, nodeIndex, [item], index, entries);
        for (const { target, path, source } of entries) {
          pushed.push({ set: true, key: target.key, path, source, bundle });
        }
      }
      state.provided.push({ own: around, whole: true });
      for (const layer of pushed) {
        pushEnvironmentLayer(state, layer);
      }
    } else {
      state.provided.push({ own: around, whole: true });
    }
    state.base = state.layers.length;
    state.providedBase = state.provided.length;
    return work(context);
  } finally {
    state.base = base;
    state.providedBase = providedBase;
    state.layers.length = base;
    if (layers !== undefined) {
      state.layers.push(...layers);
    }
    state.provided = provided;
  }
}

/** Whether a layer of the place, below the call's own, sets `key` wholly or at a path. */
export function placeSets(state: EnvironmentState, key: string): boolean {
  for (let position = 0; position < state.base; position += 1) {
    const layer = state.layers[position]!;
    if (layer.set && layer.key === key) {
      return true;
    }
  }
  return false;
}

/** Whether a layer the call pushed itself, below `start`, sets or caps one of `keys`. */
export function pushedTouches(state: EnvironmentState, keys: Iterable<string>, start: number): boolean {
  const wanted = new Set(keys);
  for (let position = state.base; position < Math.min(start, state.layers.length); position += 1) {
    if (wanted.has(state.layers[position]!.key)) {
      return true;
    }
  }
  return false;
}

/** The value of the environment value with key `key` where the evaluation stands. */
export function environmentValueOf(context: EvalContext, key: string): NxCanonicalValue {
  const target = environmentIndex(context.program).qualified.get(key);
  if (target === undefined) {
    fail("nx-ir-environment-name", `The program declares no environment value '${key}'.`);
  }
  return environmentValue(
    { ...declarationContext(context.program, target.linked, target.declaration, context.evaluation), depth: 0 }, undefined, target,
  );
}

/** Pushes `layer`, giving it the next identity of the call. */
export function pushEnvironmentLayer(state: EnvironmentState, layer: EnvironmentLayerContent): void {
  state.layers.push({ ...layer, id: state.nextId });
  state.nextId += 1;
}

/**
 * The token of `key` over the layers below `start`: the identity of the topmost of them that sets
 * or caps `key`, or `undefined` when none does.
 */
function environmentToken(state: EnvironmentState, key: string, start: number): number | undefined {
  for (let position = Math.min(start, state.layers.length) - 1; position >= 0; position -= 1) {
    const layer = state.layers[position]!;
    if (layer.key === key) {
      return layer.id;
    }
  }
  return undefined;
}

/** Notes a read of `key` in every derived evaluation under way, with its token over the layers below where each began. */
function noteEnvironmentRead(state: EnvironmentState, key: string): void {
  for (const recording of state.evaluating) {
    if (!recording.reads.has(key)) {
      recording.reads.set(key, environmentToken(state, key, recording.start));
    }
  }
}

/**
 * What a derived result the engine may keep is, so that it can be evaluated again where no use of
 * it is being evaluated: a top-level value, an environment value's default, or an entry-module
 * provide's value, evaluated for the value `key` names. A formula has none: it is evaluated where
 * its layer is read.
 */
export type DerivedSource =
  | { readonly kind: "value"; readonly linked: LinkedModule; readonly declaration: PreparedDeclaration }
  | { readonly kind: "default"; readonly target: EnvironmentDeclaration }
  | { readonly kind: "provide"; readonly position: number; readonly key: string };

/**
 * `key`'s kept result when every value it read has the same token here, or else `work` evaluated,
 * kept and returned. A reused result's reads are added to every derived evaluation under way, with
 * their tokens computed again over the layers below where each began. A failure ends the call, so
 * it is never kept. This is the rule the Rust runtime follows, so both make the same decisions.
 */
export function derivedResult(evaluation: Evaluation, key: unknown, source: DerivedSource | undefined, work: () => NxCanonicalValue): NxCanonicalValue {
  const state = evaluation.env;
  const start = state.layers.length;
  const kept = state.derived.get(key);
  if (kept !== undefined) {
    let holds = true;
    for (const [read, token] of kept.reads) {
      if (environmentToken(state, read, start) !== token) {
        holds = false;
        break;
      }
    }
    if (holds) {
      for (const read of kept.reads.keys()) {
        noteEnvironmentRead(state, read);
      }
      addUse(state, kept.tracked);
      return kept.value;
    }
  }
  const engine = evaluation.engine;
  if (engine === undefined) {
    const recording: DerivedRecording = { start, reads: new Map() };
    state.evaluating.push(recording);
    let value: NxCanonicalValue;
    try {
      value = work();
    } finally {
      state.evaluating.pop();
    }
    state.derived.set(key, { value, reads: recording.reads, tracked: undefined });
    return value;
  }
  return derivedForEngine(evaluation, engine, key, source, start, work);
}

/** `derivedResult` in a call the template engine makes, which keeps results from one computation to the next. */
function derivedForEngine(
  evaluation: Evaluation,
  engine: NonNullable<Evaluation["engine"]>,
  key: unknown,
  source: DerivedSource | undefined,
  start: number,
  work: () => NxCanonicalValue,
): NxCanonicalValue {
  const state = evaluation.env;
  const taken = engine.takeKept(evaluation, key, start);
  if (taken !== undefined) {
    return taken.value;
  }
  const recording: DerivedRecording = { start, reads: new Map() };
  state.evaluating.push(recording);
  const tracks = state.tracks!;
  const depth = tracks.length;
  const track = newTrack("derived");
  tracks.push(track);
  const mark = engine.beginDerived();
  let value: NxCanonicalValue;
  try {
    value = work();
  } finally {
    state.evaluating.pop();
    tracks.length = depth;
  }
  // A layer at or above where the evaluation began is its own.
  const passed = track.low !== undefined && track.low < start ? track.low : undefined;
  const ended = engine.endDerived(mark, evaluation, key, source, value, track, passed);
  // A kept result's use is an edge to its variant; any other gives its direct inputs to what encloses it.
  const tracked: TrackedUse = {
    variant: ended.variant, passed, leaves: track.leaves, inputs: ended.variant === undefined ? track.inputs : undefined,
  };
  addUse(state, tracked);
  // A result that holds a fragment, or what a fragment or a handler in it captured, is the
  // result of this use only.
  if (ended.reusable && !holdsFragment(value)) {
    state.derived.set(key, { value, reads: recording.reads, tracked });
  }
  return value;
}

/**
 * Enters variant `variant` of the engine's kept results into the call's own reuse as the result of
 * `key`, as if it had been evaluated at the call's start: its reads, `leaves`, with the tokens they
 * have at a use that begins at `start`, noted in every derived evaluation under way, and the use
 * added to what tracks it. With `hold` false the call's own reuse does not keep it.
 */
export function enterKept(
  evaluation: Evaluation, key: unknown, start: number, value: NxCanonicalValue, variant: number, leaves: ReadonlySet<string>, hold: boolean,
): void {
  const state = evaluation.env;
  const reads = new Map<string, number | undefined>();
  for (const leaf of leaves) {
    reads.set(leaf, environmentToken(state, leaf, start));
    noteEnvironmentRead(state, leaf);
  }
  const use: TrackedUse = { variant, passed: undefined, leaves, inputs: undefined };
  addUse(state, use);
  if (hold) {
    state.derived.set(key, { value, reads, tracked: use });
  }
}

/** The engine's variant the call's last result of `key` is, when it is one. */
export function resolvedVariant(state: EnvironmentState, key: unknown): number | undefined {
  return state.derived.get(key)?.tracked?.variant;
}

/**
 * Derived result `key`, which `source` describes, where the evaluation stands and at call depth
 * `depth`: reused, taken from the engine's kept results, or evaluated afresh. A top-level value or
 * a default is checked against its type; an entry-module provide's value, or a bundle provide's
 * bundle, is evaluated under the cap of the value it is evaluated for.
 */
export function derivedOf(program: NxPreparedProgram, evaluation: Evaluation, key: unknown, source: DerivedSource, depth: number): NxCanonicalValue {
  return derivedResult(evaluation, key, source, () => {
    switch (source.kind) {
      case "value": {
        const { linked, declaration } = source;
        if (declaration.kind.tag !== "value") {
          fail("nx-ir-reference", "A kept value names a declaration that is not a value.");
        }
        const kind = declaration.kind;
        const declared: EvalContext = { ...declarationContext(program, linked, declaration, evaluation), depth };
        return derivedRun(declared, () => {
          const value = evalNode(kind.value, declared);
          return kind.ty === undefined ? value : normalizeValue(declared, kind.ty, value, `value '${declaration.name}'`);
        });
      }
      case "default": {
        const target = source.target;
        const declared: EvalContext = { ...declarationContext(program, target.linked, target.declaration, evaluation), depth };
        return derivedRun(declared, () => {
          const evaluated = cappedEnvironment(evaluation, target.key, { exhausted: true }, () => evalNode(target.default, declared));
          return normalizeValue(declared, target.ty, evaluated, `environment value '${target.key}'`);
        });
      }
      case "provide": {
        const provides = environmentIndex(program).provides;
        const provide = provides?.list[source.position];
        if (provides === undefined || provide === undefined) {
          fail("nx-ir-reference", "A kept provide names no provide of the entry module.");
        }
        const providesContext: EvalContext = { ...declarationContext(program, provides.linked, provides.declaration, evaluation), depth };
        return derivedRun(providesContext, () =>
          cappedEnvironment(evaluation, source.key, { provide: source.position }, () => evalNode(provide.value, providesContext)));
      }
    }
  });
}

/** One pending field override on the way to a base value. */
interface PendingOverride {
  readonly path: readonly string[];
  readonly value: NxCanonicalValue;
  /** An update record from a bundle, applied as a patch rather than set. */
  readonly patch: boolean;
}

/** An evaluated override: the declaration it sets, the field path inside the value, and what it sets. */
export interface EvaluatedOverride {
  readonly target: EnvironmentDeclaration;
  readonly path: readonly string[];
  readonly source: EnvironmentSource;
}

/** What an `envProvide` or `envUpdate` override gives once evaluated where it is written. */
type EvaluatedEntry =
  | { readonly set: EvaluatedOverride }
  /** A bundle: its entries, and the `$entries` list they came from. */
  | { readonly bundle: readonly EvaluatedOverride[]; readonly items: readonly NxCanonicalValue[] };

/**
 * Resolves and checks the environment a call was given, before anything is evaluated. A root
 * value of an unknown name, or of the wrong type, fails the call. A formula is checked only for
 * its shape here, and refused at the read that evaluates it if it is not one of the program's.
 */
export function beginEnvironment(program: NxPreparedProgram, evaluation: Evaluation): void {
  const given = evaluation.environment;
  if (given.roots.length === 0 && given.entries.length === 0) {
    return;
  }
  const index = environmentIndex(program);
  const state = evaluation.env;
  for (const [name, value] of given.roots) {
    const target = environmentByHostName(index, name);
    state.roots.set(target.key, hostEnvironmentValue(program, evaluation, target, [], value, name));
  }
  const layers: EnvironmentLayerContent[] = [];
  for (const entry of given.entries) {
    hostEnvironmentLayers(program, evaluation, index, entry, false, layers);
  }
  for (const layer of layers) {
    pushEnvironmentLayer(state, layer);
  }
  state.base = state.layers.length;
}

/** The layers one host `$env` entry gives: one, or one for each entry of a bundle. */
function hostEnvironmentLayers(
  program: NxPreparedProgram,
  evaluation: Evaluation,
  index: EnvironmentIndex,
  entry: NxEnvironmentEntry,
  bundle: boolean,
  layers: EnvironmentLayerContent[],
): void {
  if ("bundle" in entry) {
    for (const inner of entry.bundle) {
      hostEnvironmentLayers(program, evaluation, index, inner, true, layers);
    }
    return;
  }
  const target = index.qualified.get(entry.value);
  if (target === undefined) {
    fail("nx-ir-environment-name", `A '$env' entry names '${entry.value}', which the program does not declare.`);
  }
  let source: EnvironmentSource;
  if ("formula" in entry) {
    source = { formula: formulaFromData(program, readHostValue(entry.formula, "an environment formula")) };
  } else if (bundle) {
    // A bundle entry may hold an update record that patches the value, which the value's own
    // type does not describe.
    source = { value: readHostValue(entry.to, `environment value '${entry.value}'`) };
  } else {
    source = { value: hostEnvironmentValue(program, evaluation, target, entry.path, entry.to, entry.value) };
  }
  layers.push({ set: true, key: target.key, path: entry.path, source, bundle });
}

/** A value the host gave for `target` at `path`, read and checked against the type there. */
function hostEnvironmentValue(
  program: NxPreparedProgram,
  evaluation: Evaluation,
  target: EnvironmentDeclaration,
  path: readonly string[],
  value: NxHostValue,
  name: string,
): NxCanonicalValue {
  const { context, ty } = environmentTypeAt(program, evaluation, target, path);
  const what = `environment value '${name}'`;
  return normalizeValue(context, ty, readHostValue(value, what), what);
}

/** The type of `target`'s value at `path`, with the context its references resolve in. */
function environmentTypeAt(
  program: NxPreparedProgram,
  evaluation: Evaluation,
  target: EnvironmentDeclaration,
  path: readonly string[],
): { context: EvalContext; ty: PreparedType } {
  let context = declarationContext(program, target.linked, target.declaration, evaluation);
  let ty = target.ty;
  for (const field of path) {
    let item = ty;
    while (item.kind === "seq") {
      item = item.item;
    }
    if (item.kind !== "nominal") {
      fail("nx-ir-environment", `Environment path field '${field}' names no record field.`);
    }
    const { linked, declaration } = resolveReference(context.linked, item.slot, item.name);
    if (declaration.kind.tag !== "record") {
      fail("nx-ir-environment", `Environment path field '${field}' names no record field.`);
    }
    const found = declaration.kind.fields.find((candidate) => candidate.name === field);
    if (found === undefined) {
      fail("nx-ir-environment", `Record '${declaration.name}' has no field '${field}' for an environment override.`);
    }
    context = declarationContext(program, linked, declaration, evaluation);
    ty = found.ty;
  }
  return { context, ty };
}

/** The environment declaration an `envRead` or override reference names. */
function environmentTarget(context: EvalContext, nodeIndex: number, slot: number, name: string): EnvironmentDeclaration {
  const { linked, declaration } = resolveReference(context.linked, slot, name);
  const target =
    declaration.kind.tag === "environment" ? environmentIndex(context.program).qualified.get(environmentKey(linked, declaration)) : undefined;
  if (target === undefined) {
    fail("nx-ir-reference", `'${name}' is not an environment value.`, context, nodeIndex);
  }
  return target;
}

export function evalEnvironmentRead(context: EvalContext, nodeIndex: number, entry: Uint32Array): NxCanonicalValue {
  const image = context.linked.module.artifact;
  return environmentValue(context, nodeIndex, environmentTarget(context, nodeIndex, entry[1]!, image.string(entry[2]!)));
}

/**
 * The environment value `target` at a read.
 *
 * <para>The sources of a value, nearest first, are the layers of the stack from the top, then the
 * host's root value, the entry module's provides, last first, and the default. The first source
 * that sets the whole value is its base, and the field overrides on the way to it are applied to
 * the base, outermost first. A formula, a provide and the default are evaluated at the read, each
 * with a cap that makes a read of the value inside it see only the sources after it; a read of the
 * value while its default is evaluated is a cycle.</para>
 */
function environmentValue(context: EvalContext, nodeIndex: number | undefined, target: EnvironmentDeclaration): NxCanonicalValue {
  const tracks = context.evaluation.env.tracks;
  if (tracks === undefined) {
    return readEnvironment(context, nodeIndex, target, undefined);
  }
  // In a call that tracks what it reads, the read is tracked: what it found, how, and what it
  // evaluated on its way.
  const depth = tracks.length;
  tracks.push(newTrack("read"));
  const info: ReadInfo = { ownWhole: false, low: undefined, host: false, capped: false, beneath: undefined };
  let value: NxCanonicalValue;
  try {
    value = readEnvironment(context, nodeIndex, target, info);
  } catch (error) {
    tracks.length = depth;
    throw error;
  }
  tracks.length = depth + 1;
  endRead(context.evaluation.env, target.key, info);
  return value;
}

function readEnvironment(
  context: EvalContext,
  nodeIndex: number | undefined,
  target: EnvironmentDeclaration,
  info: ReadInfo | undefined,
): NxCanonicalValue {
  const state = context.evaluation.env;
  noteEnvironmentRead(state, target.key);
  const own: PendingOverride[] = [];
  const beneath: PendingOverride[] = [];
  let found: NxCanonicalValue | undefined;
  let providesBelow: number | undefined;
  let position = state.layers.length;
  while (position > 0) {
    position -= 1;
    const layer = state.layers[position]!;
    if (layer.key !== target.key) {
      continue;
    }
    if (!layer.set) {
      const below = layer.below;
      if (info !== undefined) {
        info.low = lowest(info.low, position);
        // A read inside the source of a layer the call pushed itself goes on to what is beneath
        // that layer, which a lookup at the place would find too. A read inside any other source
        // is one that source's read stands for.
        if (!("layer" in below && below.layer >= state.base)) {
          info.capped = true;
        }
      }
      if ("layer" in below) {
        position = below.layer;
        continue;
      }
      if ("provide" in below) {
        providesBelow = below.provide;
        break;
      }
      environmentCycle(context, nodeIndex, target);
    }
    const isOwn = position >= state.base;
    if (info !== undefined) {
      if (isOwn) {
        info.low = lowest(info.low, position);
      } else {
        info.host = true;
      }
    }
    const mark = isOwn && info !== undefined ? inputsMark(state) : undefined;
    const value = environmentSourceValue(context, nodeIndex, target, { layer: position }, layer.source, layer);
    takeOwnInputs(state, mark);
    const patch = layer.bundle && isUpdateRecordValue(value);
    if (layer.path.length === 0 && !patch) {
      if (isOwn) {
        // Set by the call itself: nothing beneath it is read.
        if (info !== undefined) {
          info.ownWhole = true;
        }
        return applyPendingOverrides(context, nodeIndex, value, own);
      }
      found = value;
      break;
    }
    (isOwn ? own : beneath).push({ path: layer.path, value, patch });
  }
  if (found === undefined && providesBelow === undefined) {
    found = state.roots.get(target.key);
  }
  const base = found !== undefined ? found : providedOrDefault(context, nodeIndex, target, providesBelow ?? Infinity);
  const value = applyPendingOverrides(context, nodeIndex, base, beneath);
  if (info !== undefined && !info.capped) {
    info.beneath = value;
  }
  return applyPendingOverrides(context, nodeIndex, value, own);
}

/** Whether a value is an update record, which a bundle entry applies as a patch. */
function isUpdateRecordValue(value: NxCanonicalValue): boolean {
  return isObject(value) && typeof value.$type === "string" && value.$type.endsWith(".Update");
}

/** A qualified name, `identity::name`, without its module. */
function shortEnvironmentName(key: string): string {
  const at = key.lastIndexOf("::");
  return at < 0 ? key : key.slice(at + 2);
}

/** Fails a read of `target` while its default is evaluated, naming the values on the way. */
function environmentCycle(context: EvalContext, nodeIndex: number | undefined, target: EnvironmentDeclaration): never {
  const layers = context.evaluation.env.layers;
  let start = 0;
  for (let position = layers.length - 1; position >= 0; position -= 1) {
    const layer = layers[position]!;
    if (!layer.set && layer.key === target.key && "exhausted" in layer.below) {
      start = position;
      break;
    }
  }
  const path = [target.key];
  for (const layer of layers.slice(start)) {
    if (!layer.set && path[path.length - 1] !== layer.key) {
      path.push(layer.key);
    }
  }
  path.push(target.key);
  const named = path.map((key) => `'${shortEnvironmentName(key)}'`).join(" → ");
  fail(
    "nx-ir-environment-cycle",
    `Environment value '${shortEnvironmentName(target.key)}' is read while its own default is being evaluated: ${named}.`,
    context,
    nodeIndex,
  );
}

/**
 * What a source gives: its value, or a formula evaluated with reads of `target` capped at `below`.
 * A formula a layer holds is a derived result identified by that `layer`, reused while what it read
 * is unchanged; one of an entry-module bundle is evaluated at each read.
 */
function environmentSourceValue(
  context: EvalContext,
  nodeIndex: number | undefined,
  target: EnvironmentDeclaration,
  below: EnvironmentBelow,
  source: EnvironmentSource,
  layer?: EnvironmentLayer,
): NxCanonicalValue {
  if ("value" in source) {
    return source.value;
  }
  const evaluate = (): NxCanonicalValue =>
    cappedEnvironment(context.evaluation, target.key, below, () => evalEnvironmentFormula(context, nodeIndex, source.formula));
  return layer === undefined ? evaluate() : derivedResult(context.evaluation, layer, undefined, evaluate);
}

/** Evaluates a formula in the environment of the read, with its captured locals bound. */
function evalEnvironmentFormula(context: EvalContext, nodeIndex: number | undefined, formula: EnvironmentFormula): NxCanonicalValue {
  if (formula.refused !== undefined || formula.linked === undefined || formula.declaration === undefined) {
    fail(
      "nx-ir-boundary-type",
      `A formula an environment override carries is not one of this program's: ${formula.refused ?? "it is malformed"}.`,
      context,
      nodeIndex,
    );
  }
  const frame: NxCanonicalValue[] = [];
  if (formula.locals.length > 0) {
    for (const [slot, name] of slotsRead(formula.linked, formula.node)) {
      const local = formula.locals.find(([known]) => known === name);
      if (local !== undefined) {
        frame[slot] = local[1];
      }
    }
  }
  const formulaContext: EvalContext = {
    program: context.program,
    linked: formula.linked,
    declaration: formula.declaration,
    frame,
    evaluation: context.evaluation,
    depth: context.depth,
  };
  return evalNode(formula.node, formulaContext);
}

/** The nodes an image node names, by walking its layout. */
export function nodeChildren(image: NxIrImage, index: number): number[] {
  const entry = image.entry("nodes", index);
  const layout = layouts.nodes[entry[0]!];
  const children: number[] = [];
  if (layout === undefined) {
    return children;
  }
  const cursor = new Cursor(entry);
  cursor.position = 1;
  const walk = (ops: readonly Op[]): void => {
    for (const op of ops) {
      if (typeof op === "object") {
        if ("trailing" in op) {
          if (!cursor.finished) {
            walk(op.trailing);
          }
          continue;
        }
        const cell = cursor.next();
        if ("flaggedList" in op) {
          const flagged = (cell & NX_IR_FLAGGED) !== 0;
          for (let element = 0; element < (cell & ~NX_IR_FLAGGED); element += 1) {
            walk(op.flaggedList);
            if (flagged) {
              cursor.next();
            }
          }
        } else {
          for (let element = 0; element < cell; element += 1) {
            walk(op.list);
          }
        }
        continue;
      }
      const cell = cursor.next();
      if (op === "node" || (op === "optNode" && cell !== NX_IR_NONE)) {
        children.push(cell);
      } else if (op === "ref" || op === "optRef" || op === "i64" || op === "f64") {
        cursor.next();
      }
    }
  };
  walk(layout);
  return children;
}

/** The slots node `root` of `linked` and the nodes beneath it read, with their names. */
export function slotsRead(linked: LinkedModule, root: number): (readonly [number, string])[] {
  const image = linked.module.artifact;
  const read: (readonly [number, string])[] = [];
  const stack = [root];
  const seen = new Set<number>();
  while (stack.length > 0) {
    const index = stack.pop()!;
    if (seen.has(index)) {
      continue;
    }
    seen.add(index);
    const entry = image.entry("nodes", index);
    if (entry[0] === nodeKinds.slot) {
      read.push([entry[1]!, image.string(entry[2]!)]);
    }
    stack.push(...nodeChildren(image, index));
  }
  return read;
}

/** Captures the formula an override's value is, in the frame as it stands. Capturing costs one operation. */
function captureEnvironmentFormula(context: EvalContext, nodeIndex: number, value: number): EnvironmentFormula {
  charge(context, nodeIndex, 1);
  const locals: [string, NxCanonicalValue][] = [];
  const rendering = context.frame === context.evaluation.renderFrame;
  for (const [slot, name] of slotsRead(context.linked, value)) {
    if (rendering) {
      context.evaluation.renderRead[slot] = true;
    }
    const bound = slot < context.frame.length ? context.frame[slot] : undefined;
    if (bound !== undefined && locals.every(([known]) => known !== name)) {
      locals.push([name, bound]);
    }
  }
  locals.sort((left, right) => (left[0] < right[0] ? -1 : left[0] > right[0] ? 1 : 0));
  const data: NxCanonicalValue = {
    module: context.linked.module.identity,
    declaration: context.declaration.name,
    node: value,
    fingerprint: context.linked.module.fingerprint,
    locals: Object.fromEntries(locals),
  };
  return { linked: context.linked, declaration: context.declaration, node: value, locals, refused: undefined, data };
}

/** A formula from its canonical form, with the reason it is refused when it is not one of this program's. */
function formulaFromData(program: NxPreparedProgram, data: NxCanonicalValue): EnvironmentFormula {
  const record = isObject(data) ? data : undefined;
  const identity = record?.module;
  const declarationName = record?.declaration;
  const node = record?.node;
  const fingerprint = record?.fingerprint;
  const localsValue = record?.locals;
  if (
    typeof identity !== "string" ||
    typeof declarationName !== "string" ||
    typeof node !== "number" ||
    typeof fingerprint !== "string" ||
    !(localsValue === undefined || isObject(localsValue) || (Array.isArray(localsValue) && localsValue.length === 0))
  ) {
    fail("nx-ir-boundary-type", "An environment formula is malformed: it is not {module, declaration, node, fingerprint, locals}.");
  }
  const locals: [string, NxCanonicalValue][] = isObject(localsValue) ? Object.entries(localsValue) : [];
  const refused = (reason: string): EnvironmentFormula => ({
    linked: undefined,
    declaration: undefined,
    node,
    locals,
    refused: reason,
    data,
  });
  const linked = program.modulesByIdentity.get(identity);
  if (linked === undefined) {
    return refused(`module '${identity}' is not in the program`);
  }
  if (linked.module.fingerprint !== fingerprint) {
    return refused(`it was made by another build of '${identity}', whose fingerprint was ${fingerprint}`);
  }
  const declaration = linked.module.declarationsByName.get(declarationName);
  if (declaration === undefined) {
    return refused(`'${identity}' declares nothing named '${declarationName}'`);
  }
  if (!environmentIndex(program).formulas.get(linked)?.has(node)) {
    return refused(`node ${node} of '${identity}' is not the value of a formula override`);
  }
  return { linked, declaration, node, locals, refused: undefined, data };
}

/** `base` with `pending`, collected innermost first, applied outermost first. */
function applyPendingOverrides(
  context: EvalContext,
  nodeIndex: number | undefined,
  base: NxCanonicalValue,
  pending: readonly PendingOverride[],
): NxCanonicalValue {
  let value = base;
  for (let index = pending.length - 1; index >= 0; index -= 1) {
    const entry = pending[index]!;
    value = setEnvironmentPath(context, nodeIndex, value, entry.path, 0, entry.value, entry.patch);
  }
  return value;
}

/** `value` with `to` set at `path` from `at`, or with `to` applied there as an update record when `patch`. */
function setEnvironmentPath(
  context: EvalContext,
  nodeIndex: number | undefined,
  value: NxCanonicalValue,
  path: readonly string[],
  at: number,
  to: NxCanonicalValue,
  patch: boolean,
): NxCanonicalValue {
  if (at === path.length) {
    if (!patch) {
      return to;
    }
    if (isObject(value) && isObject(to) && typeof value.$type === "string") {
      return carryOrigin(applyRecordUpdate(value as NxRecordObject, to as NxRecordObject), value, context.evaluation);
    }
    fail("nx-ir-environment", "An environment update record applies only to a record value.", context, nodeIndex);
  }
  const field = path[at]!;
  if (!isObject(value)) {
    fail("nx-ir-environment", `Environment override of field '${field}' needs a record value.`, context, nodeIndex);
  }
  const current = Object.hasOwn(value, field) ? value[field] : undefined;
  let next: NxCanonicalValue;
  if (current !== undefined) {
    next = setEnvironmentPath(context, nodeIndex, current, path, at + 1, to, patch);
  } else if (at + 1 === path.length && !patch) {
    next = to;
  } else {
    fail("nx-ir-environment", `Environment override of field '${field}' found the field empty.`, context, nodeIndex);
  }
  return carryOrigin({ ...value, [field]: next }, value, context.evaluation);
}

/**
 * The value `target` gets from the entry module's provides before `below`, or else from its
 * default, each evaluated in the environment of the read.
 */
function providedOrDefault(context: EvalContext, nodeIndex: number | undefined, target: EnvironmentDeclaration, below: number): NxCanonicalValue {
  const evaluation = context.evaluation;
  const index = environmentIndex(context.program);
  const pending: PendingOverride[] = [];
  const provides = index.provides;
  if (provides !== undefined) {
    const providesContext: EvalContext = {
      ...declarationContext(context.program, provides.linked, provides.declaration, evaluation),
      depth: context.depth,
    };
    for (let position = Math.min(below, provides.list.length) - 1; position >= 0; position -= 1) {
      const provide = provides.list[position]!;
      if (provide.target !== undefined) {
        const { linked, declaration } = resolveReference(provides.linked, provide.target.slot, provide.target.name);
        if (declaration.kind.tag !== "environment" || environmentKey(linked, declaration) !== target.key) {
          continue;
        }
        const value = derivedOf(context.program, evaluation, `p${position}`, { kind: "provide", position, key: target.key }, context.depth);
        if (provide.path.length === 0) {
          return applyPendingOverrides(context, nodeIndex, value, pending);
        }
        pending.push({ path: provide.path, value, patch: false });
      } else {
        const bundle = derivedOf(
          context.program, evaluation, `b${position}:${target.key}`, { kind: "provide", position, key: target.key }, context.depth,
        );
        const entries = bundleEntries(providesContext, provide.value, bundle, index);
        for (let entry = entries.length - 1; entry >= 0; entry -= 1) {
          const { target: set, path, source } = entries[entry]!;
          if (set.key !== target.key) {
            continue;
          }
          const value = environmentSourceValue(context, nodeIndex, target, { provide: position }, source);
          const patch = isUpdateRecordValue(value);
          if (path.length === 0 && !patch) {
            return applyPendingOverrides(context, nodeIndex, value, pending);
          }
          pending.push({ path, value, patch });
        }
      }
    }
  }
  const value = derivedOf(context.program, evaluation, target, { kind: "default", target }, context.depth);
  return applyPendingOverrides(context, nodeIndex, value, pending);
}

/** Runs the evaluation of a derived result of `declared`'s declaration: one `derivedRun` event in a call the engine makes. */
function derivedRun(declared: EvalContext, work: () => NxCanonicalValue): NxCanonicalValue {
  const engine = declared.evaluation.engine;
  return engine === undefined ? work() : engine.derived(declared, declared.linked, declared.declaration, work);
}

/** Runs `work` with a read of `key` seeing only the sources `below` gives. */
function cappedEnvironment(evaluation: Evaluation, key: string, below: EnvironmentBelow, work: () => NxCanonicalValue): NxCanonicalValue {
  const layers = evaluation.env.layers;
  const depth = layers.length;
  pushEnvironmentLayer(evaluation.env, { set: false, key, below });
  try {
    return work();
  } finally {
    layers.length = depth;
  }
}

/** The `$entries` of a bundle value. */
function bundleItems(context: EvalContext, nodeIndex: number, bundle: NxCanonicalValue): readonly NxCanonicalValue[] {
  const entries = isObject(bundle) && bundle.$type === bundleTypeName ? bundle[bundleEntriesField] : undefined;
  if (!Array.isArray(entries)) {
    fail("nx-ir-environment", `A bundle needs an '${bundleTypeName}' value, got ${describeValue(bundle)}.`, context, nodeIndex);
  }
  return entries;
}

/** The entries of a bundle value, in order, a bundle entry's own entries in its place. */
function bundleEntries(context: EvalContext, nodeIndex: number, bundle: NxCanonicalValue, index: EnvironmentIndex): EvaluatedOverride[] {
  const out: EvaluatedOverride[] = [];
  bundleEntriesOf(context, nodeIndex, bundleItems(context, nodeIndex, bundle), index, out);
  return out;
}

export function bundleEntriesOf(
  context: EvalContext,
  nodeIndex: number,
  items: readonly NxCanonicalValue[],
  index: EnvironmentIndex,
  out: EvaluatedOverride[],
): void {
  for (const entry of items) {
    if (isObject(entry) && entry.bundle !== undefined) {
      if (!Array.isArray(entry.bundle)) {
        fail("nx-ir-environment", `An '${bundleTypeName}' entry is malformed.`, context, nodeIndex);
      }
      bundleEntriesOf(context, nodeIndex, entry.bundle, index, out);
      continue;
    }
    const name = isObject(entry) ? entry.value : undefined;
    const path = isObject(entry) ? entry.path : undefined;
    const to = isObject(entry) ? entry.to : undefined;
    const formula = isObject(entry) ? entry.formula : undefined;
    if (typeof name !== "string" || path === undefined || (to === undefined) === (formula === undefined)) {
      fail("nx-ir-environment", `An '${bundleTypeName}' entry is malformed.`, context, nodeIndex);
    }
    const target = index.qualified.get(name);
    if (target === undefined) {
      fail(
        "nx-ir-environment-name",
        `An '${bundleTypeName}' entry names '${name}', which the program does not declare.`,
        context,
        nodeIndex,
      );
    }
    const fields = Array.isArray(path) ? path.filter((field): field is string => typeof field === "string") : [];
    const source: EnvironmentSource = formula !== undefined ? { formula: formulaFromData(context.program, formula) } : { value: to! };
    out.push({ target, path: fields, source });
  }
}

/** The overrides of an `envProvide` or `envUpdate` node, as the image holds them, from cell `at`. */
export interface OverrideCells {
  /** The target's slot and name string, or `undefined` for a bundle. */
  readonly target: readonly [number, number] | undefined;
  readonly path: readonly number[];
  readonly value: number;
  readonly formula: boolean;
}

function readOverrideCells(entry: Uint32Array, at: number): { overrides: OverrideCells[]; next: number } {
  const count = entry[at]!;
  const flagged = (count & NX_IR_FLAGGED) !== 0;
  let position = at + 1;
  const overrides: OverrideCells[] = [];
  for (let index = 0; index < (count & ~NX_IR_FLAGGED); index += 1) {
    const slot = entry[position]!;
    const target = slot === NX_IR_NONE ? undefined : ([slot, entry[position + 1]!] as const);
    const length = entry[position + 2]!;
    const path = Array.from(entry.subarray(position + 3, position + 3 + length));
    const value = entry[position + 3 + length]!;
    position += 4 + length;
    let formula = false;
    if (flagged) {
      formula = entry[position]! !== 0;
      position += 1;
    }
    overrides.push({ target, path, value, formula });
  }
  return { overrides, next: position };
}

/**
 * The overrides of an `envProvide` or `envUpdate` node, from cell `at`, evaluated in order
 * outside it: a formula captured, a bundle evaluated to its entries.
 */
function evalEnvironmentOverrides(
  context: EvalContext,
  nodeIndex: number,
  entry: Uint32Array,
  at: number,
): { evaluated: EvaluatedEntry[]; next: number } {
  const { overrides, next } = readOverrideCells(entry, at);
  return { evaluated: evalOverrideCells(context, nodeIndex, overrides), next };
}

/** The overrides and the body of an `envProvide` node. */
export function provideCells(entry: Uint32Array): { overrides: readonly OverrideCells[]; body: number } {
  const { overrides, next } = readOverrideCells(entry, 1);
  return { overrides, body: entry[next]! };
}

/** The `$env` entry one override of an `envProvide` node gives, evaluated outside the node. */
export function overrideEntry(context: EvalContext, nodeIndex: number, override: OverrideCells): NxCanonicalValue {
  const value = environmentEntryValues(evalOverrideCells(context, nodeIndex, [override]), true).pop();
  if (value === undefined) {
    fail("nx-ir-malformed", "An override gave no entry.", context, nodeIndex);
  }
  return value;
}

function evalOverrideCells(context: EvalContext, nodeIndex: number, overrides: readonly OverrideCells[]): EvaluatedEntry[] {
  const image = context.linked.module.artifact;
  const evaluated: EvaluatedEntry[] = [];
  for (const override of overrides) {
    if (override.target === undefined) {
      const items = bundleItems(context, nodeIndex, evalNode(override.value, context));
      const entries: EvaluatedOverride[] = [];
      bundleEntriesOf(context, nodeIndex, items, environmentIndex(context.program), entries);
      evaluated.push({ bundle: entries, items });
      continue;
    }
    const target = environmentTarget(context, nodeIndex, override.target[0], image.string(override.target[1]));
    const path = override.path.map((field) => image.string(field));
    const source: EnvironmentSource = override.formula
      ? { formula: captureEnvironmentFormula(context, nodeIndex, override.value) }
      : { value: evalNode(override.value, context) };
    evaluated.push({ set: { target, path, source } });
  }
  return evaluated;
}

/**
 * An `envProvide` node: the overrides evaluated outside, the body inside them, and the overrides
 * added to every component descriptor the result reaches.
 */
export function evalEnvironmentProvide(context: EvalContext, nodeIndex: number, entry: Uint32Array): NxCanonicalValue {
  const { evaluated, next } = evalEnvironmentOverrides(context, nodeIndex, entry, 1);
  const entries = environmentEntryValues(evaluated, true);
  const state = context.evaluation.env;
  const layers = state.layers;
  const depth = layers.length;
  state.provided.push({ own: entries, whole: false });
  for (const item of evaluated) {
    if ("set" in item) {
      pushEnvironmentLayer(state, { set: true, key: item.set.target.key, path: item.set.path, source: item.set.source, bundle: false });
    } else {
      for (const { target, path, source } of item.bundle) {
        pushEnvironmentLayer(state, { set: true, key: target.key, path, source, bundle: true });
      }
    }
  }
  let result: NxCanonicalValue;
  try {
    result = evalNode(entry[next]!, context);
  } finally {
    layers.length = depth;
    state.provided.pop();
  }
  return stampEnvironment(context, nodeIndex, result, entries, environmentIndex(context.program));
}

/** An `envUpdate` node: the base's entries, then the overrides, evaluated, as one bundle value. */
export function evalEnvironmentBundle(context: EvalContext, nodeIndex: number, entry: Uint32Array): NxCanonicalValue {
  const { next } = readOverrideCells(entry, 1);
  const entries: NxCanonicalValue[] = [];
  if (next < entry.length) {
    entries.push(...bundleItems(context, nodeIndex, evalNode(entry[next]!, context)));
  }
  const { evaluated } = evalEnvironmentOverrides(context, nodeIndex, entry, 1);
  entries.push(...environmentEntryValues(evaluated, false));
  return originated({ $type: bundleTypeName, [bundleEntriesField]: entries }, context, nodeIndex);
}

/**
 * The `$env` or `$entries` entries for evaluated overrides. In `$env` a bundle is one `{bundle}`
 * entry; in a bundle's `$entries` its entries take its place.
 */
function environmentEntryValues(evaluated: readonly EvaluatedEntry[], nest: boolean): NxCanonicalValue[] {
  const out: NxCanonicalValue[] = [];
  for (const item of evaluated) {
    if ("set" in item) {
      const { target, path, source } = item.set;
      out.push(
        "value" in source
          ? { value: target.key, path: [...path], to: source.value }
          : { value: target.key, path: [...path], formula: source.formula.data },
      );
    } else if (nest) {
      out.push({ bundle: [...item.items] });
    } else {
      out.push(...item.items);
    }
  }
  return out;
}

/**
 * `value` with `entries` in front of the `$env` of every component descriptor it reaches, walking
 * sequences and the fields of every other record. Each descriptor costs one operation.
 */
export function stampEnvironment(
  context: EvalContext,
  nodeIndex: number,
  value: NxCanonicalValue,
  entries: readonly NxCanonicalValue[],
  index: EnvironmentIndex,
): NxCanonicalValue {
  if (entries.length === 0) {
    return value;
  }
  if (Array.isArray(value)) {
    return value.map((item) => stampEnvironment(context, nodeIndex, item, entries, index));
  }
  if (value instanceof NxFragment) {
    // The walk stops at a fragment: the overrides go in front of any already on it, and become
    // layers of the instance when it is placed.
    return value.with({ stamps: [...entries, ...value.stamps] }).value;
  }
  if (!isObject(value) || Object.getPrototypeOf(value) !== Object.prototype || isActionHandler(value)) {
    return value;
  }
  const type = value.$type;
  // A markup formula is stamped as a descriptor is: its run applies the entries.
  if (typeof type === "string" && (type === contentTypeName || index.componentNames.has(type))) {
    charge(context, nodeIndex, 1);
    const existing = value[environmentField];
    const carried = Array.isArray(existing) ? [...entries, ...existing] : [...entries];
    return carryOrigin({ ...value, [environmentField]: carried }, value, context.evaluation);
  }
  const output: Record<string, NxCanonicalValue> = {};
  for (const [key, field] of Object.entries(value)) {
    output[key] = stampEnvironment(context, nodeIndex, field, entries, index);
  }
  return carryOrigin(output, value, context.evaluation);
}
