/**
 * The value sink: the sink `renderOnce` replays a first build to, which builds the canonical host
 * value the ops describe (add-typescript-session D13).
 *
 * <para>It gives the value a host mirror gives for the same ops written as a batch, applied and
 * read back, without the batch, the mirror or the read: a node's value is built when its op
 * arrives, and a reference to a node is that value. The ops of a first build name a node only
 * after the op that made it, and place each node once, so no value is built twice and none is
 * shared.</para>
 *
 * <para>It checks nothing: the commit that numbers the ops makes the encoder's checks before any
 * op reaches a sink (`commit.ts`), and the templates come from an image the reader validated.</para>
 */
import type { NxCanonicalValue } from "../host.js";
import type { NxSink, SinkFrame, SinkValue, StreamTemplateEntry, StreamTypeEntry } from "./sink.js";
/** A sink that builds the canonical host value of a first build. Its `end` returns the value. */
export declare class ValueSink implements NxSink<NxCanonicalValue> {
    #private;
    readonly takesItems = false;
    begin(frame: SinkFrame): void;
    type(id: number, type: StreamTypeEntry): void;
    template(id: number, template: StreamTemplateEntry): void;
    root(value: SinkValue): void;
    create(node: number, type: number, fields: readonly (readonly [number, SinkValue])[]): void;
    createOpen(node: number, entries: readonly (readonly [string, SinkValue])[]): void;
    instance(base: number, template: number, values: readonly SinkValue[]): void;
    set(): void;
    listSplice(): void;
    listSet(): void;
    listMove(): void;
    itemRealize(): void;
    itemIndex(): void;
    itemRelease(): void;
    free(): void;
    end(): NxCanonicalValue;
}
