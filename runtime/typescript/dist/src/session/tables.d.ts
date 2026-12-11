/**
 * The node id allocator of one stream, as `nx_value_stream::NodeRuns` gives ids: in runs, a free
 * run reused only by a run of its own length. The strings, types, templates and handler tokens of
 * a stream are `journal.ts`'s.
 */
/**
 * The node id allocator. Ids are taken in runs: a data node takes a run of one and a template
 * instance one run for its addressable nodes. A run of `n` takes the lowest-starting free run that
 * was allocated as a run of exactly `n`, and the `n` ids after the highest id ever allocated when
 * there is none. A run is never split or joined with another.
 */
export declare class NodeRuns {
    #private;
    /** Takes a run of `length` ids and returns its first, or `undefined` when the ids are used up. */
    allocate(length: number): number | undefined;
    /** Frees the run of `length` ids at `base`, which must have been allocated as that run. */
    release(base: number, length: number): void;
    /** One more than the highest id ever allocated. */
    get nextFresh(): number;
    /** Forgets every run, as a reset does. */
    clear(): void;
    /** A copy that shares nothing with this one. */
    clone(): NodeRuns;
    /** @internal What a dump reads of the runs, in the metered build: the free runs, as `[length, starts ascending]` in ascending length. */
    static readonly internals: {
        dump(runs: NodeRuns): unknown;
    } | undefined;
}
