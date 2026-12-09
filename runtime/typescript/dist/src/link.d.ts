/**
 * Linking: resolves the modules a prepared entry names, checks versions and referenced
 * declarations, and indexes the program's nominal shapes.
 */
import { NxOriginSite } from "./limits.js";
import { NxIrReference, NxPreparedModule, NxResult, PreparedDeclaration, PreparedField } from "./image.js";
/** The reserved identity of the NX prelude, the module every NX module sees without an import. */
export declare const NX_PRELUDE_MODULE_IDENTITY = "@nx/prelude.nx";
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
/**
 * Resolves a record's construction site to its declaration in the linked program. Returns undefined
 * for untyped elements, missing debug metadata, or expressions that do not directly construct a type.
 * Call-site ancestry is deliberately ignored: callers do not determine nominal type identity.
 */
export declare function declarationAtOrigin(program: NxPreparedProgram, origin: NxOriginSite): PreparedDeclaration | undefined;
export declare function linkNxIrProgram(entry: NxPreparedModule, options: NxLinkOptions): NxPreparedProgram;
export declare function tryLinkNxIrProgram(entry: NxPreparedModule, options: NxLinkOptions): NxResult<NxPreparedProgram>;
/**
 * Prepares and links a self-contained artifact: one whose module table holds only itself.
 */
export declare function prepareNxIrProgram(input: Uint8Array | ArrayBuffer): NxPreparedProgram;
export declare function tryPrepareNxIrProgram(input: Uint8Array | ArrayBuffer): NxResult<NxPreparedProgram>;
/** The key that identifies one declaration across a program: its module's identity and its name. */
export declare function declarationKey(linked: LinkedModule, reference: NxIrReference): string;
/**
 * The program an evaluation API runs: a linked program, or a prepared module whose table names
 * only itself, which is a program on its own. A module that names other modules must be linked.
 */
export declare function programOf(program: NxPreparedProgram | NxPreparedModule): NxPreparedProgram;
