/**
 * How a property is presented in an inspector: its label, from its resolved visualizer or derived
 * from its name.
 */
import type { SourceCaseVisualizer, SourcePropertyVisualizer, SourceTree, SourceVisualizer } from "@nx-lang/language-protocol";

/** Words written in capitals wherever they appear in a derived label. */
const ACRONYMS = new Set(["id", "url", "uri", "ui", "api", "html", "css", "json"]);

/**
 * A label for a property named `name`, as design tools write them: `outerRadius` reads `Outer
 * radius`, `imageURL` reads `Image URL`, `max_length` reads `Max length`, and a boolean's leading
 * `is` or `has` is dropped, so `isRequired` reads `Required`.
 */
export function derivedLabel(name: string, boolean = false): string {
  const words = name
    .replace(/([a-z0-9])([A-Z])/g, "$1 $2")
    .replace(/([A-Z])([A-Z][a-z])/g, "$1 $2")
    .split(/[\s_-]+/)
    .filter((word) => word !== "");
  if (boolean && words.length > 1 && /^(is|has)$/i.test(words[0]!)) {
    words.shift();
  }
  return words
    .map((word, position) => {
      const lower = word.toLowerCase();
      if (ACRONYMS.has(lower)) {
        return lower.toUpperCase();
      }
      return position === 0 ? lower.charAt(0).toUpperCase() + lower.slice(1) : lower;
    })
    .join(" ");
}

/**
 * The words an element's kind reads by: its visualizer's label, else its name in words, as a
 * property's label is derived, so `FocusedStandaloneChatAppearance` reads `Focused standalone chat
 * appearance`. A name of three characters or fewer, or with two capitals in a row, as `NPSQuestion`,
 * reads as written.
 */
export function kindLabel(name: string, visualizer: SourceVisualizer | undefined): string {
  if (visualizer?.label !== undefined && visualizer.label.trim() !== "") {
    return visualizer.label;
  }
  return name.length <= 3 || /[A-Z]{2}/.test(name) ? name : derivedLabel(name);
}

/** The description a union's visualizer gives its case `name`, or nothing. */
export function caseDescription(descriptions: readonly SourceCaseVisualizer[] | undefined, name: string): string {
  return descriptions?.find((candidate) => candidate.name === name)?.description ?? "";
}

/** How one property presents itself. */
export interface Presentation {
  readonly name: string;
  readonly label: string;
}

/** The presentation of `name` under `visualizer`, its label derived when the visualizer gives none. */
export function presentationOf(
  visualizer: SourceVisualizer | undefined,
  name: string,
  boolean = false
): Presentation {
  const found: SourcePropertyVisualizer | undefined = visualizer?.properties?.find((property) => property.name === name);
  return {
    name,
    label: found?.label ?? derivedLabel(name, boolean),
  };
}

/** Whether a property's declared type, as spelled, is `boolean`. */
export function isBooleanType(tree: SourceTree, spelled: string | undefined): boolean {
  let name = (spelled ?? "").replace(/[?+*]$/, "").trim();
  for (let depth = 0; depth < 8; depth++) {
    if (name === "boolean") {
      return true;
    }
    const alias = tree.declarations.find((entry) => entry.kind === "alias" && entry.name === name);
    if (alias?.type === undefined) {
      return false;
    }
    name = alias.type.replace(/[?+*]$/, "").trim();
  }
  return false;
}
