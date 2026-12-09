/**
 * Building the live tree: blocks, items, template instances and component instances, and the ops
 * that create what they place, as the Rust session's `place.rs` builds them.
 */
import { type NxHostRecord } from "../host.js";
import { type ActionHandlerValue } from "../lifecycle.js";
import { type Engine } from "./engine.js";
import { type BlockSlot } from "./live.js";
/** Builds the content of a new block. */
export declare function fill(engine: Engine, block: BlockSlot): void;
/**
 * Builds the root entrypoint `root` of the entry module with `args` by name, and writes the op
 * that makes its content the root.
 */
export declare function buildRoot(engine: Engine, root: string, args: NxHostRecord): void;
export type { ActionHandlerValue };
