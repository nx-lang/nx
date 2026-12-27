/**
 * What starts folded, and what opens while it is selected: an element starts open, unless its
 * visualizer says its kind starts collapsed or its line already shows all it sets.
 */
import type { SourceVisualizer } from "@nx-lang/language-protocol";
import { compositionOwner, isComposition } from "./compact.js";
import { spreadLabel, type TreeIndex } from "./tree.js";

/** How a tree's elements fold until the reader or the host says otherwise. */
export interface FoldPlan {
  /** The elements that start folded. */
  readonly folded: readonly string[];
  /** Of those, the ones whose line shows all they set. */
  readonly short: ReadonlySet<string>;
  /** Those of a collapsed kind, which open while the selection is in them. */
  readonly collapsed: ReadonlySet<string>;
  /** Every element a property's value holds. */
  readonly values: readonly string[];
  /** The rows of the composition whose properties show whenever the row is not folded. */
  readonly openRows: ReadonlySet<string>;
}

const UTF8 = new TextDecoder();

/** What content holds that reads as rows of its own, not as the text of the element. */
const BLOCKS = new Set(["element", "condition", "match", "matchArm", "loop", "provide", "sequence", "binding"]);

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
    if (nodes[attribute]!.role === "spread") {
      return spreadLabel(index, attribute).length <= 26;
    }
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
      const written = UTF8.decode(index.bytes.subarray(value.range.startByte, value.range.endByte));
      return !written.includes("\n") && (said === true || written.length <= 26);
    }
    const literal = value.value ?? "";
    return !literal.includes("\n") && (said === true || !literal.startsWith('"') || literal.length <= 26);
  });
}

/** How the elements of `index`'s tree fold to start with. */
export function foldPlan(index: TreeIndex): FoldPlan {
  const { nodes } = index.tree;
  const folded: string[] = [];
  const values: string[] = [];
  const short = new Set<string>();
  const collapsed = new Set<string>();
  const openRows = new Set<string>();
  // An element drawn as a field of an inspector, whose line can show what it sets.
  const inspected = new Set<number>();
  const isContent = (at: number): boolean => nodes[at]!.flags?.includes("content") === true;
  const isString = (attribute: number): boolean => {
    const values = index.children[attribute] ?? [];
    return values.length === 1 && nodes[values[0]!]!.role === "literal" && (nodes[values[0]!]!.value ?? "").startsWith('"');
  };
  const isNote = (at: number): boolean => ["comment", "docComment"].includes(nodes[at]!.role);
  nodes.forEach((node, at) => {
    if (node.role !== "element") {
      return;
    }
    const visualizer = visualizerOf(index, at);
    const parent = node.parent === undefined ? undefined : nodes[node.parent]!;
    if (isComposition(index, at)) {
      // An item another row holds stays one line, as its list does, unless its visualizer opens it.
      const held = compositionOwner(index, parent?.key) !== undefined;
      const attributes = (index.children[at] ?? []).filter((child) => ["attribute", "spread"].includes(nodes[child]!.role));
      const holds = attributes.filter((child) => isContent(child) && (index.children[child] ?? []).some((item) => BLOCKS.has(nodes[item]!.role)));
      // The one value the row reads by: its title, the text it holds, or its id.
      const named = attributes.find((child) => nodes[child]!.role === "attribute" && nodes[child]!.name === visualizer?.title)
        ?? attributes.find((child) => isContent(child) && !holds.includes(child))
        ?? attributes.find((child) => nodes[child]!.name === visualizer?.id && isString(child));
      const hidden = attributes.some((child) => child !== named && !holds.includes(child));
      if (visualizer?.collapsed === true && holds.length > 0) {
        // Its inspector opens with the selection as any item's does, and what it holds with it.
        collapsed.add(node.key);
        folded.push(node.key);
      }
      if (hidden && !(visualizer?.collapsed ?? held)) {
        openRows.add(node.key);
        if (readsOnItsLine(index, at)) {
          short.add(node.key);
          folded.push(node.key);
        }
      }
      return;
    }
    values.push(node.key);
    if (parent?.role === "attribute" && parent.flags?.includes("content") !== true && parent.parent !== undefined) {
      const holder = parent.parent;
      const alone = index.children[node.parent!]!.length === 1;
      const plain = (index.children[at] ?? []).every(
        (child) => ["attribute", "spread"].includes(nodes[child]!.role) && !isContent(child) && !(index.children[child] ?? []).some(isNote)
      );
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
  return { folded, short, collapsed, values, openRows };
}
