/**
 * The construction resolver: what a construction node of a module constructs, and how its fields
 * are addressed (`ir-templates`, "One helper says what a node constructs").
 *
 * <para>This is the TypeScript form of `crates/nx-ir/src/construct.rs`, written over an image's
 * cells. The rules are here once: which nodes are constructions, which union cases are constant,
 * how a property name becomes a field or handler reference, which field is the content field and
 * whether it admits many items, which fields have a default, and whether a literal is a field's
 * value at its type. The templates reader asks them of one image, and linking asks them again with
 * the modules the image links.</para>
 *
 * <para>Names are compared as the bytes the image holds, never decoded: {@link Names} gives each
 * distinct byte string one number, across every image of a check, so a name of one module can be
 * looked up in another.</para>
 */

import { type NxIrImage, declarationKinds, nodeKinds, occurrenceFlags, typeKinds } from "./image.js";

/** `none`, as a cell holds it. */
const NONE = 0xffffffff;

/** Bit 30 of a field reference on a component node: the reference indexes the emit list. */
export const HANDLER_FIELD = 0x4000_0000;
/** Bit 31 of a field reference, which is never set; `0xFFFFFFFF` stays `none`. */
export const RESERVED_FIELD_BIT = 0x8000_0000;

/** The bit of a field's flags cell that marks the content field. */
const FIELD_CONTENT = 1;

const decoder = new TextDecoder();

/** The names the rules themselves spell. */
const known = Object.fromEntries(
  ["$bindings", "$spread", "content", "boolean", "string", "object", "int", "int32", "int64", "float32", "float64"].map(
    (name) => [name.replace("$", ""), new TextEncoder().encode(name)],
  ),
) as Record<
  "bindings" | "spread" | "content" | "boolean" | "string" | "object" | "int" | "int32" | "int64" | "float32" | "float64",
  Uint8Array
>;

/**
 * The names of a check, each distinct byte string numbered once.
 *
 * <para>A name is hashed and compared as bytes, so two images that spell a name alike give it the
 * same number and nothing is decoded. A string is read the first time a check names it.</para>
 */
export class Names {
  readonly #byHash = new Map<number, number | number[]>();
  readonly #bytes: Uint8Array[] = [];
  /** For each name, the name without a leading `on`: its number, `-1` without the prefix, `-2` unknown. */
  readonly #withoutOn: number[] = [];

  /** The tag of a `$spread` binding bag, which is an element node and no construction. */
  readonly bindings = this.#known(known.bindings);
  /** The property name of a spread. */
  readonly spread = this.#known(known.spread);
  /** The name of an element's content. */
  readonly content = this.#known(known.content);
  readonly boolean = this.#known(known.boolean);
  readonly string = this.#known(known.string);
  readonly object = this.#known(known.object);
  readonly int = this.#known(known.int);
  readonly int32 = this.#known(known.int32);
  readonly int64 = this.#known(known.int64);
  readonly float32 = this.#known(known.float32);
  readonly float64 = this.#known(known.float64);

  #known(bytes: Uint8Array): number {
    return this.intern(bytes, 0, bytes.length);
  }

  /**
   * The number of the name the bytes of `bytes` from `start` to `end` spell. A view of the bytes
   * is kept, so they must not change.
   */
  intern(bytes: Uint8Array, start: number, end: number): number {
    // FNV-1a.
    let hash = 0x811c9dc5;
    for (let at = start; at < end; at += 1) {
      hash = Math.imul(hash ^ bytes[at]!, 0x01000193);
    }
    const found = this.#byHash.get(hash);
    if (found === undefined) {
      const id = this.#add(bytes, start, end);
      this.#byHash.set(hash, id);
      return id;
    }
    if (typeof found === "number") {
      if (sameBytes(this.#bytes[found]!, bytes, start, end)) {
        return found;
      }
      const id = this.#add(bytes, start, end);
      this.#byHash.set(hash, [found, id]);
      return id;
    }
    for (const candidate of found) {
      if (sameBytes(this.#bytes[candidate]!, bytes, start, end)) {
        return candidate;
      }
    }
    const id = this.#add(bytes, start, end);
    found.push(id);
    return id;
  }

  #add(bytes: Uint8Array, start: number, end: number): number {
    this.#bytes.push(bytes.subarray(start, end));
    this.#withoutOn.push(-2);
    return this.#bytes.length - 1;
  }

  /** The name `name` without its leading `on`, or `-1` when it does not begin with `on`. */
  withoutOn(name: number): number {
    let stripped = this.#withoutOn[name]!;
    if (stripped === -2) {
      const bytes = this.#bytes[name]!;
      stripped = bytes.length >= 2 && bytes[0] === 0x6f && bytes[1] === 0x6e ? this.intern(bytes, 2, bytes.length) : -1;
      this.#withoutOn[name] = stripped;
    }
    return stripped;
  }

  /** The name as text, for a message. Bytes that are not UTF-8 read as U+FFFD. */
  text(name: number): string {
    return decoder.decode(this.#bytes[name]);
  }
}

/** Whether `name` is the bytes of `bytes` from `start` to `end`. */
function sameBytes(name: Uint8Array, bytes: Uint8Array, start: number, end: number): boolean {
  if (name.length !== end - start) {
    return false;
  }
  for (let at = 0; at < name.length; at += 1) {
    if (name[at] !== bytes[start + at]) {
      return false;
    }
  }
  return true;
}

/**
 * A construction-shaped node's head: its kind and what it names. A source may hand out one object
 * for every node, so a head is read before the source is asked for another.
 */
export interface NodeHead {
  /** One of `nodeKinds.record`, `component`, `element` and `unionCase`. */
  kind: number;
  /** The module slot of a record, component or union case; unused for an element. */
  slot: number;
  /** The declaration's name, or an element's tag. */
  name: number;
  /** A union case's case name, or `-1`. */
  case: number;
}

/** What a field's item type is, as far as a literal's eligibility needs it. */
export enum ItemKind {
  /** A primitive, or a constrained primitive's base. */
  Primitive,
  /** A nominal type; whether it is a union is the declaration's to say. */
  Nominal,
  Other,
}

/** Where a left-out field's default comes from. */
export enum FieldDefault {
  None,
  /** A default node of the module being resolved. */
  Local,
  /** A linked declaration's, which a runtime resolves in the declaring module. */
  Linked,
}

/** One field or prop of a declaration: its name, its type's occurrence and item, and its default. */
export interface FieldFacts {
  readonly name: number;
  readonly many: boolean;
  readonly empty: boolean;
  readonly item: ItemKind;
  /** A primitive item's name, or `-1`. */
  readonly primitive: number;
  /** Whether a nominal item is a union the source sees. */
  readonly union: boolean;
  readonly default: FieldDefault;
  /** The default's node when it is {@link FieldDefault.Local}. */
  readonly defaultNode: number;
  readonly content: boolean;
}

/** One case of a union. */
export interface CaseFacts {
  readonly name: number;
  readonly constant: boolean;
  readonly fields: readonly FieldFacts[];
}

/** A declaration, as a module describes it. */
export type DeclarationFacts =
  | { readonly kind: "record"; readonly fields: readonly FieldFacts[]; readonly update: boolean }
  | { readonly kind: "component"; readonly props: readonly FieldFacts[]; readonly emits: readonly number[] }
  | { readonly kind: "union"; readonly cases: readonly CaseFacts[] }
  /** Any other declaration: no construction names it. */
  | { readonly kind: "other" };

/** What the resolver asks of a module. */
export interface ConstructionSource {
  readonly names: Names;

  /** The head of node `node` when its kind is `record`, `component`, `element` or `unionCase`. */
  nodeHead(node: number): NodeHead | undefined;

  /**
   * The declaration `name` of the module in `slot` (`0` is the module itself), or `undefined` when
   * the module does not declare it or the source cannot see that module.
   */
  declaration(slot: number, name: number): DeclarationFacts | undefined;

  /** Whether the source can see the module in `slot`. A reader that holds one image cannot see the modules it links. */
  sees(slot: number): boolean;
}

/** The fields a construction addresses: a record's or a union case's fields, or a component's props and emits. */
export class Constructed {
  readonly #byName = new Map<number, number>();
  readonly #emitByName = new Map<number, number>();
  /** The content field, or `-1`. */
  readonly contentField: number;
  /** Whether the content field admits many items. */
  readonly contentMany: boolean;
  /** The fields with a declared default, in field order. */
  readonly defaulted: readonly number[];
  /** The construction as a target. */
  readonly target: Target = { kind: "declared", declared: this };

  constructor(
    readonly names: Names,
    readonly fields: readonly FieldFacts[],
    /** A component's emit names, in emit order; `undefined` for a record or union case. */
    readonly emits: readonly number[] | undefined,
    /** Whether the record is an update record. */
    readonly update: boolean,
    /** Whether the union case is constant: it has no fields and is no construction. */
    readonly constant: boolean,
    /** Whether the declaration is of a linked module. */
    readonly linked: boolean,
  ) {
    const defaulted: number[] = [];
    let contentField = -1;
    let contentMany = false;
    for (let index = 0; index < fields.length; index += 1) {
      const field = fields[index]!;
      if (!this.#byName.has(field.name)) {
        this.#byName.set(field.name, index);
      }
      if (field.default !== FieldDefault.None) {
        defaulted.push(index);
      }
      if (contentField === -1 && field.content) {
        contentField = index;
        contentMany = field.many;
      }
    }
    for (let index = 0; index < (emits?.length ?? 0); index += 1) {
      const emit = emits![index]!;
      if (!this.#emitByName.has(emit)) {
        this.#emitByName.set(emit, index);
      }
    }
    this.contentField = contentField;
    this.contentMany = contentMany;
    this.defaulted = defaulted;
  }

  /**
   * The field reference a property name addresses: a handler reference, bit 30 over the emit's
   * index, when a component's property is `on` followed by one of its emits, and the field's index
   * otherwise.
   */
  reference(name: number): number | undefined {
    if (this.#emitByName.size > 0) {
      const stripped = this.names.withoutOn(name);
      const emit = stripped === -1 ? undefined : this.#emitByName.get(stripped);
      if (emit !== undefined) {
        return (HANDLER_FIELD | emit) >>> 0;
      }
    }
    return this.#byName.get(name);
  }

  /** Whether a field reference is inside the declaration's lists. */
  holds(reference: number): boolean {
    const index = (reference & ~HANDLER_FIELD) >>> 0;
    if (this.emits !== undefined && (reference & HANDLER_FIELD) !== 0) {
      return index < this.emits.length;
    }
    return index < this.fields.length;
  }

  /** The field a plain reference names. */
  field(reference: number): FieldFacts | undefined {
    if ((reference & HANDLER_FIELD) !== 0) {
      return undefined;
    }
    return this.fields[reference];
  }
}

/** What a construction node builds. */
export type Target =
  /** An element: its tag. Its fields are addressed through the module's shape for the tag. */
  | { readonly kind: "element"; readonly tag: number }
  /** A record, a union case with fields or a component. */
  | { readonly kind: "declared"; readonly declared: Constructed }
  /** A declaration of a module the source cannot see. */
  | { readonly kind: "unseen" };

const UNSEEN: Target = { kind: "unseen" };

/** Whether a node is a construction. */
export enum NodeClass {
  NotConstruction,
  Construction,
  /** A `unionCase` node of a union the source cannot see, whose constness only the linked declaration knows. */
  Unseen,
}

/** Why a construction node does not resolve. */
export enum Unresolved {
  /** The node is of no construction kind. */
  NotConstruction,
  /** No module the source sees declares what the node names. */
  Undeclared,
  /** The declaration is not of the kind the node constructs, or has no such case. */
  WrongKind,
}

type Described =
  | { readonly kind: "record"; readonly found: Constructed }
  | { readonly kind: "component"; readonly found: Constructed }
  | { readonly kind: "union"; readonly cases: ReadonlyMap<number, Constructed> }
  | { readonly kind: "other" };

/** The resolver over one module. It reads each declaration once. */
export class Resolver {
  /** By slot, then by name; `null` for a declaration the source does not have. */
  readonly #described: Map<number, Described | null>[] = [];

  constructor(readonly source: ConstructionSource) {}

  #describe(slot: number, name: number): Described | undefined {
    let bySlot = this.#described[slot];
    if (bySlot === undefined) {
      bySlot = new Map();
      this.#described[slot] = bySlot;
    }
    const known = bySlot.get(name);
    if (known !== undefined) {
      return known ?? undefined;
    }
    const linked = slot !== 0;
    const names = this.source.names;
    const facts = this.source.declaration(slot, name);
    let found: Described | undefined;
    if (facts === undefined) {
      found = undefined;
    } else if (facts.kind === "record") {
      found = { kind: "record", found: new Constructed(names, facts.fields, undefined, facts.update, false, linked) };
    } else if (facts.kind === "component") {
      found = { kind: "component", found: new Constructed(names, facts.props, facts.emits, false, false, linked) };
    } else if (facts.kind === "union") {
      const cases = new Map<number, Constructed>();
      for (const unionCase of facts.cases) {
        if (!cases.has(unionCase.name)) {
          cases.set(
            unionCase.name,
            new Constructed(names, unionCase.fields, undefined, false, unionCase.constant, linked),
          );
        }
      }
      found = { kind: "union", cases };
    } else {
      found = { kind: "other" };
    }
    bySlot.set(name, found ?? null);
    return found;
  }

  /**
   * Whether `node` is a construction: a `record` or `component` node, an `element` node that is no
   * binding bag, or a `unionCase` node of a case that is not constant.
   */
  classify(node: number): NodeClass {
    const head = this.source.nodeHead(node);
    if (head === undefined) {
      return NodeClass.NotConstruction;
    }
    switch (head.kind) {
      case nodeKinds.record:
      case nodeKinds.component:
        return NodeClass.Construction;
      case nodeKinds.element:
        return head.name === this.source.names.bindings ? NodeClass.NotConstruction : NodeClass.Construction;
      case nodeKinds.unionCase:
        if (!this.source.sees(head.slot)) {
          return NodeClass.Unseen;
        }
        return this.#case(head)?.constant === true ? NodeClass.NotConstruction : NodeClass.Construction;
      default:
        return NodeClass.NotConstruction;
    }
  }

  #case(head: NodeHead): Constructed | undefined {
    const described = this.#describe(head.slot, head.name);
    return described?.kind === "union" ? described.cases.get(head.case) : undefined;
  }

  /** Whether a `unionCase` node names a constant case of a union the source sees. */
  isConstantCase(node: number): boolean {
    const head = this.source.nodeHead(node);
    return head !== undefined && head.kind === nodeKinds.unionCase && this.#case(head)?.constant === true;
  }

  /** What construction node `node` builds, or why it does not resolve. */
  target(node: number): Target | Unresolved {
    const head = this.source.nodeHead(node);
    if (head === undefined) {
      return Unresolved.NotConstruction;
    }
    const { kind, slot, name, case: caseName } = head;
    if (kind === nodeKinds.element) {
      return { kind: "element", tag: name };
    }
    if (!this.source.sees(slot)) {
      return UNSEEN;
    }
    const described = this.#describe(slot, name);
    if (described === undefined) {
      return Unresolved.Undeclared;
    }
    if (
      (kind === nodeKinds.record && described.kind === "record") ||
      (kind === nodeKinds.component && described.kind === "component")
    ) {
      return described.found.target;
    }
    if (kind === nodeKinds.unionCase && described.kind === "union") {
      return described.cases.get(caseName)?.target ?? Unresolved.WrongKind;
    }
    return Unresolved.WrongKind;
  }
}

/** A literal node, as a static entry's eligibility needs it. */
export type Literal =
  | { readonly kind: "bool" | "string" | "bigint" | "emptyArray" }
  /** An `int` constant. Its value is exact as a `bigint`; `wide` is the value as a float64. */
  | { readonly kind: "int"; readonly value: bigint; readonly wide: number }
  | { readonly kind: "float"; readonly value: number }
  /** A constant union case. */
  | { readonly kind: "case" };

/**
 * Whether a literal's value at the field's type is the literal itself, or at a `float32` the
 * literal rounded to the nearest `float32`, so a consumer can use it without normalizing it.
 *
 * <para>A constrained field is its base here: a literal bound to it was checked when the program
 * compiled and has no `check` node. A `float32` field takes any number literal except an integral
 * value that is not exactly a `float32`, which normalization refuses rather than rounds.</para>
 */
export function literalIsValue(names: Names, literal: Literal, field: FieldFacts): boolean {
  if (field.many) {
    return false;
  }
  const primitive = field.item === ItemKind.Primitive ? field.primitive : -1;
  const isObject = primitive === names.object;
  switch (literal.kind) {
    // `{}` at an optional field is omitted by normalization.
    case "emptyArray":
      return !field.empty && isObject;
    case "bool":
      return primitive === names.boolean || isObject;
    case "string":
      return primitive === names.string || isObject;
    case "int":
      return (
        primitive === names.int ||
        primitive === names.int64 ||
        primitive === names.float64 ||
        isObject ||
        (primitive === names.int32 && literal.value >= -2147483648n && literal.value <= 2147483647n) ||
        (primitive === names.float32 && isFloat32Value(literal.wide))
      );
    case "bigint":
      return false;
    case "float":
      return primitive === names.float64 || isObject || (primitive === names.float32 && isFloat32Value(literal.value));
    case "case":
      return (field.item === ItemKind.Nominal && field.union) || primitive === names.string || isObject;
  }
}

/**
 * Whether a number is a value normalization at a `float32` field accepts: one that is not an
 * integral value inexact as a `float32`.
 */
export function isFloat32Value(wide: number): boolean {
  // Rust's `fract` of an infinity is NaN, which differs from zero, and of a NaN is NaN.
  const integral = Number.isFinite(wide) && Math.trunc(wide) === wide;
  return !integral || Math.fround(wide) === wide;
}

// ------------------------------------------------------------------------------------ image

function cell(cells: Uint32Array, at: number): number {
  return cells[at] ?? NONE;
}

/** One image, with its declarations indexed by name on first use. */
export class ImageModule {
  #declarations: Map<number, number> | undefined;
  /** The number of each string a check has named, `0` for one it has not, else the name plus one. */
  readonly #named: Uint32Array;
  /** The string blob, and the offset of each string in it. */
  readonly #blob: Uint8Array;
  readonly #offsets: Uint32Array;

  constructor(
    readonly image: NxIrImage,
    readonly names: Names,
  ) {
    this.#named = new Uint32Array(image.stringCount);
    const strings = image.stringTable;
    this.#blob = strings.bytes;
    this.#offsets = strings.offsets;
  }

  /** The name string `index` spells. A string outside the table is the empty name. */
  name(index: number): number {
    const found = this.#named[index];
    if (found === undefined) {
      return this.names.intern(this.#blob, 0, 0);
    }
    if (found !== 0) {
      return found - 1;
    }
    const name = this.names.intern(this.#blob, this.#offsets[index]!, this.#offsets[index + 1]!);
    this.#named[index] = name + 1;
    return name;
  }

  /** The index of the declaration named `name`, the first of that name. */
  declarationIndex(name: number): number | undefined {
    if (this.#declarations === undefined) {
      const count = this.image.entryCount("declarations");
      const declarations = new Map<number, number>();
      for (let index = 0; index < count; index += 1) {
        const declared = this.name(cell(this.image.entry("declarations", index), 1));
        if (!declarations.has(declared)) {
          declarations.set(declared, index);
        }
      }
      this.#declarations = declarations;
    }
    return this.#declarations.get(name);
  }
}

/** The modules an image links, by slot, for a source that can see them. */
export type LinkedImages = (module: ImageModule, slot: number) => ImageModule | undefined;

/** A counted field list at `at`: its fields, four cells each, and the cell after them. */
export function fieldCells(cells: Uint32Array, at: number): { fields: Uint32Array; end: number } | undefined {
  const count = cells[at];
  if (count === undefined) {
    return undefined;
  }
  const end = at + 1 + count * 4;
  if (end > cells.length) {
    return undefined;
  }
  return { fields: cells.subarray(at + 1, end), end };
}

/** A module as its image's cells describe it, and the modules it links when the caller has them. */
export class ImageSource implements ConstructionSource {
  readonly names: Names;

  readonly #pool: Uint32Array;
  readonly #offsets: Uint32Array;
  readonly #nodes: number;
  readonly #head: NodeHead = { kind: 0, slot: 0, name: 0, case: -1 };

  /** A source that sees the image alone, or with `linked` the modules it finds for the image's slots. */
  constructor(
    readonly module: ImageModule,
    readonly linked?: LinkedImages,
  ) {
    this.names = module.names;
    const nodes = module.image.cells("nodes");
    this.#pool = nodes.pool;
    this.#offsets = nodes.offsets;
    this.#nodes = nodes.count;
  }

  /** The module in `slot` of `module`'s own table, which is where a type of one of its declarations names a nominal. */
  moduleFrom(module: ImageModule, slot: number): ImageModule | undefined {
    return this.#moduleFrom(module, slot);
  }

  #moduleFrom(module: ImageModule, slot: number): ImageModule | undefined {
    if (slot === 0) {
      return module;
    }
    return this.linked?.(module, slot);
  }

  /** Whether the nominal `name` in `slot` of `module`'s table is a union the source sees. */
  #isUnion(module: ImageModule, slot: number, name: number): boolean {
    const declaring = this.#moduleFrom(module, slot);
    if (declaring === undefined) {
      return false;
    }
    const index = declaring.declarationIndex(name);
    return index !== undefined && declaring.image.entry("declarations", index)[0] === declarationKinds.union;
  }

  #fields(module: ImageModule, fields: Uint32Array, local: boolean): FieldFacts[] {
    // The type table, read in place: type `index` is the cells from `offsets[index]`.
    const { count: types, offsets, pool } = module.image.cells("types");
    const facts: FieldFacts[] = [];
    for (let at = 0; at + 4 <= fields.length; at += 4) {
      let type = fields[at + 1]!;
      let many = false;
      let empty = false;
      // Where the type's cells begin, or `-1` for no type; every type has its kind and two cells
      // more at most, which a cell past its end reads as `none`.
      let entry = type < types ? offsets[type]! : -1;
      if (entry !== -1 && pool[entry] === typeKinds.seq) {
        const occurrence = entry + 2 < offsets[type + 1]! ? pool[entry + 2]! : 0;
        many = (occurrence & occurrenceFlags.many) !== 0;
        empty = (occurrence & occurrenceFlags.empty) !== 0;
        type = entry + 1 < offsets[type + 1]! ? pool[entry + 1]! : NONE;
        entry = type < types ? offsets[type]! : -1;
      }
      let item = ItemKind.Other;
      let primitive = -1;
      let union = false;
      // A constraint's base, then the primitive.
      for (let step = 0; step < 2 && entry !== -1; step += 1) {
        const end = offsets[type + 1]!;
        const kind = entry < end ? pool[entry]! : -1;
        const first = entry + 1 < end ? pool[entry + 1]! : NONE;
        if (kind === typeKinds.constrained) {
          type = first;
          entry = type < types ? offsets[type]! : -1;
          continue;
        }
        if (kind === typeKinds.primitive) {
          item = ItemKind.Primitive;
          primitive = module.name(first);
        } else if (kind === typeKinds.nominal) {
          // The slot is relative to this module.
          item = ItemKind.Nominal;
          union = this.#isUnion(module, first, module.name(entry + 2 < end ? pool[entry + 2]! : NONE));
        }
        break;
      }
      const node = fields[at + 2]!;
      facts.push({
        name: module.name(fields[at]!),
        many,
        empty,
        item,
        primitive,
        union,
        default: node === NONE ? FieldDefault.None : local ? FieldDefault.Local : FieldDefault.Linked,
        defaultNode: node,
        content: (fields[at + 3]! & FIELD_CONTENT) !== 0,
      });
    }
    return facts;
  }

  nodeHead(node: number): NodeHead | undefined {
    if (node >= this.#nodes) {
      return undefined;
    }
    const pool = this.#pool;
    const at = this.#offsets[node]!;
    const length = this.#offsets[node + 1]! - at;
    const kind = length === 0 ? -1 : pool[at]!;
    const head = this.#head;
    switch (kind) {
      case nodeKinds.record:
      case nodeKinds.component:
      case nodeKinds.element:
        if (length < 3) {
          return undefined;
        }
        head.case = -1;
        break;
      case nodeKinds.unionCase:
        if (length < 4) {
          return undefined;
        }
        head.case = this.module.name(pool[at + 3]!);
        break;
      default:
        return undefined;
    }
    head.kind = kind;
    head.slot = pool[at + 1]!;
    head.name = this.module.name(pool[at + 2]!);
    return head;
  }

  sees(slot: number): boolean {
    return this.#moduleFrom(this.module, slot) !== undefined;
  }

  declaration(slot: number, name: number): DeclarationFacts | undefined {
    const module = this.#moduleFrom(this.module, slot);
    if (module === undefined) {
      return undefined;
    }
    const local = slot === 0;
    const index = module.declarationIndex(name);
    if (index === undefined) {
      return undefined;
    }
    const cells = module.image.entry("declarations", index);
    switch (cells[0]) {
      case undefined:
        return undefined;
      case declarationKinds.record: {
        const list = fieldCells(cells, 2);
        if (list === undefined) {
          return undefined;
        }
        const references = cells[list.end];
        if (references === undefined) {
          return undefined;
        }
        const update = cells[list.end + 2 + references * 2];
        if (update === undefined) {
          return undefined;
        }
        return { kind: "record", fields: this.#fields(module, list.fields, local), update: update !== NONE };
      }
      case declarationKinds.component: {
        const props = fieldCells(cells, 2);
        const state = props === undefined ? undefined : fieldCells(cells, props.end);
        if (props === undefined || state === undefined) {
          return undefined;
        }
        const at = state.end + 2;
        const count = cells[at];
        if (count === undefined || at + 1 + count * 3 > cells.length) {
          return undefined;
        }
        const emits: number[] = [];
        for (let emit = 0; emit < count; emit += 1) {
          emits.push(module.name(cells[at + 1 + emit * 3]!));
        }
        return { kind: "component", props: this.#fields(module, props.fields, local), emits };
      }
      case declarationKinds.union: {
        const count = Math.min(cells[2] ?? 0, cells.length);
        const cases: CaseFacts[] = [];
        let at = 3;
        for (let index = 0; index < count; index += 1) {
          const caseName = cells[at];
          const list = caseName === undefined ? undefined : fieldCells(cells, at + 1);
          if (caseName === undefined || list === undefined) {
            break;
          }
          cases.push({
            name: module.name(caseName),
            constant: (cells[list.end] ?? 0) !== 0,
            fields: this.#fields(module, list.fields, local),
          });
          at = list.end + 1;
        }
        return { kind: "union", cases };
      }
      default:
        return { kind: "other" };
    }
  }
}
