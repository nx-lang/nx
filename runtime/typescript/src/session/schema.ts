/**
 * The stream schema of a linked program: types by kind with module and namespace, and fields with
 * value kind, occurrence, content flag and action type, as `nx-value-stream`'s `schema.rs` builds
 * it. A type is named by its key, its index in the schema; the encoder gives a type its wire id
 * when a batch first uses it, so keys never appear on the wire.
 *
 * <para>The order is the contract: types are declared module by module in link order and
 * declaration by declaration, a union before its cases, and an element type is added when a
 * derivation first meets its tag in a namespace. Every key, and so every id the encoder gives, is
 * a function of that order.</para>
 */

import { NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V1, fail, type NxPreparedModule, type PreparedField, type PreparedType } from "../image.js";
import type { NxPreparedProgram } from "../link.js";
import { Namespace, Occurrence, TypeKind, ValueKind } from "@nx-lang/value-stream";

export { Namespace, Occurrence, TypeKind, ValueKind };

/** The name of the reserved type of a markup formula. */
export const CONTENT_TYPE = "$content";

/**
 * What a field's declared type says about its items: one of the constants below, or the key of a
 * nominal type, which is zero or more.
 */
export type Declared = number;
export const DECLARED_ANY = -1;
export const DECLARED_BOOL = -2;
export const DECLARED_INT = -3;
export const DECLARED_FLOAT = -4;
/** `float32`, whose static entries a consumer reads rounded to the nearest `float32`. */
export const DECLARED_FLOAT32 = -5;
export const DECLARED_STRING = -6;
export const DECLARED_FUNCTION = -7;

export interface SchemaField {
  readonly name: string;
  valueKind: number;
  readonly occurrence: number;
  readonly content: boolean;
  /** The action type of a handler field. */
  readonly action: number | undefined;
  /** The declared item type, which tells a constant case from a string and a float from an int. */
  readonly declared: Declared;
}

export interface SchemaType {
  readonly kind: number;
  /** An update record: `empty` on a field reads back as present and empty. */
  readonly update: boolean;
  /** The declaring module's identity, `undefined` for an element. */
  readonly module: string | undefined;
  /** The declaration name, `Union.case` for a union case, the tag for an element. */
  readonly name: string;
  readonly ns: number;
  readonly union: number | undefined;
  readonly case: number | undefined;
  fields: SchemaField[];
  /** A union's case names in declaration order, and whether each is constant. */
  readonly cases: readonly string[];
  readonly constantCases: readonly boolean[];
}

const TWO_53 = 9_007_199_254_740_992;

/**
 * Whether a number is written as an int at a position whose declared item type is `hint`: a
 * float position never, and any other position when the number is integral and from `-2^53` to
 * `2^53`. The Rust runtime writes a float by the same rule (`float_as_int`), so for a number a
 * host passed the tag depends on the number alone.
 *
 * `-0` is a float at an untyped position, as it is in Rust, and the int `0` at an int position:
 * there Rust holds an int, whether the host passed `-0.0` (which its binding makes the int `0`)
 * or the program computed it (`0 * -1`), and an int has no negative zero.
 *
 * At an int position a number outside that range is written as the float it is, and so is a
 * fraction, NaN or an infinity. A host may pass any of them where a parameter says `int`, which
 * neither runtime refuses, and Rust writes the same float. An int the evaluator computed beyond
 * `2^53` is a float too: this runtime holds it as a number that has already lost precision,
 * where Rust holds the 64-bit int, wrapped if it overflowed. That is the divergence beyond the
 * safe range that `docs/nx-ir-format.md` (*Rust runtime*) describes. It is never written as an
 * int, which would wrap a number of `2^63` or more to 64 bits.
 */
export function writesAsInt(value: number, hint: Declared): boolean {
  if (hint === DECLARED_FLOAT || hint === DECLARED_FLOAT32) {
    return false;
  }
  if (!Number.isInteger(value) || Math.abs(value) > TWO_53) {
    return false;
  }
  return hint === DECLARED_INT || !Object.is(value, -0);
}

function templatesError(message: string): never {
  return fail("nx-ir-templates", message);
}

/**
 * The modules of a program in the order the Rust runtime links them, which numbers a meter site's
 * module and orders the schema: the entry, then each module the first time a module table names
 * it, module by module in the order they were added.
 */
export function linkOrder(program: NxPreparedProgram): NxPreparedModule[] {
  const order: NxPreparedModule[] = [program.entry.module];
  const seen = new Set<string>([program.entry.module.identity]);
  for (let next = 0; next < order.length; next += 1) {
    const linked = program.modulesByIdentity.get(order[next]!.identity)!;
    for (let slot = 1; slot < linked.slots.length; slot += 1) {
      const module = linked.slots[slot]!.module;
      if (!seen.has(module.identity)) {
        seen.add(module.identity);
        order.push(module);
      }
    }
  }
  return order;
}

/** An element's field: its content, kind any and occurrence `*`, or a property, kind any and occurrence one. */
function elementField(name: string): SchemaField {
  return name === "content"
    ? { name, valueKind: ValueKind.any, occurrence: Occurrence.zeroOrMore, content: true, action: undefined, declared: DECLARED_ANY }
    : { name, valueKind: ValueKind.any, occurrence: Occurrence.one, content: false, action: undefined, declared: DECLARED_ANY };
}

function declaredValueKind(declared: Declared): number {
  switch (declared) {
    case DECLARED_BOOL:
      return ValueKind.bool;
    case DECLARED_INT:
      return ValueKind.int;
    case DECLARED_FLOAT:
    case DECLARED_FLOAT32:
      return ValueKind.float;
    case DECLARED_STRING:
      return ValueKind.string;
    case DECLARED_FUNCTION:
      return ValueKind.function;
    default:
      // A nominal type's kind is settled once every type has its kind.
      return ValueKind.any;
  }
}

function primitive(name: string): Declared {
  switch (name) {
    case "boolean":
      return DECLARED_BOOL;
    case "int":
    case "int32":
    case "int64":
      return DECLARED_INT;
    case "float32":
      return DECLARED_FLOAT32;
    case "float64":
      return DECLARED_FLOAT;
    case "string":
      return DECLARED_STRING;
    default:
      return DECLARED_ANY;
  }
}

/** A module's element shapes: each tag and the property names used on it, in first-use order. */
export function elementShapes(module: NxPreparedModule): [string, string[]][] {
  const image = module.artifact;
  const section = image.templatesSection;
  if (section === undefined) {
    return templatesError(`module ${module.identity} has no templates section`);
  }
  const shapes: [string, string[]][] = [];
  const { offsets, pool } = section.shapes;
  for (let index = 0; index < section.shapes.count; index += 1) {
    const at = offsets[index]!;
    const names: string[] = [];
    const count = pool[at + 1]!;
    for (let name = 0; name < count; name += 1) {
      names.push(image.string(pool[at + 2 + name]!));
    }
    shapes.push([image.string(pool[at]!), names]);
  }
  return shapes;
}

export class Schema {
  readonly types: SchemaType[] = [];
  readonly #byName = new Map<string, number[]>();
  /** By the module's identity, a NUL and the name. */
  readonly #byModuleName = new Map<string, number>();
  /** Each module's shapes, in link order. */
  readonly #moduleShapes: [string, [string, string[]][]][] = [];
  readonly #mergedShapes = new Map<string, string[]>();
  /** Element types by namespace and tag. */
  readonly #elements = new Map<string, number>();
  #content: number | undefined;

  /** Builds the schema of `modules`, which are a program's in link order ({@link linkOrder}). */
  static fromModules(modules: readonly NxPreparedModule[]): Schema {
    const schema = new Schema();
    const usesEnvironment = modules.some((module) => module.artifact.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V1));
    const pending: (() => void)[] = [];
    // A key for every record, union, union case with fields and component.
    for (const module of modules) {
      const identity = module.identity;
      const blank = (kind: number, name: string, more: Partial<SchemaType> = {}): SchemaType => ({
        kind, update: false, module: identity, name, ns: Namespace.html, union: undefined, case: undefined, fields: [], cases: [],
        constantCases: [], ...more,
      });
      for (const declaration of module.declarations) {
        const kind = declaration.kind;
        const name = declaration.name;
        switch (kind.tag) {
          case "record": {
            const key = schema.declare(blank(TypeKind.record, name, { update: kind.updateTarget !== undefined }));
            pending.push(() => {
              schema.types[key]!.fields = schema.#fields(module, kind.fields);
            });
            break;
          }
          case "component": {
            const authored = !kind.isExternal;
            const key = schema.declare(blank(authored ? TypeKind.authoredComponent : TypeKind.externalComponent, name));
            pending.push(() => {
              const fields = schema.#fields(module, kind.props);
              for (const emit of kind.emits) {
                fields.push({
                  name: `on${emit.name}`, valueKind: ValueKind.handler, occurrence: Occurrence.optional, content: false,
                  action: schema.#reference(module, emit.action.slot, emit.action.name), declared: DECLARED_ANY,
                });
              }
              if (usesEnvironment && authored) {
                fields.push({
                  name: "$env", valueKind: ValueKind.record, occurrence: Occurrence.zeroOrMore, content: false, action: undefined,
                  declared: DECLARED_ANY,
                });
              }
              schema.types[key]!.fields = fields;
            });
            break;
          }
          case "union": {
            const union = schema.declare(blank(TypeKind.union, name, {
              cases: kind.cases.map((entry) => entry.name), constantCases: kind.cases.map((entry) => entry.isConstant),
            }));
            kind.cases.forEach((entry, index) => {
              if (entry.isConstant) {
                return;
              }
              const key = schema.declare(blank(TypeKind.unionCase, `${name}.${entry.name}`, { union, case: index }));
              pending.push(() => {
                schema.types[key]!.fields = schema.#fields(module, entry.fields);
              });
            });
            break;
          }
          default:
            break;
        }
      }
    }
    // Fields, now that every nominal type has a key.
    for (const fill of pending) {
      fill();
    }
    // The value kinds of nominal fields, which need every type's kind.
    for (const type of schema.types) {
      for (const field of type.fields) {
        if (field.declared >= 0) {
          field.valueKind = schema.#nominalValueKind(field.declared);
        }
      }
    }
    for (const module of modules) {
      schema.#addModuleShapes(module.identity, elementShapes(module));
    }
    return schema;
  }

  #nominalValueKind(target: number): number {
    const type = this.types[target]!;
    switch (type.kind) {
      case TypeKind.record:
      case TypeKind.unionCase:
        return ValueKind.record;
      case TypeKind.union:
        if (type.constantCases.every((constant) => constant)) {
          return ValueKind.case;
        }
        return type.constantCases.every((constant) => !constant) ? ValueKind.record : ValueKind.any;
      default:
        return ValueKind.node;
    }
  }

  /** The key of the declaration `name` of the module in `slot` of `module`'s table, if the schema holds it. */
  #reference(module: NxPreparedModule, slot: number, name: string): number | undefined {
    const entry = module.artifact.modules[slot];
    if (entry === undefined) {
      return templatesError(`module slot ${slot} is out of range`);
    }
    return this.byModuleName(entry.identity, name);
  }

  #fields(module: NxPreparedModule, fields: readonly PreparedField[]): SchemaField[] {
    return fields.map((field) => {
      const [declared, occurrence] = this.#declared(module, field.ty);
      return { name: field.name, valueKind: declaredValueKind(declared), occurrence, content: field.isContent, action: undefined, declared };
    });
  }

  /** The declared item type of a type, and its occurrence: a sequence's own, whatever it holds. */
  #declared(module: NxPreparedModule, type: PreparedType): [Declared, number] {
    switch (type.kind) {
      case "primitive":
        return [primitive(type.name), Occurrence.one];
      case "nominal":
        return [this.#reference(module, type.slot, type.name) ?? DECLARED_ANY, Occurrence.one];
      case "seq":
        return [this.#declared(module, type.item)[0], (type.mayBeEmpty ? 1 : 0) | (type.mayBeMany ? 2 : 0)];
      case "function":
      case "anyFunction":
        return [DECLARED_FUNCTION, Occurrence.one];
      case "constrained":
        return [primitive(type.base), Occurrence.one];
    }
  }

  /**
   * A copy that can gain element types and fields without changing this schema: what a call that
   * meets an element the program's templates did not name works on.
   */
  clone(): Schema {
    const copy = new Schema();
    for (const type of this.types) {
      copy.types.push({ ...type, fields: [...type.fields] });
    }
    for (const [name, keys] of this.#byName) {
      copy.#byName.set(name, [...keys]);
    }
    for (const [name, key] of this.#byModuleName) {
      copy.#byModuleName.set(name, key);
    }
    copy.#moduleShapes.push(...this.#moduleShapes);
    for (const [tag, names] of this.#mergedShapes) {
      copy.#mergedShapes.set(tag, names);
    }
    for (const [name, key] of this.#elements) {
      copy.#elements.set(name, key);
    }
    copy.#content = this.#content;
    return copy;
  }

  declare(type: SchemaType): number {
    const key = this.types.length;
    const named = this.#byName.get(type.name);
    if (named === undefined) {
      this.#byName.set(type.name, [key]);
    } else {
      named.push(key);
    }
    if (type.module !== undefined) {
      this.#byModuleName.set(`${type.module}\0${type.name}`, key);
    }
    this.types.push(type);
    return key;
  }

  #addModuleShapes(module: string, shapes: [string, string[]][]): void {
    for (const [tag, names] of shapes) {
      let merged = this.#mergedShapes.get(tag);
      if (merged === undefined) {
        merged = [];
        this.#mergedShapes.set(tag, merged);
      }
      for (const name of names) {
        if (!merged.includes(name)) {
          merged.push(name);
        }
      }
    }
    this.#moduleShapes.push([module, shapes]);
  }

  get(key: number): SchemaType {
    return this.types[key]!;
  }

  byName(name: string): readonly number[] {
    return this.#byName.get(name) ?? [];
  }

  byModuleName(module: string, name: string): number | undefined {
    return this.#byModuleName.get(`${module}\0${name}`);
  }

  fieldIndex(key: number, name: string): number | undefined {
    const index = this.types[key]!.fields.findIndex((field) => field.name === name);
    return index < 0 ? undefined : index;
  }

  /** Whether values of the type are always nodes. */
  isNodeKind(key: number): boolean {
    const kind = this.types[key]!.kind;
    return kind === TypeKind.element || kind === TypeKind.externalComponent || kind === TypeKind.authoredComponent
      || kind === TypeKind.content;
  }

  /**
   * The type a record named `name` has: the hinted one when it has that name, or the first
   * declared record, case or component of that name.
   */
  resolveType(name: string, hint: Declared): number | undefined {
    if (hint >= 0) {
      const type = this.types[hint]!;
      if (type.name === name && type.kind !== TypeKind.union) {
        return hint;
      }
    }
    return this.byName(name).find((key) => this.types[key]!.kind !== TypeKind.union);
  }

  /**
   * The union a constant case named `name` belongs to and the case's index, where the field's
   * declared type is that union. Anywhere else a case is its name as a string.
   */
  resolveCase(name: string, hint: Declared): [number, number] | undefined {
    if (hint < 0) {
      return undefined;
    }
    const type = this.types[hint]!;
    if (type.kind !== TypeKind.union) {
      return undefined;
    }
    const index = type.cases.indexOf(name);
    return index >= 0 && type.constantCases[index] === true ? [hint, index] : undefined;
  }

  /** The reserved `$content` type, made on first use. */
  contentType(): number {
    if (this.#content !== undefined) {
      return this.#content;
    }
    const field = (name: string, valueKind: number, occurrence: number, declared: Declared): SchemaField =>
      ({ name, valueKind, occurrence, content: false, action: undefined, declared });
    const key = this.types.length;
    this.types.push({
      kind: TypeKind.content, update: false, module: undefined, name: CONTENT_TYPE, ns: Namespace.html, union: undefined,
      case: undefined, cases: [], constantCases: [],
      fields: [
        field("module", ValueKind.string, Occurrence.one, DECLARED_STRING),
        field("declaration", ValueKind.string, Occurrence.one, DECLARED_STRING),
        field("node", ValueKind.int, Occurrence.one, DECLARED_INT),
        field("fingerprint", ValueKind.string, Occurrence.one, DECLARED_STRING),
        field("locals", ValueKind.any, Occurrence.one, DECLARED_ANY),
        field("$env", ValueKind.record, Occurrence.zeroOrMore, DECLARED_ANY),
        field("around", ValueKind.record, Occurrence.zeroOrMore, DECLARED_ANY),
        field("token", ValueKind.string, Occurrence.optional, DECLARED_STRING),
      ],
    });
    this.#content = key;
    return key;
  }

  findElementType(ns: number, tag: string): number | undefined {
    return this.#elements.get(`${ns}\0${tag}`);
  }

  /** The element type of a tag in a namespace, made on first use with the tag's merged shape. */
  elementType(ns: number, tag: string): number {
    const held = this.#elements.get(`${ns}\0${tag}`);
    if (held !== undefined) {
      return held;
    }
    const key = this.types.length;
    this.types.push({
      kind: TypeKind.element, update: false, module: undefined, name: tag, ns, union: undefined, case: undefined, cases: [],
      constantCases: [], fields: (this.#mergedShapes.get(tag) ?? []).map(elementField),
    });
    this.#elements.set(`${ns}\0${tag}`, key);
    return key;
  }

  /** The index of an element type's field, added when the type has none of that name. */
  elementField(key: number, name: string): number {
    const fields = this.types[key]!.fields;
    const index = fields.findIndex((field) => field.name === name);
    if (index >= 0) {
      return index;
    }
    fields.push(elementField(name));
    return fields.length - 1;
  }

  isElementTag(tag: string): boolean {
    return this.#mergedShapes.has(tag);
  }
}
