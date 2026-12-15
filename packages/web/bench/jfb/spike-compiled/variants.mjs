// SPIKE (add-compiled-hole-bodies D13): installs a variant's hand-written modules into a session
// entry's `$spike` (see build.mjs). `rt` is the root entry's `$internals`.
//
// - `base`: nothing installed; the interpreter, through the spike build (its hooks find nothing).
// - `l13`: levels 1 to 3 (compiled-app.mjs): the items body, the functions and the handlers,
//   through the evaluator's helpers, fuel through the engine hooks.
// - `l13s`: as `l13`, fuel through the meter with site constants (design D5).
// - `l13n`: as `l13`, no fuel inside bodies (pricing only: fuel moves).
// - `l13i`: as `l13s`, with records of known shape and their lists built inline (compiled-app.mjs).
// - `l4`: `l13i` plus the row builder of rows.mjs (level 4; app.nx's inline row only). Direct DOM
//   is priced on its own (direct-dom.mjs), not run as a variant.
import { compiledApp } from "./compiled-app.mjs";
import { rowBuilder } from "./rows.mjs";

const OPTIONS = {
  l13: { fuel: "hooks" },
  l13s: { fuel: "sites" },
  l13n: { fuel: "none" },
  l13i: { fuel: "sites", inlineRecords: true },
  l4: { fuel: "sites", inlineRecords: true },
};

export function install($spike, variant, rt, { metered = false } = {}) {
  $spike.modules.length = 0;
  $spike.program = undefined;
  $spike.table = undefined;
  $spike.rows = undefined;
  if (variant === "base") {
    return;
  }
  const options = OPTIONS[variant];
  if (options === undefined) {
    throw new Error(`unknown spike variant ${variant}`);
  }
  for (const layout of ["inline", "rowview"]) {
    const module = compiledApp(rt, layout, { ...options, metered });
    module.setInterpreted($spike.interpreted);
    $spike.modules.push(module);
    if (variant === "l4") {
      $spike.rows ??= rowBuilder(layout, module, $spike);
    }
  }
}
