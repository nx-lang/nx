/**
 * The environment: declarations, layers, overrides, formulas and provide scopes.
 */
import { Cursor, NX_IR_FLAGGED, NX_IR_NONE, NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V4, fail, layouts, nodeKinds, } from "./image.js";
import { isPlainInput, readHostValue, requirePlainRecord, } from "./host.js";
import { NxFragment, applyRecordUpdate, carryOrigin, charge, contentTypeName, declarationContext, describeValue, evalNode, holdsFragment, isObject, normalizeValue, originated, resolveReference, } from "./evaluate.js";
import { isActionHandler } from "./lifecycle.js";
// ------------------------------------------------------------------------------------------------
// Environment values
// ------------------------------------------------------------------------------------------------
/** The prefix of an environment declaration's name in an image: `env.colorMode`. */
const environmentPrefix = "env.";
/** The `$type` of a bundle, the value an `envUpdate` node makes. */
const bundleTypeName = "env.Update";
/** The field of a bundle that holds its entries. */
const bundleEntriesField = "$entries";
/** The reserved field of a component descriptor that carries the overrides around it. */
export const environmentField = "$env";
/**
 * The environment a call runs in: the root values a host gives, then the overrides of each
 * component descriptor down to an instance. Immutable: {@link NxEnvironment.enter} answers a new
 * one. Make one with {@link environment}.
 */
export class NxEnvironment {
    /** The root values, by the names the host gave them. */
    roots;
    /** The overrides entered, outermost first. */
    entries;
    /** @internal Use {@link environment}. */
    constructor(roots, entries) {
        this.roots = Object.freeze(roots.slice());
        this.entries = Object.freeze(entries.slice());
        Object.freeze(this);
    }
    /**
     * This environment extended with the overrides a component descriptor's `$env` carries, inside
     * the ones it holds: the environment to initialize, render or dispatch the descriptor's
     * component in. A descriptor without `$env` answers this environment. A malformed `$env` is
     * refused with `nx-ir-boundary-type`. The values are checked when a call is given the result.
     */
    enter(descriptor) {
        if (!isPlainInput(descriptor)) {
            return this;
        }
        const entries = parseEnvironmentEntries(descriptor[environmentField]);
        return entries.length === 0 ? this : new NxEnvironment(this.roots, [...this.entries, ...entries]);
    }
}
/** The environment with no root values, which a call given none runs in. */
export const rootEnvironment = new NxEnvironment([], []);
/**
 * An environment of root values, named as the program's environment values are: `colorMode`
 * when exactly one module of the program declares one of that name, and `identity::colorMode`
 * always. Each value is checked against its declared type when a call is given the environment;
 * an unknown name fails it with `nx-ir-environment-name`.
 */
export function environment(values = {}) {
    requirePlainRecord(values, "the root environment values");
    return new NxEnvironment(Object.entries(values).filter((entry) => entry[1] !== undefined), []);
}
function malformedEnvironment(message) {
    fail("nx-ir-boundary-type", `A component descriptor's '$env' is malformed: ${message}.`);
}
/** The entries of a `$env` value in host form. */
function parseEnvironmentEntries(carried) {
    if (carried === undefined || carried === null) {
        return [];
    }
    if (!Array.isArray(carried)) {
        malformedEnvironment("it is not a list");
    }
    return carried.map(parseEnvironmentEntry);
}
function parseEnvironmentEntry(item) {
    if (!isPlainInput(item)) {
        malformedEnvironment("an entry is not a record");
    }
    const entry = item;
    if ("bundle" in entry && entry.bundle !== undefined) {
        if (!Array.isArray(entry.bundle)) {
            malformedEnvironment("a 'bundle' entry is not a list");
        }
        return { bundle: entry.bundle.map(parseEnvironmentEntry) };
    }
    const value = entry.value;
    if (typeof value !== "string") {
        malformedEnvironment("an entry has no 'value' string");
    }
    const path = entry.path;
    let fields;
    if (path === undefined || path === null) {
        fields = [];
    }
    else if (typeof path === "string") {
        fields = [path];
    }
    else if (Array.isArray(path)) {
        fields = path.map((field) => {
            if (typeof field !== "string") {
                malformedEnvironment("a 'path' entry is not a string");
            }
            return field;
        });
    }
    else {
        malformedEnvironment("an entry's 'path' is not a list");
    }
    if ("formula" in entry && entry.formula !== undefined) {
        checkFormulaShape(entry.formula);
        return { value, path: fields, formula: entry.formula };
    }
    if (!("to" in entry) || entry.to === undefined) {
        malformedEnvironment("an entry has no 'to' and no 'formula'");
    }
    return { value, path: fields, to: entry.to };
}
/** Checks that a `formula` is `{module, declaration, node, fingerprint, locals}`. */
function checkFormulaShape(formula) {
    if (!isPlainInput(formula)) {
        malformedEnvironment("a 'formula' is not a record");
    }
    const record = formula;
    for (const name of ["module", "declaration", "fingerprint"]) {
        if (typeof record[name] !== "string") {
            malformedEnvironment(`a 'formula' has no '${name}' string`);
        }
    }
    if (typeof record.node !== "number" || !Number.isInteger(record.node) || record.node < 0) {
        malformedEnvironment("a 'formula' has no 'node' index");
    }
    if (record.locals !== undefined && record.locals !== null && !isPlainInput(record.locals)) {
        malformedEnvironment("a 'formula's 'locals' is not a record");
    }
}
/** Props without the reserved `$env` field, which is not a prop: a host may pass a descriptor's fields as they are. */
export function withoutEnvironment(props) {
    if (!Object.hasOwn(props, environmentField)) {
        return props;
    }
    const { [environmentField]: _env, ...rest } = props;
    return rest;
}
const environmentIndexes = new WeakMap();
function environmentKey(linked, declaration) {
    return `${linked.module.identity}::${declaration.name.slice(environmentPrefix.length)}`;
}
/** The program's environment index, built on first use. */
export function environmentIndex(program) {
    const known = environmentIndexes.get(program);
    if (known !== undefined) {
        return known;
    }
    const qualified = new Map();
    const simple = new Map();
    const componentNames = new Set();
    const formulas = new Map();
    const modules = new Set([program.entry, ...program.modulesByIdentity.values()]);
    for (const linked of modules) {
        formulas.set(linked, formulaNodes(linked.module.artifact));
        for (const declaration of linked.module.declarations) {
            // An external component's descriptor is the host's to interpret, like an intrinsic element.
            if (declaration.kind.tag === "component" && declaration.kind.body >= 0) {
                componentNames.add(declaration.name);
            }
            if (declaration.kind.tag !== "environment" || !declaration.name.startsWith(environmentPrefix)) {
                continue;
            }
            const key = environmentKey(linked, declaration);
            const found = { key, linked, declaration, default: declaration.kind.default, ty: declaration.kind.ty };
            qualified.set(key, found);
            const name = declaration.name.slice(environmentPrefix.length);
            simple.set(name, [...(simple.get(name) ?? []), found]);
        }
    }
    const providesDeclaration = program.entry.module.declarationsByName.get("$provides");
    const provides = providesDeclaration?.kind.tag === "provides"
        ? { linked: program.entry, declaration: providesDeclaration, list: providesDeclaration.kind.provides }
        : undefined;
    const hasContent = [...modules].some((linked) => linked.module.artifact.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V4));
    const index = { qualified, simple, componentNames, provides, formulas, hasContent };
    environmentIndexes.set(program, index);
    return index;
}
/** The value nodes of an image's formula overrides. */
function formulaNodes(image) {
    const found = new Set();
    for (let index = 0; index < image.entryCount("nodes"); index += 1) {
        const entry = image.entry("nodes", index);
        if (entry[0] !== nodeKinds.envProvide && entry[0] !== nodeKinds.envUpdate) {
            continue;
        }
        for (const override of readOverrideCells(entry, 1).overrides) {
            if (override.formula) {
                found.add(override.value);
            }
        }
    }
    return found;
}
/** The declaration a host names a root value by: a qualified name, or a simple name exactly one environment value has. */
export function environmentByHostName(index, name) {
    const qualified = index.qualified.get(name);
    if (qualified !== undefined) {
        return qualified;
    }
    const candidates = index.simple.get(name) ?? [];
    if (candidates.length === 1) {
        return candidates[0];
    }
    if (candidates.length > 1) {
        const modules = candidates.map((candidate) => candidate.key).sort();
        fail("nx-ir-environment-name", `Environment value '${name}' is declared more than once in the program (${modules.join(", ")}); name it as 'identity::${name}'.`);
    }
    fail("nx-ir-environment-name", `The program declares no environment value named '${name}'.`);
}
/**
 * A track that makes each of its lists when it is first asked for: a computation that reads no
 * environment value, which is most, asks for none of them.
 */
class Track {
    kind;
    low = undefined;
    heldLeaves = undefined;
    heldInputs = undefined;
    heldEdges = undefined;
    heldOwn = undefined;
    constructor(kind) {
        this.kind = kind;
    }
    get leaves() {
        return (this.heldLeaves ??= new Set());
    }
    get inputs() {
        return (this.heldInputs ??= []);
    }
    get edges() {
        return (this.heldEdges ??= []);
    }
    get ownInputs() {
        return (this.heldOwn ??= []);
    }
    get hasInputs() {
        return this.heldInputs !== undefined && this.heldInputs.length > 0;
    }
}
/** A new track of kind `kind`, with nothing read. */
export function newTrack(kind) {
    return new Track(kind);
}
/** Adds a direct input to a track, once: an edge by its variant, a read by its key, and what a result holds of its place by its kind. */
export function addInput(track, input) {
    const keyed = (kind) => kind === "root" || kind === "override" || kind === "unchecked";
    const known = track.inputs.some((held) => {
        if (held.kind === "edge" || input.kind === "edge") {
            return held.kind === "edge" && input.kind === "edge" && held.id === input.id;
        }
        return keyed(held.kind) && keyed(input.kind)
            ? held.key === input.key
            : held.kind === input.kind;
    });
    if (!known) {
        track.inputs.push(input);
    }
}
/** Adds a use of variant `variant` to a track: one of the variants a read used, or an edge of anything else. */
function addEdge(track, variant) {
    if (track.kind === "read") {
        if (!track.edges.includes(variant)) {
            track.edges.push(variant);
        }
        return;
    }
    addInput(track, { kind: "edge", id: variant });
}
function lowest(left, right) {
    return left === undefined ? right : right === undefined ? left : Math.min(left, right);
}
/**
 * Adds a use of a derived result to the track that encloses it: its variant as an edge or, for a
 * result that was not kept, its direct inputs; the lowest layer the call pushed that it met; and
 * the values it read.
 */
export function addUse(state, use) {
    const top = state.tracks?.[state.tracks.length - 1];
    if (top === undefined || use === undefined) {
        return;
    }
    for (const leaf of use.leaves) {
        top.leaves.add(leaf);
    }
    top.low = lowest(top.low, use.passed);
    if (use.variant !== undefined) {
        addEdge(top, use.variant);
        return;
    }
    for (const input of use.inputs ?? []) {
        addInput(top, input);
    }
}
/** How many direct inputs and edges the innermost track holds, for {@link takeOwnInputs}. */
function inputsMark(state) {
    const top = state.tracks?.[state.tracks.length - 1];
    return top === undefined ? undefined : [top.inputs.length, top.edges.length];
}
/**
 * Moves the direct inputs and edges the innermost track, a read's, recorded since `mark` among the
 * inputs of the sources of the call's own layers.
 */
function takeOwnInputs(state, mark) {
    const top = state.tracks?.[state.tracks.length - 1];
    if (mark === undefined || top === undefined) {
        return;
    }
    const [inputs, edges] = mark;
    if (inputs < top.inputs.length) {
        top.ownInputs.push(...top.inputs.splice(inputs));
    }
    if (edges < top.edges.length) {
        for (const id of top.edges.splice(edges)) {
            top.ownInputs.push({ kind: "edge", id });
        }
    }
}
/**
 * Ends the track of a read of `key` that found its value as `info` says, and adds the read to the
 * track around it.
 *
 * <para>A read no layer of the place sets is a root read, with the kept results that supplied it,
 * followed by the direct inputs of what it evaluated on its way that no kept result stands for. A
 * read a layer of the place sets is an override-supplied read, whose value stands for everything
 * beneath the call's own layers, followed by the direct inputs of the sources of those layers. When
 * a source of it was evaluated under a layer the call pushed itself, the value it found is not one
 * a lookup at the place gives, so the read counts as changed at every check. A read the call's own
 * layer sets wholly, and a read inside a source that is not one of the call's own layers, add only
 * what they evaluated.</para>
 */
function endRead(state, key, info) {
    const tracks = state.tracks;
    const track = tracks.pop();
    const parent = tracks[tracks.length - 1];
    if (parent === undefined) {
        return;
    }
    if (!info.ownWhole) {
        track.leaves.add(key);
    }
    for (const leaf of track.leaves) {
        parent.leaves.add(leaf);
    }
    const nested = track.low;
    // What the read met on its way, nested evaluations included.
    parent.low = lowest(parent.low, lowest(nested, info.low));
    let forwardEdges = true;
    if (!info.ownWhole && !info.capped) {
        if (info.host) {
            if (nested === undefined) {
                // The value found beneath the call's own layers stands for the place's sources, but not
                // for the formulas of the call's own path overrides on top of it, whose direct inputs
                // alone follow it.
                if (info.beneath !== undefined) {
                    addInput(parent, { kind: "override", key, value: info.beneath, lookup: [...track.leaves] });
                }
                for (const input of track.ownInputs) {
                    addInput(parent, input);
                }
                return;
            }
            // A source was evaluated under a layer the call pushed itself: what it found there cannot
            // be compared with a lookup at the place.
            addInput(parent, { kind: "unchecked", key });
        }
        else {
            addInput(parent, { kind: "root", key, edges: [...track.edges] });
            forwardEdges = false;
        }
    }
    if (forwardEdges) {
        for (const edge of track.edges) {
            addEdge(parent, edge);
        }
    }
    for (const input of track.ownInputs) {
        addInput(parent, input);
    }
    for (const input of track.inputs) {
        addInput(parent, input);
    }
}
/** A new environment state, with no layers, roots or kept results. */
export function newEnvironmentState() {
    return {
        layers: [], base: 0, roots: new Map(), nextId: 0, derived: new Map(), evaluating: [], provided: [], providedBase: 0,
        tracks: undefined,
    };
}
/** The overrides a handler made now captures: the list on top of `provided`. Capturing costs nothing. */
export function capturedOverrides(state) {
    const levels = state.provided;
    const top = levels[levels.length - 1];
    if (top === undefined) {
        return [];
    }
    if (top.around === undefined) {
        // The levels from the nearest one that holds its list, or the whole list, up to the top, each
        // one's entries after those of the levels below it.
        let start = levels.length - 1;
        while (start > 0 && !levels[start].whole && levels[start].around === undefined) {
            start -= 1;
        }
        const first = levels[start];
        const below = first.around ?? first.own;
        top.around = start === levels.length - 1 ? below : [...below, ...levels.slice(start + 1).flatMap((level) => level.own)];
    }
    return top.around;
}
/**
 * Runs `work` with a handler's captured overrides inside the environment of the call, as the
 * overrides of `envProvide` nodes around it would be: the call's own layers, each with an identity
 * of its own, a bundle's entries one layer each. Applying them costs nothing, and a value is not
 * checked against its type again.
 */
export function withCapturedOverrides(context, nodeIndex, captured, work) {
    if (captured === undefined || captured.length === 0) {
        return work();
    }
    const state = context.evaluation.env;
    const index = environmentIndex(context.program);
    const layers = [];
    for (const item of captured) {
        const bundle = isObject(item) && item.bundle !== undefined;
        const entries = [];
        bundleEntriesOf(context, nodeIndex, [item], index, entries);
        for (const { target, path, source } of entries) {
            layers.push({ set: true, key: target.key, path, source, bundle });
        }
    }
    const depth = state.layers.length;
    state.provided.push({ own: captured, whole: true });
    for (const layer of layers) {
        pushEnvironmentLayer(state, layer);
    }
    try {
        return work();
    }
    finally {
        state.layers.length = depth;
        state.provided.pop();
    }
}
/**
 * Runs `work` as a markup formula's run: its stamps, `$env` entries outermost first, are layers for
 * the run's reads, as the overrides of `envProvide` nodes around it would be, and `around` is the
 * whole list a handler made during the run captures. Applying them costs nothing.
 */
export function withRunEnvironment(context, nodeIndex, stamps, around, work) {
    const state = context.evaluation.env;
    const index = environmentIndex(context.program);
    const layers = [];
    for (const item of stamps) {
        const bundle = isObject(item) && item.bundle !== undefined;
        const entries = [];
        bundleEntriesOf(context, nodeIndex, [item], index, entries);
        for (const { target, path, source } of entries) {
            layers.push({ set: true, key: target.key, path, source, bundle });
        }
    }
    const depth = state.layers.length;
    state.provided.push({ own: around, whole: true });
    for (const layer of layers) {
        pushEnvironmentLayer(state, layer);
    }
    try {
        return work();
    }
    finally {
        state.layers.length = depth;
        state.provided.pop();
    }
}
/**
 * Runs `work` in the environment `environment` names and no other: the host's layers, then the
 * entries of `environment`, a list of `$env` entries, outermost first. The layers of the provides
 * being evaluated around the call are set aside for the length of it, and a handler made by `work`
 * captures `around`, then the provides `work` evaluates around it, and nothing of `environment`.
 * The template engine runs each computation this way, in the environment of its place.
 */
export function inEnvironment(context, nodeIndex, environment, around, work) {
    const state = context.evaluation.env;
    const base = Math.min(state.base, state.layers.length);
    // The usual place has no provide being evaluated around it, and nothing to set aside.
    const layers = state.layers.length > base ? state.layers.splice(base) : undefined;
    const provided = state.provided;
    const providedBase = state.providedBase;
    state.provided = [];
    try {
        // The environment's entries are layers of the place for the length of the work: a read of a
        // value one of them sets is a read of the place's value. This is `withRunEnvironment` with
        // the work written in place, for a place with no entry, which is most places.
        if (environment.length > 0) {
            const index = environmentIndex(context.program);
            const pushed = [];
            for (const item of environment) {
                const bundle = isObject(item) && item.bundle !== undefined;
                const entries = [];
                bundleEntriesOf(context, nodeIndex, [item], index, entries);
                for (const { target, path, source } of entries) {
                    pushed.push({ set: true, key: target.key, path, source, bundle });
                }
            }
            state.provided.push({ own: around, whole: true });
            for (const layer of pushed) {
                pushEnvironmentLayer(state, layer);
            }
        }
        else {
            state.provided.push({ own: around, whole: true });
        }
        state.base = state.layers.length;
        state.providedBase = state.provided.length;
        return work(context);
    }
    finally {
        state.base = base;
        state.providedBase = providedBase;
        state.layers.length = base;
        if (layers !== undefined) {
            state.layers.push(...layers);
        }
        state.provided = provided;
    }
}
/** Whether a layer of the place, below the call's own, sets `key` wholly or at a path. */
export function placeSets(state, key) {
    for (let position = 0; position < state.base; position += 1) {
        const layer = state.layers[position];
        if (layer.set && layer.key === key) {
            return true;
        }
    }
    return false;
}
/** Whether a layer the call pushed itself, below `start`, sets or caps one of `keys`. */
export function pushedTouches(state, keys, start) {
    const wanted = new Set(keys);
    for (let position = state.base; position < Math.min(start, state.layers.length); position += 1) {
        if (wanted.has(state.layers[position].key)) {
            return true;
        }
    }
    return false;
}
/** The value of the environment value with key `key` where the evaluation stands. */
export function environmentValueOf(context, key) {
    const target = environmentIndex(context.program).qualified.get(key);
    if (target === undefined) {
        fail("nx-ir-environment-name", `The program declares no environment value '${key}'.`);
    }
    return environmentValue({ ...declarationContext(context.program, target.linked, target.declaration, context.evaluation), depth: 0 }, undefined, target);
}
/** Pushes `layer`, giving it the next identity of the call. */
export function pushEnvironmentLayer(state, layer) {
    state.layers.push({ ...layer, id: state.nextId });
    state.nextId += 1;
}
/**
 * The token of `key` over the layers below `start`: the identity of the topmost of them that sets
 * or caps `key`, or `undefined` when none does.
 */
function environmentToken(state, key, start) {
    for (let position = Math.min(start, state.layers.length) - 1; position >= 0; position -= 1) {
        const layer = state.layers[position];
        if (layer.key === key) {
            return layer.id;
        }
    }
    return undefined;
}
/** Notes a read of `key` in every derived evaluation under way, with its token over the layers below where each began. */
function noteEnvironmentRead(state, key) {
    for (const recording of state.evaluating) {
        if (!recording.reads.has(key)) {
            recording.reads.set(key, environmentToken(state, key, recording.start));
        }
    }
}
/**
 * `key`'s kept result when every value it read has the same token here, or else `work` evaluated,
 * kept and returned. A reused result's reads are added to every derived evaluation under way, with
 * their tokens computed again over the layers below where each began. A failure ends the call, so
 * it is never kept. This is the rule the Rust runtime follows, so both make the same decisions.
 */
export function derivedResult(evaluation, key, source, work) {
    const state = evaluation.env;
    const start = state.layers.length;
    const kept = state.derived.get(key);
    if (kept !== undefined) {
        let holds = true;
        for (const [read, token] of kept.reads) {
            if (environmentToken(state, read, start) !== token) {
                holds = false;
                break;
            }
        }
        if (holds) {
            for (const read of kept.reads.keys()) {
                noteEnvironmentRead(state, read);
            }
            addUse(state, kept.tracked);
            return kept.value;
        }
    }
    const engine = evaluation.engine;
    if (engine === undefined) {
        const recording = { start, reads: new Map() };
        state.evaluating.push(recording);
        let value;
        try {
            value = work();
        }
        finally {
            state.evaluating.pop();
        }
        state.derived.set(key, { value, reads: recording.reads, tracked: undefined });
        return value;
    }
    return derivedForEngine(evaluation, engine, key, source, start, work);
}
/** `derivedResult` in a call the template engine makes, which keeps results from one computation to the next. */
function derivedForEngine(evaluation, engine, key, source, start, work) {
    const state = evaluation.env;
    const taken = engine.takeKept(evaluation, key, start);
    if (taken !== undefined) {
        return taken.value;
    }
    const recording = { start, reads: new Map() };
    state.evaluating.push(recording);
    const tracks = state.tracks;
    const depth = tracks.length;
    const track = newTrack("derived");
    tracks.push(track);
    const mark = engine.beginDerived();
    let value;
    try {
        value = work();
    }
    finally {
        state.evaluating.pop();
        tracks.length = depth;
    }
    // A layer at or above where the evaluation began is its own.
    const passed = track.low !== undefined && track.low < start ? track.low : undefined;
    const ended = engine.endDerived(mark, evaluation, key, source, value, track, passed);
    // A kept result's use is an edge to its variant; any other gives its direct inputs to what encloses it.
    const tracked = {
        variant: ended.variant, passed, leaves: track.leaves, inputs: ended.variant === undefined ? track.inputs : undefined,
    };
    addUse(state, tracked);
    // A result that holds a fragment, or what a fragment or a handler in it captured, is the
    // result of this use only.
    if (ended.reusable && !holdsFragment(value)) {
        state.derived.set(key, { value, reads: recording.reads, tracked });
    }
    return value;
}
/**
 * Enters variant `variant` of the engine's kept results into the call's own reuse as the result of
 * `key`, as if it had been evaluated at the call's start: its reads, `leaves`, with the tokens they
 * have at a use that begins at `start`, noted in every derived evaluation under way, and the use
 * added to what tracks it. With `hold` false the call's own reuse does not keep it.
 */
export function enterKept(evaluation, key, start, value, variant, leaves, hold) {
    const state = evaluation.env;
    const reads = new Map();
    for (const leaf of leaves) {
        reads.set(leaf, environmentToken(state, leaf, start));
        noteEnvironmentRead(state, leaf);
    }
    const use = { variant, passed: undefined, leaves, inputs: undefined };
    addUse(state, use);
    if (hold) {
        state.derived.set(key, { value, reads, tracked: use });
    }
}
/** The engine's variant the call's last result of `key` is, when it is one. */
export function resolvedVariant(state, key) {
    return state.derived.get(key)?.tracked?.variant;
}
/**
 * Derived result `key`, which `source` describes, where the evaluation stands and at call depth
 * `depth`: reused, taken from the engine's kept results, or evaluated afresh. A top-level value or
 * a default is checked against its type; an entry-module provide's value, or a bundle provide's
 * bundle, is evaluated under the cap of the value it is evaluated for.
 */
export function derivedOf(program, evaluation, key, source, depth) {
    return derivedResult(evaluation, key, source, () => {
        switch (source.kind) {
            case "value": {
                const { linked, declaration } = source;
                if (declaration.kind.tag !== "value") {
                    fail("nx-ir-reference", "A kept value names a declaration that is not a value.");
                }
                const kind = declaration.kind;
                const declared = { ...declarationContext(program, linked, declaration, evaluation), depth };
                return derivedRun(declared, () => {
                    const value = evalNode(kind.value, declared);
                    return kind.ty === undefined ? value : normalizeValue(declared, kind.ty, value, `value '${declaration.name}'`);
                });
            }
            case "default": {
                const target = source.target;
                const declared = { ...declarationContext(program, target.linked, target.declaration, evaluation), depth };
                return derivedRun(declared, () => {
                    const evaluated = cappedEnvironment(evaluation, target.key, { exhausted: true }, () => evalNode(target.default, declared));
                    return normalizeValue(declared, target.ty, evaluated, `environment value '${target.key}'`);
                });
            }
            case "provide": {
                const provides = environmentIndex(program).provides;
                const provide = provides?.list[source.position];
                if (provides === undefined || provide === undefined) {
                    fail("nx-ir-reference", "A kept provide names no provide of the entry module.");
                }
                const providesContext = { ...declarationContext(program, provides.linked, provides.declaration, evaluation), depth };
                return derivedRun(providesContext, () => cappedEnvironment(evaluation, source.key, { provide: source.position }, () => evalNode(provide.value, providesContext)));
            }
        }
    });
}
/**
 * Resolves and checks the environment a call was given, before anything is evaluated. A root
 * value of an unknown name, or of the wrong type, fails the call. A formula is checked only for
 * its shape here, and refused at the read that evaluates it if it is not one of the program's.
 */
export function beginEnvironment(program, evaluation) {
    const given = evaluation.environment;
    if (given.roots.length === 0 && given.entries.length === 0) {
        return;
    }
    const index = environmentIndex(program);
    const state = evaluation.env;
    for (const [name, value] of given.roots) {
        const target = environmentByHostName(index, name);
        state.roots.set(target.key, hostEnvironmentValue(program, evaluation, target, [], value, name));
    }
    const layers = [];
    for (const entry of given.entries) {
        hostEnvironmentLayers(program, evaluation, index, entry, false, layers);
    }
    for (const layer of layers) {
        pushEnvironmentLayer(state, layer);
    }
    state.base = state.layers.length;
}
/** The layers one host `$env` entry gives: one, or one for each entry of a bundle. */
function hostEnvironmentLayers(program, evaluation, index, entry, bundle, layers) {
    if ("bundle" in entry) {
        for (const inner of entry.bundle) {
            hostEnvironmentLayers(program, evaluation, index, inner, true, layers);
        }
        return;
    }
    const target = index.qualified.get(entry.value);
    if (target === undefined) {
        fail("nx-ir-environment-name", `A '$env' entry names '${entry.value}', which the program does not declare.`);
    }
    let source;
    if ("formula" in entry) {
        source = { formula: formulaFromData(program, readHostValue(entry.formula, "an environment formula")) };
    }
    else if (bundle) {
        // A bundle entry may hold an update record that patches the value, which the value's own
        // type does not describe.
        source = { value: readHostValue(entry.to, `environment value '${entry.value}'`) };
    }
    else {
        source = { value: hostEnvironmentValue(program, evaluation, target, entry.path, entry.to, entry.value) };
    }
    layers.push({ set: true, key: target.key, path: entry.path, source, bundle });
}
/** A value the host gave for `target` at `path`, read and checked against the type there. */
function hostEnvironmentValue(program, evaluation, target, path, value, name) {
    const { context, ty } = environmentTypeAt(program, evaluation, target, path);
    const what = `environment value '${name}'`;
    return normalizeValue(context, ty, readHostValue(value, what), what);
}
/** The type of `target`'s value at `path`, with the context its references resolve in. */
function environmentTypeAt(program, evaluation, target, path) {
    let context = declarationContext(program, target.linked, target.declaration, evaluation);
    let ty = target.ty;
    for (const field of path) {
        let item = ty;
        while (item.kind === "seq") {
            item = item.item;
        }
        if (item.kind !== "nominal") {
            fail("nx-ir-environment", `Environment path field '${field}' names no record field.`);
        }
        const { linked, declaration } = resolveReference(context.linked, item.slot, item.name);
        if (declaration.kind.tag !== "record") {
            fail("nx-ir-environment", `Environment path field '${field}' names no record field.`);
        }
        const found = declaration.kind.fields.find((candidate) => candidate.name === field);
        if (found === undefined) {
            fail("nx-ir-environment", `Record '${declaration.name}' has no field '${field}' for an environment override.`);
        }
        context = declarationContext(program, linked, declaration, evaluation);
        ty = found.ty;
    }
    return { context, ty };
}
/** The environment declaration an `envRead` or override reference names. */
function environmentTarget(context, nodeIndex, slot, name) {
    const { linked, declaration } = resolveReference(context.linked, slot, name);
    const target = declaration.kind.tag === "environment" ? environmentIndex(context.program).qualified.get(environmentKey(linked, declaration)) : undefined;
    if (target === undefined) {
        fail("nx-ir-reference", `'${name}' is not an environment value.`, context, nodeIndex);
    }
    return target;
}
export function evalEnvironmentRead(context, nodeIndex, entry) {
    const image = context.linked.module.artifact;
    return environmentValue(context, nodeIndex, environmentTarget(context, nodeIndex, entry[1], image.string(entry[2])));
}
/**
 * The environment value `target` at a read.
 *
 * <para>The sources of a value, nearest first, are the layers of the stack from the top, then the
 * host's root value, the entry module's provides, last first, and the default. The first source
 * that sets the whole value is its base, and the field overrides on the way to it are applied to
 * the base, outermost first. A formula, a provide and the default are evaluated at the read, each
 * with a cap that makes a read of the value inside it see only the sources after it; a read of the
 * value while its default is evaluated is a cycle.</para>
 */
function environmentValue(context, nodeIndex, target) {
    const tracks = context.evaluation.env.tracks;
    if (tracks === undefined) {
        return readEnvironment(context, nodeIndex, target, undefined);
    }
    // In a call that tracks what it reads, the read is tracked: what it found, how, and what it
    // evaluated on its way.
    const depth = tracks.length;
    tracks.push(newTrack("read"));
    const info = { ownWhole: false, low: undefined, host: false, capped: false, beneath: undefined };
    let value;
    try {
        value = readEnvironment(context, nodeIndex, target, info);
    }
    catch (error) {
        tracks.length = depth;
        throw error;
    }
    tracks.length = depth + 1;
    endRead(context.evaluation.env, target.key, info);
    return value;
}
function readEnvironment(context, nodeIndex, target, info) {
    const state = context.evaluation.env;
    noteEnvironmentRead(state, target.key);
    const own = [];
    const beneath = [];
    let found;
    let providesBelow;
    let position = state.layers.length;
    while (position > 0) {
        position -= 1;
        const layer = state.layers[position];
        if (layer.key !== target.key) {
            continue;
        }
        if (!layer.set) {
            const below = layer.below;
            if (info !== undefined) {
                info.low = lowest(info.low, position);
                // A read inside the source of a layer the call pushed itself goes on to what is beneath
                // that layer, which a lookup at the place would find too. A read inside any other source
                // is one that source's read stands for.
                if (!("layer" in below && below.layer >= state.base)) {
                    info.capped = true;
                }
            }
            if ("layer" in below) {
                position = below.layer;
                continue;
            }
            if ("provide" in below) {
                providesBelow = below.provide;
                break;
            }
            environmentCycle(context, nodeIndex, target);
        }
        const isOwn = position >= state.base;
        if (info !== undefined) {
            if (isOwn) {
                info.low = lowest(info.low, position);
            }
            else {
                info.host = true;
            }
        }
        const mark = isOwn && info !== undefined ? inputsMark(state) : undefined;
        const value = environmentSourceValue(context, nodeIndex, target, { layer: position }, layer.source, layer);
        takeOwnInputs(state, mark);
        const patch = layer.bundle && isUpdateRecordValue(value);
        if (layer.path.length === 0 && !patch) {
            if (isOwn) {
                // Set by the call itself: nothing beneath it is read.
                if (info !== undefined) {
                    info.ownWhole = true;
                }
                return applyPendingOverrides(context, nodeIndex, value, own);
            }
            found = value;
            break;
        }
        (isOwn ? own : beneath).push({ path: layer.path, value, patch });
    }
    if (found === undefined && providesBelow === undefined) {
        found = state.roots.get(target.key);
    }
    const base = found !== undefined ? found : providedOrDefault(context, nodeIndex, target, providesBelow ?? Infinity);
    const value = applyPendingOverrides(context, nodeIndex, base, beneath);
    if (info !== undefined && !info.capped) {
        info.beneath = value;
    }
    return applyPendingOverrides(context, nodeIndex, value, own);
}
/** Whether a value is an update record, which a bundle entry applies as a patch. */
function isUpdateRecordValue(value) {
    return isObject(value) && typeof value.$type === "string" && value.$type.endsWith(".Update");
}
/** A qualified name, `identity::name`, without its module. */
function shortEnvironmentName(key) {
    const at = key.lastIndexOf("::");
    return at < 0 ? key : key.slice(at + 2);
}
/** Fails a read of `target` while its default is evaluated, naming the values on the way. */
function environmentCycle(context, nodeIndex, target) {
    const layers = context.evaluation.env.layers;
    let start = 0;
    for (let position = layers.length - 1; position >= 0; position -= 1) {
        const layer = layers[position];
        if (!layer.set && layer.key === target.key && "exhausted" in layer.below) {
            start = position;
            break;
        }
    }
    const path = [target.key];
    for (const layer of layers.slice(start)) {
        if (!layer.set && path[path.length - 1] !== layer.key) {
            path.push(layer.key);
        }
    }
    path.push(target.key);
    const named = path.map((key) => `'${shortEnvironmentName(key)}'`).join(" → ");
    fail("nx-ir-environment-cycle", `Environment value '${shortEnvironmentName(target.key)}' is read while its own default is being evaluated: ${named}.`, context, nodeIndex);
}
/**
 * What a source gives: its value, or a formula evaluated with reads of `target` capped at `below`.
 * A formula a layer holds is a derived result identified by that `layer`, reused while what it read
 * is unchanged; one of an entry-module bundle is evaluated at each read.
 */
function environmentSourceValue(context, nodeIndex, target, below, source, layer) {
    if ("value" in source) {
        return source.value;
    }
    const evaluate = () => cappedEnvironment(context.evaluation, target.key, below, () => evalEnvironmentFormula(context, nodeIndex, source.formula));
    return layer === undefined ? evaluate() : derivedResult(context.evaluation, layer, undefined, evaluate);
}
/** Evaluates a formula in the environment of the read, with its captured locals bound. */
function evalEnvironmentFormula(context, nodeIndex, formula) {
    if (formula.refused !== undefined || formula.linked === undefined || formula.declaration === undefined) {
        fail("nx-ir-boundary-type", `A formula an environment override carries is not one of this program's: ${formula.refused ?? "it is malformed"}.`, context, nodeIndex);
    }
    const frame = [];
    if (formula.locals.length > 0) {
        for (const [slot, name] of slotsRead(formula.linked, formula.node)) {
            const local = formula.locals.find(([known]) => known === name);
            if (local !== undefined) {
                frame[slot] = local[1];
            }
        }
    }
    const formulaContext = {
        program: context.program,
        linked: formula.linked,
        declaration: formula.declaration,
        frame,
        evaluation: context.evaluation,
        depth: context.depth,
    };
    return evalNode(formula.node, formulaContext);
}
/** The nodes an image node names, by walking its layout. */
export function nodeChildren(image, index) {
    const entry = image.entry("nodes", index);
    const layout = layouts.nodes[entry[0]];
    const children = [];
    if (layout === undefined) {
        return children;
    }
    const cursor = new Cursor(entry);
    cursor.position = 1;
    const walk = (ops) => {
        for (const op of ops) {
            if (typeof op === "object") {
                if ("trailing" in op) {
                    if (!cursor.finished) {
                        walk(op.trailing);
                    }
                    continue;
                }
                const cell = cursor.next();
                if ("flaggedList" in op) {
                    const flagged = (cell & NX_IR_FLAGGED) !== 0;
                    for (let element = 0; element < (cell & ~NX_IR_FLAGGED); element += 1) {
                        walk(op.flaggedList);
                        if (flagged) {
                            cursor.next();
                        }
                    }
                }
                else {
                    for (let element = 0; element < cell; element += 1) {
                        walk(op.list);
                    }
                }
                continue;
            }
            const cell = cursor.next();
            if (op === "node" || (op === "optNode" && cell !== NX_IR_NONE)) {
                children.push(cell);
            }
            else if (op === "ref" || op === "optRef" || op === "i64" || op === "f64") {
                cursor.next();
            }
        }
    };
    walk(layout);
    return children;
}
/** The slots node `root` of `linked` and the nodes beneath it read, with their names. */
export function slotsRead(linked, root) {
    const image = linked.module.artifact;
    const read = [];
    const stack = [root];
    const seen = new Set();
    while (stack.length > 0) {
        const index = stack.pop();
        if (seen.has(index)) {
            continue;
        }
        seen.add(index);
        const entry = image.entry("nodes", index);
        if (entry[0] === nodeKinds.slot) {
            read.push([entry[1], image.string(entry[2])]);
        }
        stack.push(...nodeChildren(image, index));
    }
    return read;
}
/** Captures the formula an override's value is, in the frame as it stands. Capturing costs one operation. */
function captureEnvironmentFormula(context, nodeIndex, value) {
    charge(context, nodeIndex, 1);
    const locals = [];
    const rendering = context.frame === context.evaluation.renderFrame;
    for (const [slot, name] of slotsRead(context.linked, value)) {
        if (rendering) {
            context.evaluation.renderRead[slot] = true;
        }
        const bound = slot < context.frame.length ? context.frame[slot] : undefined;
        if (bound !== undefined && locals.every(([known]) => known !== name)) {
            locals.push([name, bound]);
        }
    }
    locals.sort((left, right) => (left[0] < right[0] ? -1 : left[0] > right[0] ? 1 : 0));
    const data = {
        module: context.linked.module.identity,
        declaration: context.declaration.name,
        node: value,
        fingerprint: context.linked.module.fingerprint,
        locals: Object.fromEntries(locals),
    };
    return { linked: context.linked, declaration: context.declaration, node: value, locals, refused: undefined, data };
}
/** A formula from its canonical form, with the reason it is refused when it is not one of this program's. */
function formulaFromData(program, data) {
    const record = isObject(data) ? data : undefined;
    const identity = record?.module;
    const declarationName = record?.declaration;
    const node = record?.node;
    const fingerprint = record?.fingerprint;
    const localsValue = record?.locals;
    if (typeof identity !== "string" ||
        typeof declarationName !== "string" ||
        typeof node !== "number" ||
        typeof fingerprint !== "string" ||
        !(localsValue === undefined || isObject(localsValue) || (Array.isArray(localsValue) && localsValue.length === 0))) {
        fail("nx-ir-boundary-type", "An environment formula is malformed: it is not {module, declaration, node, fingerprint, locals}.");
    }
    const locals = isObject(localsValue) ? Object.entries(localsValue) : [];
    const refused = (reason) => ({
        linked: undefined,
        declaration: undefined,
        node,
        locals,
        refused: reason,
        data,
    });
    const linked = program.modulesByIdentity.get(identity);
    if (linked === undefined) {
        return refused(`module '${identity}' is not in the program`);
    }
    if (linked.module.fingerprint !== fingerprint) {
        return refused(`it was made by another build of '${identity}', whose fingerprint was ${fingerprint}`);
    }
    const declaration = linked.module.declarationsByName.get(declarationName);
    if (declaration === undefined) {
        return refused(`'${identity}' declares nothing named '${declarationName}'`);
    }
    if (!environmentIndex(program).formulas.get(linked)?.has(node)) {
        return refused(`node ${node} of '${identity}' is not the value of a formula override`);
    }
    return { linked, declaration, node, locals, refused: undefined, data };
}
/** `base` with `pending`, collected innermost first, applied outermost first. */
function applyPendingOverrides(context, nodeIndex, base, pending) {
    let value = base;
    for (let index = pending.length - 1; index >= 0; index -= 1) {
        const entry = pending[index];
        value = setEnvironmentPath(context, nodeIndex, value, entry.path, 0, entry.value, entry.patch);
    }
    return value;
}
/** `value` with `to` set at `path` from `at`, or with `to` applied there as an update record when `patch`. */
function setEnvironmentPath(context, nodeIndex, value, path, at, to, patch) {
    if (at === path.length) {
        if (!patch) {
            return to;
        }
        if (isObject(value) && isObject(to) && typeof value.$type === "string") {
            return carryOrigin(applyRecordUpdate(value, to), value, context.evaluation);
        }
        fail("nx-ir-environment", "An environment update record applies only to a record value.", context, nodeIndex);
    }
    const field = path[at];
    if (!isObject(value)) {
        fail("nx-ir-environment", `Environment override of field '${field}' needs a record value.`, context, nodeIndex);
    }
    const current = Object.hasOwn(value, field) ? value[field] : undefined;
    let next;
    if (current !== undefined) {
        next = setEnvironmentPath(context, nodeIndex, current, path, at + 1, to, patch);
    }
    else if (at + 1 === path.length && !patch) {
        next = to;
    }
    else {
        fail("nx-ir-environment", `Environment override of field '${field}' found the field empty.`, context, nodeIndex);
    }
    return carryOrigin({ ...value, [field]: next }, value, context.evaluation);
}
/**
 * The value `target` gets from the entry module's provides before `below`, or else from its
 * default, each evaluated in the environment of the read.
 */
function providedOrDefault(context, nodeIndex, target, below) {
    const evaluation = context.evaluation;
    const index = environmentIndex(context.program);
    const pending = [];
    const provides = index.provides;
    if (provides !== undefined) {
        const providesContext = {
            ...declarationContext(context.program, provides.linked, provides.declaration, evaluation),
            depth: context.depth,
        };
        for (let position = Math.min(below, provides.list.length) - 1; position >= 0; position -= 1) {
            const provide = provides.list[position];
            if (provide.target !== undefined) {
                const { linked, declaration } = resolveReference(provides.linked, provide.target.slot, provide.target.name);
                if (declaration.kind.tag !== "environment" || environmentKey(linked, declaration) !== target.key) {
                    continue;
                }
                const value = derivedOf(context.program, evaluation, `p${position}`, { kind: "provide", position, key: target.key }, context.depth);
                if (provide.path.length === 0) {
                    return applyPendingOverrides(context, nodeIndex, value, pending);
                }
                pending.push({ path: provide.path, value, patch: false });
            }
            else {
                const bundle = derivedOf(context.program, evaluation, `b${position}:${target.key}`, { kind: "provide", position, key: target.key }, context.depth);
                const entries = bundleEntries(providesContext, provide.value, bundle, index);
                for (let entry = entries.length - 1; entry >= 0; entry -= 1) {
                    const { target: set, path, source } = entries[entry];
                    if (set.key !== target.key) {
                        continue;
                    }
                    const value = environmentSourceValue(context, nodeIndex, target, { provide: position }, source);
                    const patch = isUpdateRecordValue(value);
                    if (path.length === 0 && !patch) {
                        return applyPendingOverrides(context, nodeIndex, value, pending);
                    }
                    pending.push({ path, value, patch });
                }
            }
        }
    }
    const value = derivedOf(context.program, evaluation, target, { kind: "default", target }, context.depth);
    return applyPendingOverrides(context, nodeIndex, value, pending);
}
/** Runs the evaluation of a derived result of `declared`'s declaration: one `derivedRun` event in a call the engine makes. */
function derivedRun(declared, work) {
    const engine = declared.evaluation.engine;
    return engine === undefined ? work() : engine.derived(declared, declared.linked, declared.declaration, work);
}
/** Runs `work` with a read of `key` seeing only the sources `below` gives. */
function cappedEnvironment(evaluation, key, below, work) {
    const layers = evaluation.env.layers;
    const depth = layers.length;
    pushEnvironmentLayer(evaluation.env, { set: false, key, below });
    try {
        return work();
    }
    finally {
        layers.length = depth;
    }
}
/** The `$entries` of a bundle value. */
function bundleItems(context, nodeIndex, bundle) {
    const entries = isObject(bundle) && bundle.$type === bundleTypeName ? bundle[bundleEntriesField] : undefined;
    if (!Array.isArray(entries)) {
        fail("nx-ir-environment", `A bundle needs an '${bundleTypeName}' value, got ${describeValue(bundle)}.`, context, nodeIndex);
    }
    return entries;
}
/** The entries of a bundle value, in order, a bundle entry's own entries in its place. */
function bundleEntries(context, nodeIndex, bundle, index) {
    const out = [];
    bundleEntriesOf(context, nodeIndex, bundleItems(context, nodeIndex, bundle), index, out);
    return out;
}
export function bundleEntriesOf(context, nodeIndex, items, index, out) {
    for (const entry of items) {
        if (isObject(entry) && entry.bundle !== undefined) {
            if (!Array.isArray(entry.bundle)) {
                fail("nx-ir-environment", `An '${bundleTypeName}' entry is malformed.`, context, nodeIndex);
            }
            bundleEntriesOf(context, nodeIndex, entry.bundle, index, out);
            continue;
        }
        const name = isObject(entry) ? entry.value : undefined;
        const path = isObject(entry) ? entry.path : undefined;
        const to = isObject(entry) ? entry.to : undefined;
        const formula = isObject(entry) ? entry.formula : undefined;
        if (typeof name !== "string" || path === undefined || (to === undefined) === (formula === undefined)) {
            fail("nx-ir-environment", `An '${bundleTypeName}' entry is malformed.`, context, nodeIndex);
        }
        const target = index.qualified.get(name);
        if (target === undefined) {
            fail("nx-ir-environment-name", `An '${bundleTypeName}' entry names '${name}', which the program does not declare.`, context, nodeIndex);
        }
        const fields = Array.isArray(path) ? path.filter((field) => typeof field === "string") : [];
        const source = formula !== undefined ? { formula: formulaFromData(context.program, formula) } : { value: to };
        out.push({ target, path: fields, source });
    }
}
function readOverrideCells(entry, at) {
    const count = entry[at];
    const flagged = (count & NX_IR_FLAGGED) !== 0;
    let position = at + 1;
    const overrides = [];
    for (let index = 0; index < (count & ~NX_IR_FLAGGED); index += 1) {
        const slot = entry[position];
        const target = slot === NX_IR_NONE ? undefined : [slot, entry[position + 1]];
        const length = entry[position + 2];
        const path = Array.from(entry.subarray(position + 3, position + 3 + length));
        const value = entry[position + 3 + length];
        position += 4 + length;
        let formula = false;
        if (flagged) {
            formula = entry[position] !== 0;
            position += 1;
        }
        overrides.push({ target, path, value, formula });
    }
    return { overrides, next: position };
}
/**
 * The overrides of an `envProvide` or `envUpdate` node, from cell `at`, evaluated in order
 * outside it: a formula captured, a bundle evaluated to its entries.
 */
function evalEnvironmentOverrides(context, nodeIndex, entry, at) {
    const { overrides, next } = readOverrideCells(entry, at);
    return { evaluated: evalOverrideCells(context, nodeIndex, overrides), next };
}
/** The overrides and the body of an `envProvide` node. */
export function provideCells(entry) {
    const { overrides, next } = readOverrideCells(entry, 1);
    return { overrides, body: entry[next] };
}
/** The `$env` entry one override of an `envProvide` node gives, evaluated outside the node. */
export function overrideEntry(context, nodeIndex, override) {
    const value = environmentEntryValues(evalOverrideCells(context, nodeIndex, [override]), true).pop();
    if (value === undefined) {
        fail("nx-ir-malformed", "An override gave no entry.", context, nodeIndex);
    }
    return value;
}
function evalOverrideCells(context, nodeIndex, overrides) {
    const image = context.linked.module.artifact;
    const evaluated = [];
    for (const override of overrides) {
        if (override.target === undefined) {
            const items = bundleItems(context, nodeIndex, evalNode(override.value, context));
            const entries = [];
            bundleEntriesOf(context, nodeIndex, items, environmentIndex(context.program), entries);
            evaluated.push({ bundle: entries, items });
            continue;
        }
        const target = environmentTarget(context, nodeIndex, override.target[0], image.string(override.target[1]));
        const path = override.path.map((field) => image.string(field));
        const source = override.formula
            ? { formula: captureEnvironmentFormula(context, nodeIndex, override.value) }
            : { value: evalNode(override.value, context) };
        evaluated.push({ set: { target, path, source } });
    }
    return evaluated;
}
/**
 * An `envProvide` node: the overrides evaluated outside, the body inside them, and the overrides
 * added to every component descriptor the result reaches.
 */
export function evalEnvironmentProvide(context, nodeIndex, entry) {
    const { evaluated, next } = evalEnvironmentOverrides(context, nodeIndex, entry, 1);
    const entries = environmentEntryValues(evaluated, true);
    const state = context.evaluation.env;
    const layers = state.layers;
    const depth = layers.length;
    state.provided.push({ own: entries, whole: false });
    for (const item of evaluated) {
        if ("set" in item) {
            pushEnvironmentLayer(state, { set: true, key: item.set.target.key, path: item.set.path, source: item.set.source, bundle: false });
        }
        else {
            for (const { target, path, source } of item.bundle) {
                pushEnvironmentLayer(state, { set: true, key: target.key, path, source, bundle: true });
            }
        }
    }
    let result;
    try {
        result = evalNode(entry[next], context);
    }
    finally {
        layers.length = depth;
        state.provided.pop();
    }
    return stampEnvironment(context, nodeIndex, result, entries, environmentIndex(context.program));
}
/** An `envUpdate` node: the base's entries, then the overrides, evaluated, as one bundle value. */
export function evalEnvironmentBundle(context, nodeIndex, entry) {
    const { next } = readOverrideCells(entry, 1);
    const entries = [];
    if (next < entry.length) {
        entries.push(...bundleItems(context, nodeIndex, evalNode(entry[next], context)));
    }
    const { evaluated } = evalEnvironmentOverrides(context, nodeIndex, entry, 1);
    entries.push(...environmentEntryValues(evaluated, false));
    return originated({ $type: bundleTypeName, [bundleEntriesField]: entries }, context, nodeIndex);
}
/**
 * The `$env` or `$entries` entries for evaluated overrides. In `$env` a bundle is one `{bundle}`
 * entry; in a bundle's `$entries` its entries take its place.
 */
function environmentEntryValues(evaluated, nest) {
    const out = [];
    for (const item of evaluated) {
        if ("set" in item) {
            const { target, path, source } = item.set;
            out.push("value" in source
                ? { value: target.key, path: [...path], to: source.value }
                : { value: target.key, path: [...path], formula: source.formula.data });
        }
        else if (nest) {
            out.push({ bundle: [...item.items] });
        }
        else {
            out.push(...item.items);
        }
    }
    return out;
}
/**
 * `value` with `entries` in front of the `$env` of every component descriptor it reaches, walking
 * sequences and the fields of every other record. Each descriptor costs one operation.
 */
export function stampEnvironment(context, nodeIndex, value, entries, index) {
    if (entries.length === 0) {
        return value;
    }
    if (Array.isArray(value)) {
        return value.map((item) => stampEnvironment(context, nodeIndex, item, entries, index));
    }
    if (value instanceof NxFragment) {
        // The walk stops at a fragment: the overrides go in front of any already on it, and become
        // layers of the instance when it is placed.
        return value.with({ stamps: [...entries, ...value.stamps] }).value;
    }
    if (!isObject(value) || Object.getPrototypeOf(value) !== Object.prototype || isActionHandler(value)) {
        return value;
    }
    const type = value.$type;
    // A markup formula is stamped as a descriptor is: its run applies the entries.
    if (typeof type === "string" && (type === contentTypeName || index.componentNames.has(type))) {
        charge(context, nodeIndex, 1);
        const existing = value[environmentField];
        const carried = Array.isArray(existing) ? [...entries, ...existing] : [...entries];
        return carryOrigin({ ...value, [environmentField]: carried }, value, context.evaluation);
    }
    const output = {};
    for (const [key, field] of Object.entries(value)) {
        output[key] = stampEnvironment(context, nodeIndex, field, entries, index);
    }
    return carryOrigin(output, value, context.evaluation);
}
