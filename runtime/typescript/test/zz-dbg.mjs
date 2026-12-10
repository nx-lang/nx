import { readFileSync } from "node:fs";
import { HostMirror, encodeDispatch } from "@nx-lang/value-stream";
import * as m from "../dist/src/session/metered.js";
import { link, loadProgram, dispatchValue } from "./session-runner.mjs";
const script = JSON.parse(readFileSync(process.argv[2], "utf8"));
const upto = Number(process.argv[3]);
const session = m.startSession(link(loadProgram(script.program), script.module), { root: script.root, arguments: script.arguments, environment: script.environment, limits: script.options });
let mirror = new HostMirror(); mirror.apply(session.firstBatch);
const show = (i) => { const d = m.$session.dump(session); console.log(i, "now.args", JSON.stringify(d.now.arguments), "flushed.args", JSON.stringify(d.flushed?.arguments), Object.keys(d)); };
for (let i = 0; i <= upto; i++) {
  const step = script.steps[i]; const kind = Object.keys(step)[0];
  try {
    if (kind === "flush") { const b = session.flush(); if (b) mirror.apply(b); }
    else if (kind === "setArguments") session.setArguments(step.setArguments);
    else if (kind === "setEnvironment") session.setEnvironment(step.setEnvironment);
    else if (kind === "dispatch") session.dispatch(encodeDispatch({ epoch: mirror.epoch, sequence: session.nextDispatchSequence, dispatches: step.dispatch.map((d) => ({ token: d.token, value: dispatchValue(mirror, d.action) })) }));
  } catch (e) { console.log(i, "fails", e.diagnostics?.[0]?.code ?? e); }
  if (i >= Number(process.argv[4] ?? 0)) show(i + " " + kind);
}
