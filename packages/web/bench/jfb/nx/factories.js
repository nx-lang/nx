// The NX app's two external components (design D12): `Rows` makes the `tbody`, keeps the rows NX
// built in it in content order and takes every row's clicks; `Command` makes one top-bar button.
// Before part C2 gives factories `listen`, each listens on its own element and calls `dispatch`.

/** How many rows each create, replace and append button makes. */
const COUNTS = { run: 1000, runlots: 10000, add: 1000 };

/**
 * The factories. `command(id, context)` runs a top-bar button's click, so that a column with a
 * session dispatches it and one with only a first build renders again.
 */
export function factories(command) {
  return {
    Rows(context) {
      const tbody = document.createElement("tbody");
      tbody.__nxFactory = "Rows";
      reconcile(tbody, rowsOf(context.fields.rows));
      tbody.addEventListener("click", (event) => {
        const link = event.target.closest("a");
        if (link === null || !tbody.contains(link)) {
          return;
        }
        // The first cell holds the row's id: NX cannot yet write a hyphenated attribute such as
        // `data-id` on an intrinsic element.
        const id = BigInt(link.closest("tr").firstChild.textContent);
        context.dispatch("onRowClicked", { id, remove: link.classList.contains("remove") });
      });
      return {
        node: tbody,
        update(fields) {
          reconcile(tbody, rowsOf(fields.rows));
        }
      };
    },
    Command(context) {
      const button = document.createElement("button");
      const id = context.fields.id;
      button.__nxFactory = "Command";
      button.type = "button";
      button.className = "btn btn-primary btn-block";
      button.id = id;
      button.textContent = context.fields.label;
      button.addEventListener("click", () => command(id, context));
      return button;
    }
  };
}

/** The action of a top-bar button: the rows a create, replace or append makes, none otherwise. */
export function commandArgs(id, buildLabels) {
  const count = COUNTS[id];
  if (count === undefined) {
    return { first: 0n, labels: [] };
  }
  const { first, labels } = buildLabels(count);
  return { first: BigInt(first), labels };
}

export function commandCount(id) {
  return COUNTS[id];
}

function rowsOf(value) {
  if (value === undefined || value === null) {
    return [];
  }
  return Array.isArray(value) ? value : [value];
}

/**
 * Makes `parent`'s children the nodes `next`, in order, moving as few as a keyed list needs: the
 * common head and tail stay, nodes no longer listed are removed, and of the rest only those off
 * the longest run already in order move.
 */
export function reconcile(parent, next) {
  const children = parent.childNodes;
  const old = Array.prototype.slice.call(children);
  let start = 0;
  let oldEnd = old.length;
  let newEnd = next.length;
  while (start < oldEnd && start < newEnd && old[start] === next[start]) {
    start++;
  }
  while (oldEnd > start && newEnd > start && old[oldEnd - 1] === next[newEnd - 1]) {
    oldEnd--;
    newEnd--;
  }
  if (start === oldEnd && start === newEnd) {
    return;
  }
  if (
    old.length === 0 ||
    (start === 0 && oldEnd === old.length && newEnd === next.length && !next.some((n) => n.parentNode === parent))
  ) {
    // Everything is new: one fragment, or a clear and one fragment.
    if (old.length !== 0) {
      parent.textContent = "";
    }
    const fragment = document.createDocumentFragment();
    for (const node of next) {
      fragment.appendChild(node);
    }
    parent.appendChild(fragment);
    return;
  }
  const after = oldEnd < old.length ? old[oldEnd] : null;
  const wanted = new Map();
  for (let i = start; i < newEnd; i++) {
    wanted.set(next[i], i);
  }
  // Old positions of the kept nodes, in new order; nodes that leave are removed.
  const sources = new Array(newEnd - start).fill(-1);
  for (let i = start; i < oldEnd; i++) {
    const at = wanted.get(old[i]);
    if (at === undefined) {
      parent.removeChild(old[i]);
    } else {
      sources[at - start] = i;
    }
  }
  const stay = longestIncreasing(sources);
  let anchor = after;
  let kept = stay.length - 1;
  for (let i = newEnd - 1; i >= start; i--) {
    const node = next[i];
    if (kept >= 0 && stay[kept] === i - start) {
      kept--;
    } else {
      parent.insertBefore(node, anchor);
    }
    anchor = node;
  }
}

/** The indices of a longest strictly increasing run of the non-negative entries of `values`. */
function longestIncreasing(values) {
  const tails = [];
  const previous = new Array(values.length);
  for (let i = 0; i < values.length; i++) {
    const value = values[i];
    if (value < 0) {
      continue;
    }
    let low = 0;
    let high = tails.length;
    while (low < high) {
      const middle = (low + high) >> 1;
      if (values[tails[middle]] < value) {
        low = middle + 1;
      } else {
        high = middle;
      }
    }
    previous[i] = low > 0 ? tails[low - 1] : -1;
    tails[low] = i;
  }
  const out = new Array(tails.length);
  let at = tails.length === 0 ? -1 : tails[tails.length - 1];
  for (let i = tails.length - 1; i >= 0; i--) {
    out[i] = at;
    at = previous[at];
  }
  return out;
}
