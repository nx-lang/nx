/**
 * The value sink: what `renderOnce` gives a first build's ops to, which builds the canonical host
 * value they describe (add-typescript-session D13).
 *
 * <para>It gives the value a host mirror gives for the same ops written as a batch, applied and
 * read back, without the batch, the mirror or the read: a node's value is built when its op is
 * reached, and a reference to a node is that value. The ops of a first build name a node only
 * after the op that made it, and place each node once, so no value is built twice and none is
 * shared.</para>
 *
 * <para>It reads the op log itself, with the schema, and not through `replay` (`sink.ts`): a
 * replay tells a sink each type and template as an entry numbered for the call, which a render
 * would build for every template it instantiates and use once. How an instance of a stream
 * template is put together depends on the template alone, so it is found once for a program and
 * kept by the template (the design's *As built (part C1)* has what that saved).</para>
 *
 * <para>It checks nothing: the commit that numbers the ops makes the encoder's checks first
 * (`commit.ts`), and the templates come from an image the reader validated.</para>
 */
import type { NxCanonicalValue } from "../host.js";
import { type SOp } from "./commit.js";
import { type Schema } from "./schema.js";
/**
 * The canonical host value the ops of a first build describe: `[]` when they set no root.
 * `tokens` gives the token the commit gave each handler the ops hold.
 */
export declare function sinkValue(schema: Schema, ops: readonly SOp[], tokens: ReadonlyMap<number, number>): NxCanonicalValue;
