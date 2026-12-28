/**
 * What the reading asks of a source tree: each node's children, the slot it fills in its parent,
 * and each key's node.
 */
import type { SourceNode, SourceProperty, SourceTree } from "@nx-lang/language-protocol";

/** A source tree with the lookups the reading needs, built once per tree. */
export interface TreeIndex {
  readonly tree: SourceTree;
  readonly text: string;
  /** The indices of each node's children, in source order. */
  readonly children: readonly (readonly number[])[];
  /**
   * The slot each node fills in its parent, read from its key: `test`, `then`, `else`, `left`,
   * `right`, `operand`, `value`, `default`, `type`, `body`, `args`, `pattern`, `in` and so on, or
   * an empty string for a positional item. A comment takes the slot of the node it precedes.
   */
  readonly slots: readonly string[];
  /** Each key's node. */
  readonly byKey: ReadonlyMap<string, number>;
  /** The document's text as UTF-8, which ranges' byte offsets count in. */
  readonly bytes: Uint8Array;
}

/** A suffix that keys a node naming nothing, a comment or an unparsed region, by its sibling. */
const SIBLING_KEYED = /:(?:comment|docComment|unparsed)\[\d+\]$/;

/** Indexes `tree`, whose document's text is `text`. */
export function indexTree(tree: SourceTree, text: string): TreeIndex {
  const nodes = tree.nodes;
  const children: number[][] = nodes.map(() => []);
  const byKey = new Map<string, number>();
  nodes.forEach((node, index) => {
    if (node.parent !== undefined) {
      children[node.parent]?.push(index);
    }
    byKey.set(node.key, index);
  });
  const slots = nodes.map((node) => slotOf(node, node.parent === undefined ? undefined : nodes[node.parent]));
  return { tree, text, children, slots, byKey, bytes: new TextEncoder().encode(text) };
}

function slotOf(node: SourceNode, parent: SourceNode | undefined): string {
  if (parent === undefined) {
    return "";
  }
  const key = node.key.replace(SIBLING_KEYED, "");
  if (!key.startsWith(parent.key)) {
    return "";
  }
  const rest = key.slice(parent.key.length);
  if (!rest.startsWith(".")) {
    return "";
  }
  return rest.slice(1).split(/[.[]/)[0] ?? "";
}

/** The node at `index`. */
export function nodeOf(index: TreeIndex, at: number): SourceNode {
  const node = index.tree.nodes[at];
  if (node === undefined) {
    throw new RangeError(`No node ${at} in the source tree.`);
  }
  return node;
}

/**
 * The index of the node whose range has exactly the byte offsets `start` and `end`, preferring an
 * `element` node where several have them, as a record's value origin names its element. Nothing
 * when no node has them.
 */
export function nodeAtSpan(tree: SourceTree, start: number, end: number): number | undefined {
  let found: number | undefined;
  tree.nodes.forEach((node, index) => {
    if (node.range.startByte === start && node.range.endByte === end && prefers(tree, index, found)) {
      found = index;
    }
  });
  return found;
}

/** Whether the node at `candidate` wins over `found` for the same span: the first, or an element. */
function prefers(tree: SourceTree, candidate: number, found: number | undefined): boolean {
  return found === undefined || (tree.nodes[candidate]?.role === "element" && tree.nodes[found]?.role !== "element");
}

/**
 * The properties an element takes: its record's, action's or component's, or for an element of a
 * union's case, the union's shared ones and then the case's. Nothing for an element of no known
 * declaration.
 */
export function elementProperties(tree: SourceTree, element: SourceNode): readonly SourceProperty[] | undefined {
  const declaration = element.declaration === undefined ? undefined : tree.declarations[element.declaration];
  if (declaration === undefined) {
    return undefined;
  }
  if (declaration.kind !== "union") {
    return declaration.properties ?? [];
  }
  const name = element.name ?? "";
  const written = name.slice(name.lastIndexOf(".") + 1);
  const found = (declaration.cases ?? []).find((candidate) => candidate.name === written);
  return found === undefined ? undefined : [...(declaration.properties ?? []), ...(found.properties ?? [])];
}

/**
 * The element whose property the attribute at `at` sets: its parent, or the element whose
 * property-list condition or match it is written under.
 */
export function attributeElement(tree: SourceTree, at: number): number | undefined {
  let current = tree.nodes[at]?.parent;
  while (current !== undefined) {
    const node = tree.nodes[current]!;
    if (node.role === "element") {
      return current;
    }
    if (node.role === "attribute" || node.role === "declaration") {
      return undefined;
    }
    current = node.parent;
  }
  return undefined;
}

/** Whether `node` is written by position: a record's or a case's construction, or a value of one. */
export function isPositional(node: SourceNode | undefined): boolean {
  return node?.flags?.includes("positional") === true;
}

/** The name an element reads by: the one written, or for a construction without one, its record's. */
export function elementName(tree: SourceTree, element: SourceNode): string | undefined {
  return element.name ?? (element.declaration === undefined ? undefined : tree.declarations[element.declaration]?.name);
}

/**
 * Whether the element at `at` takes `property` as another value: always where its properties are
 * written with names, and by position only the one whose value comes next.
 */
export function takesNext(index: TreeIndex, at: number, property: SourceProperty): boolean {
  const { nodes } = index.tree;
  if (!isPositional(nodes[at])) {
    return true;
  }
  return property.position === (index.children[at] ?? []).filter((child) => nodes[child]!.role === "attribute").length;
}

/** What the spread at `at` is written as, `...cardLook`, on one line. */
export function spreadLabel(index: TreeIndex, at: number): string {
  const { startByte, endByte } = index.tree.nodes[at]!.range;
  return new TextDecoder().decode(index.bytes.subarray(startByte, endByte)).replace(/\s+/g, " ");
}

/**
 * The spread that would set the property of the attribute at `at` were it left out: the last one
 * before it that always has a value for it. Nothing for an attribute under a condition.
 */
export function spreadUnder(index: TreeIndex, at: number): number | undefined {
  const { nodes } = index.tree;
  const { parent, name } = nodes[at]!;
  if (parent === undefined || nodes[parent]!.role !== "element" || name === undefined) {
    return undefined;
  }
  return (index.children[parent] ?? [])
    .filter((child) => child < at && nodes[child]!.role === "spread" && nodes[child]!.overridden?.includes(name) === true)
    .at(-1);
}

/**
 * The spreads that give `name` its value on the element at `at`, which does not write it: `always`,
 * the one whose value it has unless one of `maybe`, those after it, has one.
 */
export function spreadsSetting(index: TreeIndex, at: number, name: string): { readonly always: number | undefined; readonly maybe: readonly number[] } {
  const { nodes } = index.tree;
  let always: number | undefined;
  let maybe: number[] = [];
  const collect = (holder: number, conditional: boolean): void => {
    for (const child of index.children[holder] ?? []) {
      const { role, sets, maySet } = nodes[child]!;
      if (role === "spread") {
        const sure = sets?.includes(name) === true;
        if (sure && !conditional) {
          always = child;
          maybe = [];
        } else if (sure || maySet?.includes(name) === true) {
          maybe.push(child);
        }
      } else if (role !== "attribute" && role !== "element") {
        collect(child, true);
      }
    }
  };
  collect(at, false);
  return { always, maybe };
}

/**
 * Whether the node at `at` is a whole value: an attribute's value, the value of a `let` that takes
 * no parameters, or an item of a braced sequence that is itself a whole value.
 */
export function isWholeValue(index: TreeIndex, at: number): boolean {
  const { tree } = index;
  const node = tree.nodes[at]!;
  const owner = node.parent === undefined ? undefined : tree.nodes[node.parent];
  if (owner === undefined) {
    return false;
  }
  switch (owner.role) {
    case "attribute":
      return node.key === `${owner.key}.value`;
    case "declaration":
      return (
        node.key === `${owner.key}.value` &&
        !(index.children[node.parent!] ?? []).some((child) => tree.nodes[child]!.role === "parameter")
      );
    case "sequence":
      return node.key.startsWith(`${owner.key}[`) && isWholeValue(index, node.parent!);
    default:
      return false;
  }
}
