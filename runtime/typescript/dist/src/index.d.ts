/**
 * The NX IR runtime: prepares schema 5 images, links them by name, and evaluates them.
 *
 * An image carries one module as flat tables of 32-bit cells over one string blob, and the runtime
 * reads it in place. `prepareNxIrModule` validates every section, offset and index of the image and
 * indexes the module's declarations by name; `linkNxIrProgram` resolves the modules the entry names
 * through a host resolver and checks versions and referenced declarations eagerly; every
 * evaluation API then takes the linked program. A prepared module is never copied by linking, so
 * one prepared catalog serves any number of programs.
 */
import { NX_PRELUDE_VERSION } from "./prelude-image.js";
/**
 * The channels of an `@nx/color` `Color` as an sRGB screen shows it, for a host that draws in sRGB.
 *
 * Takes a `Color` value as the runtime hands it to a host (a `Color.srgb`, `Color.displayP3`,
 * `Color.oklab` or `Color.oklch` record) and returns `[red, green, blue, alpha]`, each in `[0, 1]`.
 * A color outside sRGB is mapped into it with the CSS Color 4 gamut-mapping algorithm, and every
 * channel is rounded to float32, exactly as NX graphics and the Rust runtime's
 * `nx_value::color::srgb_channels` do. Throws an `Error` whose `code` is `color-invalid-channel`
 * for anything that is not a valid `Color`.
 */
export declare function colorToSrgb(value: unknown): [number, number, number, number];
export declare const NX_IR_SCHEMA_VERSION = 6;
export declare const NX_IR_RUNTIME_ABI = "nx-ir-runtime-v2";
export declare const NX_IR_REQUIRED_FEATURE_CONDITIONAL_PROPERTIES_V1 = "conditional-properties-v1";
export declare const NX_IR_REQUIRED_FEATURE_STANDARD_MATH_V1 = "standard-math-v1";
export declare const NX_IR_REQUIRED_FEATURE_UPDATE_RECORDS_V1 = "update-records-v1";
export declare const NX_IR_REQUIRED_FEATURE_PROPERTY_UNIONS_V1 = "property-unions-v1";
export declare const NX_IR_REQUIRED_FEATURE_UPDATE_INTRINSICS_V1 = "update-intrinsics-v1";
export declare const NX_IR_REQUIRED_FEATURE_ACTION_HANDLERS_V1 = "action-handlers-v1";
/** Function types, function references as values, and calls of function-typed values by name. */
export declare const NX_IR_REQUIRED_FEATURE_FUNCTION_VALUES_V1 = "function-values-v1";
/** The function reference type, `<function ... />: R`: the `anyFunction` type kind. */
export declare const NX_IR_REQUIRED_FEATURE_FUNCTION_REFERENCE_TYPE_V1 = "function-reference-type-v1";
/** Iteration over a range: the `forRange` node. Building a range needs no feature. */
export declare const NX_IR_REQUIRED_FEATURE_RANGES_V1 = "ranges-v1";
/**
 * A loop's key: the trailing node of a `for` or `forRange`. This runtime validates the key and walks
 * it as a child, and evaluates a loop only for its value, which the key does not change.
 */
export declare const NX_IR_REQUIRED_FEATURE_KEYS_V1 = "keys-v1";
/**
 * The presence operators — `exists`, `optionalMember` and `coalesce` nodes — and the `{}` match
 * pattern. A `seq` type alone needs no feature: it is a type kind, not a node.
 */
export declare const NX_IR_REQUIRED_FEATURE_OCCURRENCE_V1 = "occurrence-v1";
/**
 * Value constraints: the `constrained` type kind, the `check` node and the `interval` pattern.
 */
export declare const NX_IR_REQUIRED_FEATURE_CONSTRAINTS_V1 = "constraints-v1";
/**
 * Environment values: the `environment` and `provides` declaration kinds and the `envRead`,
 * `envProvide` and `envUpdate` nodes.
 */
export declare const NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V1 = "environment-v1";
/**
 * Environment formulas: an override flagged as a formula, a bundle override in an `envProvide`,
 * and an `envUpdate` with a base.
 */
export declare const NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V2 = "environment-v2";
/**
 * Action handlers that read the environment: a handler node with the environment flag, which
 * captures the overrides of the provides around it.
 */
export declare const NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V3 = "environment-v3";
/**
 * Markup formulas: the `envContent` node, markup captured where it is written and run where its
 * value is placed.
 */
export declare const NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V4 = "environment-v4";
/**
 * A record declaration's key fields: a trailing list of field indexes, the type's key clause. This
 * runtime validates the list and keys nothing by it.
 */
export declare const NX_IR_REQUIRED_FEATURE_RECORD_KEYS_V1 = "record-keys-v1";
/** The reserved identity of the NX prelude, the module every NX module sees without an import. */
export declare const NX_PRELUDE_MODULE_IDENTITY = "@nx/prelude.nx";
/**
 * The prelude contract this release carries, which is what a module table that lists the prelude
 * records for it.
 *
 * <para>It names the prelude's declarations rather than its text, so it is unchanged by an edit
 * that changes no declaration. Linking compares it like any other module's version, which is how a
 * package whose built-in prelude is a different contract from the one an image was compiled against
 * is caught at the link rather than at evaluation.</para>
 */
export { NX_PRELUDE_VERSION };
/** The cell value that spells an absent optional operand. */
export declare const NX_IR_NONE = 4294967295;
/** The tables whose entries are cells. */
export type NxIrTable = "types" | "constants" | "nodes" | "declarations";
export interface NxIrModuleEntry {
    readonly identity: string;
    readonly version: string;
    readonly fingerprint: string;
}
/**
 * An opened image. The tables are typed-array views over the bytes the host handed in; a string is
 * decoded the first time it is named and remembered.
 *
 * <para>`open` establishes that every section, offset array and string range lies inside the image
 * and that the string blob is UTF-8. The table entries are checked against their layouts by the
 * reader that prepares the module; after that, every index an entry holds is in range.</para>
 */
export declare class NxIrImage {
    #private;
    readonly schemaVersion: number;
    readonly runtimeAbi: string;
    readonly requiredFeatures: readonly string[];
    /** Slot `0` is the image's own module. */
    readonly modules: readonly NxIrModuleEntry[];
    readonly functionEntrypoints: Uint32Array;
    readonly componentEntrypoints: Uint32Array;
    private constructor();
    /**
     * Opens an image, reporting what is wrong with it as diagnostics. A view whose byte offset is
     * not a multiple of four is copied first, since the tables are read as 32-bit cells.
     */
    static open(input: Uint8Array | ArrayBuffer, diagnostics: NxIrDiagnostic[]): NxIrImage | undefined;
    /** The number of strings in the string table. */
    get stringCount(): number;
    /** String `index`, decoded on first use. The index must be inside the table. */
    string(index: number): string;
    /** The number of entries in `table`. */
    entryCount(table: NxIrTable): number;
    /** Entry `index` of `table`, kind cell first, as a view over the pool. The index must be inside the table. */
    entry(table: NxIrTable, index: number): Uint32Array;
    /** Whether the image carries its debug section. */
    get hasDebug(): boolean;
    /** The module's source text, when the debug section is present. */
    get source(): string | undefined;
    /** The byte span of declaration `index` in the source, when the debug section records one. */
    declarationSpan(index: number): readonly [number, number] | undefined;
    /** The byte span of node `index` in the source, when the debug section records one. */
    nodeSpan(index: number): readonly [number, number] | undefined;
}
/**
 * The kind numbers of schema 5, as `docs/nx-ir-format.md` assigns them. Kind `0`, the `null`
 * node, was retired with schema 5: the language has no null value, so a reader reports the kind
 * as malformed rather than evaluating it.
 */
export declare const nodeKinds: {
    readonly bool: 1;
    readonly string: 2;
    readonly number: 3;
    readonly slot: 4;
    readonly reference: 5;
    readonly binary: 6;
    readonly unary: 7;
    readonly call: 8;
    readonly intrinsic: 9;
    readonly standardMath: 26;
    readonly standardColor: 27;
    readonly if: 10;
    readonly ifIs: 11;
    readonly array: 12;
    readonly for: 13;
    readonly member: 14;
    readonly record: 15;
    readonly unionCase: 16;
    readonly element: 17;
    readonly component: 18;
    readonly actionHandler: 19;
    readonly text: 20;
    readonly namedCall: 21;
    readonly forRange: 22;
    /** `x?`: `[23, operand]`, true when the operand holds at least one item. */
    readonly exists: 23;
    /** `x?.m`: `[24, receiver, str]`, the empty value when the receiver is empty and `x.m` otherwise. */
    readonly optionalMember: 24;
    /** `x ?? y`: `[25, left, right]`, the left operand when it holds an item and the right one otherwise. */
    readonly coalesce: 25;
    /** `[28, operand, type, site]`: the operand's value once every item of it lies in the type's interval. */
    readonly check: 28;
    /** `[29, type]`: a pattern-list entry that matches a scrutinee in the type's interval. */
    readonly interval: 29;
    /** `env.name`: `[30, ref]`, the environment value the reference names at the read. */
    readonly envRead: 30;
    /** `provide overrides { body }`: `[31, overrides, body]`. */
    readonly envProvide: 31;
    /** `<env.Update … />`: `[32, overrides, base?]`, the base's entries and the overrides as one bundle value. */
    readonly envUpdate: 32;
    /** A markup formula: `[33, body]`, the `element` or `component` body run where its value is placed. */
    readonly envContent: 33;
};
/**
 * The type kinds. `2` (`array`) and `3` (`nullable`) were retired with schema 5, replaced by
 * `seq`, and stay assigned so no later kind reuses them; a reader reports either as malformed.
 */
export declare const typeKinds: {
    readonly primitive: 0;
    readonly nominal: 1;
    readonly function: 4;
    readonly seq: 5;
    readonly anyFunction: 6;
    readonly constrained: 7;
};
/**
 * The bits of a `seq` type's occurrence cell: whether the type admits no value and whether it
 * admits more than one. `?` is `1`, `+` is `2` and `*` is `3`; exactly one is never a `seq`.
 */
export declare const occurrenceFlags: {
    readonly empty: 1;
    readonly many: 2;
};
export declare const constantKinds: {
    readonly int: 0;
    readonly bigint: 1;
    readonly float: 2;
};
export declare const declarationKinds: {
    readonly function: 0;
    readonly value: 1;
    readonly record: 2;
    readonly component: 3;
    readonly union: 4;
    readonly typeAlias: 5;
    /** `env.name`: `[6, name, default, type]`. */
    readonly environment: 6;
    /** The entry module's top-level provides: `[7, "$provides", provides]`. */
    readonly provides: 7;
};
export type NxDiagnosticSeverity = "error" | "warning" | "info" | "hint";
export interface NxIrSourceSpan {
    /** The identity of the module whose source the span indexes. */
    readonly identity: string;
    readonly start: number;
    readonly end: number;
}
export interface NxIrDiagnostic {
    readonly severity: NxDiagnosticSeverity;
    readonly code: string;
    readonly message: string;
    /** The span of the expression, when the artifact carries a debug section. */
    readonly source?: NxIrSourceSpan;
    /** The declaration the expression belongs to, as `identity::name`, when it is known. */
    readonly declaration?: string;
    /**
     * The limit that was reached. Every `nx-ir-resource-limit` diagnostic carries one, and no other
     * does, so a host tells an exhausted budget from runaway recursion without reading the message.
     */
    readonly limit?: NxIrLimit;
    /**
     * The parameter whose argument the failure is in, by its declared name. It is present when
     * `callFunction` or `evaluateFunction` refuses a value the host passed for one parameter (a
     * value that does not fit the parameter's type, at any depth, or a `Function` record in it that
     * names no function) and when a required parameter was given nothing. Nothing else carries it:
     * not a failure a default raises, a resource limit, a failure in the function's body or result,
     * or a failure of another entry point.
     */
    readonly argument?: string;
}
/**
 * A limit an evaluation reached. `name` is `maxOperations`, `maxInputSize`, `maxCallDepth` or
 * `maxRangeLength` for the limits a host sets, `maxExpressionNesting` for the fixed bound on
 * nesting, or `engine` for a limit of the JavaScript engine, which has no value and depends on
 * where the runtime runs. The Rust runtime reports the same names for the limits the two share.
 */
export interface NxIrLimit {
    readonly name: string;
    readonly value?: number;
}
export type NxResult<T> = {
    readonly ok: true;
    readonly value: T;
} | {
    readonly ok: false;
    readonly diagnostics: readonly NxIrDiagnostic[];
};
/**
 * A canonical value in its JavaScript form, which `docs/nx-ir-format.md` (*Host values*) defines:
 * what a host passes to an evaluation API and gets back, held in plain JavaScript data. A host
 * that computed a value passes it as it is, as one that read it from JSON does; nothing is
 * encoded on the way. A record is a plain object and a sequence is an array. Anything else
 * JavaScript can hold, an instance of a class, a `Date`, a `Map`, a typed array, a function, is
 * refused where it is passed. A host may also set a member to `undefined` to leave it out, which
 * {@link NxHostValue}, the type the evaluation APIs take, admits; a value the runtime returns
 * has no such member.
 *
 * <para>The empty value — an absent optional, an untaken branch, an empty `for` — is the empty
 * array, and the runtime never holds `null` as an NX value. `null` is here for the host boundary
 * only: it is read as the empty value wherever the site admits zero, and it is written for a
 * cleared field of an update record, which is the one place canonical JSON spells `null`.</para>
 */
export type NxCanonicalValue = null | boolean | number | string | readonly NxCanonicalValue[] | {
    readonly [key: string]: NxCanonicalValue;
};
/**
 * A canonical value as a host passes one: an {@link NxCanonicalValue} in which a member of a plain
 * object may be `undefined`, which is a member left out. Every evaluation API takes its input at
 * this type and returns an `NxCanonicalValue`, which has no such member, so a value the runtime
 * returned is one a host can pass back.
 */
export type NxHostValue = null | boolean | number | string | readonly NxHostValue[] | {
    readonly [key: string]: NxHostValue | undefined;
};
/** Named host values as a host passes them: props, a state, a state patch or arguments by name. */
export type NxHostRecord = {
    readonly [key: string]: NxHostValue | undefined;
};
export declare class NxIrRuntimeError extends Error {
    readonly diagnostics: readonly NxIrDiagnostic[];
    constructor(diagnostics: readonly NxIrDiagnostic[]);
}
/**
 * A type as the image spells it. A `seq` carries an occurrence over an exactly-one item type:
 * `?` is `mayBeEmpty` alone, `+` is `mayBeMany` alone and `*` is both. An item type is never a
 * `seq`, so an exactly-one type is any of the other three.
 */
export type PreparedType = {
    readonly kind: "primitive";
    readonly name: string;
} | {
    readonly kind: "nominal";
    readonly slot: number;
    readonly name: string;
} | {
    readonly kind: "seq";
    readonly item: PreparedType;
    readonly mayBeEmpty: boolean;
    readonly mayBeMany: boolean;
} | {
    readonly kind: "function";
    readonly params: readonly PreparedParam[];
    readonly result: PreparedType;
}
/** A function type whose parameters are not stated, `<function ... />: R`. */
 | {
    readonly kind: "anyFunction";
    readonly result: PreparedType;
}
/** A numeric primitive narrowed to an interval. Everywhere but a check it behaves as its base. */
 | {
    readonly kind: "constrained";
    readonly base: string;
    readonly interval: Interval;
};
/** The values a constrained type admits, compared at its base. An `undefined` end is open. */
export interface Interval {
    readonly low?: number;
    readonly high?: number;
    readonly lowExclusive: boolean;
    readonly highExclusive: boolean;
    /** Whether the base is an integer type, which is how the bounds are spelled. */
    readonly integer: boolean;
    /** Whether the base is `float32`, whose bounds are spelled with the shortest `float32` digits. */
    readonly float32: boolean;
}
export interface NxIrReference {
    readonly slot: number;
    readonly name: string;
}
export interface PreparedField {
    readonly name: string;
    readonly ty: PreparedType;
    /** Node index of the default, or `-1`. */
    readonly default: number;
    readonly isContent: boolean;
    readonly isRequired: boolean;
}
export interface PreparedParam {
    readonly name: string;
    /** The parameter's read type: `T?` for one declared `p?:T`. */
    readonly ty: PreparedType;
    readonly isContent: boolean;
    /** Whether the parameter carries the `?` mark, so a call may leave it out. */
    readonly isOptional: boolean;
}
/** A parameter of a function declaration, which, unlike one of a function type, may have a default. */
export interface PreparedDeclaredParam extends PreparedParam {
    /**
     * The node the function evaluates for the parameter when a call leaves it out, reading the
     * parameters before it through their slots, or `-1` when it has no default.
     */
    readonly default: number;
}
export interface PreparedUnionCase {
    readonly name: string;
    readonly fields: readonly PreparedField[];
    readonly isConstant: boolean;
}
/** One action a component emits: the local name a parent binds as `on<Name>`, and its record. */
export interface PreparedEmit {
    readonly name: string;
    readonly action: NxIrReference;
}
export type PreparedDeclarationKind = {
    readonly tag: "function";
    readonly params: readonly PreparedDeclaredParam[];
    readonly body: number;
    /** The declared result type the body's value is normalized to, when the source declares one. */
    readonly result: PreparedType | undefined;
    /** The result type, declared or inferred, is a standalone `T?`. */
    readonly isOptionalResult: boolean;
} | {
    readonly tag: "value";
    readonly value: number;
    /** The declared type the value is normalized to, when the source declares one. */
    readonly ty: PreparedType | undefined;
} | {
    readonly tag: "record";
    readonly fields: readonly PreparedField[];
    readonly bases: readonly NxIrReference[];
    readonly isAbstract: boolean;
    readonly updateTarget: NxIrReference | undefined;
} | {
    readonly tag: "component";
    readonly props: readonly PreparedField[];
    readonly state: readonly PreparedField[];
    /** Node index of the body, or `-1`. */
    readonly body: number;
    readonly isAbstract: boolean;
    readonly isExternal: boolean;
    /** The effective emits, inherited included, in declaration order. */
    readonly emits: readonly PreparedEmit[];
    /**
     * The component's `<Component>.State` record, when the image emits it. A handler result
     * whose update target is this record patches the component's state.
     */
    readonly stateRecord: NxIrReference | undefined;
} | {
    readonly tag: "union";
    readonly cases: readonly PreparedUnionCase[];
    readonly bases: readonly NxIrReference[];
    readonly propertyTarget: NxIrReference | undefined;
} | {
    readonly tag: "typeAlias";
} | {
    readonly tag: "environment";
    /** Node index of the default, evaluated at a read that reaches it unless the call reuses an earlier result. */
    readonly default: number;
    readonly ty: PreparedType;
} | {
    readonly tag: "provides";
    readonly provides: readonly PreparedProvide[];
};
/**
 * One top-level provide of a module: `provide env.name.path = value` with a target, and
 * `provide env with bundle` without one.
 */
export interface PreparedProvide {
    readonly target: NxIrReference | undefined;
    readonly path: readonly string[];
    /** Node index of the value. */
    readonly value: number;
}
export interface PreparedDeclaration {
    readonly index: number;
    readonly name: string;
    readonly module: NxPreparedModule;
    readonly kind: PreparedDeclarationKind;
}
/**
 * One artifact, validated and indexed. Linking never copies it, so a host prepares a large module
 * once and links any number of programs against it.
 */
export interface NxPreparedModule {
    readonly identity: string;
    readonly version: string;
    readonly fingerprint: string;
    /** The opened image the module is read from. */
    readonly artifact: NxIrImage;
    readonly declarations: readonly PreparedDeclaration[];
    readonly declarationsByName: ReadonlyMap<string, PreparedDeclaration>;
    readonly functionEntrypoints: ReadonlyMap<string, PreparedDeclaration>;
    readonly componentEntrypoints: ReadonlyMap<string, PreparedDeclaration>;
    /** The declaration names this module references in each other module of its table, by slot. */
    readonly externalReferences: ReadonlyMap<number, ReadonlySet<string>>;
    /**
     * Every constructible nominal shape this module declares, keyed by the `$type` a value of it
     * carries. Built once here rather than per link, so preparing a catalog is what costs and
     * linking a snippet against it does not.
     */
    readonly nominalShapeSkeletons: ReadonlyMap<string, readonly NominalShapeSkeleton[]>;
}
/** A prepared module inside one linked program, with its module table resolved. */
export interface LinkedModule {
    readonly module: NxPreparedModule;
    /** Slot `0` is the module itself. */
    readonly slots: readonly LinkedModule[];
}
/**
 * One record or union case of a single module, before any program links it.
 *
 * <para>This is what preparation indexes, so a module the size of a control catalog is walked once
 * however many programs link against it. Its `bases` are still the references the artifact carries,
 * `(slot, name)`; only a link knows which module a slot reaches, so only a link can turn them into
 * the declaration keys a `NominalShape` holds.</para>
 */
export interface NominalShapeSkeleton {
    /** The `$type` a value of this shape carries: a record's name, or `Union.case`. */
    readonly discriminator: string;
    /** The declaring declaration's own name, which is the record's or the union's. */
    readonly declarationName: string;
    readonly fields: readonly PreparedField[];
    readonly bases: readonly NxIrReference[];
    readonly isAbstract: boolean;
}
/**
 * One record or union case as it appears on the wire, in one linked program.
 *
 * `bases` holds declaration keys, `identity::name`, rather than names because that is the only
 * identity that survives separate modules: two records named `Card` are two types, and only the key
 * says which one a base-typed site meant.
 */
export interface NominalShape {
    /** The `$type` a value of this shape carries: a record's name, or `Union.case`. */
    readonly discriminator: string;
    readonly declaration: string;
    readonly fields: readonly PreparedField[];
    readonly bases: readonly string[];
    readonly isAbstract: boolean;
    /** Where the fields' types and defaults are read. */
    readonly linked: LinkedModule;
}
export interface NxPreparedProgram {
    readonly entry: LinkedModule;
    readonly modulesByIdentity: ReadonlyMap<string, LinkedModule>;
    readonly functionEntrypoints: ReadonlyMap<string, PreparedDeclaration>;
    readonly componentEntrypoints: ReadonlyMap<string, PreparedDeclaration>;
    /**
     * The constructible shapes of every linked module that a value's `$type` names. This answers
     * more than one shape when two modules each declare a record of one name; the caller decides
     * what to do about that rather than being handed a guess.
     *
     * <para>Resolved on the question rather than indexed at link time: a linked module already has
     * its own shapes indexed, so this reads one map per module instead of walking every declaration
     * of every module on every link.</para>
     */
    readonly nominalShapesFor: (discriminator: string) => readonly NominalShape[];
}
export interface NxLinkOptions {
    /** Supplies the prepared module of an identity the entry's module table names. */
    readonly resolve: (identity: string) => NxPreparedModule | undefined;
    /**
     * Whether to link a module whose version differs from the one the entry recorded, as long as
     * every declaration the entry references is present. Off by default.
     */
    readonly allowVersionMismatch?: boolean;
}
export interface NxRuntimeOptions {
    /** How deeply function calls may nest. 100 by default. */
    readonly maxCallDepth?: number;
    /**
     * The most integers one range may hold when a `forRange` iterates it. One million by default.
     *
     * <para>A range makes an enormous loop one token long, so the count is checked before the body
     * runs at all rather than discovered part-way through.</para>
     */
    readonly maxRangeLength?: number;
    /**
     * The most operations one call may cost, counted as `docs/nx-ir-format.md` defines an operation:
     * one per node evaluated, one per item placed in a sequence, and one per 64 UTF-16 code units of
     * a string a concatenation produces. Absent, the call is unlimited.
     *
     * <para>One budget covers one call of an evaluation function and everything it evaluates; for
     * `dispatchComponentActions`, every handler of the batch and the render after it. A host that
     * evaluates code it did not write should set it: the call depth and the range length bound
     * neither work nor allocation. A value that is not a non-negative safe integer is refused with
     * `nx-ir-options`.</para>
     */
    readonly maxOperations?: number;
    /**
     * The largest input one call may be given, measured as `docs/nx-ir-format.md` defines the input
     * size of a call and as {@link measureInputSize} measures one value: one for each value, and one
     * more for every 64 UTF-16 code units of a string, a type name and a field name. Absent, the
     * input is unlimited and nothing is measured.
     *
     * <para>It covers every value the host passes to one call: arguments, props, content, a state,
     * the entries of a batch and a state patch. An instance is not input. A call whose input is
     * larger fails with `nx-ir-resource-limit` whose `limit.name` is `maxInputSize`, before the
     * program is looked at, and measuring stops as soon as the size passes the limit. The limit is
     * separate from `maxOperations`: measuring charges no operation. A value that is not a
     * non-negative safe integer is refused with `nx-ir-options`.</para>
     */
    readonly maxInputSize?: number;
    /**
     * An object of the host's that the runtime reports what the call used to. The runtime removes
     * both members when the call begins and sets them when it ends, whether it returns or throws.
     * An object the runtime cannot write to is refused with `nx-ir-options` before anything runs.
     *
     * <para>Calls that overlap and share one object leave the numbers of whichever ended last, so
     * give each call its own.</para>
     */
    readonly usage?: NxRuntimeUsage;
    /**
     * An object of the host's that the runtime reports where the records of the call's value were
     * constructed to. The runtime sets its `entries` to an empty list when the call begins and, when
     * a call of `evaluateFunction`, `callFunction`, `initializeComponent`, `evaluateComponent` or
     * `dispatchComponentActions` returns, to one entry for each record of the function's value or of
     * the rendered output that has an origin. A call that throws, and every other call, leaves it
     * empty. An object the runtime cannot write to is refused with `nx-ir-options` before anything
     * runs.
     *
     * <para>Only a call given a report gives the records it constructs an origin, so a host that never
     * gives one does no more work than it did before origins existed, and a call's result is the
     * same either way. A record rebuilt from one that has an origin keeps it in any call, so an
     * instance keeps the origins of its state through a dispatch given no report. A record the host
     * passes in has none. A record has an origin only when the image of the module that constructed
     * it carries its debug section. Calls that overlap and share one object leave the entries of whichever ended last, so
     * give each call its own.</para>
     */
    readonly origins?: NxRuntimeOrigins;
    /**
     * The environment the call runs in: the root values a host gives, and the overrides of each
     * component descriptor down to the instance, made with {@link environment} and
     * {@link NxEnvironment.enter}. Absent, the call runs with no root values, so every `env.` read
     * finds an override, a provide of the entry module or the value's default. Its root values and
     * the values of its overrides are checked against their declared types when the call begins.
     */
    readonly environment?: NxEnvironment;
}
/** Where the records of one call's value were constructed, as {@link NxRuntimeOptions.origins} reports it. */
export interface NxRuntimeOrigins {
    /** Opt in to source call-site ancestry, innermost first, without changing construction identity.
     * Useful when a host maps expanded helper output back to authored invocations. */
    readonly includeCallSites?: boolean;
    /**
     * One entry for each record of the value that has an origin, in the order of a depth-first walk
     * of the value: a record before its fields, a list's items in order and a record's fields by
     * name, the walk that numbers handler tokens.
     */
    entries?: NxOriginEntry[];
}
/** One record of a call's value and where it was constructed. */
export interface NxOriginEntry {
    /**
     * The record's JSON pointer (RFC 6901) within the value the host received: `""` for the value
     * itself, `/content/0` for the first item of its `content` field.
     */
    readonly path: string;
    /** Optional call-site ancestry (innermost first), recorded only with includeCallSites. */
    readonly callSites?: readonly NxOriginSite[];
    /** The identity of the module whose source the span indexes. */
    readonly module: string;
    /** The UTF-8 byte offsets, in that module's source, of the element expression that constructed the record. */
    readonly start: number;
    readonly end: number;
}
/** A debug source location; offsets are UTF-8 bytes in the named module. */
export interface NxOriginSite {
    readonly module: string;
    readonly start: number;
    readonly end: number;
}
/**
 * Resolves a record's construction site to its declaration in the linked program. Returns undefined
 * for untyped elements, missing debug metadata, or expressions that do not directly construct a type.
 * Call-site ancestry is deliberately ignored: callers do not determine nominal type identity.
 */
export declare function declarationAtOrigin(program: NxPreparedProgram, origin: NxOriginSite): PreparedDeclaration | undefined;
/** What one call of an evaluation function used, as {@link NxRuntimeOptions.usage} reports it. */
export interface NxRuntimeUsage {
    /**
     * The operations the call used, when `maxOperations` was set; absent otherwise, since with no
     * budget the runtime counts nothing. For a call that returned this is its operation count, the
     * least budget it succeeds under. For one that threw it is what was charged before the failure:
     * a charge the budget refused is not among them, so the number is never more than the budget.
     */
    operations?: number;
    /**
     * The input size of the call, when `maxInputSize` was set and the input was within it; absent
     * otherwise, since input that is refused is not measured to its end.
     */
    inputSize?: number;
}
/** The default of {@link NxRuntimeOptions.maxCallDepth}. */
export declare const NX_DEFAULT_MAX_CALL_DEPTH = 100;
/** The default of {@link NxRuntimeOptions.maxRangeLength}. */
export declare const NX_DEFAULT_MAX_RANGE_LENGTH = 1000000;
/**
 * A handler as the runtime holds it between the render that created it and the dispatch that
 * runs it. Opaque to hosts: it reaches them only as an `ActionHandler` record in canonical output,
 * and comes back only as a token.
 */
export interface ActionHandlerValue {
    readonly $nxKind: "actionHandler";
    /** The module and declaration the handler node was written in, where its body is evaluated. */
    readonly linked: LinkedModule;
    readonly declaration: PreparedDeclaration;
    /** The declaration key of the component whose emit the handler answers. */
    readonly component: string;
    /** That component's declaration name, for diagnostics. */
    readonly componentName: string;
    readonly emit: string;
    /** The action record the handler accepts; its declaration name is the public action name. */
    readonly action: {
        readonly linked: LinkedModule;
        readonly declaration: PreparedDeclaration;
    };
    readonly actionSlot: number;
    /** The declaration key of the component whose body bound the handler, or `undefined` at the root. */
    readonly owner: string | undefined;
    readonly body: number;
    /** The frame as it stood when the handler was created: the by-value capture. */
    readonly captured: readonly NxCanonicalValue[];
    /**
     * For a handler whose node reads the environment, the overrides of the provides around it when
     * it was made, as `$env` entries, outermost first; `undefined` for any other.
     */
    readonly environment: readonly NxCanonicalValue[] | undefined;
}
/**
 * A component instance: what dispatch needs to run a batch against a component that initialization
 * or a previous dispatch rendered. Opaque to hosts and never modified; every dispatch returns a new
 * one, and the one it was given stays valid for a retry.
 */
export interface NxComponentInstance {
    readonly component: string;
    readonly declaration: PreparedDeclaration;
    /** The declared props, normalized. */
    readonly props: Readonly<Record<string, NxCanonicalValue>>;
    /** The handlers the parent bound, by property name (`onTapped`). Never in the body's scope. */
    readonly handlerProps: ReadonlyMap<string, ActionHandlerValue>;
    readonly state: Readonly<Record<string, NxCanonicalValue>>;
    /** The handlers in the most recent rendered output, by the token that output carries. */
    readonly handlers: ReadonlyMap<string, ActionHandlerValue>;
    /** The render generation the tokens belong to. */
    readonly generation: number;
}
export interface ComponentInitOptions extends NxRuntimeOptions {
    /**
     * The instance whose rendered output the props were read from. Every `ActionHandler` record in
     * the props, at any depth, is replaced by the handler that instance holds under the record's
     * token, which is how a parent's binding reaches a child the host initializes.
     */
    readonly parent?: NxComponentInstance;
    /**
     * The state to use in place of the initial one, validated as a complete state for the component.
     * Initializing again with the state an instance holds and new props is how a host re-renders an
     * instance whose props changed without losing its state.
     */
    readonly state?: NxHostRecord;
}
export interface ComponentInitResult {
    readonly rendered: NxCanonicalValue;
    readonly state: Record<string, NxCanonicalValue>;
    readonly instance: NxComponentInstance;
}
export interface ComponentEvaluateResult {
    readonly rendered: NxCanonicalValue;
}
export interface ComponentDispatchResult {
    /** The body rendered against the next state, its handlers carrying fresh tokens. */
    readonly rendered: NxCanonicalValue;
    /** Everything the handlers returned for the host, in dispatch order. */
    readonly effects: readonly NxCanonicalValue[];
    readonly state: Record<string, NxCanonicalValue>;
    readonly instance: NxComponentInstance;
}
export declare function prepareNxIrModule(input: Uint8Array | ArrayBuffer): NxPreparedModule;
/**
 * Opens and validates an image and indexes its module. A view whose byte offset is not a multiple
 * of four is copied first; an `ArrayBuffer` or a fresh `Uint8Array` is read in place.
 */
export declare function tryPrepareNxIrModule(input: Uint8Array | ArrayBuffer): NxResult<NxPreparedModule>;
export declare function linkNxIrProgram(entry: NxPreparedModule, options: NxLinkOptions): NxPreparedProgram;
export declare function tryLinkNxIrProgram(entry: NxPreparedModule, options: NxLinkOptions): NxResult<NxPreparedProgram>;
/**
 * Prepares and links a self-contained artifact: one whose module table holds only itself.
 */
export declare function prepareNxIrProgram(input: Uint8Array | ArrayBuffer): NxPreparedProgram;
export declare function tryPrepareNxIrProgram(input: Uint8Array | ArrayBuffer): NxResult<NxPreparedProgram>;
/** The key that identifies one declaration across a program: its module's identity and its name. */
export declare function declarationKey(linked: LinkedModule, reference: NxIrReference): string;
export declare function evaluateFunction(program: NxPreparedProgram | NxPreparedModule, name: string, args?: readonly (NxHostValue | undefined)[], options?: NxRuntimeOptions): NxCanonicalValue;
export declare function constructComponentDescriptor(program: NxPreparedProgram | NxPreparedModule, name: string, props?: NxHostRecord, content?: readonly NxHostValue[], options?: NxRuntimeOptions): NxCanonicalValue;
export declare function initializeComponent(program: NxPreparedProgram | NxPreparedModule, name: string, props?: NxHostRecord, options?: ComponentInitOptions): ComponentInitResult;
export declare function evaluateComponent(program: NxPreparedProgram | NxPreparedModule, name: string, props: NxHostRecord, state: NxHostRecord, options?: NxRuntimeOptions): ComponentEvaluateResult;
/**
 * Dispatches a batch against an instance and returns the next one, without touching the instance
 * given. Each entry is either an action the component emits, which runs the handler the parent
 * bound on the instance's props, or an `ActionHandlerInvocation` naming a handler of the
 * instance's most recent rendered output by token, with the action to feed it. Entries run in
 * order. A handler the component's own body bound reads the state live and patches it with the
 * component's `State.Update` records; any other handler sees only what it captured, and
 * everything it returns is an effect. The body is rendered once against the state the batch
 * produced. A failure throws before anything is returned, so the instance given stays the state of
 * record. One operation budget covers the whole batch and the render after it.
 */
export declare function dispatchComponentActions(program: NxPreparedProgram | NxPreparedModule, instance: NxComponentInstance, batch: readonly NxHostValue[], options?: NxRuntimeOptions): ComponentDispatchResult;
export declare function normalizeComponentState(program: NxPreparedProgram | NxPreparedModule, name: string, state: NxHostRecord, options?: NxRuntimeOptions): Record<string, NxCanonicalValue>;
/**
 * Applies a patch to host-owned component state and returns the validated next state.
 *
 * The patch is either a plain partial state object or the update record of the component's state,
 * `{ $type: "<Component>.State.Update", ... }`. Either way a present field replaces the current value, an
 * absent one keeps it, and a present empty value — `null` or `[]` — clears an optional state field,
 * so the next state carries no key for it; for a field that is not optional it is rejected.
 */
export declare function applyComponentStatePatch(program: NxPreparedProgram | NxPreparedModule, name: string, currentState: NxHostRecord, patch: NxHostRecord, options?: NxRuntimeOptions): Record<string, NxCanonicalValue>;
/**
 * The size of one value as `docs/nx-ir-format.md` defines the input size of a call and as
 * {@link NxRuntimeOptions.maxInputSize} measures it. It evaluates nothing and needs no program.
 *
 * <para>With a `limit`, measuring stops as soon as the size passes it and the result is some
 * number greater than the limit: the value is too large, and how large is not found out. A host
 * uses this to hold one part of what it passes to a number of its own before it calls.</para>
 *
 * <para>Pass a limit for any value that did not come from JSON. The walk takes every reference
 * as a new value, so a value that holds itself has no finite size, and measuring one with no
 * limit does not return: it ends when the engine runs out of memory.</para>
 *
 * <para>An object is measured as one record, which is how the props, the state, the patch and the
 * arguments by name of a call are measured. An array is measured as the list it is, which is one
 * more than its items add to a call that takes them as its positional arguments, its content or
 * its batch, since a call counts the entries and not the list.</para>
 */
export declare function measureInputSize(value: unknown, limit?: number): number;
/**
 * The record a function value renders as, and the one a host supplies where a function value is
 * expected. Read it from a member declared at a function type, and call it with `callFunction`.
 */
export type NxFunctionRecord = {
    readonly $type: "Function";
    readonly module: string;
    readonly name: string;
};
/**
 * Calls the function a canonical `Function` record names with arguments keyed by parameter name,
 * and returns the canonical result. An argument the function does not declare is dropped, as the
 * subset rule allows; a parameter it declares and the arguments lack is a diagnostic naming it.
 */
export declare function callFunction(program: NxPreparedProgram | NxPreparedModule, value: NxHostValue, args?: NxHostRecord, options?: NxRuntimeOptions): NxCanonicalValue;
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
/**
 * An environment of root values, named as the program's environment values are: `colorMode`
 * when exactly one module of the program declares one of that name, and `identity::colorMode`
 * always. Each value is checked against its declared type when a call is given the environment;
 * an unknown name fails it with `nx-ir-environment-name`.
 */
export declare function environment(values?: NxHostRecord): NxEnvironment;
/** A record or update record as the runtime holds it: a `$type` and its fields. */
export type NxRecordObject = {
    readonly $type: string;
    readonly [key: string]: NxCanonicalValue;
};
/** The update record of `T`: the same `$type` family, every field optional. */
export type NxUpdateOf<T extends NxRecordObject> = {
    readonly $type: string;
} & {
    readonly [K in keyof T as K extends "$type" ? never : K]?: T[K];
};
/**
 * `apply(record, update)`: the record with each field present in the update replaced, and each
 * field the update clears — present as `null` or the empty value — left out of the result, which
 * is how the canonical encoding writes an empty optional field; every absent field keeps its
 * value. The update must be the record's own `<Type>.Update`.
 */
export declare function applyUpdate<T extends NxRecordObject>(record: T, update: NxUpdateOf<T>): T;
/**
 * `merge(first, second)`: every field present in either update, the second winning, a cleared
 * field included. A cleared field is `null` in the result, as the canonical encoding spells it.
 */
export declare function mergeUpdates<T extends NxRecordObject>(first: T, second: T): T;
/**
 * `diff(before, after)`: the `<Type>.Update` carrying exactly the fields whose values differ, each
 * with its value from `after`, comparing records and lists structurally. A field either record
 * leaves out is empty there, so a field `after` clears is present and `null` in the result.
 */
export declare function diffRecords<T extends NxRecordObject>(before: T, after: T): NxUpdateOf<T>;
/**
 * `changed(update)`: the names of the fields present in the update, cleared ones included, in the
 * order the update record's declaration in `program` lists them. Fails when the program does not
 * declare the update record, since the order is then unknowable from the value.
 */
export declare function changedFields(update: NxRecordObject, program: NxPreparedProgram): string[];
/**
 * The canonical text form of a `float32`, which the runtime carries as the `number` it widens to.
 *
 * `String(value)` prints that widening's digits, `0.10000000149011612` for the `float32` nearest
 * `0.1`. This prints the shortest digits that round-trip to the same `float32`, `0.1`, in the same
 * ECMAScript layout every other number prints in. A `float32` needs at most nine significant
 * digits, so the search ends there.
 */
export declare function float32Text(value: number): string;
