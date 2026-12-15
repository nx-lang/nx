// SPIKE (add-compiled-hole-bodies D13): a Node resolve hook that runs the runtime's own tests on a
// spike runtime: `runtime/typescript/dist/src/{index,session/index,session/metered}.js` resolve to
// `out/runtime-$SPIKE_VARIANT/...` (base by default).
//
//   SPIKE_VARIANT=l13 node --import ./redirect.mjs ../../../../../runtime/typescript/test/session-scripts.test.mjs
import { register } from "node:module";

register("./redirect-hooks.mjs", import.meta.url, { data: { variant: process.env.SPIKE_VARIANT ?? "base" } });
