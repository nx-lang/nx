/**
 * The sink contract: what receives a call's ops once the call has succeeded, in place of a byte
 * batch (add-typescript-session D4).
 *
 * <para>A session started with a sink writes no bytes. Each call that writes ops (the start, a
 * flush, a reset) commits first (`commit.ts`), which numbers its types, templates and handler
 * tokens, makes the encoder's checks, and counts and frees strings as the byte path does, so that
 * a call takes a sequence number here exactly when its batch would; then the op log is replayed here,
 * one call of the sink for each op, in the op log's order, passing the op log's own objects. A
 * sink that throws leaves its output part-applied and breaks the session until `reset`.</para>
 */
import type { Committed, SOp, Sv } from "./commit.js";
/** A value of an op: Rust's `Sv`. A `type` is a schema key, which {@link SinkFrame.typeId} maps to the stream type's id. */
export type SinkValue = Sv;
/** One field of a stream type, as a sink is told of it. */
export interface StreamTypeField {
    readonly name: string;
    readonly valueKind: number;
    readonly occurrence: number;
    /** Bit 0: the field is the type's content. */
    readonly flags: number;
    /** The stream type id of the action a handler field takes, or `null`. */
    readonly actionType: number | null;
}
/** A stream type, as a sink is told of it at its first use: a batch's type entry with its strings as text. */
export interface StreamTypeEntry {
    readonly id: number;
    readonly kind: number;
    /** Bit 0: the type is an update record. */
    readonly flags: number;
    readonly module: string | null;
    readonly name: string;
    readonly ns: number;
    /** The stream type id of the union a case type belongs to, and the case's index in it. */
    readonly union: number | null;
    readonly case: number | null;
    readonly fields: readonly StreamTypeField[];
    readonly cases: readonly string[];
}
/** A stream template, as a sink is told of it at its first instantiation: a batch's template entry with its values as sink values. */
export interface StreamTemplateEntry {
    readonly id: number;
    readonly tnodes: readonly {
        /** The stream type id of the node. */
        readonly type: number;
        readonly addressable: boolean;
        readonly parent: number | null;
        readonly field: number | null;
        readonly position: number | null;
        readonly statics: readonly {
            readonly field: number;
            readonly position: number | null;
            readonly value: SinkValue;
        }[];
    }[];
    readonly holes: readonly {
        readonly tnode: number;
        readonly field: number;
        readonly position: number | null;
        readonly kind: number;
    }[];
}
/** What a sink reads of the call whose ops it receives. */
export interface SinkFrame {
    readonly epoch: number;
    readonly sequence: number;
    readonly reset: boolean;
    /** The stream type id of a schema key a {@link SinkValue} carries. */
    typeId(key: number): number;
    /** The token of a handler a {@link SinkValue} carries by its handle. */
    token(handle: number): number;
}
/**
 * A sink: one call for each op of a call that succeeded, between `begin` and `end`. The `type` of
 * `create` and the `template` of `instance` are stream ids, each told by `type` or `template`
 * before the op that first uses it; nodes, fields and positions are the stream's.
 */
export interface NxSink<R> {
    /** Whether the sink takes realized-item ops; `realizeItem` is refused on a session whose sink does not. */
    readonly takesItems: boolean;
    begin(frame: SinkFrame): void;
    type(id: number, type: StreamTypeEntry): void;
    template(id: number, template: StreamTemplateEntry): void;
    root(value: SinkValue): void;
    create(node: number, type: number, fields: readonly (readonly [number, SinkValue])[]): void;
    createOpen(node: number, entries: readonly (readonly [string, SinkValue])[]): void;
    instance(base: number, template: number, values: readonly SinkValue[]): void;
    set(node: number, field: number, value: SinkValue): void;
    listSplice(node: number, field: number, at: number, remove: number, values: readonly SinkValue[]): void;
    listSet(node: number, field: number, at: number, value: SinkValue): void;
    listMove(node: number, field: number, from: number, to: number): void;
    itemRealize(item: number, node: number, field: number, index: number, value: SinkValue): void;
    itemIndex(item: number, index: number): void;
    itemRelease(item: number): void;
    free(node: number): void;
    end(): R | undefined;
}
/** What replay reads of the tables: the ids the commit gave. */
export interface ReplayTables {
    typeId(key: number): number | undefined;
    templateId(key: string): number | undefined;
}
/**
 * Replays the op log of a committed call to `sink`: the definitions the commit made, each before
 * the op that first uses it, and the ops in order. Nothing is allocated for an op.
 */
export declare function replay<R>(sink: NxSink<R>, tables: ReplayTables, committed: Committed, ops: readonly SOp[], header: {
    readonly epoch: number;
    readonly sequence: number;
    readonly reset: boolean;
}): R | undefined;
