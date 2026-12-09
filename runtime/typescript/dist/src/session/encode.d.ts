/**
 * The engine's side of the wire: values and ops with types and strings still symbolic, and the
 * encoder that gives them ids in order of first use, as the Rust session's `encode.rs` does.
 *
 * <para>The build writes symbolic ops as it creates nodes, since an element type gains fields
 * while values are typed and a type entry must list every field the batch uses. Encoding then
 * walks the ops once, in order, and numbers strings, types, templates and handler tokens as it
 * meets them, so the bytes are a function of the ops alone. The batch is written by
 * `@nx-lang/value-stream`'s writer.</para>
 */
import type { StaticValue, StreamTemplate } from "./derive.js";
import { Schema, type Declared } from "./schema.js";
import type { Tables } from "./tables.js";
/** A value of an op, with its types as schema keys and its strings as text. */
export type Sv = {
    readonly tag: "absent";
} | {
    readonly tag: "empty";
} | {
    readonly tag: "bool";
    readonly value: boolean;
} | {
    readonly tag: "int";
    readonly value: bigint;
} | {
    readonly tag: "float";
    readonly value: number;
} | {
    readonly tag: "string";
    readonly value: string;
} | {
    readonly tag: "case";
    readonly type: number;
    readonly index: number;
} | {
    readonly tag: "node";
    readonly id: number;
} | {
    readonly tag: "list";
    readonly items: readonly Sv[];
}
/** Its fields in ascending field order. */
 | {
    readonly tag: "record";
    readonly type: number;
    readonly fields: readonly (readonly [number, Sv])[];
}
/** Its entries in the order of the names' code points. */
 | {
    readonly tag: "open";
    readonly entries: readonly (readonly [string, Sv])[];
} | {
    readonly tag: "handler";
    readonly action: number;
    readonly handle: number;
} | {
    readonly tag: "function";
    readonly module: string;
    readonly name: string;
};
export declare const SV_ABSENT: Sv;
export declare const SV_EMPTY: Sv;
/** An op of the first batch, symbolic. */
export type SOp = {
    readonly op: "root";
    readonly value: Sv;
}
/** A data node of a declared type, with its fields by index, or an open record, with its entries by name. */
 | {
    readonly op: "create";
    readonly node: number;
    readonly type: number;
    readonly fields: readonly (readonly [number, Sv])[];
} | {
    readonly op: "createOpen";
    readonly node: number;
    readonly named: readonly (readonly [string, Sv])[];
}
/** A template instance: `key` names the stream template, by module, template, node and namespace. */
 | {
    readonly op: "instance";
    readonly base: number;
    readonly key: string;
    readonly template: StreamTemplate;
    readonly values: readonly Sv[];
};
/** The name of the entry of an open record that holds the record's type name. */
export declare const TYPE_ENTRY = "$type";
/** A number as an op writes it at a position whose declared item type is `hint`. */
export declare function numberValue(value: number, hint: Declared): Sv;
/** A static entry's value typed against the schema, as an op's value is. */
export declare function typeStatic(schema: Schema, value: StaticValue, hint: Declared): Sv;
/**
 * Encodes the ops of a first build as one producer batch: sequence `0` of epoch `0`, with the
 * strings, types and templates the ops use, each numbered in order of first use.
 */
export declare function encode(schema: Schema, sent: Tables, ops: readonly SOp[]): Uint8Array;
