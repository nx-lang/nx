/**
 * The stage 1 reading of a render: the first batch applied to a host mirror, and the mirror's
 * root read in the runtime's canonical host form.
 *
 * <para>`renderOnce` builds its value with the value sink (`value-sink.ts`) and reads no batch.
 * This reading is kept for the package's tests, which compare the two for every render-once
 * record, and is part of the metered build alone.</para>
 */
import type { NxCanonicalValue } from "../host.js";
/** The value a host mirror reads from the first batch `batch`. */
export declare function mirrorValue(batch: Uint8Array): NxCanonicalValue;
