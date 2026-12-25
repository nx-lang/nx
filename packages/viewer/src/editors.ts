/**
 * The pieces of the reading's editors: where in a value's rendering its text sits, the value shown
 * once an edit is made and before the host answers, a number's steps, and the popovers' content.
 */
import type { SourceCase, SourceCaseVisualizer, SourceEditorHints, SourceValueFormat } from "@nx-lang/language-protocol";

import {
  isHexColor,
  isNumericLiteral,
  writtenNumber,
  type EditorHints,
  type EditTarget,
  type NumberUnits,
  type TypeEditor
} from "./edit.js";
import { decodeString, hexParts } from "./source.js";
import { caseDescription } from "./labels.js";

/** A boolean's mark, as the reading draws it. */
export const BOOLEAN_MARKS = { true: "✓", false: "✗" } as const;

/**
 * Where a value's text sits in its rendering: the element holding it, the quotes drawn around it
 * there, and what else it holds that stays, as a color's swatch.
 */
export interface ValueHost {
  readonly host: HTMLElement;
  readonly lead: Node | undefined;
  readonly trail: Node | undefined;
  readonly keep: readonly Element[];
}

/**
 * Where the text of the value drawn by `span`, written as `written`, sits: in its words' box for UI
 * text, or in the span itself, with the quotes the reading draws, kept as they are drawn.
 */
export function valueHost(span: HTMLElement, written: string): ValueHost {
  const document = span.ownerDocument;
  const host = span.classList.contains("uitext-body") ? span : (span.querySelector<HTMLElement>(".uitext-body") ?? span);
  const keep = [...host.children].filter((child) => child.classList.contains("swatch"));
  // Which quotes the reading draws around the text is found once, from the rendering as drawn, and
  // kept on it, since a value shown since no longer reads as written.
  let quotes = span.dataset["quotes"];
  if (quotes === undefined) {
    const shown = host.textContent ?? "";
    const quoted = written.length >= 2 && written.startsWith('"') && written.endsWith('"');
    // The reading draws a string's quote and backslash escapes as what they escape, except in a
    // string drawn as code, between its own quotes.
    const read = quoted ? `"${decodeString(written) ?? written.slice(1, -1)}"` : written;
    quotes =
      quoted && shown === written
        ? "both"
        : quoted && (shown === written.slice(1) || shown === read.slice(1))
          ? "trail"
          : "none";
    span.dataset["quotes"] = quotes;
  }
  const both = quotes === "both";
  const trailing = both || quotes === "trail";
  const quote = (node: ChildNode | null): Node =>
    node !== null && node.nodeType === 1 && /quote/.test((node as Element).className)
      ? node
      : document.createTextNode('"');
  return {
    host,
    lead: both ? quote(host.firstChild) : undefined,
    trail: trailing ? quote(host.lastChild) : undefined,
    keep,
  };
}

/**
 * Shows `value` in place of what `span` draws for `target`, muted as waiting for the host: a mark
 * for a boolean, a case's name after its qualifier, and otherwise the text between the quotes the
 * reading draws.
 */
export function showValue(span: HTMLElement, target: EditTarget, written: string, value: string): void {
  span.classList.add("pending");
  if (target.kind === "boolean") {
    const on = value === "true";
    span.textContent = on ? BOOLEAN_MARKS.true : BOOLEAN_MARKS.false;
    span.classList.toggle("true", on);
    span.classList.toggle("false", !on);
    span.setAttribute("aria-label", value);
    return;
  }
  if (target.kind === "case") {
    const name = span.querySelector<HTMLElement>(":scope > .case-name");
    if (name !== null) {
      name.textContent = value;
      const description = caseDescriptionAfter(span);
      if (description !== undefined) {
        description.textContent = caseDescription(target.caseDescriptions, value);
      }
      return;
    }
    const shown = span.textContent ?? "";
    const dot = shown.lastIndexOf(".");
    span.replaceChildren(`${dot < 0 ? "" : shown.slice(0, dot + 1)}${value}`);
    return;
  }
  // A color shown in its parts keeps them: its swatch, its hex, its alpha digits and its opacity.
  const hex = span.querySelector<HTMLElement>(":scope > .color-hex");
  if (target.kind === "color" && hex !== null && isHexColor(value.trim())) {
    const parts = hexParts(value.trim());
    span.querySelector<HTMLElement>(":scope > .swatch")?.style.setProperty("background-color", value.trim());
    hex.textContent = parts.rgb;
    const digits = span.querySelector<HTMLElement>(":scope > .color-alpha-digits");
    if (digits !== null) {
      digits.textContent = parts.alpha;
    }
    const percent = span.querySelector<HTMLElement>(":scope > .color-opacity > .opacity-value");
    if (percent !== null) {
      percent.textContent = String(parts.percent);
    }
    return;
  }
  const { host, lead, trail, keep } = valueHost(span, written);
  for (const swatch of keep) {
    (swatch as HTMLElement).style.backgroundColor = value.trim();
  }
  // A string drawn as code, between its own quotes, shows its quotes and backslashes escaped, as the
  // reading draws it.
  const shown = lead !== undefined && target.kind === "text" ? value.replace(/[\\"]/g, "\\$&") : value;
  host.replaceChildren(...keep, ...(lead === undefined ? [] : [lead]), shown, ...(trail === undefined ? [] : [trail]));
}

/**
 * `text`, a numeric literal, moved by `steps` of `hints.step`, or of one: an integer stays one, and a
 * real keeps as many decimals as it or the step has; it stays within `hints.min` and `hints.max`,
 * and unless `signed`, it stops at zero. A step onto or past an exclusive end leaves `text` as it
 * is. Nothing when `text` is not a decimal number.
 */
export function stepNumber(text: string, steps: number, signed = true, hints?: EditorHints): string | undefined {
  const trimmed = text.trim();
  if (!isNumericLiteral(trimmed) || /[xXeE]/.test(trimmed)) {
    return undefined;
  }
  const step = hints?.step !== undefined && hints.step > 0 ? hints.step : 1;
  const decimals = Math.max(decimalsOf(trimmed), decimalsOf(String(step)));
  let next = Number(trimmed) + steps * step;
  // Where a number cannot be negative, it stops at zero.
  if (!signed) {
    next = Math.max(0, next);
  }
  next = clamp(next, hints);
  const shown = decimals === 0 ? String(Math.round(next)) : next.toFixed(decimals);
  return rangeProblem(shown, hints) === undefined || rangeProblem(trimmed, hints) !== undefined ? shown : trimmed;
}

/**
 * `text`, a number as `target` holds it, moved by `steps` of its unit's step, which `fine` makes a
 * tenth as long, though never below one for a whole number. It keeps its suffix. Nothing when `text`
 * is not a decimal number, or is in a unit the place does not take.
 */
export function stepTarget(target: EditTarget, text: string, steps: number, fine = false): string | undefined {
  const written = writtenNumber(text.trim());
  if (written === undefined || (written.suffix !== "" && target.units?.has(written.suffix) !== true)) {
    return undefined;
  }
  const hints = hintsFor(target, written.suffix);
  const step = hints?.step !== undefined && hints.step > 0 ? hints.step : 1;
  const tenth = hints?.integer === true ? Math.max(1, Math.round(step / 10)) : step / 10;
  const stepped = stepNumber(written.number, steps, target.signed !== false, fine ? { ...hints, step: tenth } : hints);
  return stepped === undefined ? undefined : stepped + written.suffix;
}

/** `entry` with `suffix` after it, when it is a number with none of its own. */
export function withSuffix(entry: string, suffix: string): string {
  const number = entry.trim();
  return isNumericLiteral(number) ? number + suffix : entry;
}

/** The hints a number of `target` written with `suffix` edits with, or with none when it is empty. */
function hintsFor(target: EditTarget, suffix: string): EditorHints | undefined {
  return suffix === "" ? target.hints : target.units?.get(suffix)?.hints;
}

/**
 * Why `target` cannot take the number `entry`, its suffix included, or nothing when it can: a range
 * reads in the entry's own unit, as `At most 100%`.
 */
export function numberProblem(target: EditTarget, entry: string): string | undefined {
  const written = writtenNumber(entry);
  if (written === undefined) {
    return "Not a number";
  }
  const { number, suffix } = written;
  if (suffix !== "" && target.units?.has(suffix) !== true) {
    const units = [...(target.units?.keys() ?? [])];
    return units.length === 0 ? "Not a number" : `Takes ${listed(units)}`;
  }
  if (target.signed === false && number.startsWith("-")) {
    return "Cannot be negative here";
  }
  const problem = rangeProblem(number, hintsFor(target, suffix));
  return problem === undefined ? undefined : problem + suffix;
}

/** `names` in words: `px`, `px or %`, `px, % or auto`. */
function listed(names: readonly string[]): string {
  return names.length < 2 ? (names[0] ?? "") : `${names.slice(0, -1).join(", ")} or ${names.at(-1)}`;
}

/** How many decimals a number is written with, `1e-7` with seven. */
function decimalsOf(text: string): number {
  const exponent = /[eE]([+-]?\d+)$/.exec(text);
  const mantissa = exponent === null ? text : text.slice(0, exponent.index);
  const written = mantissa.includes(".") ? mantissa.length - mantissa.indexOf(".") - 1 : 0;
  return Math.max(0, written - Number(exponent?.[1] ?? 0));
}

/** `value` kept within the range `hints` gives, if any. */
function clamp(value: number, hints: SourceEditorHints | undefined): number {
  const low = hints?.min ?? -Infinity;
  const high = hints?.max ?? Infinity;
  return low > high ? value : Math.min(high, Math.max(low, value));
}

/**
 * Why the number `entry` is outside the range its hints give, as `At most 64`, or `Below 1` for an
 * exclusive end, or nothing.
 */
export function rangeProblem(entry: string, hints: EditorHints | undefined): string | undefined {
  if (hints === undefined || !Number.isFinite(Number(entry))) {
    return undefined;
  }
  // A `float32` is compared as the checker compares it: the value and the bounds rounded to `float32`.
  const at = (number: number): number => (hints.float32 === true ? Math.fround(number) : number);
  const value = at(Number(entry));
  const min = hints.min === undefined ? undefined : at(hints.min);
  const max = hints.max === undefined ? undefined : at(hints.max);
  if (hints.min !== undefined && hints.max !== undefined && hints.min > hints.max) {
    // An empty range bounds nothing.
    return undefined;
  }
  if (min !== undefined && hints.minExclusive === true && value <= min) {
    return `Above ${hints.min}`;
  }
  if (min !== undefined && value < min) {
    return `At least ${hints.min}`;
  }
  if (max !== undefined && hints.maxExclusive === true && value >= max) {
    return `Below ${hints.max}`;
  }
  if (max !== undefined && value > max) {
    return `At most ${hints.max}`;
  }
  return undefined;
}

/** A choice as the list offers it: the text its editor holds for it, and its label. */
export interface Choice {
  readonly value: string;
  readonly label?: string | undefined;
}

/**
 * The choices of `hints` that `kind`'s editor takes, as its field holds them: a number's text for a
 * number, a string's content for a text or a color. A plain number reads in the unit `suffix`, when
 * the value is written in one of `units`, so that picking it keeps the unit.
 */
export function choicesOf(
  hints: SourceEditorHints | undefined,
  kind: EditTarget["kind"],
  units?: NumberUnits,
  suffix = ""
): Choice[] {
  const unit = units?.get(suffix);
  const choices: Choice[] = [];
  for (const choice of hints?.choices ?? []) {
    const value = choice.value;
    if (kind === "number" && value.kind === "number" && isNumericLiteral(value.text)) {
      const converted = unit === undefined ? value.text : inUnit(Number(value.text), unit.factor) + suffix;
      choices.push({ value: converted, label: choice.label });
    } else if ((kind === "text" || kind === "color") && value.kind === "string") {
      choices.push({ value: value.value, label: choice.label });
    }
  }
  return choices;
}

/** `value`, a number in a type's own unit, as the text of a number in a unit worth `factor`. */
function inUnit(value: number, factor: number): string {
  const digits = String(Number((value / factor).toPrecision(12)));
  // An exponent needs decimals before it to read as one.
  return digits.replace(/^(-?\d+)e/, "$1.0e");
}

/**
 * Whether `a` and `b` are the same value of `kind`: the same number, however written, `1500` and
 * `1.5s` alike where `units` make them so, or the same text.
 */
export function sameValue(kind: EditTarget["kind"], a: string, b: string, units?: NumberUnits): boolean {
  if (kind === "number") {
    const worth = (text: string): { amount: number; case?: string | undefined } | undefined => {
      const written = writtenNumber(text.trim());
      const unit = written === undefined || written.suffix === "" ? undefined : units?.get(written.suffix);
      if (written === undefined || (written.suffix !== "" && unit === undefined)) {
        return undefined;
      }
      return { amount: Number((Number(written.number) * (unit?.factor ?? 1)).toPrecision(12)), case: unit?.case };
    };
    const left = worth(a);
    const right = worth(b);
    return left !== undefined && right !== undefined && left.amount === right.amount && left.case === right.case;
  }
  return a === b;
}

/**
 * The rows of a choices list: the default's first, when `fallback` gives one, reading `Default` and
 * its value; then each choice, its label and its value after it, quieter, or its value alone when
 * no choice has a label. The row of `current` is marked: the default's when `current` is undefined.
 */
export function choiceRows(
  document: Document,
  target: EditTarget,
  choices: readonly Choice[],
  current: string | undefined,
  fallback: string | undefined
): HTMLElement[] {
  const labeled = choices.some((choice) => choice.label !== undefined);
  const row = (value: string, label: string | undefined, marked: boolean): HTMLElement => {
    const option = document.createElement("div");
    option.className = marked ? "option choice current" : "option choice";
    option.setAttribute("role", "option");
    option.setAttribute("aria-selected", String(marked));
    option.dataset["value"] = value;
    if (label !== undefined) {
      option.dataset["label"] = label;
      const name = document.createElement("span");
      name.className = "choice-label";
      name.textContent = label;
      option.append(name);
    } else if (labeled) {
      option.append(Object.assign(document.createElement("span"), { className: "choice-label" }));
    }
    const shown = document.createElement("span");
    shown.className = label === undefined && !labeled ? "choice-value alone" : "choice-value";
    if (target.kind === "color") {
      const swatch = document.createElement("span");
      swatch.className = "swatch";
      swatch.style.backgroundColor = value.trim();
      swatch.setAttribute("aria-hidden", "true");
      if (swatch.style.backgroundColor !== "") {
        shown.append(swatch);
      }
    }
    shown.append(value);
    option.append(shown);
    return option;
  };
  const rows: HTMLElement[] = [];
  if (fallback !== undefined) {
    const option = row(fallback, "Default", current === undefined);
    option.classList.add("choice-default");
    option.dataset["default"] = "true";
    rows.push(option);
  }
  const marked = current === undefined ? -1 : choices.findIndex((choice) => sameValue(target.kind, choice.value, current, target.units));
  choices.forEach((choice, position) => rows.push(row(choice.value, choice.label, position === marked)));
  return rows;
}

/** Whether the choice `option` holds `typed`: in its label or its value, ignoring case. */
export function choiceMatches(option: HTMLElement, typed: string): boolean {
  const query = typed.trim().toLowerCase();
  if (query === "") {
    return true;
  }
  const label = (option.dataset["label"] ?? "").toLowerCase();
  const value = (option.dataset["value"] ?? "").toLowerCase();
  return label.includes(query) || value.includes(query);
}

/**
 * What an unwritten property's editor opens on: its default, when it is a literal its editor takes,
 * as a string's content or a case's name; otherwise nothing.
 */
export function defaultValue(written: string | undefined, editor: TypeEditor | undefined): string {
  const text = written?.trim();
  if (text === undefined || editor === undefined) {
    return "";
  }
  switch (editor.kind) {
    case "number":
      return writtenNumber(text) === undefined ? "" : text;
    case "boolean":
      return text === "true" || text === "false" ? text : "";
    case "case": {
      const name = text.slice(text.lastIndexOf(".") + 1);
      return editor.cases?.some((candidate) => candidate.name === name) === true ? name : "";
    }
    default:
      return text.startsWith('"') && text.endsWith('"') && text.length >= 2 ? (decodeString(text) ?? "") : "";
  }
}

/**
 * An unwritten property's default as the reading reads values: a string without its quotes, with
 * its swatch when it is a color, a boolean as its mark, and anything else as written. Nothing for a
 * property with no default.
 */
export function defaultShown(
  document: Document,
  written: string | undefined,
  editor: TypeEditor | undefined,
  format: SourceValueFormat | undefined
): Node[] {
  const text = written?.trim();
  if (text === undefined) {
    return [];
  }
  if (text === "true" || text === "false") {
    const mark = document.createElement("span");
    mark.className = `sheet-boolean ${text}`;
    mark.textContent = BOOLEAN_MARKS[text];
    mark.setAttribute("aria-label", text);
    return [mark];
  }
  if (text.startsWith('"') && text.endsWith('"') && text.length >= 2) {
    const words = decodeString(text) ?? text.slice(1, -1);
    if (editor?.kind === "color" || format === "color") {
      const swatch = document.createElement("span");
      swatch.className = "swatch";
      swatch.style.backgroundColor = words.trim();
      swatch.setAttribute("aria-hidden", "true");
      return swatch.style.backgroundColor === "" ? [document.createTextNode(words)] : [swatch, document.createTextNode(words)];
    }
    return [document.createTextNode(words)];
  }
  return [document.createTextNode(text)];
}

/** A doc comment's first paragraph as plain text, for one line under a case's name. */
export function firstParagraph(doc: string | undefined): string {
  if (doc === undefined) {
    return "";
  }
  const paragraph = doc.trim().split(/\n\s*\n/)[0] ?? "";
  return paragraph.replace(/[`*_]/g, "").replace(/\s+/g, " ").trim();
}

/**
 * The description that follows the case value `span` draws, past the tools drawn after it, if
 * any.
 */
export function caseDescriptionAfter(span: HTMLElement): HTMLElement | undefined {
  let next = span.nextElementSibling;
  while (next?.classList.contains("value-tools") === true) {
    next = next.nextElementSibling;
  }
  return next instanceof HTMLElement && next.classList.contains("case-description") ? next : undefined;
}

/**
 * The options of a case's popover: each case's name, and under it its visualizer's description or
 * else its doc's first paragraph, the current marked.
 */
export function caseOptions(
  document: Document,
  cases: readonly SourceCase[],
  current: string,
  descriptions?: readonly SourceCaseVisualizer[]
): HTMLElement[] {
  return cases.map((option) => {
    const row = document.createElement("div");
    row.className = option.name === current ? "option current" : "option";
    row.setAttribute("role", "option");
    row.setAttribute("aria-selected", String(option.name === current));
    row.dataset["name"] = option.name;
    const name = document.createElement("span");
    name.className = "option-name";
    name.textContent = option.name;
    row.append(name);
    const description = caseDescription(descriptions, option.name);
    const words = description === "" ? firstParagraph(option.doc) : description;
    if (words !== "") {
      const doc = document.createElement("span");
      doc.className = "option-doc";
      doc.textContent = words;
      row.append(doc);
    }
    return row;
  });
}

/**
 * The color `text` names as `#rrggbb`, for the browser's color picker: a hex color as it is, less
 * any alpha, or the color `fallback` is drawn in, or black.
 */
export function pickerColor(text: string, fallback: Element | undefined): string {
  const hex = text.trim();
  if (/^#[0-9a-fA-F]{6}([0-9a-fA-F]{2})?$/.test(hex)) {
    return hex.slice(0, 7).toLowerCase();
  }
  if (/^#[0-9a-fA-F]{3,4}$/.test(hex)) {
    return `#${[...hex.slice(1, 4)].map((digit) => digit + digit).join("")}`.toLowerCase();
  }
  const drawn = fallback === undefined ? "" : getComputedStyle(fallback).backgroundColor;
  const rgb = /^rgba?\((\d+)[, ]+(\d+)[, ]+(\d+)/.exec(drawn);
  if (rgb !== null) {
    return `#${rgb.slice(1, 4).map((part) => Number(part).toString(16).padStart(2, "0")).join("")}`;
  }
  return "#000000";
}

/**
 * The offset in `element`'s text nearest the point `x`, `y`, as a caret placed there by a click
 * would fall: on the line the point is on, before or after the character it is over. Measured from
 * the characters' boxes, since the browsers' own lookups do not reach into a shadow root alike.
 * The end of the text when nothing is laid out.
 */
export function offsetAtPoint(element: HTMLElement, x: number, y: number): number {
  const text = element.textContent ?? "";
  const node = element.firstChild;
  if (node === null || node.nodeType !== 3 || text === "") {
    return text.length;
  }
  const range = element.ownerDocument.createRange();
  let best = text.length;
  let bestLine = Infinity;
  let bestX = Infinity;
  for (let at = 0; at < text.length; at++) {
    range.setStart(node, at);
    range.setEnd(node, at + 1);
    const box = range.getBoundingClientRect?.();
    if (box === undefined || (box.width === 0 && box.height === 0)) {
      continue;
    }
    const line = y < box.top ? box.top - y : y > box.bottom ? y - box.bottom : 0;
    const across = x < box.left ? box.left - x : x > box.right ? x - box.right : 0;
    if (line < bestLine || (line === bestLine && across < bestX)) {
      bestLine = line;
      bestX = across;
      best = x < (box.left + box.right) / 2 ? at : at + 1;
    }
  }
  return best;
}

/**
 * The entry a color's hex field or opacity field holds, as the color it makes with the rest of `from`,
 * the color the field opened on: a new hex keeps `from`'s alpha, and a new percent its color. A field
 * left as it opened gives `from` itself, so a percent that rounds its alpha changes nothing.
 */
export function colorFromPart(part: "hex" | "opacity", entry: string, from: string): string {
  const parts = hexParts(from);
  const trimmed = entry.trim();
  if (part === "hex") {
    if (trimmed === parts.rgb) {
      return from;
    }
    if (!isHexColor(trimmed)) {
      return entry;
    }
    const digits = trimmed.length - 1;
    if (digits === 4 || digits === 8 || parts.alpha === "") {
      return trimmed;
    }
    return expandHex(trimmed) + (parts.alpha.length === 1 ? parts.alpha + parts.alpha : parts.alpha);
  }
  if (trimmed === String(parts.percent)) {
    return from;
  }
  const percent = Number(trimmed);
  if (trimmed === "" || !Number.isFinite(percent) || percent < 0 || percent > 100) {
    return `${entry}%`;
  }
  return withOpacity(expandHex(parts.rgb), Math.round(percent));
}

/** A hex color written out in full: `#abc` reads `#aabbcc`, and `#abcd` reads `#aabbccdd`. */
export function expandHex(hex: string): string {
  const digits = hex.slice(1);
  return digits.length === 3 || digits.length === 4 ? "#" + [...digits].map((digit) => digit + digit).join("") : hex;
}

/**
 * A hex color with the opacity `percent` as its alpha: a color with an alpha of its own keeps it, and
 * a color at full opacity takes none. Anything not a hex color is returned as it is.
 */
export function withOpacity(color: string, percent: number): string {
  const trimmed = color.trim();
  if (!isHexColor(trimmed) || !Number.isFinite(percent) || percent < 0 || percent > 100) {
    return color;
  }
  const digits = trimmed.length - 1;
  if (digits === 4 || digits === 8 || percent === 100) {
    return color;
  }
  return expandHex(trimmed) + Math.round((percent / 100) * 255).toString(16).padStart(2, "0");
}

/** Replace RGB while retaining an explicitly authored hex alpha channel. */
export function preserveHexAlpha(rgb: string, original: string): string {
  if (!isHexColor(original)) return rgb;
  const digits = original.slice(1);
  const alpha = digits.length === 4 ? digits[3]! + digits[3]! : digits.length === 8 ? digits.slice(6) : "";
  return rgb.slice(0, 7) + alpha.toLowerCase();
}
