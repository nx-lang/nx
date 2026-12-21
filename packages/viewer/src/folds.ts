/**
 * What starts folded, and what opens while it is selected: an element starts open, unless its
 * visualizer says its kind starts collapsed or its line already shows all it sets.
 */
import type { SourceVisualizer } from "@nx-lang/language-protocol";
import { compositionOwner, isComposition } from "./compact.js";
import type { TreeIndex } from "./tree.js";

/** How a tree's elements fold until the reader or the host says otherwise. */
export interface FoldPlan {
  /** The elements that start folded. */
  readonly folded: readonly string[];
  /** Of those, the ones whose line shows all they set. */
  readonly short: ReadonlySet<string>;
  /** Those of a collapsed kind, which open while the selection is in them. */
  readonly collapsed: ReadonlySet<string>;
  /** The rows of the composition whose properties show whenever the row is not folded. */
  readonly openRows: ReadonlySet<string>;
}

const visualizerOf = (index: TreeIndex, at: number): SourceVisualizer | undefined => {
  const declaration = index.tree.nodes[at]!.declaration;
  return declaration === undefined ? undefined : index.tree.declarations[declaration]?.visualizer;
};

/**
 * Whether an element value reads its set properties on its field's line, each editable there: as
 * its visualizer says, and otherwise when it sets one to four, each one simple value, a string no
 * longer than 24 characters.
 */
export function readsOnItsLine(index: TreeIndex, at: number): boolean {
  const { nodes } = index.tree;
  const said = visualizerOf(index, at)?.inline;
  const attributes = index.children[at] ?? [];
  if (said === false || attributes.length === 0 || (said !== true && attributes.length > 4)) {
    return false;
  }
  return attributes.every((attribute) => {
    if (nodes[attribute]!.flags?.includes("content") === true) {
      return false;
    }
    const values = index.children[attribute] ?? [];
    const value = values.length === 1 ? nodes[values[0]!]! : undefined;
    if (value?.role === "case" || value?.role === "reference") {
      return true;
    }
    if (value === undefined || ["element", "sequence", "comment", "docComment", "unparsed"].includes(value.role)) {
      return false;
    }
    if (value.role !== "literal") {
      // A computed value, as `env.color.accent`, counts as it is written.
      const written = new TextDecoder().decode(index.bytes.subarray(value.range.startByte, value.range.endByte));
      return !written.includes("\n") && (said === true || written.length <= 26);
    }
    const literal = value.value ?? "";
    return said === true || !literal.startsWith('"') || literal.length <= 26;
  });
}

/** How the elements of `index`'s tree fold to start with. */
export function foldPlan(index: TreeIndex): FoldPlan {
  const { nodes } = index.tree;
  const folded: string[] = [];
  const short = new Set<string>();
  const collapsed = new Set<string>();
  const openRows = new Set<string>();
  // An element drawn as a field of an inspector, whose line can show what it sets.
  const inspected = new Set<number>();
  nodes.forEach((node, at) => {
    if (node.role !== "element") {
      return;
    }
    const visualizer = visualizerOf(index, at);
    const parent = node.parent === undefined ? undefined : nodes[node.parent]!;
    if (isComposition(index, at)) {
      // An item another row holds stays one line, as its list does, unless its visualizer opens it.
      const held = compositionOwner(index, parent?.key) !== undefined;
      const shown = visualizer?.title ?? visualizer?.id;
      const hidden = (index.children[at] ?? []).some((child) => {
        const { role, flags, name } = nodes[child]!;
        return role === "attribute" && flags?.includes("content") !== true && name !== shown;
      });
      if (hidden && !(visualizer?.collapsed ?? held)) {
        openRows.add(node.key);
        if (readsOnItsLine(index, at)) {
          short.add(node.key);
          folded.push(node.key);
        }
      }
      return;
    }
    if (parent?.role === "attribute" && parent.flags?.includes("content") !== true && parent.parent !== undefined) {
      const holder = parent.parent;
      const alone = index.children[node.parent!]!.length === 1;
      const plain = (index.children[at] ?? []).every((child) => nodes[child]!.role === "attribute" && nodes[child]!.flags?.includes("content") !== true);
      if (alone && plain && (inspected.has(holder) || isComposition(index, holder))) {
        inspected.add(at);
      }
    }
    if (visualizer?.collapsed === true) {
      collapsed.add(node.key);
      folded.push(node.key);
    } else if (inspected.has(at) && ((index.children[at] ?? []).length === 0 || readsOnItsLine(index, at))) {
      short.add(node.key);
      folded.push(node.key);
    }
  });
  return { folded, short, collapsed, openRows };
}
