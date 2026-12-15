// SPIKE (add-compiled-hole-bodies D13, task 1.3): level 4 of design D1 for app.nx's row, by hand:
// one function that builds a row of the `for row in table.rows key row.id` loop, its held
// construction (the `tr` template instance) and the instance's three value entries (class, id,
// label), in place of the engine's generic walk (`buildRow` -> `buildPosition` -> `runHeld` ->
// `place` -> `instantiateAt` -> `instance` -> `buildEntry` -> `runEntry`).
//
// It makes the same records with the same live-tree calls in the same order, as the trace of the
// generic path shows them, and skips what the generic path decides at run time that is fixed for
// this template: the block position's spec, whether the body is held directly, the fragment's
// normalization at the `tbody` content field, the stream lookup, the per-hole dispatch (exact read
// or exact branch, found from the image), the scalar checks and the normalization of each entry's
// value at its field. Each skipped decision is checked once per block (`prepare`); a row it does
// not fit (a value of another type, an inexact read) is built by the generic path.
//
// Guarded build only (`metered` false: no recheck, no sites). The inline app only: RowView's row
// is a folded component level (a different walk), priced from this one in the report.

const hasOwn = Object.prototype.hasOwnProperty;

/** The builder for `layout`'s row loop, or `undefined` for a layout it does not build. */
export function rowBuilder(layout, compiled, $spike) {
  if (layout !== "inline") {
    return undefined;
  }
  const ITEMS = 201;
  const BODY = 198;
  const prepared = new WeakMap();

  /** What is fixed for the rows of loop block `block`: checked from the image and the first fragment. */
  function prepare(engine, S, block, fragment, spec) {
    const linked = spec.linked;
    const statics = engine.statics;
    const module = engine.module(fragment.linked);
    const { stream, key } = engine.streamOf(module, fragment.template, fragment.tnode, spec.ctx.ns);
    if (stream === "component" || stream.plain.length !== 0 || stream.holes.length !== 3) {
      return null;
    }
    const holes = [];
    for (let index = 0; index < stream.holes.length; index += 1) {
      const hole = stream.holes[index];
      if (!hole.scalar || hole.src.kind !== "block") {
        return null;
      }
      const exact = statics.exact(linked, hole.src.node);
      if (exact !== undefined) {
        holes.push({ index, exact, hint: hole.hint });
        continue;
      }
      const condition = statics.condition(linked, hole.src.node);
      if (condition === undefined) {
        return null;
      }
      const literal = (node) => {
        if (node === undefined) {
          return [];
        }
        const read = statics.exact(linked, node);
        return read === undefined || read.slots.length > 0 ? S.INEXACT : read.run([]);
      };
      const yes = literal(condition.then);
      const no = literal(condition.otherwise);
      if (yes === S.INEXACT || no === S.INEXACT || typeof yes !== "string" || typeof no !== "string") {
        return null;
      }
      holes.push({
        index, condition: condition.read, yes, no, then: condition.then, otherwise: condition.otherwise ?? 0xffffffff, hint: hole.hint,
      });
    }
    return { stream, key, holes, within: spec.within ?? spec.site, limit: engine.limits.maxInstanceDepth };
  }

  return function buildRow(engine, id, position, item, key) {
    const S = $spike.internals;
    if (S === undefined || S.metered) {
      return undefined;
    }
    const live = engine.live;
    const block = live.block(id);
    if (block === undefined || block.node !== ITEMS || !compiled.matches(engine.program)) {
      return undefined;
    }
    const entry = block.linked.module.artifact.entry("nodes", block.node);
    if (entry[6] !== BODY || typeof item !== "object" || item === null || !hasOwn.call(item, "id") || !hasOwn.call(item, "label")) {
      return undefined;
    }
    let spec = prepared.get(block.ctx)?.spec;
    if (spec === undefined) {
      spec = S.childSpec(engine, block, BODY, true);
    }
    // ---- the row (buildRow)
    const row = live.insert(id, {
      id: S.NEW_ID, generation: S.NEW_GENERATION, parent: undefined, ordinal: 0, watchers: S.NO_WATCHERS,
      kind: "row", itemSlot: entry[1], indexSlot: entry[3] === 0xffffffff ? undefined : entry[3], item: S.newCell(item),
      index: S.newCell(position), key, body: undefined,
    });
    engine.countItems(1);
    engine.meter.iteration(block.site ?? S.NO_SITE);
    // ---- its body, a construction held directly (buildPosition, runHeld)
    live.setChild(row, S.PENDING);
    const parent = S.atOwn(row);
    const below = S.atOwn(S.PENDING);
    const scope = S.scopeAt(live, row);
    const around = S.aroundUnder(live, parent, below);
    const fragment = engine.heldFragment(scope, spec.linked, spec.declaration, spec.node, parent, below, around, spec.ctx.ns);
    if (fragment === S.INEXACT) {
      throw new Error("spike row builder: the row's construction gave no fragment without a run");
    }
    let fixed = prepared.get(block.ctx);
    if (fixed === undefined) {
      fixed = { spec, ...(prepare(engine, S, block, fragment, spec) ?? { failed: true }) };
      prepared.set(block.ctx, fixed);
    }
    if (fixed.failed) {
      throw new Error("spike row builder: the row template is not the one this builder makes");
    }
    const reads = engine.reads;
    engine.countItems(1);
    const ns = spec.ctx.ns;
    const plain = fragment.depth === 0 && fragment.deferred === undefined && fragment.through && fragment.frame.length === 0
      && fragment.stamps.length === 0 && fragment.ns === (fragment.tnode !== 0 ? ns : undefined);
    const heldRecord = { comp: S.NO_COMP, value: plain ? undefined : fragment, ctx: spec.ctx, listed: false, within: fixed.within, linked: spec.linked, declaration: spec.declaration };
    const held = plain ? engine.shareHeld(heldRecord) : heldRecord;
    engine.holding = { parent, held };
    // ---- the template instance (instantiateAt, instance)
    if (S.depthOf(live, row, "instance") >= fixed.limit) {
      engine.holding = undefined;
      throw new Error("spike row builder: maxInstanceDepth");
    }
    const made = S.madeOf(engine, fragment, ns);
    engine.meter.instantiation(S.NO_SITE);
    const info = fixed.stream;
    const inst = live.buildInto(row, {
      id: S.NEW_ID, generation: S.NEW_GENERATION, parent: undefined, ordinal: 0, watchers: S.NO_WATCHERS, ownGeneration: S.NEW_GENERATION, levels: undefined,
      kind: "instance", made, key: fixed.key, info, base: S.NONE, plain: S.noPlain(0), holes: [], entries: S.NO_ENTRIES, held: undefined,
      realized: S.NO_ITEMS, keyed: S.NO_ITEMS,
    });
    if (inst !== row) {
      S.number(engine, inst, row);
    }
    S.adopt(engine, S.atOwn(inst), row);
    // ---- the three value entries (buildEntry, runEntry), each read from the row's cells
    const at = S.atOwn(inst);
    for (let k = 0; k < fixed.holes.length; k += 1) {
      const hole = fixed.holes[k];
      const slot = live.writableInstance(inst);
      slot.holes.push(S.ENTRY);
      const valueEntry = { hole: hole.index, comp: S.NO_COMP, value: [], placed: undefined, listed: true, branches: NO_BRANCHES };
      if (slot.entries === S.NO_ENTRIES) {
        slot.entries = [valueEntry];
      } else {
        slot.entries.push(valueEntry);
      }
      const index = slot.entries.length - 1;
      engine.meter.holeRun(S.NO_SITE);
      const comp = S.compRef(inst, index);
      const entryScope = live.scopeRef(inst, false);
      let value;
      let branches = NO_BRANCHES;
      if (hole.exact !== undefined) {
        value = engine.exact(hole.exact, entryScope, at, true);
      } else {
        const condition = engine.exact(hole.condition, entryScope, at, true);
        if (typeof condition === "boolean") {
          value = condition ? hole.yes : hole.no;
          branches = [condition ? hole.then : hole.otherwise];
        } else {
          value = S.INEXACT;
        }
      }
      const type = typeof value;
      if (value === S.INEXACT || (type !== "string" && type !== "number")) {
        throw new Error("spike row builder: an entry is not an exact scalar read");
      }
      engine.record(comp);
      engine.countItems(1);
      const placed = S.place(engine, S.ENTRY, value, hole.hint, 0);
      S.holdPlaced(engine, placed);
      const written = live.writableInstance(inst);
      const found = written.entries[index];
      written.entries[index] = { hole: hole.index, comp: found.comp, value, placed: placed.value, listed: false, branches };
    }
    const slot = live.writableInstance(inst);
    slot.holes = slot.holes.slice();
    if (slot.entries.length > 1) {
      slot.entries = slot.entries.slice();
    }
    S.emitInstance(engine, inst);
    // ---- back in buildPosition
    const unclaimed = engine.holding !== undefined;
    engine.holding = undefined;
    if (unclaimed) {
      throw new Error("spike row builder: the instance was not adopted");
    }
    const heldAt = live.heldCompAt(live.outer(inst));
    engine.reads = reads;
    engine.record(heldAt);
    return row;
  };
}

const NO_BRANCHES = [];
