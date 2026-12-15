// SPIKE (add-compiled-hole-bodies D13, task 1.1): splits a V8 CPU profile's samples by phase.
//
// A sample is put in the first phase that matches its stack:
//
// - `handler` and `patch`: under a frame named `runHandler`, the evaluator's part (the handler's
//   body, the NX functions it calls, normalizing their values) and the session's (the dispatch, the
//   state patch and its depth check, the cell writes), by which of the two the innermost frame is;
// - `domsink`: the innermost frame that is of the session or of `packages/web`'s `dom-sink` is of
//   `dom-sink` (the replay into the DOM, the DOM calls and factories it makes);
// - `oplog`: that innermost frame is in `commit.ts`, `sink.ts` or `value-sink.ts`
//   (the commit's walk of the op log and the replay loop; the op objects the engine allocates while
//   it builds are counted in `engine`);
// - `bodies`: under the session, the innermost runtime frame is the evaluator or its helpers
//   (`evaluate`, `environment`, `lifecycle`, `host`, `image`, `link`, `construct`), or the spike's
//   compiled code: hole bodies run by the evaluator, or compiled, during the engine's build;
// - `engine`: any other frame of the session (`runtime/typescript/src/session/*`);
// - `gc`, and `rest`: everything else under the app (event dispatch, the factories, mount.ts).
//
// With `app` (the page bundle's URL), a sample with no frame of that URL is the harness's, not counted.
//
// The module of a frame is read from the `// path` comment esbuild writes before each module of an
// unminified bundle, so this needs the readable bundles.

/** For each script URL: the sorted list of [first line, module path] of its modules. */
export function moduleMap(sources) {
  const maps = new Map();
  for (const [url, text] of sources) {
    const marks = [];
    const lines = text.split("\n");
    for (let i = 0; i < lines.length; i++) {
      const m = /^\/\/ (\S+\.(?:ts|js|mjs)|internals:\w+)$/.exec(lines[i]);
      if (m !== null) {
        marks.push([i, m[1]]);
      }
    }
    maps.set(url, marks);
  }
  return maps;
}

function moduleOf(maps, url, line) {
  const marks = maps.get(url);
  if (marks === undefined) {
    return url;
  }
  let lo = 0;
  let hi = marks.length - 1;
  let found = "";
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    if (marks[mid][0] <= line) {
      found = marks[mid][1];
      lo = mid + 1;
    } else {
      hi = mid - 1;
    }
  }
  return found;
}

const EVALUATOR = /(?:^|\/)(?:dist\/)?src\/(?:evaluate|environment|lifecycle|host|image|link|construct|limits|templates|math|color)\.(?:ts|js)$|spike-compiled\/compiled-app\.mjs$/;
const OPLOG = /session\/(?:commit|sink|value-sink)\.ts$/;
const SESSION = /runtime\/typescript\/src\/session\//;
const DOMSINK = /web\/(?:src|dist\/src)\/session\/dom-sink\.(?:ts|js)$/;

export const PHASES = ["handler", "patch", "bodies", "engine", "oplog", "domsink", "gc", "rest"];

/**
 * The milliseconds of each phase in `profile` (a CDP `Profiler.Profile`), from `from` to `to` (µs
 * of the profile's clock; the whole profile by default). Idle and `(program)` samples count as
 * neither script nor phase.
 */
export function splitProfile(profile, maps, { from = -Infinity, to = Infinity, debug, app } = {}) {
  const byId = new Map(profile.nodes.map((n) => [n.id, n]));
  const parent = new Map();
  for (const n of profile.nodes) {
    for (const c of n.children ?? []) {
      parent.set(c, n.id);
    }
  }
  const memo = new Map();
  const classify = (id) => {
    const known = memo.get(id);
    if (known !== undefined) {
      return known;
    }
    const stack = [];
    for (let at = id; at !== undefined; at = parent.get(at)) {
      stack.push(byId.get(at));
    }
    const leafName = stack[0].callFrame.functionName;
    let phase;
    if (leafName === "(idle)" || leafName === "(program)" || leafName === "(root)") {
      phase = "idle";
    } else if (leafName === "(garbage collector)") {
      phase = "gc";
    } else if (app !== undefined && !stack.some((n) => n.callFrame.url === app)) {
      // Not under the page's bundle: the harness's injected scripts (Playwright's polling).
      phase = "idle";
    } else {
      const modules = stack.map((n) => moduleOf(maps, n.callFrame.url, n.callFrame.lineNumber));
      const inner = modules.findIndex((m) => SESSION.test(m) || DOMSINK.test(m));
      if (stack.some((n) => n.callFrame.functionName === "runHandler")) {
        // Split: the evaluator's share (the handler body, the functions, normalization) and the
        // session's (the dispatch, the state patch and its checks), by the innermost of the two.
        const evaluator = modules.findIndex((m) => EVALUATOR.test(m) || m.startsWith("internals:"));
        phase = evaluator >= 0 && (inner < 0 || evaluator < inner) ? "handler" : "patch";
      } else if (inner < 0) {
        phase = "rest";
      } else if (DOMSINK.test(modules[inner])) {
        phase = "domsink";
      } else if (OPLOG.test(modules[inner])) {
        phase = "oplog";
      } else if (modules.slice(0, inner).some((m) => EVALUATOR.test(m) || m.startsWith("internals:"))) {
        phase = "bodies";
      } else {
        phase = "engine";
      }
    }
    memo.set(id, phase);
    return phase;
  };
  const out = Object.fromEntries(PHASES.map((p) => [p, 0]));
  let t = profile.startTime;
  for (let i = 0; i < profile.samples.length; i++) {
    t += profile.timeDeltas[i];
    const next = i + 1 < profile.samples.length ? profile.timeDeltas[i + 1] : 0;
    if (t < from || t > to) {
      continue;
    }
    const phase = classify(profile.samples[i]);
    if (phase !== "idle") {
      out[phase] += next / 1000;
      if (debug !== undefined && phase === debug.phase) {
        let at = profile.samples[i];
        const names = [];
        while (at !== undefined && names.length < debug.depth) {
          const n = byId.get(at);
          names.push(`${n.callFrame.functionName || "(anon)"}@${moduleOf(maps, n.callFrame.url, n.callFrame.lineNumber).split("/").pop()}`);
          at = parent.get(at);
        }
        const key = names.join(" < ");
        debug.top.set(key, (debug.top.get(key) ?? 0) + next / 1000);
      }
    }
  }
  out.script = PHASES.reduce((sum, p) => sum + out[p], 0);
  return out;
}

export const median = (values) => {
  const sorted = [...values].sort((a, b) => a - b);
  const middle = sorted.length >> 1;
  return sorted.length % 2 === 1 ? sorted[middle] : (sorted[middle - 1] + sorted[middle]) / 2;
};

/** The median of each phase over several splits. */
export function medianSplit(splits) {
  const out = {};
  for (const key of [...PHASES, "script"]) {
    out[key] = +median(splits.map((s) => s[key])).toFixed(2);
  }
  return out;
}

/**
 * The phases as shares of the profiled script time summed over several splits, scaled to `wall`,
 * the step's unprofiled median: the profiler slows the step, and the shares are what it reports
 * more steadily than each sample's phase.
 */
export function shareSplit(splits, wall) {
  const sum = Object.fromEntries([...PHASES, "script"].map((p) => [p, splits.reduce((s, x) => s + x[p], 0)]));
  const out = { wall: +wall.toFixed(2) };
  for (const p of PHASES) {
    out[p] = +((sum[p] / sum.script) * wall).toFixed(2);
  }
  out.shares = Object.fromEntries(PHASES.map((p) => [p, +(sum[p] / sum.script).toFixed(3)]));
  return out;
}
