/**
 * The node id allocator of one stream, as `nx_value_stream::NodeRuns` gives ids: in runs, a free
 * run reused only by a run of its own length. The strings, types, templates and handler tokens of
 * a stream are `journal.ts`'s.
 */
const metered = typeof METERED === "undefined" ? true : METERED;
/** A min-heap of run starts. */
function push(heap, value) {
    let at = heap.length;
    heap.push(value);
    while (at > 0) {
        const parent = (at - 1) >> 1;
        if (heap[parent] <= value) {
            break;
        }
        heap[at] = heap[parent];
        at = parent;
    }
    heap[at] = value;
}
function pop(heap) {
    const top = heap[0];
    const last = heap.pop();
    const length = heap.length;
    if (length > 0) {
        let at = 0;
        for (;;) {
            let child = 2 * at + 1;
            if (child >= length) {
                break;
            }
            if (child + 1 < length && heap[child + 1] < heap[child]) {
                child += 1;
            }
            if (heap[child] >= last) {
                break;
            }
            heap[at] = heap[child];
            at = child;
        }
        heap[at] = last;
    }
    return top;
}
/**
 * The node id allocator. Ids are taken in runs: a data node takes a run of one and a template
 * instance one run for its addressable nodes. A run of `n` takes the lowest-starting free run that
 * was allocated as a run of exactly `n`, and the `n` ids after the highest id ever allocated when
 * there is none. A run is never split or joined with another.
 */
export class NodeRuns {
    #free = new Map();
    #nextFresh = 0;
    /** Takes a run of `length` ids and returns its first, or `undefined` when the ids are used up. */
    allocate(length) {
        if (length === 0) {
            return this.#nextFresh;
        }
        const heap = this.#free.get(length);
        if (heap !== undefined && heap.length > 0) {
            const base = pop(heap);
            if (heap.length === 0) {
                this.#free.delete(length);
            }
            return base;
        }
        const base = this.#nextFresh;
        if (base + length > 0xffffffff) {
            return undefined;
        }
        this.#nextFresh = base + length;
        return base;
    }
    /** Frees the run of `length` ids at `base`, which must have been allocated as that run. */
    release(base, length) {
        if (length === 0) {
            return;
        }
        let heap = this.#free.get(length);
        if (heap === undefined) {
            heap = [];
            this.#free.set(length, heap);
        }
        push(heap, base);
    }
    /** One more than the highest id ever allocated. */
    get nextFresh() {
        return this.#nextFresh;
    }
    /** Forgets every run, as a reset does. */
    clear() {
        this.#free = new Map();
        this.#nextFresh = 0;
    }
    /** A copy that shares nothing with this one. */
    clone() {
        const copy = new NodeRuns();
        copy.#nextFresh = this.#nextFresh;
        for (const [length, heap] of this.#free) {
            copy.#free.set(length, heap.slice());
        }
        return copy;
    }
    /** @internal What a dump reads of the runs, in the metered build: the free runs, as `[length, starts ascending]` in ascending length. */
    static internals = metered
        ? {
            dump(runs) {
                return {
                    nextFresh: runs.#nextFresh,
                    free: [...runs.#free].sort((left, right) => left[0] - right[0]).map(([length, heap]) => [length, heap.slice().sort((a, b) => a - b)]),
                };
            },
        }
        : undefined;
}
