/**
 * The metered session entry, `@nx-lang/ir-runtime/session/metered`: the engine of the `session`
 * entry, which also counts its events by site and fills the `meter` option. For tests, tooling
 * and CI; a client ships the `session` entry.
 */

export * from "./index.js";
