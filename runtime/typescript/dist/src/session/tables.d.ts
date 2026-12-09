/**
 * The tables one stream numbers things from: node ids in runs, strings, types and templates in
 * order of first use, and handler tokens, as the Rust session's `tables.rs` and
 * `nx_value_stream::NodeRuns` give them.
 *
 * <para>A render builds one batch and drops everything, so these tables hold what the first batch
 * of a session needs and no journal: nothing is undone, freed or reused.</para>
 */
/**
 * The node id allocator. Ids are taken in runs: a template instance takes one run for its
 * addressable nodes. A first build frees nothing, so every run is fresh and the next one starts
 * where the last one ended.
 */
export declare class NodeRuns {
    #private;
    /** Takes a run of `length` ids and returns its first, or `undefined` when the ids are used up. */
    allocate(length: number): number | undefined;
    get nextFresh(): number;
}
/** A handler the output holds: what the engine knows of it, and the token a batch gave it. */
export interface HeldHandler<T> {
    readonly handler: T;
    token: number | undefined;
}
/**
 * The stream tables: the id of each string, type and template a batch has sent, and the handlers
 * held, by the handle their placed value carries.
 */
export declare class Tables<T = unknown> {
    #private;
    get nextString(): number;
    /**
     * The id of a string, given on its first use. A call gave the id when it is the `nextString`
     * of before the call.
     */
    stringId(text: string): number;
    typeId(key: number): number | undefined;
    /** Gives a type the next wire id. */
    addType(key: number): number;
    templateId(key: string): number | undefined;
    /** Gives a template the next id, in order of first instantiation. */
    addTemplate(key: string): number;
    /** Holds a handler the output places, and returns its handle. A handle is internal: no batch carries one. */
    hold(handler: T): number;
    /**
     * The token of a handler value as a batch writes it: the next token, each time the value is
     * written, so tokens follow the order of the batch's ops.
     */
    sendHandler(handle: number): number;
    /** The handlers held, by handle. */
    get handlers(): readonly HeldHandler<T>[];
}
