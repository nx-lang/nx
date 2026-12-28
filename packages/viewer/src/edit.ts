/**
 * What the reading can edit, and with which editor: decided from the source tree alone, as the
 * language service decides what a source edit may change. A value is editable when it is a literal
 * or a bare union case that is a whole value (an attribute's value, an item of a braced sequence,
 * or a parameterless `let`'s value), or a run of plain text written on one line, and an editor fits
 * its type. The service checks again, so this decides only what the reading offers.
 */
import type {
  SourceBounds,
  SourceCase,
  SourceCaseVisualizer,
  SourceDeclaration,
  SourceEdit,
  SourceEditorHints,
  SourceEditValue,
  SourceProperty,
  SourceUnit,
  SourceValueFormat
} from "@nx-lang/language-protocol";

import { decodeString, formattedNodes } from "./source.js";
import {
  attributeElement,
  elementProperties,
  isPositional,
  isWholeValue,
  spreadLabel,
  spreadsSetting,
  spreadUnder,
  takesNext,
  type TreeIndex
} from "./tree.js";

/**
 * The editor a value opens: a text field (strings, UI text and ids), a number field, a toggle, a
 * popover of a union's cases, a popover with a color picker, or a one-line field for a run of text.
 */
export type EditorKind = "text" | "number" | "boolean" | "case" | "color" | "run";

/** One editable value of the reading. */
export interface EditTarget {
  /** The index of its node in the tree. */
  readonly at: number;
  readonly key: string;
  readonly kind: EditorKind;
  /**
   * What the editor starts with: a string's content without its quotes and escapes, a number or a
   * run as written, a case's name, or `true` or `false`.
   */
  readonly value: string;
  /** A native hexadecimal literal rather than a formatted string. */
  readonly colorLiteral?: boolean;
  /** The cases a case's popover lists: those of its union that hold no properties. */
  readonly cases?: readonly SourceCase[];
  /** The descriptions its union's visualizer gives its cases. */
  readonly caseDescriptions?: readonly SourceCaseVisualizer[];
  /**
   * Whether a number may be negative here: only an unbraced attribute or `let` value takes a sign,
   * since in a sequence or inside braces `-` reads as an operator.
   */
  readonly signed?: boolean;
  /**
   * How its property's visualizers say it edits: a range, a unit, choices, several lines. A number's
   * range is narrowed to its type's constraint.
   */
  readonly hints?: EditorHints;
  /**
   * The units a number may be written in here, by suffix; nothing where it takes none. The number's
   * own suffix is part of `value`.
   */
  readonly units?: NumberUnits;
  /**
   * The unit a number needs here, by suffix, when the reader gives none: the one worth 1, or else the
   * first its type lists. Nothing where a plain number is taken.
   */
  readonly usual?: string;
  /** A plain number as the source writes it, where `value` holds the same value in the usual unit. */
  readonly plain?: string;
  /**
   * The element and the property the value is set on, for a whole value of an attribute or of a
   * property the element does not write.
   */
  readonly property?: { readonly element: string; readonly name: string };
  /**
   * Set for a property the element does not write, which an edit adds: its value is the
   * property's default, or nothing, and its node is the element's.
   */
  readonly adding?: boolean;
  /**
   * Set for a value written by a name that Replace with value writes over: the editor starts at the
   * name's preview, and committing writes even that value, since the name is what it replaces.
   */
  readonly detach?: boolean;
}

/** The types a number field edits, and their aliases' ends. */
const NUMBER_TYPES = new Set(["int", "int32", "int64", "float32", "float64"]);

/** The floating-point types, whose step a constraint's span gives when no hint does. */
const FLOAT_TYPES = new Set(["float32", "float64"]);
/** The whole-number types: `int`, `int32`, `uint8` and the like. */
const INTEGER_TYPE = /^u?int\d*$/;

/**
 * Editor hints with a constraint's bounds folded into their range: `minExclusive` and
 * `maxExclusive` mark an end the value may not reach.
 */
export interface EditorHints extends SourceEditorHints {
  readonly minExclusive?: boolean;
  readonly maxExclusive?: boolean;
  /** Whether the number is a `float32`, which a value and the bounds are compared as. */
  readonly float32?: boolean;
  /** Whether the number is a whole number, which never steps by less than one. */
  readonly integer?: boolean;
}

/** What a suffix means where a number is written. */
export interface NumberUnit {
  /** What one of it is worth in the site's type, or in the field of the case it selects. */
  readonly factor: number;
  /** The case of the site's union the suffix selects, unless a number without one is read as it too. */
  readonly case?: string;
  /** The hints a number written in the unit edits with, their range and step in that unit. */
  readonly hints: EditorHints | undefined;
}

/** The units a place takes, by suffix, in the order its type declares them. */
export type NumberUnits = ReadonlyMap<string, NumberUnit>;

/** The hints a number of the type `base` edits with when it is written in a unit worth `factor`. */
function hintsInUnit(
  hints: SourceEditorHints | undefined,
  bounds: SourceBounds | undefined,
  base: string | undefined,
  factor: number
): EditorHints | undefined {
  // Dividing by a factor such as 0.01 leaves noise in the last digits, which no one wrote. An end at
  // the largest number there is bounds nothing in any unit.
  const scaled = (value: number): number =>
    Math.abs(value) >= LARGEST_FLOAT32 ? value : Number((value / factor).toPrecision(12));
  const bound = (value: number): number => scaled(base === "float32" ? shortestFloat32(value) : value);
  const converted = boundedHints(
    hints === undefined
      ? undefined
      : {
          ...hints,
          ...(hints.min === undefined ? {} : { min: scaled(hints.min) }),
          ...(hints.max === undefined ? {} : { max: scaled(hints.max) }),
          ...(hints.step === undefined ? {} : { step: scaled(hints.step) })
        },
    bounds === undefined
      ? undefined
      : {
          ...bounds,
          ...(bounds.min === undefined ? {} : { min: bound(bounds.min) }),
          ...(bounds.max === undefined ? {} : { max: bound(bounds.max) })
        },
    base
  );
  // A tenth of a second is a whole number of milliseconds.
  if (converted?.integer === true && factor % 10 === 0) {
    const { integer: _integer, ...rest } = converted;
    return rest;
  }
  return converted;
}

/**
 * The units a number takes at a place whose type ends at `base` and declares `units`, with the
 * place's `hints` and `bounds`: those its type declares; at a union, those of its cases, whose number
 * field gives the bounds, and those its implicit case's field takes, read as `nested`. `union` is the
 * place's union where it is known.
 */
function numberUnits(
  index: TreeIndex,
  base: string | undefined,
  units: readonly SourceUnit[] | undefined,
  hints: SourceEditorHints | undefined,
  bounds: SourceBounds | undefined,
  union?: SourceDeclaration,
  nested = false
): NumberUnits | undefined {
  const accepted = new Map<string, NumberUnit>();
  if (base !== undefined && NUMBER_TYPES.has(base)) {
    for (const { name, factor } of units ?? []) {
      accepted.set(name, { factor, hints: hintsInUnit(hints, bounds, base, factor) });
    }
  } else {
    const cases = (union ?? unionNamed(index, base))?.cases ?? [];
    // A range or a step hinted for the property is in no one case's unit, so only the choices stay.
    const choices = hints?.choices === undefined ? undefined : { choices: hints.choices };
    for (const { name: selected, units: listed, properties, implicit } of cases) {
      const field = implicit ?? properties?.[0];
      const own = implicit === undefined ? { case: selected } : {};
      for (const { name, factor } of listed ?? []) {
        const type = resolveType(index, field?.type).base;
        accepted.set(name, { factor, ...own, hints: hintsInUnit(choices, field?.bounds, type, factor) });
      }
    }
    for (const { name: selected, implicit } of cases) {
      if (implicit === undefined || nested) {
        continue;
      }
      const type = resolveType(index, implicit.type);
      const inner = numberUnits(index, type.base, implicit.units, { ...type.editor, ...choices }, implicit.bounds, undefined, true);
      for (const [name, unit] of inner ?? []) {
        if (!accepted.has(name)) {
          accepted.set(name, unit.case === undefined ? unit : { ...unit, case: `${selected}.${unit.case}` });
        }
      }
    }
  }
  return accepted.size === 0 ? undefined : accepted;
}

/** What a number's place, a property, an alias or a `let`, declares about its units and bounds. */
type UnitsPlace = Pick<SourceProperty, "units" | "unitsOptional" | "bounds">;

/**
 * The unit a plain number needs at `place`, or, at a `union`, in the field of its implicit case: the
 * one worth 1, or else the first listed. Nothing where units are optional or there are none, nor where
 * another case of the union lists that unit, which would select that case. `accepted` is what
 * `numberUnits` gives for the place.
 */
function usualUnit(place: UnitsPlace | undefined, union: SourceDeclaration | undefined, accepted: NumberUnits | undefined): string | undefined {
  const listed = place?.units?.length ? place : union?.cases?.find((candidate) => candidate.implicit !== undefined)?.implicit;
  if (listed?.units === undefined || listed.unitsOptional === true) {
    return undefined;
  }
  const usual = (listed.units.find((unit) => unit.factor === 1) ?? listed.units[0])?.name;
  const unit = usual === undefined ? undefined : accepted?.get(usual);
  return unit === undefined || unit.case !== undefined ? undefined : usual;
}

/** `text`, a plain number, as the same value in the `usual` unit, or as it is where that can't be written exactly. */
export function inUsualUnit(text: string, units: NumberUnits | undefined, usual: string | undefined): string {
  const unit = usual === undefined ? undefined : units?.get(usual);
  if (unit === undefined || !isNumericLiteral(text)) {
    return text;
  }
  const converted = exactlyInUnit(text, unit.factor);
  return converted === undefined ? text : converted + usual!;
}

/** `text`, a numeric literal, as the number of units worth `factor` that is exactly the same value, if there is one. */
export function exactlyInUnit(text: string, factor: number): string | undefined {
  const value = decimalOf(text);
  const unit = decimalOf(String(factor));
  if (unit.digits === 0n) {
    return undefined;
  }
  // Past any float's range the number is an error, and writing it out could take gigabytes.
  if (Math.abs(value.exponent) > MOST_ZEROS) {
    return undefined;
  }
  let { digits } = value;
  let exponent = value.exponent - unit.exponent;
  while (digits % unit.digits !== 0n) {
    digits *= 10n;
    exponent -= 1;
    if (exponent < -MOST_DECIMALS) {
      return undefined;
    }
  }
  digits /= unit.digits;
  const sign = digits < 0n ? "-" : "";
  const whole = (digits < 0n ? -digits : digits).toString().padStart(1 - exponent, "0") + "0".repeat(Math.max(0, exponent));
  const point = exponent < 0 ? whole.length + exponent : whole.length;
  const decimals = whole.slice(point).replace(/0+$/, "");
  return digits === 0n ? "0" : `${sign}${whole.slice(0, point)}${decimals === "" ? "" : `.${decimals}`}`;
}

/** The most decimals a converted number is written with, past which no one wrote the value. */
const MOST_DECIMALS = 15;

/** The largest power of ten a number is written out from. */
const MOST_ZEROS = 400;

/** `text`, a number, as a whole number times a power of ten. */
function decimalOf(text: string): { digits: bigint; exponent: number } {
  const [, sign, number] = /^(-?)(.*)$/.exec(text)!;
  if (/^0[xX]/.test(number!)) {
    return { digits: sign === "-" ? -BigInt(number!) : BigInt(number!), exponent: 0 };
  }
  const [mantissa, power] = number!.split(/[eE]/);
  const [whole, decimals = ""] = mantissa!.split(".");
  const digits = BigInt(whole! + decimals);
  return { digits: sign === "-" ? -digits : digits, exponent: Number(power ?? 0) - decimals.length };
}

/**
 * The units a number takes where the name at `at` is written, when a value typed `spelled` in the
 * module `from` replaces it, and the usual one of them.
 */
export function unitsInPlaceOf(index: TreeIndex, at: number, spelled: string | undefined, from?: string): Pick<EditTarget, "units" | "usual"> {
  const declared = resolveType(index, spelled, from);
  const union = declared.base === undefined ? undefined : declarationNamed(index, declared.base, "union", declared.from);
  const place = placeOf(index, at);
  const units = numberUnits(index, declared.base, place?.units, hintsOf(index, at, spelled), place?.bounds, union);
  const usual = usualUnit(place, union, units);
  return { ...(units === undefined ? {} : { units }), ...(usual === undefined ? {} : { usual }) };
}

/**
 * The hints a number of the type `base` edits with, given its constraint's `bounds`: the range of
 * the hints narrowed to the bounds, or the bounds alone where the hints give no range or one that
 * does not overlap them. A floating-point number with no `step` hint and two ends steps by the
 * largest power of ten not above a tenth of that range's span, as one with hints alone does.
 */
export function boundedHints(
  hints: SourceEditorHints | undefined,
  bounds: SourceBounds | undefined,
  base: string | undefined
): EditorHints | undefined {
  const integer = base !== undefined && INTEGER_TYPE.test(base);
  if (bounds === undefined || (bounds.min === undefined && bounds.max === undefined)) {
    // With no constraint the hints alone give the range offered, and its step as above.
    const derived = hints?.step === undefined ? derivedStep(base, hints?.min, hints?.max) : undefined;
    const stepped = derived === undefined ? hints : { ...hints, step: derived };
    return integer ? { ...stepped, integer } : stepped;
  }
  const { min: _min, max: _max, ...rest } = hints ?? {};
  // A `float32` bound arrives as the `float64` it widens to, `0.10000000149011612`, and reads as
  // the shortest number that rounds to it, `0.1`.
  const float32 = base === "float32";
  const end = (value: number | undefined): number | undefined =>
    value === undefined || !float32 ? value : shortestFloat32(value);
  let low = end(bounds.min);
  let high = end(bounds.max);
  let lowExclusive = bounds.minExclusive === true;
  let highExclusive = bounds.maxExclusive === true;
  const hintLow = hints?.min;
  const hintHigh = hints?.max;
  const below = (value: number): boolean => low !== undefined && (value < low || (value === low && lowExclusive));
  const above = (value: number): boolean => high !== undefined && (value > high || (value === high && highExclusive));
  const empty = hintLow !== undefined && hintHigh !== undefined && hintLow > hintHigh;
  const overlaps = !empty && !(hintHigh !== undefined && below(hintHigh)) && !(hintLow !== undefined && above(hintLow));
  if (overlaps) {
    if (hintLow !== undefined && (low === undefined || hintLow > low)) {
      low = hintLow;
      lowExclusive = false;
    }
    if (hintHigh !== undefined && (high === undefined || hintHigh < high)) {
      high = hintHigh;
      highExclusive = false;
    }
  }
  let step = hints?.step;
  // The step comes from the range the editor offers, the hints' where they narrow the bounds.
  step ??= derivedStep(base, low, high);
  return {
    ...rest,
    ...(low === undefined ? {} : { min: low }),
    ...(high === undefined ? {} : { max: high }),
    ...(step === undefined ? {} : { step }),
    ...(lowExclusive ? { minExclusive: true } : {}),
    ...(highExclusive ? { maxExclusive: true } : {}),
    ...(float32 ? { float32: true } : {}),
    ...(integer ? { integer: true } : {})
  };
}

/** The largest finite `float32`, a little less: an end at or past it is no end a reader steps to. */
const LARGEST_FLOAT32 = 3.4e38;

/**
 * The step of a floating-point number offered `low` to `high`: the largest power of ten not above
 * a tenth of the span, or nothing for an integer or a range without both ends.
 */
function derivedStep(base: string | undefined, low: number | undefined, high: number | undefined): number | undefined {
  if (base === undefined || !FLOAT_TYPES.has(base) || low === undefined || high === undefined || !(high > low)) {
    return undefined;
  }
  // An end `finite` gives, the largest float there is, bounds no range a reader steps through.
  if (Math.abs(low) >= LARGEST_FLOAT32 || Math.abs(high) >= LARGEST_FLOAT32) {
    return undefined;
  }
  return 10 ** Math.floor(Math.log10((high - low) / 10));
}

/** The shortest number that rounds to the same `float32` as `value`: `0.1` for `0.10000000149011612`. */
function shortestFloat32(value: number): number {
  const target = Math.fround(value);
  if (!Number.isFinite(target) || target === 0) {
    return target;
  }
  for (let precision = 1; precision <= 9; precision += 1) {
    const candidate = Number(target.toPrecision(precision));
    if (Math.fround(candidate) === target) {
      return candidate;
    }
  }
  return target;
}

/** Whether `text` is an NX numeric literal: an integer, a real or a hex literal, with a leading minus. */
export function isNumericLiteral(text: string): boolean {
  return /^-?(?:0[xX][0-9a-fA-F]+|\d+(?:\.\d+)?|\d+\.\d+[eE][+-]?\d+)$/.test(text);
}

/** A numeric literal as written: its number, and its suffix, empty when it has none. */
export interface WrittenNumber {
  readonly number: string;
  readonly suffix: string;
}

/**
 * `text` as a numeric literal, with a suffix or without, or nothing when it is none. An `e` reads as
 * an exponent only after decimals and before digits, as the parser reads it, and hex takes no suffix.
 */
export function writtenNumber(text: string): WrittenNumber | undefined {
  if (isNumericLiteral(text)) {
    return { number: text, suffix: "" };
  }
  const parts = /^(?!-?0[xX])(-?\d+(?:\.\d+(?:[eE][+-]?\d+)?)?)(%|[a-zA-Z]+)$/.exec(text);
  return parts === null ? undefined : { number: parts[1]!, suffix: parts[2]! };
}

/**
 * A run of text content, as the grammar reads one: it starts with neither a space nor `<` or `{`,
 * holds neither `<` nor `{`, and does not start with `if`, `for` or `else`, or the start of one of
 * them, as a word, which a block takes.
 */
const TEXT_RUN =
  /^(?:[^\s<{ife][^<{]*|i[^f\s<{][^<{]*|if[^\s<{][^<{]*|f[^o\s<{][^<{]*|fo[^r\s<{][^<{]*|for[^\s<{][^<{]*|e[^l\s<{][^<{]*|el[^s\s<{][^<{]*|els[^e\s<{][^<{]*|else[^\s<{][^<{]*)$/;

/**
 * Why a run of text cannot be written as typed, or nothing when it can: element content has no
 * escapes, so what would start a tag, a braced value or a block cannot be in a run, and a run
 * cannot start with a space or hold a line break. The language service checks again.
 */
export function runProblem(text: string): string | undefined {
  if (text.trim() === "") {
    return "Text cannot be empty";
  }
  if (/[\r\n]/.test(text)) {
    return "Text takes one line";
  }
  if (/^\s/.test(text)) {
    return "Text cannot start with a space";
  }
  if (/[<{]/.test(text)) {
    return "Text cannot hold < or {";
  }
  if (!TEXT_RUN.test(text)) {
    return "Text cannot start with if, for or else, or the start of one, as a word";
  }
  return undefined;
}

/** Whether `text` is a color a hex field takes: `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`. */
export function isHexColor(text: string): boolean {
  return /^#(?:[0-9a-fA-F]{3,4}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$/.test(text);
}

/** The edit that sets `target` to `value`, as its editor holds it. */
export function editOf(target: EditTarget, value: string): SourceEdit {
  if (target.kind === "run") {
    return { kind: "setText", text: value };
  }
  return valueEdit(target, valueOf(target, value));
}

function valueEdit(target: EditTarget, value: SourceEditValue): SourceEdit {
  return target.adding === true && target.property !== undefined
    ? { kind: "addProperty", name: target.property.name, value }
    : { kind: "setValue", value };
}

function valueOf(target: EditTarget, value: string): SourceEditValue {
  if (target.colorLiteral === true) return { kind: "color", text: value };
  switch (target.kind) {
    case "number":
      return { kind: "number", text: value };
    case "boolean":
      return { kind: "boolean", value: value === "true" };
    case "case":
      return { kind: "case", name: value };
    default:
      return { kind: "string", value };
  }
}

/** Every editable value of the tree, by key. */
export function editTargets(index: TreeIndex): Map<string, EditTarget> {
  const { tree } = index;
  const formats = formattedNodes(index);
  const targets = new Map<string, EditTarget>();
  tree.nodes.forEach((node, at) => {
    const target = targetOf(index, at, formats);
    if (target !== undefined) {
      targets.set(node.key, target);
    }
  });
  return targets;
}

/**
 * Whether the attribute at `at` may be left out: its property has a default, which it goes back to,
 * or is optional.
 */
export function isRemovable(index: TreeIndex, at: number): boolean {
  return removalOf(index, at) !== undefined;
}

/**
 * How the attribute at `at` is left out: `spread` where its property then takes the value of a spread
 * before it, `reset` to the default its property has, `remove` for an optional property, or nothing
 * for one that may not be left out. A spread is left out, `remove`, unless a property that has to be
 * set would then not be.
 */
export function removalOf(index: TreeIndex, at: number): "reset" | "remove" | "spread" | undefined {
  const { tree } = index;
  const attribute = tree.nodes[at];
  if (attribute?.role === "spread") {
    return spreadIsNeeded(index, at) ? undefined : "remove";
  }
  if (attribute?.role !== "attribute" || attribute.flags?.includes("content") === true || attribute.parent === undefined) {
    return undefined;
  }
  const element = tree.nodes[attribute.parent]!;
  if (element.role !== "element") {
    return undefined;
  }
  if (spreadUnder(index, at) !== undefined) {
    return "spread";
  }
  if (isPositional(element) && !isLastToGo(index, at)) {
    return undefined;
  }
  const property = elementProperties(tree, element)?.find((candidate) => candidate.name === attribute.name);
  if (property?.default !== undefined) {
    return "reset";
  }
  return property?.flags?.includes("optional") === true ? "remove" : undefined;
}

/**
 * Whether the value at `at` of a construction by position can go: the values before it keep their
 * places, so only the last can, and one value in parentheses with no name before them is no record.
 */
function isLastToGo(index: TreeIndex, at: number): boolean {
  const { nodes } = index.tree;
  const element = nodes[at]!.parent!;
  const values = (index.children[element] ?? []).filter((child) => nodes[child]!.role === "attribute");
  return values.at(-1) === at && (nodes[element]!.name !== undefined || values.length > 2);
}

/** Whether a property has to be set: it has no default and is not optional. */
export function isRequired(property: SourceProperty): boolean {
  return property.default === undefined && property.flags?.includes("optional") !== true && !/[?*]$/.test(property.type);
}

/** Whether only the spread at `at` sets a property that its element has to set. */
function spreadIsNeeded(index: TreeIndex, at: number): boolean {
  const { nodes } = index.tree;
  const elementAt = attributeElement(index.tree, at);
  const properties = elementAt === undefined ? undefined : elementProperties(index.tree, nodes[elementAt]!);
  return (nodes[at]!.sets ?? []).some((name) => {
    const property = properties?.find((candidate) => candidate.name === name);
    // Another spread before it would then set the property.
    const covered = (index.children[elementAt!] ?? []).some((child) => child < at && nodes[child]!.overridden?.includes(name) === true);
    return property !== undefined && isRequired(property) && !covered;
  });
}

function targetOf(
  index: TreeIndex,
  at: number,
  formats: ReadonlyMap<number, SourceValueFormat>
): EditTarget | undefined {
  const { tree } = index;
  const node = tree.nodes[at]!;
  const key = node.key;
  if (node.role === "text") {
    // The space after a run separates it from what follows, a braced value or an element, and stays.
    const value = (node.value ?? "").trimEnd();
    return isPlainRun(index, at) && value !== "" ? { at, key, kind: "run", value } : undefined;
  }
  if (!isWholeValue(index, at)) {
    return undefined;
  }
  const spelled = declaredType(index, at);
  const declared = resolveType(index, spelled);
  const hints = hintsOf(index, at, spelled);
  const property = propertyOf(index, at);
  const extra = { ...(hints === undefined ? {} : { hints }), ...(property === undefined ? {} : { property }) };
  // The picker edits sRGB colors, whose swatch text is hex. A wider color is shown, not rewritten.
  if ((node.role === "call" || node.role === "element") && node.color !== undefined) {
    return node.color.startsWith("#") ? { at, key, kind: "color", value: node.color, colorLiteral: true, ...extra } : undefined;
  }
  if (node.role !== "literal" && node.role !== "case") {
    return undefined;
  }
  if (node.role === "case") {
    const union = node.declaration === undefined ? undefined : tree.declarations[node.declaration];
    const cases = union?.kind === "union" ? (union.cases ?? []).filter((candidate) => (candidate.properties ?? []).length === 0) : [];
    const caseDescriptions = union?.visualizer?.cases ?? [];
    return cases.length > 0 && node.name !== undefined ? { at, key, kind: "case", value: node.name, cases, caseDescriptions, ...extra } : undefined;
  }
  const written = node.value ?? "";
  const place = placeOf(index, at);
  if (isHexColor(written)) return { at, key, kind: "color", value: written, colorLiteral: true, ...extra };
  if (written.startsWith('"') && written.endsWith('"') && written.length >= 2) {
    const filled = unionNamed(index, declared.base)?.cases?.find((candidate) => candidate.implicit !== undefined);
    const format = formats.get(at) ?? declared.format ?? resolveType(index, filled?.implicit?.type).format;
    const value = decodeString(written);
    return value === undefined ? undefined : { at, key, kind: format === "color" ? "color" : "text", value, ...extra };
  }
  if (written === "true" || written === "false") {
    return { at, key, kind: "boolean", value: written, ...extra };
  }
  // The number refers to the union it is read as a case of, however the place names it.
  const read = node.implicitCase?.declaration ?? node.declaration;
  const referred = read === undefined ? undefined : tree.declarations[read];
  const union = referred?.kind === "union" ? referred : unionNamed(index, declared.base);
  const units = numberUnits(index, declared.base, place?.units, hints, place?.bounds, union);
  const number = writtenNumber(written);
  // At a union, a number is the case its suffix selects, or fills the field of its implicit case.
  const field = union?.cases?.find((candidate) => candidate.implicit !== undefined)?.implicit;
  const filled = resolveType(index, field?.type);
  const takes = (base: string | undefined): boolean => base !== undefined && NUMBER_TYPES.has(base);
  const numeric =
    declared.base === undefined || takes(declared.base) || (number?.suffix === "" ? takes(filled.base) : units !== undefined);
  if (number !== undefined && numeric) {
    const owner = node.parent === undefined ? undefined : tree.nodes[node.parent];
    const signed = (owner?.role === "attribute" || owner?.role === "declaration") && node.flags?.includes("braced") !== true;
    // A range or a step hinted for the property is for the union, so only its choices say something
    // about the field.
    const bounded =
      field === undefined || takes(declared.base)
        ? boundedHints(hints, place?.bounds, declared.base)
        : boundedHints(
            { ...filled.editor, ...(hints?.choices === undefined ? {} : { choices: hints.choices }) },
            field.bounds,
            filled.base
          );
    const usual = usualUnit(place, union, units);
    const value = inUsualUnit(written, units, usual);
    return {
      at,
      key,
      kind: "number",
      value,
      ...(value === written ? {} : { plain: written }),
      signed,
      ...extra,
      ...(bounded === undefined ? {} : { hints: bounded }),
      ...(units === undefined ? {} : { units }),
      ...(usual === undefined ? {} : { usual })
    };
  }
  // A literal of any other kind, or a number where something else is declared, reads as it is.
  return undefined;
}

/** Whether the text node at `at` is a run of plain text on one line, outside typed and raw bodies. */
function isPlainRun(index: TreeIndex, at: number): boolean {
  const { tree } = index;
  const node = tree.nodes[at]!;
  if (node.textType !== undefined || node.flags?.includes("raw") === true || node.range.start.line !== node.range.end.line) {
    return false;
  }
  // The run is in an element's body; a typed body, as `<Note:markdown>`, is the element's.
  for (let parent = node.parent; parent !== undefined; parent = tree.nodes[parent]!.parent) {
    const holder = tree.nodes[parent]!;
    if (holder.textType !== undefined || holder.flags?.includes("raw") === true) {
      return false;
    }
    if (holder.role === "element") {
      break;
    }
  }
  return true;
}

/**
 * The type the place of the whole value at `at` declares, as spelled: its property's, its `let`'s,
 * or for an item, its list's. Nothing where none is declared.
 */
function declaredType(index: TreeIndex, at: number): string | undefined {
  const { tree } = index;
  const node = tree.nodes[at]!;
  if (node.place !== undefined) {
    return node.place.type;
  }
  const owner = node.parent === undefined ? undefined : tree.nodes[node.parent];
  switch (owner?.role) {
    case "attribute": {
      const elementAt = attributeElement(tree, node.parent!);
      const element = elementAt === undefined ? undefined : tree.nodes[elementAt];
      return element?.role === "element"
        ? elementProperties(tree, element)?.find((property) => property.name === owner.name)?.type
        : undefined;
    }
    case "declaration": {
      const written = (index.children[node.parent!] ?? []).find(
        (child) => index.slots[child] === "type" && tree.nodes[child]!.role === "typeReference"
      );
      return written === undefined ? undefined : tree.nodes[written]!.value;
    }
    case "sequence":
      return declaredType(index, node.parent!);
    default:
      return undefined;
  }
}

/**
 * What the place of the whole value at `at` declares: its property, its `let`, or for an item, its
 * list's. It gives the bounds its type's constraint puts on the value and the units the type takes.
 */
function placeOf(index: TreeIndex, at: number): UnitsPlace | undefined {
  const { tree } = index;
  const node = tree.nodes[at]!;
  if (node.place !== undefined) {
    return node.place;
  }
  const owner = node.parent === undefined ? undefined : tree.nodes[node.parent];
  switch (owner?.role) {
    case "attribute": {
      const elementAt = attributeElement(tree, node.parent!);
      const element = elementAt === undefined ? undefined : tree.nodes[elementAt];
      return element?.role === "element"
        ? elementProperties(tree, element)?.find((property) => property.name === owner.name)
        : undefined;
    }
    case "declaration":
      return owner.declaration === undefined ? undefined : tree.declarations[owner.declaration];
    case "sequence":
      return placeOf(index, node.parent!);
    default:
      return undefined;
  }
}

/** `spelled` without its constraint and units: `float32 where in 0.0..=1.0 units { ms }` is `float32`. */
function withoutConstraint(spelled: string): string {
  return spelled.replace(/\s+(?:where|(?:optional\s+)?units)\s[\s\S]*$/, "");
}

/**
 * A spelled type followed through the aliases the tree declares: the type it ends at, without its
 * `?`, `+` or `*`; the format and the editor hints the first alias with a visualizer gives its
 * values; and whether it is a list anywhere along the way. `from` is the module that spells it, when it
 * is not the document.
 */
function resolveType(
  index: TreeIndex,
  spelled: string | undefined,
  from?: string
): { from: string | undefined; base: string | undefined; format: SourceValueFormat | undefined; editor: SourceEditorHints | undefined; list: boolean } {
  const unconstrained = spelled === undefined ? undefined : withoutConstraint(spelled);
  let name = unconstrained?.replace(/[?+*]+$/, "").trim();
  let list = unconstrained !== undefined && /[+*]/.test(unconstrained.trim().slice(-2));
  let format: SourceValueFormat | undefined;
  let editor: SourceEditorHints | undefined;
  for (let depth = 0; name !== undefined && name !== "" && depth < 8; depth++) {
    const alias = declarationNamed(index, name, "alias", from);
    if (alias === undefined || alias.type === undefined) {
      break;
    }
    format ??= alias.visualizer?.format;
    editor ??= alias.visualizer?.editor;
    const target = withoutConstraint(alias.type);
    list ||= /[+*]/.test(target.trim().slice(-2));
    name = target.replace(/[?+*]+$/, "").trim();
    from = alias.module;
  }
  return { from, base: name === "" ? undefined : name, format, editor, list };
}

/**
 * The declaration of the kind `kind` a type spelled `name` names: the one of that name, or, for a
 * name through an import's alias, as `design.Radius`, the one another module declares named by its last part.
 * Where the module `from` spells it, its own comes first, then another module's, then the document's.
 */
function declarationNamed(index: TreeIndex, name: string, kind: "alias" | "union", from?: string): SourceDeclaration | undefined {
  const declarations = index.tree.declarations;
  if (from !== undefined) {
    const named = declarations.filter((entry) => entry.kind !== "value" && entry.name === name);
    const nearest = named.find((entry) => entry.module === from) ?? named.find((entry) => entry.range === undefined);
    if (nearest !== undefined) {
      return nearest.kind === kind ? nearest : undefined;
    }
  }
  const exact = declarations.find((entry) => entry.kind === kind && entry.name === name);
  const dot = name.lastIndexOf(".");
  return exact ?? (dot < 0 ? undefined : declarations.find((entry) => entry.kind === kind && entry.name === name.slice(dot + 1) && entry.range === undefined));
}

/** The union a type that ends at `base` names, or nothing when it names none the tree lists. */
function unionNamed(index: TreeIndex, base: string | undefined): SourceDeclaration | undefined {
  return base === undefined ? undefined : declarationNamed(index, base, "union");
}

/**
 * The type of the field a plain value fills where the type `spelled` is a union with an implicit case,
 * and the module that spells it. `from` is the module that spells `spelled`, when it is not the document.
 */
export function implicitType(index: TreeIndex, spelled: string | undefined, from?: string): { readonly type: string; readonly from: string } | undefined {
  const declared = resolveType(index, spelled, from);
  const union = declared.list || declared.base === undefined ? undefined : declarationNamed(index, declared.base, "union", declared.from);
  const type = union?.cases?.find((candidate) => candidate.implicit !== undefined)?.implicit?.type;
  return union === undefined || type === undefined ? undefined : { type, from: union.module };
}

/** The editor a value of the type `spelled` opens, and what it needs: nothing for a type no editor takes. */
export interface TypeEditor {
  readonly kind: Exclude<EditorKind, "run">;
  readonly cases?: readonly SourceCase[];
  readonly caseDescriptions?: readonly SourceCaseVisualizer[];
  readonly signed?: boolean;
}

/** The types a value of which reads as a boolean. */
const BOOLEAN_TYPES = new Set(["boolean"]);

/**
 * The editor a value of the type `spelled` opens, formatted as `format` says: a number field, a
 * toggle, a text field or a color's, or a union's cases where it has cases with no properties.
 * Nothing for a list, a record, an element, a function or a type the tree does not know.
 */
export function editorOfType(
  index: TreeIndex,
  spelled: string | undefined,
  format: SourceValueFormat | undefined,
  signed = true
): TypeEditor | undefined {
  const declared = resolveType(index, spelled);
  const base = declared.base;
  if (base === undefined || declared.list) {
    return undefined;
  }
  if (NUMBER_TYPES.has(base)) {
    return { kind: "number", signed };
  }
  if (BOOLEAN_TYPES.has(base)) {
    return { kind: "boolean" };
  }
  if (base === "string") {
    return { kind: (format ?? declared.format) === "color" ? "color" : "text" };
  }
  const union = declarationNamed(index, base, "union");
  const cases = (union?.cases ?? []).filter((candidate) => (candidate.properties ?? []).length === 0);
  return cases.length > 0 ? { kind: "case", cases, caseDescriptions: union?.visualizer?.cases ?? [] } : undefined;
}

/**
 * The editor hints of the whole value at `at`, whose place declares `spelled`: its property's, as
 * its element's visualizer resolves them, or else those of the alias its type names.
 */
function hintsOf(index: TreeIndex, at: number, spelled: string | undefined): SourceEditorHints | undefined {
  const { tree } = index;
  let place = tree.nodes[at]!.parent;
  while (place !== undefined && tree.nodes[place]!.role === "sequence") {
    place = tree.nodes[place]!.parent;
  }
  const attribute = place === undefined ? undefined : tree.nodes[place];
  const elementAt = attribute?.role === "attribute" ? attributeElement(tree, place!) : undefined;
  if (attribute !== undefined && elementAt !== undefined) {
    const element = tree.nodes[elementAt]!;
    const declaration = element.declaration === undefined ? undefined : tree.declarations[element.declaration];
    const own = declaration?.visualizer?.properties?.find((candidate) => candidate.name === attribute.name)?.editor;
    if (own !== undefined) {
      return own;
    }
  }
  return resolveType(index, spelled).editor;
}

/** The element and the property whose value the node at `at` is: an attribute's whole value, not an item. */
function propertyOf(index: TreeIndex, at: number): EditTarget["property"] {
  const { tree } = index;
  const attributeAt = tree.nodes[at]!.parent;
  const attribute = attributeAt === undefined ? undefined : tree.nodes[attributeAt];
  if (attribute?.role !== "attribute" || attribute.name === undefined || attribute.flags?.includes("content") === true) {
    return undefined;
  }
  const element = attributeElement(tree, attributeAt!);
  return element === undefined ? undefined : { element: tree.nodes[element]!.key, name: attribute.name };
}

/** A property an element does not write, as the reading offers it to add. */
export interface UnwrittenProperty {
  readonly property: SourceProperty;
  /** How its value edits, or nothing when no editor takes its type, as a record's or a list's. */
  readonly editor: TypeEditor | undefined;
  readonly hints: EditorHints | undefined;
  /** The units its number may be written in. */
  readonly units: NumberUnits | undefined;
  /** The unit its number needs when the reader gives none. */
  readonly usual: string | undefined;
  readonly format: SourceValueFormat | undefined;
  /** Whether the element takes it as it is written: by position, only the property that comes next. */
  readonly addable: boolean;
  /** The spread it has its value from, `...cardLook`. */
  readonly from?: string;
  /** The spreads it has its value from when they hold one. */
  readonly maybeFrom?: readonly string[];
}

/** The title property of the element at `at`, which its inspector always has a field for. */
function titleOf(index: TreeIndex, at: number): string | undefined {
  const declaration = index.tree.nodes[at]?.declaration;
  return declaration === undefined ? undefined : index.tree.declarations[declaration]?.visualizer?.title;
}

/** Those of `unwrittenProperties` the list of unset properties shows: all but its title. */
export function unsetProperties(index: TreeIndex, at: number): UnwrittenProperty[] {
  const title = titleOf(index, at);
  return unwrittenProperties(index, at).filter(({ property }) => property.name !== title);
}

/** How many `unsetProperties` answers, without working out how each edits. */
export function unsetCount(index: TreeIndex, at: number): number {
  const title = titleOf(index, at);
  return leftOut(index, at).filter((property) => property.name !== title).length;
}

/**
 * The properties the element at `at` declares and does not write, its content left out unless it is
 * written by position, where content is a value like any other.
 */
function leftOut(index: TreeIndex, at: number): SourceProperty[] {
  const { nodes } = index.tree;
  const node = nodes[at];
  const declared = node?.role === "element" ? elementProperties(index.tree, node) : undefined;
  if (declared === undefined) {
    return [];
  }
  const written = new Set<string>();
  // A property under a property-list condition or match is written too.
  const collect = (holder: number): void => {
    for (const child of index.children[holder] ?? []) {
      const { role, name } = nodes[child]!;
      if (role === "attribute") {
        written.add(name ?? "");
      } else if (role !== "element" && role !== "declaration") {
        collect(child);
      }
    }
  };
  collect(at);
  return declared.filter(
    (property) => (isPositional(node) || property.flags?.includes("content") !== true) && !written.has(property.name)
  );
}

/**
 * The properties the element at `at` declares and does not write, even under a property-list
 * condition, its content left out, in the order its visualizer lists them, else in declaration
 * order. Nothing for a node that is not an element.
 */
export function unwrittenProperties(index: TreeIndex, at: number): UnwrittenProperty[] {
  const { tree } = index;
  const node = tree.nodes[at];
  const declaration = node?.declaration === undefined ? undefined : tree.declarations[node.declaration];
  if (declaration === undefined) {
    return [];
  }
  const properties = leftOut(index, at);
  const order = (declaration.visualizer?.properties ?? []).map((candidate) => candidate.name);
  const rank = (name: string): number => {
    const found = order.indexOf(name);
    return found < 0 ? order.length : found;
  };
  return properties
    .map((property, position) => ({ property, position }))
    .sort((a, b) => rank(a.property.name) - rank(b.property.name) || a.position - b.position)
    .map(({ property }) => {
      const visualizer = declaration.visualizer?.properties?.find((candidate) => candidate.name === property.name);
      const declared = resolveType(index, property.type);
      const format = visualizer?.format ?? declared.format;
      const editor = editorOfType(index, property.type, format);
      const hints = visualizer?.editor ?? declared.editor;
      const { always, maybe } = spreadsSetting(index, at, property.name);
      const units = editor?.kind === "number" ? numberUnits(index, declared.base, property.units, hints, property.bounds) : undefined;
      return {
        property,
        ...(always === undefined ? {} : { from: spreadLabel(index, always) }),
        ...(maybe.length === 0 ? {} : { maybeFrom: maybe.map((spread) => spreadLabel(index, spread)) }),
        editor,
        hints: editor?.kind === "number" ? boundedHints(hints, property.bounds, declared.base) : hints,
        units,
        usual: usualUnit(property, undefined, units),
        format,
        addable: takesNext(index, at, property)
      };
    });
}
