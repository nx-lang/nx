/**
 * The commit of a call: one walk of the op log that numbers what the ops use, makes the encoder's
 * checks and, on the byte path, writes the batch, as the Rust session's `encode.rs` does
 * (add-typescript-session D4).
 *
 * <para>The engine writes symbolic ops as it creates nodes, since an element type gains fields
 * while values are typed and a type entry must list every field the batch uses. The commit walks
 * the ops once, in order, and gives stream types, templates and handler tokens their ids at first
 * use, nested values included, through the journaled tables, so a call that fails later takes
 * them back. It refuses what the wire cannot carry with `nx-ir-templates`, for every sink, so
 * every sink fails the same calls. A session with no sink also numbers strings, lists the strings
 * no live value holds any more as freed, and writes the bytes with
 * `@nx-lang/value-stream`'s writer. The commit charges no fuel.</para>
 */
import type { StaticValue, StreamTemplate } from "./derive.js";
import type { Journaled } from "./journal.js";
import { Schema, type Declared } from "./schema.js";
import type { StreamTemplateEntry, StreamTypeEntry } from "./sink.js";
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
/** An op of a batch, symbolic: Rust's `SOp`. */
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
} | {
    readonly op: "set";
    readonly node: number;
    readonly field: number;
    readonly value: Sv;
} | {
    readonly op: "listSplice";
    readonly node: number;
    readonly field: number;
    readonly position: number;
    readonly remove: number;
    readonly values: readonly Sv[];
} | {
    readonly op: "listSet";
    readonly node: number;
    readonly field: number;
    readonly position: number;
    readonly value: Sv;
} | {
    readonly op: "listMove";
    readonly node: number;
    readonly field: number;
    readonly from: number;
    readonly to: number;
} | {
    readonly op: "free";
    readonly node: number;
} | {
    readonly op: "itemRealize";
    readonly node: number;
    readonly field: number;
    readonly item: number;
    readonly index: number;
    readonly value: Sv;
} | {
    readonly op: "itemIndex";
    readonly item: number;
    readonly index: number;
} | {
    readonly op: "itemRelease";
    readonly item: number;
};
/** The name of the entry of an open record that holds the record's type name. */
export declare const TYPE_ENTRY = "$type";
/** A number as an op writes it at a position whose declared item type is `hint`. */
export declare function numberValue(value: number, hint: Declared): Sv;
/** A static entry's value typed against the schema, as an op's value is. */
export declare function typeStatic(schema: Schema, value: StaticValue, hint: Declared): Sv;
/** Calls `visit` with every string a value holds, in the order a batch writes them. */
export declare function eachString(value: Sv, visit: (text: string) => void): void;
/** A stream type or template the commit defined, and the op that first used it. */
export interface Def {
    /** The index of the op at whose walk the definition was made. */
    readonly at: number;
    readonly type?: StreamTypeEntry;
    readonly template?: StreamTemplateEntry;
}
/** What a commit gave. */
export interface Committed {
    /** The batch, on the byte path, when it says anything. */
    readonly batch: Uint8Array | undefined;
    /**
     * Whether the call's batch says anything: an op, a string, a type, a template, a string freed,
     * or a reset. The same on both paths, so a call takes a sequence number on one when it does on
     * the other.
     */
    readonly says: boolean;
    /** The types and templates defined, in order, for a sink; empty on the byte path. */
    readonly defs: readonly Def[];
    /** The token each handler value of the ops was given, by its handle: the last one, for a handle written twice. */
    readonly tokens: ReadonlyMap<number, number>;
}
/** The header of the batch a commit writes. */
export interface CommitHeader {
    readonly reset: boolean;
    readonly epoch: number;
    readonly sequence: number;
}
/**
 * Commits the ops of a call. With `bytes` it writes them as one producer batch, with the strings,
 * types and templates the ops use, each numbered in order of first use, and the strings no live
 * value holds once the ops are applied listed as freed; the batch is `undefined` when it would say
 * nothing. Without, it numbers and checks alone, and lists what it defined for a sink; the strings
 * are numbered, counted and freed all the same, so `says` is what the byte path's would be.
 * Without `bytes`, `defining` says whether it lists what it defined, which a sink told of each
 * type and template needs. A render's commit takes neither: its value sink reads the schema
 * itself and nothing receives an id, so the walk only checks, numbering types and handler tokens
 * and no string, and fails where the other paths fail.
 *
 * <para>Every table write goes through `sent`'s journal, so the caller undoes a commit that
 * throws, or one whose batch it refuses, by undoing the journal.</para>
 */
export declare function commit(schema: Schema, sent: Journaled, ops: readonly SOp[], header: CommitHeader, bytes: boolean, defining?: boolean): Committed;
