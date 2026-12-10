/**
 * @internal The types of `$session.start`, the first build's seam for part H's benchmark spike
 * (add-typescript-session D15). Test-only: no package entry exports them, and part B1's commit and
 * `NxSink` replace the seam (task 4.2). Not part of the API.
 */
import type { StaticValue, StreamTemplate } from "./derive.js";
import type { Sv } from "./commit.js";
import type { SchemaType } from "./schema.js";
/**
 * What a first build's sink receives, before part B1's commit numbers and checks the ops (design
 * D4): each op of the build's log in order, with its types as schema keys, its strings as text and
 * its templates as derived. Part H times a `DomSink` prototype through it.
 */
export interface FirstBuildSink {
    begin(frame: FirstBuildFrame): void;
    root(value: Sv): void;
    create(node: number, type: number, fields: readonly (readonly [number, Sv])[]): void;
    createOpen(node: number, named: readonly (readonly [string, Sv])[]): void;
    /** `key` names the stream template, which is the same object for every instance of one key. */
    instance(base: number, key: string, template: StreamTemplate, values: readonly Sv[]): void;
    end(): void;
}
/** What a first build's sink reads of the engine. */
export interface FirstBuildFrame {
    /** The schema type of a key. */
    type(key: number): SchemaType;
    /** A template's static entry as an op's value: typed against field `field` of type `type`. */
    value(value: StaticValue, type: number, field: number): Sv;
    /** The token of a handler, numbered at first use as the encoder numbers it. */
    token(handle: number): number;
}
/** What a first build gave: the batch on the byte path, the op count, fuel and live nodes. */
export interface FirstBuilt {
    readonly batch: Uint8Array | undefined;
    readonly ops: number;
    readonly fuel: number;
    readonly liveNodes: number;
}
