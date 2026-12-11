// The NX app's two external components (design D12): `DataTable` makes the `table`, holds the
// intrinsic `tbody` NX builds and places rows in, and takes every row's clicks with one `listen`;
// `Command` makes one top-bar button. Both listen through the delegation of `DomApplier` and
// `DomSink`, so neither element has a listener of its own.

/** How many rows each create, replace and append button makes. */
const COUNTS = { run: 1000, runlots: 10000, add: 1000 };

/** The table's classes, as upstream's apps write them. */
const TABLE_CLASS = "table table-hover table-striped test-data";

/** The factories. `buildLabels(count)` makes a create's, replace's or append's row data. */
export function factories(buildLabels) {
  return {
    DataTable(context) {
      const table = document.createElement("table");
      table.__nxFactory = "DataTable";
      table.className = TABLE_CLASS;
      table.append(...nodesOf(context.fields.body));
      context.listen(table, "click", "onRowClicked", (event) => {
        const link = event.target.closest("a");
        if (link === null || !table.contains(link)) {
          return null;
        }
        // The first cell holds the row's id: NX cannot yet write a hyphenated attribute such as
        // `data-id` on an intrinsic element (specs/future.md).
        const id = BigInt(link.closest("tr").firstChild.textContent);
        return { id, remove: link.classList.contains("remove") };
      });
      return {
        node: table,
        update(fields) {
          table.replaceChildren(...nodesOf(fields.body));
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
      context.listen(button, "click", "onClicked", () => commandArgs(id, buildLabels));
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

function nodesOf(value) {
  if (value === undefined || value === null) {
    return [];
  }
  return Array.isArray(value) ? value : [value];
}
