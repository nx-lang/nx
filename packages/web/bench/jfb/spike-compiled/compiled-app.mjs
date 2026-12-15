// SPIKE (add-compiled-hole-bodies D13, task 1.2): the compiled module a generator would write for
// `bench/jfb/app.nx` and `app-rowview.nx`, written by hand. Levels 1 to 3 of design D1: the hole
// bodies that still reach the evaluator (the row loop's `items` body), the NX functions (`make`,
// `updated`, `swapped`, `at`, `without`) and the six top-bar handlers and the row click.
//
// It follows the evaluator node by node (D4): every value is made by the helpers the evaluator
// uses (`normalizeValue`, `normalizeFields`, the patch normalization, `originated`, `settleValue`),
// and only a slot read, a member of a record that holds it, an integer operation on numbers and an
// equality of two numbers are inlined. Wherever an inlined guard fails (an unbound slot, a value of
// another type, a field not stored), the node is handed to the evaluator, which gives its value or
// its failure; the frame slots are kept as the evaluator keeps them so that it can.
//
// `options`:
// - `fuel`: "hooks" charges each call and iteration through the evaluator's engine hooks
//   (`engine.call`, `engine.iteration`), "sites" calls the meter directly with a site constant per
//   function (design D5), "none" charges nothing inside a body (fuel moves: pricing only).
// - `inlineRecords`: a `RowData` whose `id` is a number and `label` a string is built as the
//   object `normalizeFields` returns, and marked settled, without the call; and the list a loop
//   builds of settled records is marked settled at its type in place of being normalized again.
//   Same values, same identities the engine compares; what a generator with the field types can do.
//
// `layout`: node numbers of the program, `inline` (app.nx) or `rowview` (app-rowview.nx): their
// functions are the same nodes, and their `Main` is 23 nodes later in `app-rowview.nx`.

const hasOwn = Object.prototype.hasOwnProperty;
const NONE = 4294967295;

export const LAYOUTS = {
  inline: { main: 0, items: 201, iterable: 172, keyNode: 200, itemSlot: 10, tableSlot: 1, declarations: 14 },
  rowview: { main: 23, items: 204, iterable: 195, keyNode: 203, itemSlot: 10, tableSlot: 1, declarations: 15 },
};

/** The node kinds each compiled body relies on, checked once per program (a stand-in for the image hash of D3). */
function expectations(nodeKinds, L) {
  const m = L.main;
  return [
    [6, nodeKinds.for], [5, nodeKinds.record], [3, nodeKinds.binary], [14, nodeKinds.for], [11, nodeKinds.binary],
    [21, nodeKinds.for], [41, nodeKinds.for], [29, nodeKinds.call], [36, nodeKinds.call], [57, nodeKinds.for],
    [54, nodeKinds.record], [53, nodeKinds.binary], [47, nodeKinds.binary], [45, nodeKinds.binary],
    [m + 81, nodeKinds.record], [m + 78, nodeKinds.call], [m + 96, nodeKinds.record], [m + 93, nodeKinds.call],
    [m + 113, nodeKinds.record], [m + 111, nodeKinds.array], [m + 110, nodeKinds.call], [m + 125, nodeKinds.record],
    [m + 123, nodeKinds.call], [m + 134, nodeKinds.record], [m + 148, nodeKinds.record], [m + 146, nodeKinds.call],
    [m + 169, nodeKinds.if], [m + 163, nodeKinds.call], [m + 168, nodeKinds.record],
    [L.items, nodeKinds.for], [L.iterable, nodeKinds.member], [L.keyNode, nodeKinds.member],
  ];
}

/**
 * The module for `layout`. `rt` is the root entry's `$internals`; `metered` whether the session
 * entry it is installed in is the metered build.
 */
export function compiledApp(rt, layout, { fuel = "hooks", inlineRecords = false, metered = false } = {}) {
  const L = LAYOUTS[layout];
  const E = rt.evaluate;
  const { nodeKinds, failLimit, fail } = rt.image;
  const settledAs = E.$spikeSettledAs;
  const m = L.main;

  // ------------------------------------------------------------------------- program and declarations

  const checked = new WeakMap();
  function matches(program) {
    const linked = program?.entry;
    if (linked === undefined) {
      return false;
    }
    if (!checked.has(program)) {
      const module = linked.module;
      let ok = module.declarations.length === L.declarations
        && ["make", "without", "at", "swapped", "updated", "RowData", "Table", "Main"].every((n) => module.declarationsByName.has(n));
      for (const [node, kind] of expectations(nodeKinds, L)) {
        ok &&= module.artifact.entry("nodes", node)[0] === kind;
      }
      checked.set(program, ok);
    }
    return checked.get(program);
  }

  /** Resolved declarations of the module, by name, once per linked module. */
  const resolved = new WeakMap();
  function decl(linked, name) {
    let byName = resolved.get(linked);
    if (byName === undefined) {
      byName = new Map();
      resolved.set(linked, byName);
    }
    let found = byName.get(name);
    if (found === undefined) {
      found = E.resolveReference(linked, 0, name);
      byName.set(name, found);
    }
    return found;
  }

  // ------------------------------------------------------------------------- inlined reads

  /** A slot read (`nodeKinds.slot`): notes the read where the evaluator would. */
  function slot(ctx, node, index) {
    const frame = ctx.frame;
    const evaluation = ctx.evaluation;
    if (frame === evaluation.renderFrame) {
      evaluation.renderRead[index] = true;
    }
    const value = frame[index];
    return value === undefined ? E.evalNode(node, ctx) : value;
  }

  /**
   * A member of a record that stores it, or, for a field the record's type declares optional and
   * leaves out, the empty value (`optional`). Anything else is the evaluator's (`node` re-reads its
   * receiver, a slot, which is pure).
   */
  function member(ctx, node, base, name, optional) {
    if (typeof base === "object" && base !== null && !Array.isArray(base) && !(base instanceof E.NxFragment)) {
      if (hasOwn.call(base, name)) {
        return base[name];
      }
      if (optional && base.$type !== undefined && !hasOwn.call(base, "$content")) {
        return E.evalNode(node, ctx);
      }
    }
    return E.evalNode(node, ctx);
  }

  const num = (ctx, node, a, b) => (typeof a === "number" && typeof b === "number" ? undefined : E.evalNode(node, ctx));

  // ------------------------------------------------------------------------- fuel

  const sites = new Map();
  function siteOf(engine, linked, declaration) {
    let site = sites.get(declaration);
    if (site === undefined) {
      site = { module: engine.module(linked), kind: 4, index: declaration.index, hole: 0 };
      sites.set(declaration, site);
    }
    return site;
  }

  /** The call of `name` at node `node`: one `call` event, the depth check, bound parameters, the body, the normalized result. */
  function call(ctx, node, name, args, body) {
    const evaluation = ctx.evaluation;
    const engine = evaluation.engine;
    const { linked, declaration } = decl(ctx.linked, name);
    let outer;
    let site;
    if (fuel === "hooks") {
      outer = engine.call(ctx, node, linked, declaration);
    } else if (fuel === "sites") {
      site = siteOf(engine, linked, declaration);
      engine.meter.call(site);
      if (metered) {
        outer = engine.meter.enter(site);
      }
    }
    try {
      const depth = ctx.depth + 1;
      const max = evaluation.maxCallDepth;
      if (depth > max) {
        failLimit({ name: "maxCallDepth", value: max }, `Maximum NX IR call depth ${max} was exceeded.`);
      }
      const kind = declaration.kind;
      E.$spikeRequireArgumentCount(declaration.name, kind.params, args.length);
      const frame = [];
      const fctx = { program: ctx.program, linked, declaration, frame, evaluation, depth };
      for (let i = 0; i < kind.params.length; i++) {
        frame[i] = E.normalizeValue(fctx, kind.params[i].ty, args[i], kind.params[i].name);
      }
      const result = body(fctx, frame, engine, site);
      if (inlineRecords && result.settled !== undefined) {
        // Every item a settled record of the list's item type: normalizing it gives a copy of it
        // marked settled; this list is that copy.
        const list = result.items;
        settledAs.set(list, result.settled);
        return list;
      }
      return E.normalizeValue(fctx, kind.result, inlineRecords ? result.items : result, `return value for '${declaration.name}'`);
    } finally {
      if (fuel === "hooks") {
        engine.leave(outer);
      } else if (fuel === "sites" && metered) {
        engine.meter.enter(outer);
      }
    }
  }

  /** One iteration event of the loop at node `node`. */
  function iteration(ctx, node, engine, site) {
    if (fuel === "hooks") {
      engine.iteration(ctx, node);
    } else if (fuel === "sites") {
      engine.meter.iteration(site);
    }
  }

  // ------------------------------------------------------------------------- records

  /** A record construction of a declared record with properties `props`, as `evalRecord` makes it. */
  function record(ctx, node, name, props) {
    const { linked, declaration } = decl(ctx.linked, name);
    const kind = declaration.kind;
    if (kind.updateTarget !== undefined) {
      const normalized = E.$spikeNormalizePatchFields({ ...ctx, linked, declaration, frame: [] }, kind.fields, props, name);
      return E.originated({ $type: name, ...normalized }, ctx, node);
    }
    const made = E.normalizeFields(ctx.program, linked, declaration, kind.fields, props, [], name, false, ctx.evaluation, name, true);
    return E.originated(made, ctx, node);
  }

  /** `<RowData id={id} label={label} />` at node `node`. */
  function rowData(ctx, node, id, label) {
    if (inlineRecords && typeof id === "number" && typeof label === "string" && !ctx.evaluation.recording) {
      const made = { $type: "RowData", id, label };
      settledAs.set(made, decl(ctx.linked, "RowData").declaration);
      return made;
    }
    return record(ctx, node, "RowData", { id, label });
  }

  /** What a loop of the functions below builds: its items, and whether each is a settled `RowData`. */
  const built = (ctx, items, settles) => (inlineRecords ? { items, settled: settles ? decl(ctx.linked, "RowData").declaration : undefined } : items);
  const isRow = (ctx, value) => settledAs.get(value) === decl(ctx.linked, "RowData").declaration;

  // ------------------------------------------------------------------------- functions

  /** `make(first, labels)`: node 6, `for label, i in labels { <RowData id={first + i} label={label} /> }`. */
  function make(ctx, frame, engine, site) {
    const first = frame[0];
    const labels = slot(ctx, 0, 1);
    const items = Array.isArray(labels) ? labels : [];
    const results = [];
    for (let i = 0; i < items.length; i++) {
      const label = items[i];
      frame[2] = label;
      frame[3] = i;
      iteration(ctx, 6, engine, site);
      const id = num(ctx, 3, first, i) ?? first + i;
      results.push(rowData(ctx, 5, id, label));
    }
    return built(ctx, results, true);
  }

  /** `without(id, rows)`: node 14, `for row in rows { if row.id != id { row } }`. */
  function without(ctx, frame, engine, site) {
    const id = frame[0];
    const rows = frame[1];
    const items = Array.isArray(rows) ? rows : [];
    const results = [];
    let settles = true;
    for (let i = 0; i < items.length; i++) {
      const row = items[i];
      frame[2] = row;
      iteration(ctx, 14, engine, site);
      const rowId = member(ctx, 9, row, "id", false);
      const differs = num(ctx, 11, rowId, id) ?? rowId !== id;
      if (differs === true) {
        results.push(row);
        settles &&= inlineRecords && isRow(ctx, row);
      } else if (differs !== false) {
        E.evalNode(13, ctx);
      }
    }
    return built(ctx, results, settles);
  }

  /** `at(position, rows)`: node 21, `for row, i in rows { if i == position { row } }`. */
  function at(ctx, frame, engine, site) {
    const position = frame[0];
    const rows = frame[1];
    const items = Array.isArray(rows) ? rows : [];
    const results = [];
    let settles = true;
    for (let i = 0; i < items.length; i++) {
      const row = items[i];
      frame[2] = row;
      frame[3] = i;
      iteration(ctx, 21, engine, site);
      const same = num(ctx, 18, i, position) ?? i === position;
      if (same === true) {
        results.push(row);
        settles &&= inlineRecords && isRow(ctx, row);
      }
    }
    return built(ctx, results, settles);
  }

  /** `swapped(a, b, rows)`: node 41. */
  function swapped(ctx, frame, engine, site) {
    const a = frame[0];
    const b = frame[1];
    const rows = frame[2];
    const items = Array.isArray(rows) ? rows : [];
    const results = [];
    let settles = true;
    for (let i = 0; i < items.length; i++) {
      const row = items[i];
      frame[3] = row;
      frame[4] = i;
      iteration(ctx, 41, engine, site);
      let value;
      if ((num(ctx, 25, i, a) ?? i === a) === true) {
        value = call(ctx, 29, "at", [b, rows], at);
      } else if ((num(ctx, 32, i, b) ?? i === b) === true) {
        value = call(ctx, 36, "at", [a, rows], at);
      } else {
        results.push(row);
        settles &&= inlineRecords && isRow(ctx, row);
        continue;
      }
      for (const item of value) {
        results.push(item);
        settles &&= inlineRecords && isRow(ctx, item);
      }
    }
    return built(ctx, results, settles);
  }

  /** `updated(rows)`: node 57, `for row, i in rows { if i % 10 == 0 { <RowData …/> } else { row } }`. */
  function updated(ctx, frame, engine, site) {
    const rows = frame[0];
    const items = Array.isArray(rows) ? rows : [];
    const results = [];
    let settles = true;
    for (let i = 0; i < items.length; i++) {
      const row = items[i];
      frame[1] = row;
      frame[2] = i;
      iteration(ctx, 57, engine, site);
      const rest = i % 10;
      if ((rest === 0 ? 0 : rest) === 0) {
        const id = member(ctx, 49, row, "id", false);
        const label = member(ctx, 51, row, "label", false);
        const text = typeof label === "string" ? label + " !!!" : E.evalNode(53, ctx);
        const made = rowData(ctx, 54, id, text);
        results.push(made);
        settles &&= inlineRecords && isRow(ctx, made);
      } else {
        results.push(row);
        settles &&= inlineRecords && isRow(ctx, row);
      }
    }
    return built(ctx, results, settles);
  }

  // ------------------------------------------------------------------------- handler bodies

  const rows = (ctx, node) => member(ctx, node, slot(ctx, node - 1, L.tableSlot), "rows", true);
  const update = (ctx, node, props) => [record(ctx, node, "Main.State.Update", props)];

  /** `<State.Update table=<Table rows={make(action.first, action.labels)} /> selected=0 />`. */
  const create = (actionSlot, base) => (ctx) => {
    const action = slot(ctx, base - 7, actionSlot);
    const first = member(ctx, base - 6, action, "first", false);
    const labels = member(ctx, base - 4, action, "labels", true);
    const table = record(ctx, base - 2, "Table", { rows: call(ctx, base - 3, "make", [first, labels], make) });
    return record(ctx, base, "Main.State.Update", { table, selected: 0 });
  };

  /** A handler run as `invokeHandler` runs one, with `body` for the evaluation of its body node. */
  function handler(body) {
    return (engine, handler, action, live) => {
      const program = engine.program;
      const evaluation = engine.evaluation;
      if ((handler.environment !== undefined && handler.environment.length > 0) || evaluation.engine === undefined) {
        return rt.lifecycle.invokeHandler(program, handler, action, live, evaluation);
      }
      const label = `${handler.componentName}.${handler.emit}`;
      const expected = handler.action.declaration.name;
      if (action.$type !== expected) {
        fail("nx-ir-type", `Expected an action of type '${expected}' for handler ${label}, got '${String(action.$type)}'.`);
      }
      const normalizedAction = rt.lifecycle.$spikeNormalizeActionInput(program, handler.action, action, `${label} action`, evaluation);
      const frame = handler.captured.slice();
      if (live !== undefined) {
        live.component.state.forEach((field, index) => {
          frame[live.component.props.length + index] = live.state[field.name] ?? [];
        });
      }
      frame[handler.actionSlot] = normalizedAction;
      const ctx = { program, linked: handler.linked, declaration: handler.declaration, frame, evaluation, depth: 0 };
      const result = E.settleValue(ctx, body(ctx));
      const results = Array.isArray(result) ? result.slice() : [result];
      for (const item of results) {
        if (typeof item !== "object" || item === null || typeof item.$type !== "string") {
          fail("nx-ir-handler-result", `Handler ${label} returned ${JSON.stringify(item)}; a handler returns an action, an update record, or a list of them.`);
        }
      }
      return results;
    };
  }

  const handlers = [];
  handlers[m + 81] = handler(create(3, m + 81));
  handlers[m + 96] = handler(create(4, m + 96));
  // add: `<State.Update table=<Table rows={table.rows make(action.first, action.labels)} /> />`
  handlers[m + 113] = handler((ctx) => {
    const kept = rows(ctx, m + 104);
    const action = slot(ctx, m + 106, 5);
    const first = member(ctx, m + 107, action, "first", false);
    const labels = member(ctx, m + 109, action, "labels", true);
    const made = call(ctx, m + 110, "make", [first, labels], make);
    const all = [];
    for (const part of [kept, made]) {
      if (Array.isArray(part)) {
        for (const item of part) {
          all.push(item);
        }
      } else {
        all.push(part);
      }
    }
    return record(ctx, m + 113, "Main.State.Update", { table: record(ctx, m + 112, "Table", { rows: all }) });
  });
  // update: `<State.Update table=<Table rows={updated(table.rows)} /> />`
  handlers[m + 125] = handler((ctx) => {
    const table = record(ctx, m + 124, "Table", { rows: call(ctx, m + 123, "updated", [rows(ctx, m + 122)], updated) });
    return record(ctx, m + 125, "Main.State.Update", { table });
  });
  // clear: `<State.Update table=<Table /> selected=0 />`
  handlers[m + 134] = handler((ctx) => record(ctx, m + 134, "Main.State.Update", { table: record(ctx, m + 132, "Table", {}), selected: 0 }));
  // swaprows: `<State.Update table=<Table rows={swapped(1, 998, table.rows)} /> />`
  handlers[m + 148] = handler((ctx) => {
    const table = record(ctx, m + 147, "Table", { rows: call(ctx, m + 146, "swapped", [1, 998, rows(ctx, m + 145)], swapped) });
    return record(ctx, m + 148, "Main.State.Update", { table });
  });
  // the row click: `if action.remove { <State.Update table=<Table rows={without(action.id, table.rows)} /> /> } else { <State.Update selected={action.id} /> }`
  handlers[m + 169] = handler((ctx) => {
    const action = slot(ctx, m + 156, 9);
    const remove = member(ctx, m + 157, action, "remove", false);
    if (typeof remove !== "boolean") {
      return E.evalNode(m + 169, ctx);
    }
    if (remove) {
      const id = member(ctx, m + 160, slot(ctx, m + 159, 9), "id", false);
      const table = record(ctx, m + 164, "Table", { rows: call(ctx, m + 163, "without", [id, rows(ctx, m + 162)], without) });
      return record(ctx, m + 165, "Main.State.Update", { table });
    }
    return record(ctx, m + 168, "Main.State.Update", { selected: member(ctx, m + 167, slot(ctx, m + 166, 9), "id", false) });
  });

  // ------------------------------------------------------------------------- hole bodies

  /**
   * The row loop's `items` body: `table.rows` and each row's key `row.id`, as `irBodies` gives them
   * (`Looped`), the keys read from the rows in place of the exact read.
   */
  function items(body, ctx, engine) {
    const evaluation = ctx.evaluation;
    const frame = ctx.frame;
    const iterable = rows(ctx, L.iterable);
    if (!Array.isArray(iterable) || evaluation.remaining !== Infinity) {
      return $interpreted(body, ctx, engine);
    }
    const count = iterable.length;
    const keys = new Array(count);
    if (count > 0 && frame === evaluation.renderFrame) {
      evaluation.renderRead[L.itemSlot] = true;
    }
    for (let position = 0; position < count; position += 1) {
      const row = iterable[position];
      frame[L.itemSlot] = row;
      const key = typeof row === "object" && row !== null && hasOwn.call(row, "id") && !(row instanceof E.NxFragment) ? row.id : E.force(ctx, E.evalNode(L.keyNode, ctx));
      keys[position] = key;
    }
    return { count, item: (position) => iterable[position], listed: true, keys };
  }
  let $interpreted;

  return {
    name: `app.nx (${layout})`,
    matches,
    setInterpreted(interpreted) {
      $interpreted = (body, ctx, engine) => interpreted.run(body, ctx, engine);
    },
    bodies: { items: { [L.items]: items } },
    handlers,
  };
}
