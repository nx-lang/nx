/**
 * The environment: declarations, layers, overrides, formulas and provide scopes.
 */
import { NxIrImage, PreparedDeclaration, PreparedProvide, PreparedType } from "./image.js";
import { LinkedModule, NxPreparedProgram } from "./link.js";
import { NxCanonicalValue, NxHostRecord, NxHostValue } from "./host.js";
import { EvalContext, Evaluation } from "./evaluate.js";
/** The reserved field of a component descriptor that carries the overrides around it. */
export declare const environmentField = "$env";
/**
 * One entry a component descriptor's `$env` carries, outermost first: an override's value, a
 * formula computed where the value is read, or the entries of a bundle applied by
 * `provide env with`.
 */
export type NxEnvironmentEntry = {
    /** The environment value: its module identity and name, `identity::name`. */
    readonly value: string;
    /** The field path the override sets; empty for the whole value. */
    readonly path: readonly string[];
    /** The value it sets. */
    readonly to: NxHostValue;
} | {
    readonly value: string;
    readonly path: readonly string[];
    /**
     * `{module, declaration, node, fingerprint, locals}`. Only its shape is checked when it is
     * entered; a formula of another build is refused at the read that evaluates it.
     */
    readonly formula: NxHostValue;
} | {
    readonly bundle: readonly NxEnvironmentEntry[];
};
/**
 * The environment a call runs in: the root values a host gives, then the overrides of each
 * component descriptor down to an instance. Immutable: {@link NxEnvironment.enter} answers a new
 * one. Make one with {@link environment}.
 */
export declare class NxEnvironment {
    /** The root values, by the names the host gave them. */
    readonly roots: readonly (readonly [string, NxHostValue])[];
    /** The overrides entered, outermost first. */
    readonly entries: readonly NxEnvironmentEntry[];
    /** @internal Use {@link environment}. */
    constructor(roots: readonly (readonly [string, NxHostValue])[], entries: readonly NxEnvironmentEntry[]);
    /**
     * This environment extended with the overrides a component descriptor's `$env` carries, inside
     * the ones it holds: the environment to initialize, render or dispatch the descriptor's
     * component in. A descriptor without `$env` answers this environment. A malformed `$env` is
     * refused with `nx-ir-boundary-type`. The values are checked when a call is given the result.
     */
    enter(descriptor: NxHostValue): NxEnvironment;
}
/** The environment with no root values, which a call given none runs in. */
export declare const rootEnvironment: NxEnvironment;
/**
 * An environment of root values, named as the program's environment values are: `colorMode`
 * when exactly one module of the program declares one of that name, and `identity::colorMode`
 * always. Each value is checked against its declared type when a call is given the environment;
 * an unknown name fails it with `nx-ir-environment-name`.
 */
export declare function environment(values?: NxHostRecord): NxEnvironment;
/** Props without the reserved `$env` field, which is not a prop: a host may pass a descriptor's fields as they are. */
export declare function withoutEnvironment(props: Record<string, NxCanonicalValue>): Record<string, NxCanonicalValue>;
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
    readonly provides: {
        readonly linked: LinkedModule;
        readonly declaration: PreparedDeclaration;
        readonly list: readonly PreparedProvide[];
    } | undefined;
    /** The value nodes of each module's formula overrides, the only nodes a formula may name. */
    readonly formulas: ReadonlyMap<LinkedModule, ReadonlySet<number>>;
    /** Whether any module can make markup formulas: without one, nothing is placed or settled. */
    readonly hasContent: boolean;
}
/** The program's environment index, built on first use. */
export declare function environmentIndex(program: NxPreparedProgram): EnvironmentIndex;
/** The declaration a host names a root value by: a qualified name, or a simple name exactly one environment value has. */
export declare function environmentByHostName(index: EnvironmentIndex, name: string): EnvironmentDeclaration;
/**
 * Where a read of a value continues while one of that value's sources is evaluated: the sources
 * after the one being evaluated.
 */
type EnvironmentBelow = 
/** The layers beneath this position, then the root value, the provides and the default. */
{
    readonly layer: number;
}
/** The entry module's provides before this index, then the default. */
 | {
    readonly provide: number;
}
/** Nothing: the default is being evaluated, so a read of the value is a cycle. */
 | {
    readonly exhausted: true;
};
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
type EnvironmentSource = {
    readonly value: NxCanonicalValue;
} | {
    readonly formula: EnvironmentFormula;
};
/** One layer of the environment stack: an override, or a cap while a source of `key` is evaluated. */
type EnvironmentLayer = EnvironmentLayerContent & {
    /** The layer's identity: a number no other layer of the call has, given when it is pushed. */
    readonly id: number;
};
/** What a layer is, before it is pushed. */
export type EnvironmentLayerContent = {
    readonly set: true;
    readonly key: string;
    readonly path: readonly string[];
    readonly source: EnvironmentSource;
    /** An entry of a bundle, whose update-record value patches the value rather than replacing it. */
    readonly bundle: boolean;
}
/** While a source of `key` is evaluated, a read of `key` sees only the sources `below` gives. */
 | {
    readonly set: false;
    readonly key: string;
    readonly below: EnvironmentBelow;
};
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
{
    readonly kind: "root";
    readonly key: string;
    readonly edges: readonly number[];
}
/** A kept result used directly, by its variant: a top-level value. */
 | {
    readonly kind: "edge";
    readonly id: number;
}
/** A read a layer of the place sets, with the value found beneath the call's own layers and the values its lookup read. */
 | {
    readonly kind: "override";
    readonly key: string;
    readonly value: NxCanonicalValue;
    readonly lookup: readonly string[];
}
/** A read a layer of the place sets, a source of which was evaluated under a layer the call pushed itself. */
 | {
    readonly kind: "unchecked";
    readonly key: string;
}
/** The overrides written around the use, which a fragment or a handler in the result captured. */
 | {
    readonly kind: "around";
    readonly value: readonly NxCanonicalValue[];
}
/** The environment the result's data was made in. */
 | {
    readonly kind: "place";
    readonly value: readonly NxCanonicalValue[];
};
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
/** A new track of kind `kind`, with nothing read. */
export declare function newTrack(kind: TrackKind): EnvironmentTrack;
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
export declare function addInput(track: EnvironmentTrack, input: KeptInput): void;
/**
 * Adds a use of a derived result to the track that encloses it: its variant as an edge or, for a
 * result that was not kept, its direct inputs; the lowest layer the call pushed that it met; and
 * the values it read.
 */
export declare function addUse(state: EnvironmentState, use: TrackedUse | undefined): void;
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
export declare function newEnvironmentState(): EnvironmentState;
/** The overrides a handler made now captures: the list on top of `provided`. Capturing costs nothing. */
export declare function capturedOverrides(state: EnvironmentState): readonly NxCanonicalValue[];
/**
 * Runs `work` with a handler's captured overrides inside the environment of the call, as the
 * overrides of `envProvide` nodes around it would be: the call's own layers, each with an identity
 * of its own, a bundle's entries one layer each. Applying them costs nothing, and a value is not
 * checked against its type again.
 */
export declare function withCapturedOverrides<T>(context: EvalContext, nodeIndex: number, captured: readonly NxCanonicalValue[] | undefined, work: () => T): T;
/**
 * Runs `work` as a markup formula's run: its stamps, `$env` entries outermost first, are layers for
 * the run's reads, as the overrides of `envProvide` nodes around it would be, and `around` is the
 * whole list a handler made during the run captures. Applying them costs nothing.
 */
export declare function withRunEnvironment<T>(context: EvalContext, nodeIndex: number, stamps: readonly NxCanonicalValue[], around: readonly NxCanonicalValue[], work: () => T): T;
/**
 * Runs `work` in the environment `environment` names and no other: the host's layers, then the
 * entries of `environment`, a list of `$env` entries, outermost first. The layers of the provides
 * being evaluated around the call are set aside for the length of it, and a handler made by `work`
 * captures `around`, then the provides `work` evaluates around it, and nothing of `environment`.
 * The template engine runs each computation this way, in the environment of its place.
 */
export declare function inEnvironment<T>(context: EvalContext, nodeIndex: number, environment: readonly NxCanonicalValue[], around: readonly NxCanonicalValue[], work: (context: EvalContext) => T): T;
/** Whether a layer of the place, below the call's own, sets `key` wholly or at a path. */
export declare function placeSets(state: EnvironmentState, key: string): boolean;
/** Whether a layer the call pushed itself, below `start`, sets or caps one of `keys`. */
export declare function pushedTouches(state: EnvironmentState, keys: Iterable<string>, start: number): boolean;
/** The value of the environment value with key `key` where the evaluation stands. */
export declare function environmentValueOf(context: EvalContext, key: string): NxCanonicalValue;
/** Pushes `layer`, giving it the next identity of the call. */
export declare function pushEnvironmentLayer(state: EnvironmentState, layer: EnvironmentLayerContent): void;
/**
 * What a derived result the engine may keep is, so that it can be evaluated again where no use of
 * it is being evaluated: a top-level value, an environment value's default, or an entry-module
 * provide's value, evaluated for the value `key` names. A formula has none: it is evaluated where
 * its layer is read.
 */
export type DerivedSource = {
    readonly kind: "value";
    readonly linked: LinkedModule;
    readonly declaration: PreparedDeclaration;
} | {
    readonly kind: "default";
    readonly target: EnvironmentDeclaration;
} | {
    readonly kind: "provide";
    readonly position: number;
    readonly key: string;
};
/**
 * `key`'s kept result when every value it read has the same token here, or else `work` evaluated,
 * kept and returned. A reused result's reads are added to every derived evaluation under way, with
 * their tokens computed again over the layers below where each began. A failure ends the call, so
 * it is never kept. This is the rule the Rust runtime follows, so both make the same decisions.
 */
export declare function derivedResult(evaluation: Evaluation, key: unknown, source: DerivedSource | undefined, work: () => NxCanonicalValue): NxCanonicalValue;
/**
 * Enters variant `variant` of the engine's kept results into the call's own reuse as the result of
 * `key`, as if it had been evaluated at the call's start: its reads, `leaves`, with the tokens they
 * have at a use that begins at `start`, noted in every derived evaluation under way, and the use
 * added to what tracks it. With `hold` false the call's own reuse does not keep it.
 */
export declare function enterKept(evaluation: Evaluation, key: unknown, start: number, value: NxCanonicalValue, variant: number, leaves: ReadonlySet<string>, hold: boolean): void;
/** The engine's variant the call's last result of `key` is, when it is one. */
export declare function resolvedVariant(state: EnvironmentState, key: unknown): number | undefined;
/**
 * Derived result `key`, which `source` describes, where the evaluation stands and at call depth
 * `depth`: reused, taken from the engine's kept results, or evaluated afresh. A top-level value or
 * a default is checked against its type; an entry-module provide's value, or a bundle provide's
 * bundle, is evaluated under the cap of the value it is evaluated for.
 */
export declare function derivedOf(program: NxPreparedProgram, evaluation: Evaluation, key: unknown, source: DerivedSource, depth: number): NxCanonicalValue;
/** An evaluated override: the declaration it sets, the field path inside the value, and what it sets. */
export interface EvaluatedOverride {
    readonly target: EnvironmentDeclaration;
    readonly path: readonly string[];
    readonly source: EnvironmentSource;
}
/**
 * Resolves and checks the environment a call was given, before anything is evaluated. A root
 * value of an unknown name, or of the wrong type, fails the call. A formula is checked only for
 * its shape here, and refused at the read that evaluates it if it is not one of the program's.
 */
export declare function beginEnvironment(program: NxPreparedProgram, evaluation: Evaluation): void;
export declare function evalEnvironmentRead(context: EvalContext, nodeIndex: number, entry: Uint32Array): NxCanonicalValue;
/** The nodes an image node names, by walking its layout. */
export declare function nodeChildren(image: NxIrImage, index: number): number[];
/** The slots node `root` of `linked` and the nodes beneath it read, with their names. */
export declare function slotsRead(linked: LinkedModule, root: number): (readonly [number, string])[];
export declare function bundleEntriesOf(context: EvalContext, nodeIndex: number, items: readonly NxCanonicalValue[], index: EnvironmentIndex, out: EvaluatedOverride[]): void;
/** The overrides of an `envProvide` or `envUpdate` node, as the image holds them, from cell `at`. */
export interface OverrideCells {
    /** The target's slot and name string, or `undefined` for a bundle. */
    readonly target: readonly [number, number] | undefined;
    readonly path: readonly number[];
    readonly value: number;
    readonly formula: boolean;
}
/** The overrides and the body of an `envProvide` node. */
export declare function provideCells(entry: Uint32Array): {
    overrides: readonly OverrideCells[];
    body: number;
};
/** The `$env` entry one override of an `envProvide` node gives, evaluated outside the node. */
export declare function overrideEntry(context: EvalContext, nodeIndex: number, override: OverrideCells): NxCanonicalValue;
/**
 * An `envProvide` node: the overrides evaluated outside, the body inside them, and the overrides
 * added to every component descriptor the result reaches.
 */
export declare function evalEnvironmentProvide(context: EvalContext, nodeIndex: number, entry: Uint32Array): NxCanonicalValue;
/** An `envUpdate` node: the base's entries, then the overrides, evaluated, as one bundle value. */
export declare function evalEnvironmentBundle(context: EvalContext, nodeIndex: number, entry: Uint32Array): NxCanonicalValue;
/**
 * `value` with `entries` in front of the `$env` of every component descriptor it reaches, walking
 * sequences and the fields of every other record. Each descriptor costs one operation.
 */
export declare function stampEnvironment(context: EvalContext, nodeIndex: number, value: NxCanonicalValue, entries: readonly NxCanonicalValue[], index: EnvironmentIndex): NxCanonicalValue;
export {};
