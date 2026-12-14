/**
 * Dispatch: running a handler against the component instance that owns it, and routing what it
 * returns, as the Rust session's `dispatch.rs` does. An update record of the owner's state patches
 * the state's cells; an action the owner emits goes to the handler bound to that emit, when one
 * is; everything else is an effect for the host.
 */
import type { NxCanonicalValue } from "../host.js";
import { type ActionHandlerValue } from "../lifecycle.js";
import { type Engine } from "./engine.js";
import { type At, type Id, type ScopeRef } from "./live.js";
/** What a handler produced for the host: the component that emitted it, when one did, and the action. */
export type Produced = readonly [string | undefined, NxCanonicalValue];
/** The component instance or the level whose body the computations of `scope` belong to. */
export declare function ownerOf(engine: Engine, scope: ScopeRef): At | undefined;
/**
 * The realized item whose function body, outside any component, made the scope: where a handler
 * made there runs. `undefined` for any other scope.
 */
export declare function itemOf(engine: Engine, scope: ScopeRef): Id | undefined;
/**
 * Runs `handler` with `action`, and what it returns: a state update patches its owner, an emitted
 * action runs the handler bound to that emit, and anything else is added to `effects`.
 */
export declare function runHandler(engine: Engine, handler: ActionHandlerValue, action: Readonly<Record<string, NxCanonicalValue>>, depth: number, effects: Produced[]): void;
/**
 * How deeply a value of component state may nest, a handler's capture counting as a level: the Rust
 * runtime's bound.
 */
export declare const MAX_VALUE_NESTING = 256;
