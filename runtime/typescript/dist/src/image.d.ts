/**
 * The image reader: validates an NX IR image's sections, offsets and indices, reads its tables in
 * place and prepares a module from it.
 */
import { type TemplatesSection } from "./templates.js";
import { NxIrLimit } from "./limits.js";
import { NominalShapeSkeleton } from "./link.js";
import { EvalContext } from "./evaluate.js";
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
/**
 * Template marks: a value or items hole's `extra` cell may set the *scalar* and *alias* marks of
 * `ir-templates`. This runtime checks them and gives them no effect.
 */
export declare const NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1 = "template-marks-v1";
/** The bit a flagged list's count cell sets when each element is followed by a flag cell. */
export declare const NX_IR_FLAGGED = 2147483648;
/** The cell value that spells an absent optional operand. */
export declare const NX_IR_NONE = 4294967295;
/** The tables whose entries are cells. */
export type NxIrTable = "types" | "constants" | "nodes" | "declarations";
export interface NxIrModuleEntry {
    readonly identity: string;
    readonly version: string;
    readonly fingerprint: string;
}
export interface CellTable {
    readonly count: number;
    /** `count + 1` cells. */
    readonly offsets: Uint32Array;
    readonly pool: Uint32Array;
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
    /**
     * The string table as the image holds it, for the runtime's own readers: string `index` is the
     * bytes of `bytes` from `offsets[index]` to `offsets[index + 1]`, in UTF-8.
     */
    get stringTable(): {
        readonly offsets: Uint32Array;
        readonly bytes: Uint8Array;
    };
    /** The number of entries in `table`. */
    entryCount(table: NxIrTable): number;
    /** Entry `index` of `table`, kind cell first, as a view over the pool. The index must be inside the table. */
    entry(table: NxIrTable, index: number): Uint32Array;
    /**
     * The offsets and the pool of `table`, for the runtime's own readers of it: entry `index` is the
     * cells of the pool from `offsets[index]` to `offsets[index + 1]`.
     */
    cells(table: NxIrTable): CellTable;
    /** Whether the image carries the templates section. */
    get hasTemplates(): boolean;
    /**
     * The templates section's two tables, for the runtime's own reader of them; `undefined` without
     * the section. Preparing the module checks every entry.
     */
    get templatesSection(): TemplatesSection | undefined;
    /** The number of templates, or `0` without the section. */
    get templateCount(): number;
    /**
     * Template `index`, its cells read in place: `declaration, case, handler, root`, then the
     * counted lists of template nodes (nine cells each), static entries (three), holes (six) and
     * spread field lists. `undefined` past the table's end or without the section.
     */
    template(index: number): Uint32Array | undefined;
    /**
     * The template whose root is node `root`, found by binary search over the templates, which are
     * sorted by root.
     */
    templateForRoot(root: number): number | undefined;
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
/** The primitive types a `text` node can name: the ones with a canonical text form. */
declare const textTypes: readonly ["int", "int32", "int64", "float32", "float64", "boolean"];
export type TextType = (typeof textTypes)[number];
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
export declare const binaryOperators: readonly ["add", "sub", "mul", "div", "idiv", "mod", "imod", "concat", "eq", "ne", "lt", "le", "gt", "ge", "and", "or", "fadd32", "fsub32", "fmul32", "fdiv32"];
export declare const unaryOperators: readonly ["neg", "not"];
export declare const intrinsicNames: readonly ["apply", "merge", "diff", "changed"];
export declare const componentFlags: {
    readonly abstract: 1;
    readonly external: 2;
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
    /** What else the host should know: the inputs a session discarded when a flush failed, by name. */
    readonly note?: string;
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
export type NxResult<T> = {
    readonly ok: true;
    readonly value: T;
} | {
    readonly ok: false;
    readonly diagnostics: readonly NxIrDiagnostic[];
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
/** Whether `value` lies in the interval. `NaN` lies in none. */
export declare function intervalAdmits(interval: Interval, value: number): boolean;
/** A number at the interval's base: a `float32` in its shortest digits, `0.1`, not `0.10000000149011612`. */
export declare function intervalNumberText(interval: Interval, value: number): string;
/** The interval as a constraint spells it: `1..=10`, `0.0..1.0`, `>= 0`, `> 0.0 && <= 1.0`. */
export declare function intervalText(interval: Interval): string;
/** The interval of a `constrained` type entry, read from a validated image. */
export declare function constrainedInterval(image: NxIrImage, typeIndex: number): Interval;
/** Whether a site of this type admits the empty value: a `?` or `*` occurrence. */
export declare function admitsEmpty(ty: PreparedType): boolean;
/** Whether a site of this type holds an array: a `+` or `*` occurrence. */
export declare function admitsMany(ty: PreparedType): boolean;
/** The top type, which holds any value — a sequence included, opaquely. */
export declare function isObjectType(ty: PreparedType): boolean;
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
    /** The indexes of the fields of the type's key clause, its own or inherited, in written order; empty without one. */
    readonly keyFields: readonly number[];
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
export declare function prepareNxIrModule(input: Uint8Array | ArrayBuffer): NxPreparedModule;
/**
 * Opens and validates an image and indexes its module. A view whose byte offset is not a multiple
 * of four is copied first; an `ArrayBuffer` or a fresh `Uint8Array` is read in place.
 */
export declare function tryPrepareNxIrModule(input: Uint8Array | ArrayBuffer): NxResult<NxPreparedModule>;
/**
 * One operand of a table entry and how it is written as cells. These are the rules of the format:
 * every layout `docs/nx-ir-format.md` gives is a sequence of these.
 */
export type Op = "int" | "binary" | "unary" | "intrinsic" | "standardColor" | "standardMath" | "str" | "textType" | "type" | "itemType" | "occurrence" | "const" | "optConst" | "node" | "optNode" | "optType" | "optSlot" | "propertyName" | "optStr" | "ref" | "optRef" | "i64" | "f64" | {
    readonly list: readonly Op[];
}
/** A list whose count cell may set {@link NX_IR_FLAGGED}: then each element is followed by a flag cell. */
 | {
    readonly flaggedList: readonly Op[];
}
/** Operands an entry may end without: present when the entry has cells left. Only last in a layout. */
 | {
    readonly trailing: readonly Op[];
};
/**
 * The operands after the kind cell, by table and kind number. A hole is a kind number that is
 * assigned but retired — the `array` and `nullable` types and the `null` node of schema 4 — so an
 * entry of that kind is reported as malformed rather than laid out.
 */
export declare const layouts: Record<NxIrTable, readonly (readonly Op[] | undefined)[]>;
/** A position in one entry's cells. */
export declare class Cursor {
    readonly cells: Uint32Array;
    position: number;
    constructor(cells: Uint32Array);
    /** The next cell. After validation every read is inside the entry. */
    next(): number;
    get finished(): boolean;
}
export declare const float64Cells: Uint32Array<ArrayBuffer>;
export declare const float64View: Float64Array<ArrayBuffer>;
export declare const littleEndian: boolean;
/**
 * The canonical text form of a `float32`, which the runtime carries as the `number` it widens to.
 *
 * `String(value)` prints that widening's digits, `0.10000000149011612` for the `float32` nearest
 * `0.1`. This prints the shortest digits that round-trip to the same `float32`, `0.1`, in the same
 * ECMAScript layout every other number prints in. A `float32` needs at most nine significant
 * digits, so the search ends there.
 */
export declare function float32Text(value: number): string;
/**
 * Raises a runtime diagnostic. With a context, the diagnostic names the declaration the node
 * belongs to, and its span when the artifact carries a debug section.
 */
export declare function fail(code: string, message: string, context?: EvalContext, nodeIndex?: number): never;
/** Raises an `nx-ir-resource-limit` diagnostic that carries the limit reached. */
export declare function failLimit(limit: NxIrLimit, message: string, context?: EvalContext, nodeIndex?: number): never;
export declare function diagnostic(code: string, message: string, context?: EvalContext, nodeIndex?: number): NxIrDiagnostic;
export {};
