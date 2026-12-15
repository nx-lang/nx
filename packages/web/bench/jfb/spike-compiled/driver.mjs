// SPIKE (add-compiled-hole-bodies D13): drives the jfb app's session in Node, as
// `runtime/typescript/bench/steps.mjs` does (its `start`), with swap and remove added, and an
// optional sink of the caller's to see the ops.

/** Starts `Main` of `program` on `session` (an `@nx-lang/ir-runtime/session` entry). */
export function startApp(session, program, buildLabels, { sink: outer, options = {} } = {}) {
  const types = new Map();
  const handlers = [];
  let frame;
  const scan = (v) => {
    if (v === undefined || v === null) {
      return;
    }
    if (v.tag === "handler") {
      handlers.push({ token: frame.token(v.handle), action: types.get(frame.typeId(v.action)) });
    } else if (v.tag === "list") {
      v.items.forEach(scan);
    } else if (v.tag === "record") {
      v.fields.forEach(([, f]) => scan(f));
    }
  };
  const none = () => {};
  const call = (name, fn) => (...args) => {
    fn(...args);
    outer?.[name]?.(...args);
  };
  const sink = {
    takesItems: true,
    begin: call("begin", (f) => {
      frame = f;
    }),
    type: call("type", (id, t) => types.set(id, t.name)),
    template: call("template", (id, t) => t.tnodes.forEach((tn) => tn.statics.forEach((s) => scan(s.value)))),
    root: call("root", scan),
    create: call("create", (node, type, fields) => fields.forEach(([, f]) => scan(f))),
    createOpen: call("createOpen", none),
    instance: call("instance", (base, template, values) => values.forEach(scan)),
    set: call("set", none),
    listSplice: call("listSplice", none),
    listSet: call("listSet", none),
    listMove: call("listMove", none),
    itemRealize: call("itemRealize", none),
    itemIndex: call("itemIndex", none),
    itemRelease: call("itemRelease", none),
    free: call("free", none),
    end: () => outer?.end?.(),
  };
  const live = session.startSession(program, { root: "Main", sink, ...options });
  // The `Command` buttons in source order: run, runlots, add, update, clear, swaprows.
  const [run, runlots, add, update, clear, swap] = handlers.filter(
    (h) => String(h.action).includes("Clicked") && !String(h.action).includes("RowClicked"),
  );
  const rowClicked = handlers.find((h) => String(h.action).includes("RowClicked"));
  let created = 0;
  const act = (h, count) => {
    const { first, labels } = count === 0 ? { first: 0, labels: [] } : buildLabels(count);
    if (count > 0) {
      created = first;
    }
    live.dispatchActions([{ token: h.token, action: { $type: h.action, first, labels } }]);
    live.flush();
  };
  const rowClick = (offset, remove) => {
    live.dispatchActions([{ token: rowClicked.token, action: { $type: rowClicked.action, id: created + offset, remove } }]);
    live.flush();
  };
  return {
    session: live,
    create: () => act(run, 1000),
    append: () => act(add, 1000),
    update: () => act(update, 0),
    clear: () => act(clear, 0),
    swap: () => act(swap, 0),
    lots: () => act(runlots, 10000),
    select: (offset) => rowClick(offset, false),
    remove: (offset) => rowClick(offset, true),
  };
}

/** Labels as the benchmark makes them, but from a seeded generator, so two runs see the same rows. */
export function seededLabels(seed = 1) {
  const adjectives = ["pretty", "large", "big", "small", "tall", "short", "long", "handsome", "plain", "quaint"];
  const colors = ["red", "yellow", "blue", "green", "pink", "brown", "purple", "white", "black", "orange"];
  const nouns = ["table", "chair", "house", "bbq", "desk", "car", "pony", "cookie", "sandwich", "burger"];
  let state = seed;
  const random = (max) => {
    state = (state * 1103515245 + 12345) % 2147483648;
    return state % max;
  };
  let nextId = 1;
  return (count) => {
    const first = nextId;
    nextId += count;
    const labels = new Array(count);
    for (let i = 0; i < count; i++) {
      labels[i] = `${adjectives[random(10)]} ${colors[random(10)]} ${nouns[random(10)]}`;
    }
    return { first, labels };
  };
}
