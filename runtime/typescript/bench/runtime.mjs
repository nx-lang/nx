/**
 * Loading a build of the runtime for the harness, in Node: the root entry, `index.js` of the build
 * directory, with `renderOnce` and `startSession` of the `session` entry beside its exports when the
 * build has one.
 *
 * The root entry imports nothing. The `session` entry imports `@nx-lang/value-stream`, which is
 * resolved from where the build is: through the workspace for this package's own `dist`, and
 * through the `node_modules` `compare.mjs` puts beside a revision's build. A build from before the
 * `session` entry has no `renderOnce`, and a step that needs it is reported as unavailable. One
 * whose `session` entry is there and does not load, as when the dependency is not built or not
 * linked, is returned with the `problem`, which `run.mjs` and `compare.mjs` end on.
 */
import { existsSync } from "node:fs";
import { fileURLToPath } from "node:url";

/**
 * The runtime at `runtimeUrl`, the URL of a build's `index.js`: every export of the root entry,
 * `renderOnce` and `startSession`. `problem` is why a `session` entry that is there could not be loaded.
 */
export async function loadRuntime(runtimeUrl) {
  const root = await import(runtimeUrl);
  const sessionUrl = new URL("session/index.js", runtimeUrl);
  if (!existsSync(fileURLToPath(sessionUrl))) {
    return { runtime: root };
  }
  try {
    const session = await import(sessionUrl.href);
    // A build from before sessions has `renderOnce` and no `startSession`, and its session steps are unavailable.
    return {
      runtime: typeof session.renderOnce === "function"
        ? { ...root, renderOnce: session.renderOnce, ...(typeof session.startSession === "function" ? { startSession: session.startSession } : {}) }
        : root,
    };
  } catch (error) {
    return { runtime: root, problem: error instanceof Error ? error.message.split("\n")[0] : String(error) };
  }
}
