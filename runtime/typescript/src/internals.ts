/**
 * @internal The runtime's own modules, by name, for the `session` entries of this package.
 *
 * <para>The `session` entries are bundles of their own, and they take the evaluator, the image
 * reader and the linker from here, out of the root entry, in place of holding a second copy: a
 * program the root entry prepared is then a program to the engine, by the same classes. Nothing
 * here is part of the API, and any of it may change in any release.</para>
 */

export * as environment from "./environment.js";
export * as evaluate from "./evaluate.js";
export * as host from "./host.js";
export * as image from "./image.js";
export * as lifecycle from "./lifecycle.js";
export * as limits from "./limits.js";
export * as link from "./link.js";
