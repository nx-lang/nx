/**
 * The stream schema of a linked program: types by kind with module and namespace, and fields with
 * value kind, occurrence, content flag and action type, as `nx-value-stream`'s `schema.rs` builds
 * it. A type is named by its key, its index in the schema; the encoder gives a type its wire id
 * when a batch first uses it, so keys never appear on the wire.
 *
 * <para>The order is the contract: types are declared module by module in link order and
 * declaration by declaration, a union before its cases, and an element type is added when a
 * derivation first meets its tag in a namespace. Every key, and so every id the encoder gives, is
 * a function of that order.</para>
 */
import { type NxPreparedModule } from "../image.js";
import type { NxPreparedProgram } from "../link.js";
import { Namespace, Occurrence, TypeKind, ValueKind } from "@nx-lang/value-stream";
export { Namespace, Occurrence, TypeKind, ValueKind };
/** The name of the reserved type of a markup formula. */
export declare const CONTENT_TYPE = "$content";
/**
 * What a field's declared type says about its items: one of the constants below, or the key of a
 * nominal type, which is zero or more.
 */
export type Declared = number;
export declare const DECLARED_ANY = -1;
export declare const DECLARED_BOOL = -2;
export declare const DECLARED_INT = -3;
export declare const DECLARED_FLOAT = -4;
/** `float32`, whose static entries a consumer reads rounded to the nearest `float32`. */
export declare const DECLARED_FLOAT32 = -5;
export declare const DECLARED_STRING = -6;
export declare const DECLARED_FUNCTION = -7;
export interface SchemaField {
    readonly name: string;
    valueKind: number;
    readonly occurrence: number;
    readonly content: boolean;
    /** The action type of a handler field. */
    readonly action: number | undefined;
    /** The declared item type, which tells a constant case from a string and a float from an int. */
    readonly declared: Declared;
}
export interface SchemaType {
    readonly kind: number;
    /** An update record: `empty` on a field reads back as present and empty. */
    readonly update: boolean;
    /** The declaring module's identity, `undefined` for an element. */
    readonly module: string | undefined;
    /** The declaration name, `Union.case` for a union case, the tag for an element. */
    readonly name: string;
    readonly ns: number;
    readonly union: number | undefined;
    readonly case: number | undefined;
    fields: SchemaField[];
    /** A union's case names in declaration order, and whether each is constant. */
    readonly cases: readonly string[];
    readonly constantCases: readonly boolean[];
}
/**
 * Whether a number is written as an int at a position whose declared item type is `hint`: a
 * float position never, and any other position when the number is integral and from `-2^53` to
 * `2^53`. The Rust runtime writes a float by the same rule (`float_as_int`), so for a number a
 * host passed the tag depends on the number alone.
 *
 * `-0` is a float at an untyped position, as it is in Rust, and the int `0` at an int position:
 * there Rust holds an int, whether the host passed `-0.0` (which its binding makes the int `0`)
 * or the program computed it (`0 * -1`), and an int has no negative zero.
 *
 * At an int position a number outside that range is written as the float it is, and so is a
 * fraction, NaN or an infinity. A host may pass any of them where a parameter says `int`, which
 * neither runtime refuses, and Rust writes the same float. An int the evaluator computed beyond
 * `2^53` is a float too: this runtime holds it as a number that has already lost precision,
 * where Rust holds the 64-bit int, wrapped if it overflowed. That is the divergence beyond the
 * safe range that `docs/nx-ir-format.md` (*Rust runtime*) describes. It is never written as an
 * int, which would wrap a number of `2^63` or more to 64 bits.
 */
export declare function writesAsInt(value: number, hint: Declared): boolean;
/**
 * The modules of a program in the order the Rust runtime links them, which numbers a meter site's
 * module and orders the schema: the entry, then each module the first time a module table names
 * it, module by module in the order they were added.
 */
export declare function linkOrder(program: NxPreparedProgram): NxPreparedModule[];
/** A module's element shapes: each tag and the property names used on it, in first-use order. */
export declare function elementShapes(module: NxPreparedModule): [string, string[]][];
export declare class Schema {
    #private;
    readonly types: SchemaType[];
    /** Builds the schema of `modules`, which are a program's in link order ({@link linkOrder}). */
    static fromModules(modules: readonly NxPreparedModule[]): Schema;
    /**
     * A copy that can gain element types and fields without changing this schema: what a call that
     * meets an element the program's templates did not name works on.
     */
    clone(): Schema;
    declare(type: SchemaType): number;
    get(key: number): SchemaType;
    byName(name: string): readonly number[];
    byModuleName(module: string, name: string): number | undefined;
    fieldIndex(key: number, name: string): number | undefined;
    /** Whether values of the type are always nodes. */
    isNodeKind(key: number): boolean;
    /**
     * The type a record named `name` has: the hinted one when it has that name, or the first
     * declared record, case or component of that name.
     */
    resolveType(name: string, hint: Declared): number | undefined;
    /**
     * The union a constant case named `name` belongs to and the case's index, where the field's
     * declared type is that union. Anywhere else a case is its name as a string.
     */
    resolveCase(name: string, hint: Declared): [number, number] | undefined;
    /** The reserved `$content` type, made on first use. */
    contentType(): number;
    findElementType(ns: number, tag: string): number | undefined;
    /** The element type of a tag in a namespace, made on first use with the tag's merged shape. */
    elementType(ns: number, tag: string): number;
    /** The index of an element type's field, added when the type has none of that name. */
    elementField(key: number, name: string): number;
    isElementTag(tag: string): boolean;
}
