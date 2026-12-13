// internals:environment
import { $internals } from "../index.js";
var from = $internals.environment;
var NxEnvironment = from.NxEnvironment;
var beginEnvironment = from.beginEnvironment;
var bundleEntriesOf = from.bundleEntriesOf;
var capturedOverrides = from.capturedOverrides;
var derivedOf = from.derivedOf;
var enterKept = from.enterKept;
var environment = from.environment;
var environmentByHostName = from.environmentByHostName;
var environmentField = from.environmentField;
var environmentIndex = from.environmentIndex;
var environmentValueOf = from.environmentValueOf;
var inEnvironment = from.inEnvironment;
var newTrack = from.newTrack;
var nodeChildren = from.nodeChildren;
var overrideEntry = from.overrideEntry;
var placeSets = from.placeSets;
var provideCells = from.provideCells;
var pushedTouches = from.pushedTouches;
var resolvedVariant = from.resolvedVariant;
var slotsRead = from.slotsRead;
var stampEnvironment = from.stampEnvironment;
var withRunEnvironment = from.withRunEnvironment;
var withoutEnvironment = from.withoutEnvironment;

// internals:evaluate
import { $internals as $internals2 } from "../index.js";
var from2 = $internals2.evaluate;
var NxFragment = from2.NxFragment;
var bindParameters = from2.bindParameters;
var captureContent = from2.captureContent;
var contentTypeName = from2.contentTypeName;
var engineLimit = from2.engineLimit;
var evalNode = from2.evalNode;
var evalPlain = from2.evalPlain;
var evaluate = from2.evaluate;
var force = from2.force;
var forceHeld = from2.forceHeld;
var forcing = from2.forcing;
var integerRange = from2.integerRange;
var isEmptyValue = from2.isEmptyValue;
var isFunctionReference = from2.isFunctionReference;
var isObject = from2.isObject;
var normalizeFields = from2.normalizeFields;
var normalizeValue = from2.normalizeValue;
var openContent = from2.openContent;
var readNamedHostArguments = from2.readNamedHostArguments;
var resolveReference = from2.resolveReference;
var sameHandler = from2.sameHandler;
var settleValue = from2.settleValue;
var takenBranch = from2.takenBranch;

// internals:host
import { $internals as $internals3 } from "../index.js";
var from3 = $internals3.host;
var measureRecord = from3.measureRecord;
var measureValue = from3.measureValue;
var ownHostValue = from3.ownHostValue;
var readHostRecord = from3.readHostRecord;
var readHostValue = from3.readHostValue;
var requirePlainRecord = from3.requirePlainRecord;

// internals:image
import { $internals as $internals4 } from "../index.js";
var from4 = $internals4.image;
var NX_IR_NONE = from4.NX_IR_NONE;
var NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V1 = from4.NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V1;
var NxIrRuntimeError = from4.NxIrRuntimeError;
var admitsEmpty = from4.admitsEmpty;
var admitsMany = from4.admitsMany;
var binaryOperators = from4.binaryOperators;
var constantKinds = from4.constantKinds;
var fail = from4.fail;
var failLimit = from4.failLimit;
var float64Cells = from4.float64Cells;
var float64View = from4.float64View;
var littleEndian = from4.littleEndian;
var nodeKinds = from4.nodeKinds;
var unaryOperators = from4.unaryOperators;

// internals:link
import { $internals as $internals5 } from "../index.js";
var from5 = $internals5.link;
var declarationKey = from5.declarationKey;
var programOf = from5.programOf;

// internals:lifecycle
import { $internals as $internals6 } from "../index.js";
var from6 = $internals6.lifecycle;
var canonicalizeRendered = from6.canonicalizeRendered;
var invokeHandler = from6.invokeHandler;
var isActionHandler = from6.isActionHandler;
var isUpdateRecordFor = from6.isUpdateRecordFor;
var lengthCost = from6.lengthCost;
var propsFrame = from6.propsFrame;
var resolveParentHandlersInProps = from6.resolveParentHandlersInProps;
var splitHandlerProperties = from6.splitHandlerProperties;

// internals:limits
import { $internals as $internals7 } from "../index.js";
var from7 = $internals7.limits;
var MAX_EXPRESSION_NESTING = from7.MAX_EXPRESSION_NESTING;
var NX_DEFAULT_MAX_CALL_DEPTH = from7.NX_DEFAULT_MAX_CALL_DEPTH;
var NX_DEFAULT_MAX_RANGE_LENGTH = from7.NX_DEFAULT_MAX_RANGE_LENGTH;

// dist/src/session/schema.js
import { Namespace, Occurrence, TypeKind, ValueKind } from "@nx-lang/value-stream";
var CONTENT_TYPE = "$content";
var DECLARED_ANY = -1;
var DECLARED_BOOL = -2;
var DECLARED_INT = -3;
var DECLARED_FLOAT = -4;
var DECLARED_FLOAT32 = -5;
var DECLARED_STRING = -6;
var DECLARED_FUNCTION = -7;
var TWO_53 = 9007199254740992;
function writesAsInt(value, hint) {
  if (hint === DECLARED_FLOAT || hint === DECLARED_FLOAT32) {
    return false;
  }
  if (!Number.isInteger(value) || Math.abs(value) > TWO_53) {
    return false;
  }
  return hint === DECLARED_INT || !Object.is(value, -0);
}
function templatesError(message) {
  return fail("nx-ir-templates", message);
}
function linkOrder(program) {
  const order = [program.entry.module];
  const seen = /* @__PURE__ */ new Set([program.entry.module.identity]);
  for (let next = 0; next < order.length; next += 1) {
    const linked = program.modulesByIdentity.get(order[next].identity);
    for (let slot = 1; slot < linked.slots.length; slot += 1) {
      const module = linked.slots[slot].module;
      if (!seen.has(module.identity)) {
        seen.add(module.identity);
        order.push(module);
      }
    }
  }
  return order;
}
function elementField(name) {
  return name === "content" ? { name, valueKind: ValueKind.any, occurrence: Occurrence.zeroOrMore, content: true, action: void 0, declared: DECLARED_ANY } : { name, valueKind: ValueKind.any, occurrence: Occurrence.one, content: false, action: void 0, declared: DECLARED_ANY };
}
function declaredValueKind(declared) {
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
      return ValueKind.any;
  }
}
function primitive(name) {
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
function elementShapes(module) {
  const image = module.artifact;
  const section = image.templatesSection;
  if (section === void 0) {
    return templatesError(`module ${module.identity} has no templates section`);
  }
  const shapes = [];
  const { offsets, pool } = section.shapes;
  for (let index = 0; index < section.shapes.count; index += 1) {
    const at = offsets[index];
    const names = [];
    const count = pool[at + 1];
    for (let name = 0; name < count; name += 1) {
      names.push(image.string(pool[at + 2 + name]));
    }
    shapes.push([image.string(pool[at]), names]);
  }
  return shapes;
}
var Schema = class _Schema {
  types = [];
  #byName = /* @__PURE__ */ new Map();
  /** By the module's identity, a NUL and the name. */
  #byModuleName = /* @__PURE__ */ new Map();
  /** Each module's shapes, in link order. */
  #moduleShapes = [];
  #mergedShapes = /* @__PURE__ */ new Map();
  /** Element types by namespace and tag. */
  #elements = /* @__PURE__ */ new Map();
  #content;
  /** Builds the schema of `modules`, which are a program's in link order ({@link linkOrder}). */
  static fromModules(modules) {
    const schema = new _Schema();
    const usesEnvironment = modules.some((module) => module.artifact.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V1));
    const pending = [];
    for (const module of modules) {
      const identity = module.identity;
      const blank = (kind, name, more = {}) => ({
        kind,
        update: false,
        module: identity,
        name,
        ns: Namespace.html,
        union: void 0,
        case: void 0,
        fields: [],
        cases: [],
        constantCases: [],
        ...more
      });
      for (const declaration of module.declarations) {
        const kind = declaration.kind;
        const name = declaration.name;
        switch (kind.tag) {
          case "record": {
            const key = schema.declare(blank(TypeKind.record, name, { update: kind.updateTarget !== void 0 }));
            pending.push(() => {
              schema.types[key].fields = schema.#fields(module, kind.fields);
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
                  name: `on${emit.name}`,
                  valueKind: ValueKind.handler,
                  occurrence: Occurrence.optional,
                  content: false,
                  action: schema.#reference(module, emit.action.slot, emit.action.name),
                  declared: DECLARED_ANY
                });
              }
              if (usesEnvironment && authored) {
                fields.push({
                  name: "$env",
                  valueKind: ValueKind.record,
                  occurrence: Occurrence.zeroOrMore,
                  content: false,
                  action: void 0,
                  declared: DECLARED_ANY
                });
              }
              schema.types[key].fields = fields;
            });
            break;
          }
          case "union": {
            const union = schema.declare(blank(TypeKind.union, name, {
              cases: kind.cases.map((entry) => entry.name),
              constantCases: kind.cases.map((entry) => entry.isConstant)
            }));
            kind.cases.forEach((entry, index) => {
              if (entry.isConstant) {
                return;
              }
              const key = schema.declare(blank(TypeKind.unionCase, `${name}.${entry.name}`, { union, case: index }));
              pending.push(() => {
                schema.types[key].fields = schema.#fields(module, entry.fields);
              });
            });
            break;
          }
          default:
            break;
        }
      }
    }
    for (const fill2 of pending) {
      fill2();
    }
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
  #nominalValueKind(target) {
    const type = this.types[target];
    switch (type.kind) {
      case TypeKind.record:
      case TypeKind.unionCase:
        return ValueKind.record;
      case TypeKind.union:
        if (type.constantCases.every((constant2) => constant2)) {
          return ValueKind.case;
        }
        return type.constantCases.every((constant2) => !constant2) ? ValueKind.record : ValueKind.any;
      default:
        return ValueKind.node;
    }
  }
  /** The key of the declaration `name` of the module in `slot` of `module`'s table, if the schema holds it. */
  #reference(module, slot, name) {
    const entry = module.artifact.modules[slot];
    if (entry === void 0) {
      return templatesError(`module slot ${slot} is out of range`);
    }
    return this.byModuleName(entry.identity, name);
  }
  #fields(module, fields) {
    return fields.map((field) => {
      const [declared, occurrence] = this.#declared(module, field.ty);
      return { name: field.name, valueKind: declaredValueKind(declared), occurrence, content: field.isContent, action: void 0, declared };
    });
  }
  /** The declared item type of a type, and its occurrence: a sequence's own, whatever it holds. */
  #declared(module, type) {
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
  clone() {
    const copy = new _Schema();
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
  declare(type) {
    const key = this.types.length;
    const named = this.#byName.get(type.name);
    if (named === void 0) {
      this.#byName.set(type.name, [key]);
    } else {
      named.push(key);
    }
    if (type.module !== void 0) {
      this.#byModuleName.set(`${type.module}\0${type.name}`, key);
    }
    this.types.push(type);
    return key;
  }
  #addModuleShapes(module, shapes) {
    for (const [tag, names] of shapes) {
      let merged = this.#mergedShapes.get(tag);
      if (merged === void 0) {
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
  get(key) {
    return this.types[key];
  }
  byName(name) {
    return this.#byName.get(name) ?? [];
  }
  byModuleName(module, name) {
    return this.#byModuleName.get(`${module}\0${name}`);
  }
  fieldIndex(key, name) {
    const index = this.types[key].fields.findIndex((field) => field.name === name);
    return index < 0 ? void 0 : index;
  }
  /** Whether values of the type are always nodes. */
  isNodeKind(key) {
    const kind = this.types[key].kind;
    return kind === TypeKind.element || kind === TypeKind.externalComponent || kind === TypeKind.authoredComponent || kind === TypeKind.content;
  }
  /**
   * The type a record named `name` has: the hinted one when it has that name, or the first
   * declared record, case or component of that name.
   */
  resolveType(name, hint) {
    if (hint >= 0) {
      const type = this.types[hint];
      if (type.name === name && type.kind !== TypeKind.union) {
        return hint;
      }
    }
    return this.byName(name).find((key) => this.types[key].kind !== TypeKind.union);
  }
  /**
   * The union a constant case named `name` belongs to and the case's index, where the field's
   * declared type is that union. Anywhere else a case is its name as a string.
   */
  resolveCase(name, hint) {
    if (hint < 0) {
      return void 0;
    }
    const type = this.types[hint];
    if (type.kind !== TypeKind.union) {
      return void 0;
    }
    const index = type.cases.indexOf(name);
    return index >= 0 && type.constantCases[index] === true ? [hint, index] : void 0;
  }
  /** The reserved `$content` type, made on first use. */
  contentType() {
    if (this.#content !== void 0) {
      return this.#content;
    }
    const field = (name, valueKind, occurrence, declared) => ({ name, valueKind, occurrence, content: false, action: void 0, declared });
    const key = this.types.length;
    this.types.push({
      kind: TypeKind.content,
      update: false,
      module: void 0,
      name: CONTENT_TYPE,
      ns: Namespace.html,
      union: void 0,
      case: void 0,
      cases: [],
      constantCases: [],
      fields: [
        field("module", ValueKind.string, Occurrence.one, DECLARED_STRING),
        field("declaration", ValueKind.string, Occurrence.one, DECLARED_STRING),
        field("node", ValueKind.int, Occurrence.one, DECLARED_INT),
        field("fingerprint", ValueKind.string, Occurrence.one, DECLARED_STRING),
        field("locals", ValueKind.any, Occurrence.one, DECLARED_ANY),
        field("$env", ValueKind.record, Occurrence.zeroOrMore, DECLARED_ANY),
        field("around", ValueKind.record, Occurrence.zeroOrMore, DECLARED_ANY),
        field("token", ValueKind.string, Occurrence.optional, DECLARED_STRING)
      ]
    });
    this.#content = key;
    return key;
  }
  findElementType(ns, tag) {
    return this.#elements.get(`${ns}\0${tag}`);
  }
  /** The element type of a tag in a namespace, made on first use with the tag's merged shape. */
  elementType(ns, tag) {
    const held = this.#elements.get(`${ns}\0${tag}`);
    if (held !== void 0) {
      return held;
    }
    const key = this.types.length;
    this.types.push({
      kind: TypeKind.element,
      update: false,
      module: void 0,
      name: tag,
      ns,
      union: void 0,
      case: void 0,
      cases: [],
      constantCases: [],
      fields: (this.#mergedShapes.get(tag) ?? []).map(elementField)
    });
    this.#elements.set(`${ns}\0${tag}`, key);
    return key;
  }
  /** The index of an element type's field, added when the type has none of that name. */
  elementField(key, name) {
    const fields = this.types[key].fields;
    const index = fields.findIndex((field) => field.name === name);
    if (index >= 0) {
      return index;
    }
    fields.push(elementField(name));
    return fields.length - 1;
  }
  isElementTag(tag) {
    return this.#mergedShapes.has(tag);
  }
};

// dist/src/session/derive.js
var NONE = 4294967295;
var HANDLER_FIELD = 1073741824;
var IrHoleKind = { value: 0, items: 1, default: 2, spread: 3 };
var StreamHoleKind = { value: 0, items: 1 };
function readIrTemplate(module, index) {
  const section = module.artifact.templatesSection;
  const cells = section.templates.pool.subarray(section.templates.offsets[index], section.templates.offsets[index + 1]);
  let at = 4;
  const nodes = [];
  for (let left = cells[at++]; left > 0; left -= 1, at += 9) {
    nodes.push({
      node: cells[at],
      shape: cells[at + 1],
      parent: cells[at + 2],
      field: cells[at + 3],
      position: cells[at + 4],
      staticStart: cells[at + 5],
      staticCount: cells[at + 6],
      holeStart: cells[at + 7],
      holeCount: cells[at + 8]
    });
  }
  const statics2 = [];
  for (let left = cells[at++]; left > 0; left -= 1, at += 3) {
    statics2.push({ field: cells[at], position: cells[at + 1], node: cells[at + 2] });
  }
  const holes = [];
  for (let left = cells[at++]; left > 0; left -= 1, at += 6) {
    holes.push({
      kind: cells[at],
      tnode: cells[at + 1],
      field: cells[at + 2],
      position: cells[at + 3],
      node: cells[at + 4],
      extra: cells[at + 5]
    });
  }
  const spreadFields = [];
  for (let left = cells[at++]; left > 0; left -= 1) {
    const count = cells[at++];
    spreadFields.push(Array.from(cells.subarray(at, at + count)));
    at += count;
  }
  return { declaration: cells[0], case: cells[1], handler: cells[2], root: cells[3], nodes, statics: statics2, holes, spreadFields };
}
function refuse(message) {
  return fail("nx-ir-templates", message);
}
var opt = (cell) => cell === NONE ? void 0 : cell;
var positionKey = (position) => position ?? -1;
var encoder = new TextEncoder();
function compareBytes(left, right) {
  if (left === right) {
    return 0;
  }
  const a = encoder.encode(left);
  const b = encoder.encode(right);
  const length = Math.min(a.length, b.length);
  for (let index = 0; index < length; index += 1) {
    if (a[index] !== b[index]) {
      return a[index] - b[index];
    }
  }
  return a.length - b.length;
}
var numberCells = new DataView(new ArrayBuffer(8));
function staticValue(module, node, declared) {
  const image = module.artifact;
  const entry = image.entry("nodes", node);
  switch (entry[0]) {
    case nodeKinds.bool:
      return { tag: "bool", value: entry[1] !== 0 };
    case nodeKinds.string:
      return { tag: "string", value: image.string(entry[1]) };
    case nodeKinds.number: {
      const constant2 = image.entry("constants", entry[1]);
      numberCells.setUint32(0, constant2[1] ?? 0, true);
      numberCells.setUint32(4, constant2[2] ?? 0, true);
      if (constant2[0] === constantKinds.int) {
        const value = numberCells.getBigInt64(0, true);
        if (declared === DECLARED_FLOAT32) {
          return { tag: "float", value: Math.fround(Number(value)) };
        }
        return declared === DECLARED_FLOAT ? { tag: "float", value: Number(value) } : { tag: "int", value };
      }
      if (constant2[0] === constantKinds.float) {
        const value = numberCells.getFloat64(0, true);
        return { tag: "float", value: declared === DECLARED_FLOAT32 ? Math.fround(value) : value };
      }
      return refuse("a static number is not an int or float constant");
    }
    case nodeKinds.array:
      if (entry[1] !== 0) {
        refuse("a static array is not empty");
      }
      return { tag: "array", items: [] };
    case nodeKinds.unionCase:
      return { tag: "string", value: image.string(entry[3]) };
    default:
      return refuse("a static entry's node is not a literal");
  }
}
function resolve(schema, module, shapes, template) {
  const image = module.artifact;
  return template.nodes.map((tnode, index) => {
    const entry = image.entry("nodes", tnode.node);
    const kind = entry[0];
    let construct;
    if (kind === nodeKinds.element) {
      const shape = shapes[tnode.shape];
      if (shape === void 0) {
        return refuse(`tnode ${index}: shape ${tnode.shape} is out of range`);
      }
      construct = { kind: "element", tag: shape[0], names: shape[1] };
    } else if (kind === nodeKinds.record || kind === nodeKinds.component || kind === nodeKinds.unionCase) {
      const slot = entry[1];
      const identity = image.modules[slot]?.identity;
      if (identity === void 0) {
        return refuse(`module slot ${slot} is out of range`);
      }
      const name = image.string(entry[2]);
      const key = schema.byModuleName(identity, name);
      const found = key === void 0 ? void 0 : schema.get(key);
      const wrongKind = () => refuse(`tnode ${index}: ${name} is not what node ${tnode.node} constructs`);
      if (key === void 0 || found === void 0) {
        if (kind === nodeKinds.component) {
          return refuse(`${identity}: ${name} is not in the schema`);
        }
        construct = { kind: "foreign" };
      } else if (kind === nodeKinds.component) {
        if (found.kind !== TypeKind.externalComponent && found.kind !== TypeKind.authoredComponent) {
          wrongKind();
        }
        construct = { kind: "component", key };
      } else if (kind === nodeKinds.unionCase) {
        const caseName = image.string(entry[3]);
        const at = found.kind === TypeKind.union ? found.cases.indexOf(caseName) : -1;
        if (at < 0) {
          return refuse(`tnode ${index}: ${name} has no case ${caseName}`);
        }
        if (found.constantCases[at] === true) {
          construct = { kind: "constantCase", name: caseName };
        } else {
          const caseKey = schema.byModuleName(identity, `${name}.${caseName}`);
          if (caseKey === void 0) {
            return refuse(`${identity}: ${name}.${caseName} is not in the schema`);
          }
          construct = { kind: "record", key: caseKey };
        }
      } else {
        if (found.kind !== TypeKind.record) {
          wrongKind();
        }
        construct = { kind: "record", key };
      }
    } else {
      return refuse(`tnode ${index}: node ${tnode.node} is no construction`);
    }
    const fieldType = (field) => (construct.kind === "record" || construct.kind === "component" ? schema.get(construct.key).fields[field]?.declared : void 0) ?? DECLARED_ANY;
    const statics2 = template.statics.slice(tnode.staticStart, tnode.staticStart + tnode.staticCount).map((entry2) => [entry2.field, opt(entry2.position), staticValue(module, entry2.node, fieldType(entry2.field))]);
    const holes = template.holes.slice(tnode.holeStart, tnode.holeStart + tnode.holeCount).map((hole, offset) => {
      if (hole.kind > IrHoleKind.spread) {
        refuse(`tnode ${index}: unknown hole kind ${hole.kind}`);
      }
      const spread = hole.kind === IrHoleKind.spread ? template.spreadFields[hole.extra] : [];
      if (spread === void 0) {
        return refuse(`tnode ${index}: a spread's fields are out of range`);
      }
      return { kind: hole.kind, spread, field: opt(hole.field), position: opt(hole.position), index: tnode.holeStart + offset };
    });
    return { construct, parent: opt(tnode.parent), field: opt(tnode.field), position: opt(tnode.position), statics: statics2, holes, origin: index };
  });
}
var Context = class {
  schema;
  ir;
  children;
  constructor(schema, ir) {
    this.schema = schema;
    this.ir = ir;
    this.children = ir.map(() => []);
    ir.forEach((tnode, index) => {
      if (index === 0) {
        if (tnode.parent !== void 0) {
          refuse("the root has a parent");
        }
      } else if (tnode.parent !== void 0 && tnode.parent < index) {
        this.children[tnode.parent].push(index);
      } else {
        refuse(`tnode ${index} needs an earlier parent`);
      }
    });
  }
  isAuthored(t) {
    const construct = this.ir[t].construct;
    return construct.kind === "component" && this.schema.get(construct.key).kind === TypeKind.authoredComponent;
  }
  /** Whether a node's value is a stream node: an element or component, or a record holding one. */
  isNode(t) {
    const construct = this.ir[t].construct;
    switch (construct.kind) {
      case "element":
      case "component":
        return true;
      case "record":
        return this.children[t].some((child) => this.isNode(child));
      default:
        return false;
    }
  }
  /** Whether a subtree holds a hole or an authored component at any depth. */
  hasHoles(t) {
    return this.ir[t].holes.length > 0 || this.isAuthored(t) || this.ir[t].construct.kind === "foreign" || this.children[t].some((child) => this.hasHoles(child));
  }
  /** The stream field index of field reference `field` of node `t`, whose stream type is `type`. */
  fieldIndex(t, type, field) {
    const construct = this.ir[t].construct;
    if (construct.kind === "element") {
      const name = construct.names[field];
      if (name === void 0) {
        return refuse(`tnode ${t}: element field ${field} is not in the shape`);
      }
      return this.schema.elementField(type, name);
    }
    const fields = this.schema.get(type).fields;
    if (construct.kind === "component" && (field & HANDLER_FIELD) !== 0) {
      let emit = field & ~HANDLER_FIELD;
      for (let index = 0; index < fields.length; index += 1) {
        if (fields[index].valueKind === ValueKind.handler && emit-- === 0) {
          return index;
        }
      }
      return refuse(`tnode ${t}: emit ${field & ~HANDLER_FIELD} is out of range`);
    }
    if (field >= fields.length) {
      refuse(`tnode ${t}: field ${field} is out of range`);
    }
    return field;
  }
  /** The static value of an inline record with no holes. */
  inlineValue(t) {
    const tnode = this.ir[t];
    const construct = tnode.construct;
    if (construct.kind === "constantCase") {
      return { tag: "string", value: construct.name };
    }
    if (construct.kind !== "record") {
      return refuse(`tnode ${t} is not a record`);
    }
    const type = this.schema.get(construct.key);
    const properties = /* @__PURE__ */ new Map();
    const add = (field, position, value) => {
      const name = field === void 0 ? void 0 : type.fields[field]?.name;
      if (name === void 0) {
        return refuse(`tnode ${t}: field ${String(field)} of ${type.name} is out of range`);
      }
      const entries2 = properties.get(name);
      if (entries2 === void 0) {
        properties.set(name, [[position, value]]);
      } else {
        entries2.push([position, value]);
      }
    };
    for (const [field, position, value] of tnode.statics) {
      add(field, position, value);
    }
    for (const child of this.children[t]) {
      add(this.ir[child].field, this.ir[child].position, this.inlineValue(child));
    }
    const entries = Array.from(properties, ([name, held]) => {
      if (held.length === 1 && held[0][0] === void 0) {
        return [name, held[0][1]];
      }
      held.sort((left, right) => positionKey(left[0]) - positionKey(right[0]));
      return [name, { tag: "array", items: held.map(([, value]) => value) }];
    });
    entries.sort((left, right) => compareBytes(left[0], right[0]));
    return { tag: "record", typeName: type.name, properties: entries };
  }
};
function derive(schema, module, shapes, template, ns) {
  return deriveView(schema, resolve(schema, module, shapes, template), ns);
}
function deriveView(schema, ir, ns) {
  if (ir.length === 0) {
    refuse("an IR template has no tnodes");
  }
  const cx = new Context(schema, ir);
  const content = [];
  const root = ir[0].construct;
  if (root.kind === "component" && cx.isAuthored(0)) {
    collectContent(cx, 0, ns, content);
    return { root: { kind: "componentBody", component: root.key }, content };
  }
  if (!cx.isNode(0)) {
    return { root: { kind: "inline" }, content };
  }
  const streamIndex = ir.map(() => void 0);
  const contextNs = ir.map(() => ns);
  const tnodes = [];
  const viewIndex = [];
  const holes = [];
  ir.forEach((tnode, t) => {
    const parentNs = tnode.parent === void 0 ? ns : contextNs[tnode.parent];
    const included = tnode.parent === void 0 || streamIndex[tnode.parent] !== void 0 && cx.isNode(t) && !cx.isAuthored(t);
    let ownNs = parentNs;
    let childNs = parentNs;
    const construct = tnode.construct;
    if (construct.kind === "element") {
      ownNs = construct.tag === "svg" ? Namespace.svg : construct.tag === "math" ? Namespace.mathml : parentNs;
      childNs = ownNs === Namespace.svg && construct.tag === "foreignObject" ? Namespace.html : ownNs;
    }
    contextNs[t] = childNs;
    if (!included) {
      return;
    }
    let type;
    if (construct.kind === "element") {
      type = schema.elementType(ownNs, construct.tag);
    } else if (construct.kind === "record" || construct.kind === "component") {
      type = construct.key;
    } else {
      return refuse("a constant case or a foreign record is never a node");
    }
    streamIndex[t] = tnodes.length;
    viewIndex.push(t);
    const parent = tnode.parent === void 0 ? void 0 : streamIndex[tnode.parent];
    const field = tnode.parent !== void 0 && tnode.field !== void 0 ? cx.fieldIndex(tnode.parent, tnodes[parent].type, tnode.field) : void 0;
    tnodes.push({ type, addressable: false, parent, field, position: tnode.position, statics: [], irTnode: tnode.origin });
  });
  tnodes.forEach((stream, s) => {
    const t = viewIndex[s];
    const tnode = ir[t];
    const origin = tnode.origin;
    const type = stream.type;
    const fields = /* @__PURE__ */ new Map();
    const sourcesOf = (field) => {
      let sources = fields.get(field);
      if (sources === void 0) {
        sources = { single: [], positioned: [] };
        fields.set(field, sources);
      }
      return sources;
    };
    const put = (field, position, item) => {
      const sources = sourcesOf(field);
      if (position === void 0) {
        sources.single.push(item);
      } else {
        sources.positioned.push([position, item]);
      }
    };
    for (const [field, position, value] of tnode.statics) {
      put(cx.fieldIndex(t, type, field), position, { kind: "static", value });
    }
    for (const hole of tnode.holes) {
      if (hole.kind === IrHoleKind.spread) {
        for (const field of hole.spread) {
          const mapped = cx.fieldIndex(t, type, field);
          sourcesOf(mapped).single.push({ kind: "hole", source: { kind: "spreadField", tnode: origin, hole: hole.index, field: mapped } });
        }
        continue;
      }
      if (hole.field === void 0) {
        return refuse(`tnode ${t}: a hole has no field`);
      }
      const source = { kind: "hole", tnode: origin, hole: hole.index };
      if (hole.kind === IrHoleKind.items) {
        if (hole.position === void 0) {
          return refuse(`tnode ${t}: an items hole has no position`);
        }
        sourcesOf(cx.fieldIndex(t, type, hole.field)).positioned.push([hole.position, { kind: "hole", source }]);
      } else {
        sourcesOf(cx.fieldIndex(t, type, hole.field)).single.push({ kind: "hole", source });
      }
    }
    for (const child of cx.children[t]) {
      const tc = ir[child];
      const field = cx.fieldIndex(t, type, tc.field);
      let item;
      if (streamIndex[child] !== void 0) {
        item = { kind: "child", child };
      } else if (cx.isAuthored(child)) {
        collectContent(cx, child, contextNs[t], content);
        item = { kind: "hole", source: { kind: "component", tnode: tc.origin } };
      } else if (cx.hasHoles(child)) {
        item = { kind: "hole", source: { kind: "inlineRecord", tnode: tc.origin } };
      } else {
        item = { kind: "static", value: cx.inlineValue(child) };
      }
      put(field, tc.position, item);
    }
    for (const field of Array.from(fields.keys()).sort((left, right) => left - right)) {
      const sources = fields.get(field);
      if (sources.single.length === 1) {
        const single = sources.single[0];
        if (single.kind === "static") {
          stream.statics.push([field, void 0, single.value]);
        } else if (single.kind === "hole") {
          holes.push({ tnode: s, field, position: void 0, kind: StreamHoleKind.value, source: single.source });
        }
      } else if (sources.single.length > 1) {
        const merged = sources.single.map((single) => {
          switch (single.kind) {
            case "static":
              return { kind: "static", tnode: origin, field };
            case "hole":
              return single.source;
            case "child":
              return refuse(`tnode ${ir[single.child].origin} shares field ${field} with another source`);
          }
        });
        holes.push({ tnode: s, field, position: void 0, kind: StreamHoleKind.value, source: { kind: "merged", sources: merged } });
      }
      sources.positioned.sort((left, right) => left[0] - right[0]);
      for (const [position, item] of sources.positioned) {
        if (item.kind === "static") {
          stream.statics.push([field, position, item.value]);
        } else if (item.kind === "hole") {
          holes.push({ tnode: s, field, position, kind: StreamHoleKind.items, source: item.source });
        }
      }
    }
    stream.statics.sort((left, right) => left[0] - right[0] || positionKey(left[1]) - positionKey(right[1]));
  });
  holes.sort((left, right) => left.tnode - right.tnode || left.field - right.field || positionKey(left.position) - positionKey(right.position));
  tnodes.forEach((tnode, s) => {
    tnode.addressable = s === 0 || holes.some((hole) => hole.tnode === s);
  });
  return { root: { kind: "template", template: { ns, tnodes, holes } }, content };
}
function collectContent(cx, component, ns, out) {
  const construct = cx.ir[component].construct;
  if (construct.kind !== "component") {
    return;
  }
  const contentField = cx.schema.get(construct.key).fields.findIndex((field) => field.content);
  if (contentField < 0) {
    return;
  }
  for (const child of cx.children[component]) {
    if (cx.ir[child].field !== contentField) {
      continue;
    }
    out.push([cx.ir[child].origin, deriveView(cx.schema, subtree(cx.ir, child), ns)]);
  }
}
function subtree(ir, root) {
  const map = /* @__PURE__ */ new Map([[root, 0]]);
  const tnodes = [{ ...ir[root], parent: void 0, field: void 0, position: void 0 }];
  for (let index = root + 1; index < ir.length; index += 1) {
    const parent = ir[index].parent;
    const mapped = parent === void 0 ? void 0 : map.get(parent);
    if (mapped === void 0) {
      break;
    }
    map.set(index, tnodes.length);
    tnodes.push({ ...ir[index], parent: mapped });
  }
  return tnodes;
}

// dist/src/session/kept.js
function variantUser(id) {
  return -1 - id;
}
function computationUser(at) {
  return at;
}
function edgesOf(input) {
  switch (input.kind) {
    case "root":
      return input.edges;
    case "edge":
      return [input.id];
    default:
      return [];
  }
}
function keysOf(input) {
  switch (input.kind) {
    case "root":
    case "unchecked":
      return [input.key];
    case "override":
      return input.lookup.includes(input.key) ? input.lookup : [...input.lookup, input.key];
    default:
      return [];
  }
}
var KeptStore = class {
  revision = 0;
  #next = 0;
  /** The revision at which each root value last changed: set, changed or cleared. */
  #roots;
  #variants;
  /** The variants of each kept result, in the order they were kept. */
  #byDerived;
  /** For each variant, the computations and variants whose records hold an edge to it. */
  #users;
  /**
   * For each environment value, the computations and variants with a root read of it, an
   * override-supplied read whose lookup read it, or a read beneath a call's own overrides.
   */
  #readers;
  /** The variants that were kept or lost a user since the last sweep: the only ones a sweep can find unused. */
  #orphans;
  /** A new store, or a copy of `from` that shares nothing with it that either writes. */
  constructor(from8) {
    const sets = (held) => {
      const out = /* @__PURE__ */ new Map();
      for (const [key, users] of held) {
        out.set(key, new Set(users));
      }
      return out;
    };
    if (from8 === void 0) {
      this.#roots = /* @__PURE__ */ new Map();
      this.#variants = /* @__PURE__ */ new Map();
      this.#byDerived = /* @__PURE__ */ new Map();
      this.#users = /* @__PURE__ */ new Map();
      this.#readers = /* @__PURE__ */ new Map();
      this.#orphans = /* @__PURE__ */ new Set();
      return;
    }
    this.revision = from8.revision;
    this.#next = from8.#next;
    this.#roots = new Map(from8.#roots);
    this.#variants = new Map(from8.#variants);
    this.#byDerived = /* @__PURE__ */ new Map();
    for (const [key, ids2] of from8.#byDerived) {
      this.#byDerived.set(key, ids2.slice());
    }
    this.#users = sets(from8.#users);
    this.#readers = sets(from8.#readers);
    this.#orphans = new Set(from8.#orphans);
  }
  /** The revision at which the root value of `key` last changed. */
  rootRevision(key) {
    return this.#roots.get(key) ?? 0;
  }
  variant(id) {
    return this.#variants.get(id);
  }
  /** The variants of the kept result `key`, in the order they were kept. */
  variantsOf(key) {
    return this.#byDerived.get(key) ?? [];
  }
  /** Whether a sweep has anything to look at. */
  get swept() {
    return this.#orphans.size === 0;
  }
  /**
   * Starts a new revision in which the root values of `keys` changed. The variants the indexes
   * reach from them, transitively, are possibly stale. Everything else that was valid at the
   * revision before is valid at the new one, since nothing it read changed.
   */
  changeRoots(keys) {
    const previous = this.revision;
    this.revision += 1;
    for (const key of keys) {
      this.#roots.set(key, this.revision);
    }
    const stale = /* @__PURE__ */ new Set();
    const queue = [];
    for (const key of keys) {
      queue.push(...this.#readers.get(key) ?? []);
    }
    for (let user = queue.pop(); user !== void 0; user = queue.pop()) {
      if (user >= 0) {
        continue;
      }
      const id = -1 - user;
      if (!stale.has(id)) {
        stale.add(id);
        queue.push(...this.#users.get(id) ?? []);
      }
    }
    for (const [id, variant] of this.#variants) {
      if (variant.verified === previous && !stale.has(id)) {
        this.#variants.set(id, { ...variant, verified: this.revision });
      }
    }
  }
  /** Records that `user` holds `inputs`, in the reverse indexes. */
  link(user, inputs) {
    const add = (index, key) => {
      let users = index.get(key);
      if (users === void 0) {
        users = /* @__PURE__ */ new Set();
        index.set(key, users);
      }
      users.add(user);
    };
    for (const input of inputs) {
      for (const edge of edgesOf(input)) {
        add(this.#users, edge);
      }
      for (const key of keysOf(input)) {
        add(this.#readers, key);
      }
    }
  }
  /** Takes `user`'s `inputs` out of the reverse indexes. */
  unlink(user, inputs) {
    for (const input of inputs) {
      for (const edge of edgesOf(input)) {
        const users = this.#users.get(edge);
        if (users !== void 0) {
          users.delete(user);
          if (users.size === 0) {
            this.#users.delete(edge);
            this.#orphans.add(edge);
          }
        }
      }
      for (const key of keysOf(input)) {
        const readers = this.#readers.get(key);
        if (readers !== void 0) {
          readers.delete(user);
          if (readers.size === 0) {
            this.#readers.delete(key);
          }
        }
      }
    }
  }
  /**
   * Drops every variant no computation's record and no other variant's record holds an edge to,
   * and in turn what only those held. Done when a call ends, starting from the variants kept or
   * left without a user since the last sweep, so it costs what changed.
   */
  sweep() {
    while (this.#orphans.size > 0) {
      const id = this.#orphans.values().next().value;
      this.#orphans.delete(id);
      if (this.#users.has(id)) {
        continue;
      }
      const variant = this.#variants.get(id);
      if (variant === void 0) {
        continue;
      }
      this.#variants.delete(id);
      const ids2 = this.#byDerived.get(variant.key);
      if (ids2 !== void 0) {
        const kept = ids2.filter((held) => held !== id);
        if (kept.length === 0) {
          this.#byDerived.delete(variant.key);
        } else {
          this.#byDerived.set(variant.key, kept);
        }
      }
      this.unlink(variantUser(id), variant.inputs);
    }
  }
  /** Marks variant `id` as found valid at revision `verified`. */
  verify(id, verified) {
    const variant = this.#variants.get(id);
    if (variant !== void 0 && variant.verified !== verified) {
      this.#variants.set(id, { ...variant, verified });
    }
  }
  /**
   * Puts the result just evaluated in place of the stale variant `id`: its inputs and its scope,
   * found valid now, and its value unless `same`, in which case the revision at which it last
   * changed stays and nothing that used it is evaluated or run again.
   */
  replace(id, value, same, inputs, scope) {
    const variant = this.#variants.get(id);
    const user = variantUser(id);
    if (variant !== void 0) {
      this.unlink(user, variant.inputs);
    }
    this.link(user, inputs);
    if (variant !== void 0) {
      this.#variants.set(id, {
        key: variant.key,
        source: variant.source,
        value: same ? variant.value : value,
        changed: same ? variant.changed : this.revision,
        verified: this.revision,
        inputs,
        scope
      });
    }
  }
  /** Keeps a new variant of the result `key`, and returns it. Its use's record has not been linked yet. */
  add(key, source, value, inputs, scope) {
    const id = this.#next;
    this.#next += 1;
    this.link(variantUser(id), inputs);
    this.#variants.set(id, { key, source, value, changed: this.revision, verified: this.revision, inputs, scope });
    const ids2 = this.#byDerived.get(key);
    if (ids2 === void 0) {
      this.#byDerived.set(key, [id]);
    } else {
      ids2.push(id);
    }
    this.#orphans.add(id);
    return id;
  }
  /** The values variant `id` read at any depth, through its edges included. */
  leaves(id, into = /* @__PURE__ */ new Set(), seen = /* @__PURE__ */ new Set()) {
    if (seen.has(id)) {
      return into;
    }
    seen.add(id);
    const variant = this.#variants.get(id);
    if (variant === void 0) {
      return into;
    }
    for (const input of variant.inputs) {
      for (const key of keysOf(input)) {
        into.add(key);
      }
      for (const edge of edgesOf(input)) {
        this.leaves(edge, into, seen);
      }
    }
    return into;
  }
  /** @internal The store as plain data, in the metered build: the revisions, each variant with its inputs, and the reverse indexes. */
  static internals = false ? {
    dump(store) {
      const sorted = (users) => [...users].sort((left, right) => left - right);
      const ids2 = [...store.#variants.keys()].sort((left, right) => left - right);
      return {
        revision: store.revision,
        next: store.#next,
        roots: [...store.#roots].sort(([left], [right]) => left < right ? -1 : left > right ? 1 : 0),
        variants: ids2.map((id) => {
          const variant = store.#variants.get(id);
          return { id, changed: variant.changed, verified: variant.verified, inputs: variant.inputs.map(dumpInput), scoped: variant.scope !== void 0 };
        }),
        users: [...store.#users].map(([id, users]) => [id, sorted(users)]).sort(([left], [right]) => left - right),
        readers: [...store.#readers].map(([key, users]) => [key, sorted(users)]).sort(([left], [right]) => left < right ? -1 : left > right ? 1 : 0),
        orphans: sorted(store.#orphans)
      };
    }
  } : void 0;
};

// dist/src/session/probe.js
function tableWrite() {
  if (false) {
    probe.tableWrites += 1;
    if (probe.faultAfterWrites !== void 0) {
      probe.faultAfterWrites -= 1;
      if (probe.faultAfterWrites <= 0) {
        probe.faultAfterWrites = void 0;
        throw new ProbeFault("after a table write");
      }
    }
  }
}
function callEntry() {
  if (false) {
    probe.faultAtCall = false;
    throw new ProbeFault("at a call's entry");
  }
}
function pageCopy() {
  if (false) {
    probe.pageCopies += 1;
  }
}
function slotCopy() {
  if (false) {
    probe.slotCopies += 1;
  }
}
function partCopy() {
  if (false) {
    probe.partCopies += 1;
  }
}
function wholeCopy() {
  if (false) {
    probe.wholeCopies += 1;
  }
}
function guard() {
  if (false) {
    probe.guards += 1;
  }
}

// dist/src/session/journal.js
var Mark = { clean: 0, check: 1, run: 2 };
var INDEX = 1048576;
function compRef(slot, index) {
  return slot * INDEX + index;
}
function compSlot(at) {
  return Math.floor(at / INDEX);
}
function compIndex(at) {
  return at % INDEX;
}
function refsCount(refs2) {
  return Array.isArray(refs2) ? refs2.length : refs2.size;
}
function refsSorted(refs2) {
  const list = Array.isArray(refs2) ? refs2.slice() : Array.from(refs2);
  return list.length < 2 ? list : list.sort((left, right) => left - right);
}
var LEVEL = 524288;
function readsAny(inputs, keys) {
  if (keys === void 0) {
    return inputs.length > 0;
  }
  return inputs.some((input) => {
    switch (input.kind) {
      case "edge":
      case "around":
      case "place":
        return true;
      case "root":
        return keys.has(input.key) || input.edges.length > 0;
      case "unchecked":
        return keys.has(input.key);
      case "override":
        return keys.has(input.key) || input.lookup.some((read) => keys.has(read));
    }
  });
}
var Journaled = class {
  // The stream tables.
  #strings = /* @__PURE__ */ new Map();
  #nextString = 0;
  #types = /* @__PURE__ */ new Map();
  #typeKeys = [];
  #templates = /* @__PURE__ */ new Map();
  /** The strings that may be unheld: checked, and freed if so, when the next batch is written. */
  #noted = [];
  // The handler table.
  #held = [];
  #free = [];
  #released = [];
  #tokens = /* @__PURE__ */ new Map();
  #nextToken = 0;
  // The marks.
  #marked = /* @__PURE__ */ new Set();
  #below = /* @__PURE__ */ new Set();
  #comps = /* @__PURE__ */ new Map();
  /**
   * The computations a write reached whose value it did not change ({@link Journaled.defer}): each
   * is owed the run the mark would have given it, which the flush charges without making it.
   */
  #deferred = /* @__PURE__ */ new Set();
  // The journal.
  #records = [];
  #settled = 0;
  // -------------------------------------------------------------------------------- the journal
  /** Where the journal stands: a call that fails undoes back to the position it started at. */
  get position() {
    return this.#records.length;
  }
  /** How many of the first records are of the last flush interval, kept for `undoFlush`. */
  get settled() {
    return this.#settled;
  }
  /** After a successful flush: with `keep` the records since the flush before become the kept interval, and without it the journal is dropped. */
  settle(keep) {
    if (keep) {
      this.#records.splice(0, this.#settled);
      this.#settled = this.#records.length;
    } else {
      this.clear();
    }
  }
  clear() {
    this.#records = [];
    this.#settled = 0;
  }
  /** Undoes every write since the last successful flush. */
  undoAll() {
    this.#undoRecords(this.#settled);
  }
  /** Undoes both segments: back to the flush before the last successful one. */
  undoFlush() {
    this.#undoRecords(0);
    this.#settled = 0;
  }
  /** Undoes back to `position`, where a call started. */
  undoTo(position) {
    this.#undoRecords(Math.max(position, this.#settled));
  }
  #push(record) {
    this.#records.push(record);
    tableWrite();
  }
  // ------------------------------------------------------------------------------------ strings
  get nextString() {
    return this.#nextString;
  }
  /** Counts one more live value that holds `text`. */
  holdString(text) {
    const old = this.#strings.get(text);
    this.#strings.set(text, old === void 0 ? { id: void 0, count: 1, pinned: false } : { ...old, count: old.count + 1 });
    this.#push({ k: "string", text, old });
  }
  /** Counts one live value fewer that holds `text`. One no value holds is noted, to be freed by the next batch. */
  releaseString(text) {
    const old = this.#strings.get(text);
    if (old === void 0 || old.count === 0) {
      return;
    }
    const count = old.count - 1;
    this.#strings.set(text, { ...old, count });
    this.#push({ k: "string", text, old });
    if (count === 0 && !old.pinned) {
      this.#note(text);
    }
  }
  #note(text) {
    this.#noted.push(text);
    this.#push({ k: "noted" });
  }
  /**
   * The id of a string as a batch writes it, and whether this call gave it: a string not sent yet
   * takes the next id. With `pinning` a type or a template names it, and it is never freed.
   */
  stringId(text, pinning) {
    const next = this.#nextString;
    const old = this.#strings.get(text);
    if (old !== void 0) {
      const id = old.id ?? next;
      const pinned = old.pinned || pinning;
      if (id !== old.id || pinned !== old.pinned) {
        this.#strings.set(text, { id, count: old.count, pinned });
        this.#push({ k: "string", text, old });
      }
      if (old.id !== void 0) {
        return [old.id, false];
      }
    } else {
      this.#strings.set(text, { id: next, count: 0, pinned: pinning });
      this.#push({ k: "string", text, old: void 0 });
      if (!pinning) {
        this.#note(text);
      }
    }
    this.#nextString = next + 1;
    this.#push({ k: "nextString", old: next });
    return [next, true];
  }
  /** Forgets every noted string no value holds, and returns the ids of those that were sent, ascending. */
  freeStrings() {
    if (this.#noted.length === 0) {
      return [];
    }
    const freed = [];
    for (const text of this.#noted) {
      const old = this.#strings.get(text);
      if (old === void 0 || old.count !== 0 || old.pinned) {
        continue;
      }
      this.#strings.delete(text);
      if (old.id !== void 0) {
        freed.push(old.id);
      }
      this.#push({ k: "string", text, old });
    }
    const noted = this.#noted;
    this.#noted = [];
    this.#push({ k: "checked", noted });
    return freed.sort((left, right) => left - right);
  }
  // ---------------------------------------------------------------------- types and templates
  typeId(key) {
    return this.#types.get(key);
  }
  /** The schema key of each stream type, by its wire id. */
  get typeKeys() {
    return this.#typeKeys;
  }
  /** Gives a type the next wire id. */
  addType(key) {
    const id = this.#types.size;
    this.#types.set(key, id);
    this.#typeKeys.push(key);
    this.#push({ k: "type", key });
    return id;
  }
  templateId(key) {
    return this.#templates.get(key);
  }
  /** Gives a template the next id, in order of first instantiation. */
  addTemplate(key) {
    const id = this.#templates.size;
    this.#templates.set(key, id);
    this.#push({ k: "template", key });
    return id;
  }
  // ----------------------------------------------------------------------------------- handlers
  /** The handler a token names, if the output holds it. */
  handler(token) {
    const handle = this.#tokens.get(token);
    return handle === void 0 ? void 0 : this.#held[handle]?.handler;
  }
  /** The token the last batch gave the handler a handle names. */
  tokenOf(handle) {
    return this.#held[handle]?.token;
  }
  /** Holds a handler the output places, and returns its handle. A handle is internal: no batch carries one. */
  hold(handler) {
    const held = { handler, token: void 0 };
    const reused = this.#free.pop();
    let handle;
    if (reused !== void 0) {
      this.#held[reused] = held;
      handle = reused;
    } else {
      handle = this.#held.length;
      this.#held.push(held);
    }
    this.#push({ k: "hold", handle, reused: reused !== void 0 });
    return handle;
  }
  /** Lets go of a handler no live value holds: its token is retired. The handle is free once the batch is written. */
  release(handle) {
    const held = this.#held[handle];
    if (held === void 0) {
      return;
    }
    this.#held[handle] = void 0;
    if (held.token !== void 0) {
      this.#tokens.delete(held.token);
    }
    this.#released.push(handle);
    this.#push({ k: "release", handle, held });
  }
  /**
   * The token of a handler value as a batch writes it: the next token, each time the value is
   * written, so tokens follow the order of the batch's ops.
   */
  sendHandler(handle) {
    const token = this.#nextToken;
    this.#nextToken = token + 1;
    const held = this.#held[handle];
    let old = null;
    if (held !== void 0) {
      old = held.token;
      if (old !== void 0) {
        this.#tokens.delete(old);
      }
      held.token = token;
      this.#tokens.set(token, handle);
    }
    this.#push({ k: "sent", handle, token, old });
    return token;
  }
  /** Frees the handles released since the last batch: no op of a later batch names one. */
  freeReleased() {
    const count = this.#released.length;
    if (count === 0) {
      return;
    }
    this.#free.push(...this.#released);
    this.#released = [];
    this.#push({ k: "freed", count });
  }
  /** How many tokens and handles the table holds. */
  get handlerSizes() {
    return [this.#tokens.size, this.#held.length];
  }
  // -------------------------------------------------------------------------------------- reset
  /** Forgets every id the stream gave: strings, types, templates and tokens start again from `0`. Held handlers stay held. */
  reset() {
    const old = {
      strings: this.#strings,
      nextString: this.#nextString,
      types: this.#types,
      typeKeys: this.#typeKeys,
      templates: this.#templates,
      noted: this.#noted,
      tokens: this.#tokens,
      nextToken: this.#nextToken
    };
    this.#strings = /* @__PURE__ */ new Map();
    this.#nextString = 0;
    this.#types = /* @__PURE__ */ new Map();
    this.#typeKeys = [];
    this.#templates = /* @__PURE__ */ new Map();
    this.#noted = [];
    this.#tokens = /* @__PURE__ */ new Map();
    this.#nextToken = 0;
    for (const held of this.#held) {
      if (held !== void 0) {
        held.token = void 0;
      }
    }
    this.#push({ k: "reset", old });
  }
  // -------------------------------------------------------------------------------------- marks
  isMarked(id) {
    return this.#marked.has(id);
  }
  isBelow(id) {
    return this.#below.has(id);
  }
  markOf(at) {
    return this.#comps.get(at) ?? Mark.clean;
  }
  /** Whether a computation of slot `id` is marked. */
  holdsMark(live, id) {
    if (this.#comps.size === 0) {
      return false;
    }
    const levels = live.levelComputations(id);
    for (let index = LEVEL; index < LEVEL + levels; index += 1) {
      if (this.markOf(compRef(id, index)) !== Mark.clean) {
        return true;
      }
    }
    const count = live.computations(id);
    for (let index = 0; index < count; index += 1) {
      if (this.markOf(compRef(id, index)) !== Mark.clean) {
        return true;
      }
    }
    return false;
  }
  get marksEmpty() {
    return this.#marked.size === 0 && this.#below.size === 0 && this.#comps.size === 0 && this.#deferred.size === 0;
  }
  // ---------------------------------------------------------------------------- deferred runs
  /** How many computations are owed a run no flush has charged yet. */
  get deferredCount() {
    return this.#deferred.size;
  }
  isDeferred(at) {
    return this.#deferred.size > 0 && this.#deferred.has(at);
  }
  /**
   * Notes computations a write reached that would run to the value they hold: none is marked, so
   * the flush visits none, and each is owed one run. A computation marked later is marked to run
   * and owed nothing ({@link mark}), and one whose slot is freed is owed nothing either.
   */
  defer(ats) {
    const added = [];
    for (const at of ats) {
      if (!this.#deferred.has(at)) {
        this.#deferred.add(at);
        added.push(at);
      }
    }
    if (added.length > 0) {
      this.#push({ k: "deferred", ats: added });
    }
  }
  #undefer(at) {
    if (this.#deferred.size === 0 || !this.#deferred.delete(at)) {
      return false;
    }
    this.#push({ k: "undeferred", at });
    return true;
  }
  /** Takes the computations owed a run, ascending: the flush charges each and they are owed nothing. */
  takeDeferred() {
    const old = this.#deferred;
    if (old.size === 0) {
      return [];
    }
    this.#deferred = /* @__PURE__ */ new Set();
    this.#push({ k: "charged", old });
    return [...old].sort((left, right) => left - right);
  }
  /** Marks every computation owed a run to run, as the write that reached it would have. */
  markDeferred(live) {
    for (const at of this.takeDeferred()) {
      this.mark(live, at, Mark.run);
    }
  }
  #setMarked(id) {
    if (!this.#marked.has(id)) {
      this.#marked.add(id);
      this.#push({ k: "marked", id });
    }
  }
  /** Clears the mark of slot `id`, and returns whether it was marked. */
  clearMarked(id) {
    const was = this.#marked.delete(id);
    if (was) {
      this.#push({ k: "unmarked", id });
    }
    return was;
  }
  #setBelow(id) {
    if (this.#below.has(id)) {
      return false;
    }
    this.#below.add(id);
    this.#push({ k: "below", id });
    return true;
  }
  clearBelow(id) {
    if (this.#below.delete(id)) {
      this.#push({ k: "notBelow", id });
    }
  }
  /** Clears the mark of a computation, and returns the mark it had. */
  clearMark(at) {
    if (this.#comps.size === 0) {
      return Mark.clean;
    }
    const old = this.#comps.get(at);
    if (old === void 0) {
      return Mark.clean;
    }
    this.#comps.delete(at);
    this.#push({ k: "comp", at, old });
    return old;
  }
  /** Marks a computation, and its slot for the flush to visit. A mark never lowers the one it has. */
  mark(live, at, mark) {
    if (this.#undefer(at)) {
      mark = Mark.run;
    }
    if (live.compOf(at) === void 0 || this.markOf(at) >= mark) {
      return;
    }
    const old = this.#comps.get(at);
    this.#comps.set(at, mark);
    this.#push({ k: "comp", at, old });
    const slot = compSlot(at);
    if (live.running === slot) {
      return;
    }
    this.markSlot(live, slot);
  }
  /** Marks slot `id` for the next flush to visit, and notes every slot above it. */
  markSlot(live, id) {
    if (!live.holds(id)) {
      return;
    }
    this.#setMarked(id);
    let above = live.parentOf(id);
    while (above !== void 0 && live.holds(above)) {
      if (!this.#setBelow(above)) {
        break;
      }
      above = live.parentOf(above);
    }
  }
  /**
   * Marks the computations whose environment takes entries from `source`, a slot or a level: with `environment`
   * the ones that read a value of `keys` (every reader with no keys) have their records checked,
   * and one that read through an override of its place runs; with `around` what captured the
   * entries runs.
   */
  markWatchers(live, source, environment2, keys, around) {
    const watchers = live.watchersOf(source);
    if (watchers === void 0 || refsCount(watchers) === 0) {
      return;
    }
    for (const watcher of refsSorted(watchers)) {
      const comp = live.compOf(watcher);
      if (comp === void 0) {
        continue;
      }
      const captures = around && comp.captured && comp.sources.slice(0, comp.around).includes(source);
      let mark;
      if (captures || environment2 && comp.overridden) {
        mark = Mark.run;
      } else if (environment2 && readsAny(comp.inputs, keys)) {
        mark = Mark.check;
      } else {
        continue;
      }
      this.mark(live, watcher, mark);
    }
  }
  /** Clears every mark of slot `id`, which is being freed, while it still says how many computations it has. */
  clearSlot(live, id) {
    if (this.marksEmpty) {
      return;
    }
    const levels = live.levelComputations(id);
    for (let index = LEVEL; index < LEVEL + levels; index += 1) {
      this.clearMark(compRef(id, index));
      this.#undefer(compRef(id, index));
    }
    const count = live.computations(id);
    for (let index = 0; index < count; index += 1) {
      this.clearMark(compRef(id, index));
      this.#undefer(compRef(id, index));
    }
    this.clearMarked(id);
    this.clearBelow(id);
  }
  // --------------------------------------------------------------------------------------- undo
  #undoRecords(position) {
    while (this.#records.length > position) {
      this.#undo(this.#records.pop());
    }
  }
  #undo(record) {
    switch (record.k) {
      case "marked":
        this.#marked.delete(record.id);
        return;
      case "unmarked":
        this.#marked.add(record.id);
        return;
      case "below":
        this.#below.delete(record.id);
        return;
      case "notBelow":
        this.#below.add(record.id);
        return;
      case "comp":
        if (record.old === void 0) {
          this.#comps.delete(record.at);
        } else {
          this.#comps.set(record.at, record.old);
        }
        return;
      case "deferred":
        for (const at of record.ats) {
          this.#deferred.delete(at);
        }
        return;
      case "undeferred":
        this.#deferred.add(record.at);
        return;
      case "charged":
        this.#deferred = new Set(record.old);
        return;
      case "string":
        if (record.old === void 0) {
          this.#strings.delete(record.text);
        } else {
          this.#strings.set(record.text, record.old);
        }
        return;
      case "nextString":
        this.#nextString = record.old;
        return;
      case "noted":
        this.#noted.pop();
        return;
      case "checked":
        this.#noted = record.noted;
        return;
      case "type":
        this.#types.delete(record.key);
        this.#typeKeys.pop();
        return;
      case "template":
        this.#templates.delete(record.key);
        return;
      case "hold":
        if (record.reused) {
          this.#held[record.handle] = void 0;
          this.#free.push(record.handle);
        } else {
          this.#held.pop();
        }
        return;
      case "release":
        this.#released.pop();
        if (record.held.token !== void 0) {
          this.#tokens.set(record.held.token, record.handle);
        }
        this.#held[record.handle] = record.held;
        return;
      case "sent": {
        this.#nextToken = record.token;
        if (record.old !== null) {
          this.#tokens.delete(record.token);
          if (record.old !== void 0) {
            this.#tokens.set(record.old, record.handle);
          }
          const held = this.#held[record.handle];
          if (held !== void 0) {
            held.token = record.old;
          }
        }
        return;
      }
      case "freed":
        this.#released = this.#free.splice(this.#free.length - record.count);
        return;
      case "reset": {
        const old = record.old;
        for (const [token, handle] of old.tokens) {
          const held = this.#held[handle];
          if (held !== void 0) {
            held.token = token;
          }
        }
        this.#strings = old.strings;
        this.#nextString = old.nextString;
        this.#types = old.types;
        this.#typeKeys = old.typeKeys;
        this.#templates = old.templates;
        this.#noted = old.noted;
        this.#tokens = old.tokens;
        this.#nextToken = old.nextToken;
      }
    }
  }
  // ----------------------------------------------------------------------------- the metered build
  /**
   * @internal What a test reads of the tables, and nothing in the guarded build: `dump`, the tables
   * in a canonical form for a comparison of two sessions, in which `handler` names a handler; and
   * `clone`, a copy that shares nothing a later write changes, the tables and the journal whole,
   * as a copy of a session copies them.
   */
  static internals = false ? {
    dump(tables, handler) {
      const sorted = (map) => [...map].sort((left, right) => left[0] < right[0] ? -1 : left[0] > right[0] ? 1 : 0);
      return {
        strings: sorted(tables.#strings).map(([text, sent]) => [text, sent.id ?? null, sent.count, sent.pinned]),
        nextString: tables.#nextString,
        types: tables.#typeKeys,
        templates: sorted(tables.#templates),
        noted: tables.#noted,
        held: tables.#held.map((held) => held === void 0 ? null : [handler(held.handler), held.token ?? null]),
        free: tables.#free,
        released: tables.#released,
        tokens: sorted(tables.#tokens),
        nextToken: tables.#nextToken,
        marked: [...tables.#marked].sort((left, right) => left - right),
        below: [...tables.#below].sort((left, right) => left - right),
        comps: [...tables.#comps].sort((left, right) => left[0] - right[0]),
        deferred: [...tables.#deferred].sort((left, right) => left - right),
        journal: [tables.#records.length, tables.#settled]
      };
    },
    clone(tables) {
      wholeCopy();
      const copy = new _Journaled();
      copy.#strings = new Map(tables.#strings);
      copy.#nextString = tables.#nextString;
      copy.#types = new Map(tables.#types);
      copy.#typeKeys = [...tables.#typeKeys];
      copy.#templates = new Map(tables.#templates);
      copy.#noted = [...tables.#noted];
      copy.#held = tables.#held.map((held) => held === void 0 ? void 0 : { ...held });
      copy.#free = [...tables.#free];
      copy.#released = [...tables.#released];
      copy.#tokens = new Map(tables.#tokens);
      copy.#nextToken = tables.#nextToken;
      copy.#marked = new Set(tables.#marked);
      copy.#below = new Set(tables.#below);
      copy.#comps = new Map(tables.#comps);
      copy.#deferred = new Set(tables.#deferred);
      copy.#records = tables.#records.map(copiedRecord);
      copy.#settled = tables.#settled;
      return copy;
    }
  } : void 0;
};

// dist/src/session/tables.js
function push(heap, value) {
  let at = heap.length;
  heap.push(value);
  while (at > 0) {
    const parent = at - 1 >> 1;
    if (heap[parent] <= value) {
      break;
    }
    heap[at] = heap[parent];
    at = parent;
  }
  heap[at] = value;
}
function pop(heap) {
  const top = heap[0];
  const last = heap.pop();
  const length = heap.length;
  if (length > 0) {
    let at = 0;
    for (; ; ) {
      let child = 2 * at + 1;
      if (child >= length) {
        break;
      }
      if (child + 1 < length && heap[child + 1] < heap[child]) {
        child += 1;
      }
      if (heap[child] >= last) {
        break;
      }
      heap[at] = heap[child];
      at = child;
    }
    heap[at] = last;
  }
  return top;
}
var NodeRuns = class _NodeRuns {
  #free = /* @__PURE__ */ new Map();
  #nextFresh = 0;
  /** Takes a run of `length` ids and returns its first, or `undefined` when the ids are used up. */
  allocate(length) {
    if (length === 0) {
      return this.#nextFresh;
    }
    const heap = this.#free.get(length);
    if (heap !== void 0 && heap.length > 0) {
      const base2 = pop(heap);
      if (heap.length === 0) {
        this.#free.delete(length);
      }
      return base2;
    }
    const base = this.#nextFresh;
    if (base + length > 4294967295) {
      return void 0;
    }
    this.#nextFresh = base + length;
    return base;
  }
  /** Frees the run of `length` ids at `base`, which must have been allocated as that run. */
  release(base, length) {
    if (length === 0) {
      return;
    }
    let heap = this.#free.get(length);
    if (heap === void 0) {
      heap = [];
      this.#free.set(length, heap);
    }
    push(heap, base);
  }
  /** One more than the highest id ever allocated. */
  get nextFresh() {
    return this.#nextFresh;
  }
  /** Forgets every run, as a reset does. */
  clear() {
    this.#free = /* @__PURE__ */ new Map();
    this.#nextFresh = 0;
  }
  /** A copy that shares nothing with this one. */
  clone() {
    const copy = new _NodeRuns();
    copy.#nextFresh = this.#nextFresh;
    for (const [length, heap] of this.#free) {
      copy.#free.set(length, heap.slice());
    }
    return copy;
  }
  /** @internal What a dump reads of the runs, in the metered build: the free runs, as `[length, starts ascending]` in ascending length. */
  static internals = false ? {
    dump(runs) {
      return {
        nextFresh: runs.#nextFresh,
        free: [...runs.#free].sort((left, right) => left[0] - right[0]).map(([length, heap]) => [length, heap.slice().sort((a, b) => a - b)])
      };
    }
  } : void 0;
};

// dist/src/session/live.js
var ROOT = 0;
var OWN = -1;
var LEVEL2 = 524288;
var atOwn = (id) => id * 256;
var atLevel = (id, level) => id * 256 + level + 1;
var atOf = (id, level) => id * 256 + level + 1;
var atId = (at) => (at - (at & 255)) / 256;
var levelOf = (at) => (at & 255) - 1;
var isLevel = (at) => (at & 255) !== 0;
var CellKind = { arg: 0, prop: 1, state: 2, capture: 3, item: 4, index: 5, param: 6, level: 7 };
function cellRef(kind, id, index) {
  return (id * 65536 + index) * 8 + kind;
}
var cellKind = (cell) => cell % 8;
var cellId = (cell) => Math.floor(cell / 524288);
var cellIndex = (cell) => Math.floor(cell / 8) % 65536;
var FEW = 8;
function refsHave(refs2, at) {
  return Array.isArray(refs2) ? refs2.includes(at) : refs2.has(at);
}
function refsLeave(refs2, at) {
  if (Array.isArray(refs2)) {
    const found = refs2.indexOf(at);
    if (found >= 0) {
      refs2.splice(found, 1);
    }
  } else {
    refs2.delete(at);
  }
}
var NO_REFS = [];
var NO_WATCHERS = NO_REFS;
var NO_LEVELS = [];
var EMPTY_LEAF = { kind: "leaf", items: [] };
function joined(refs2, at) {
  if (!Array.isArray(refs2)) {
    refs2.add(at);
    return refs2;
  }
  if (refs2.includes(at)) {
    return refs2;
  }
  const count = refs2.length;
  if (count >= FEW) {
    const set = new Set(refs2);
    set.add(at);
    return set;
  }
  const own = new Array(count + 1);
  for (let index = 0; index < count; index += 1) {
    own[index] = refs2[index];
  }
  own[count] = at;
  return own;
}
var copyRefs = (refs2) => Array.isArray(refs2) ? refs2.length === 0 ? NO_REFS : refs2.slice() : new Set(refs2);
function newCell(value) {
  return { value, readers: NO_REFS };
}
var NO_ITEMS = [];
var NO_SOURCES = [];
var NO_ENTRIES = [];
var NO_COMP = { cells: [], inputs: [], verified: 0, overridden: false, captured: false, sources: [], around: 0 };
var ENTRY = 4294967295;
var PENDING = 4294967294;
var BODY = { id: -1, generation: -1, body: true, level: -1 };
var NO_LEVEL_CELLS = [];
var NO_LEVEL_EMITS = [];
var NO_LEVEL_PLAIN = [];
var NO_LEVEL_ALIASES = [];
var NO_LEVEL_STATE = [];
var NO_CARRIED = [];
var LevelW = class {
  /** The generation of the tree that may write the level in place. */
  generation;
  /** The computations whose environment takes entries from the level. */
  watchers;
  made;
  info;
  props;
  emits;
  plain;
  aliases;
  held;
  /** The `$env` entries of a construction whose props are evaluated whole (`setProps`); none for most. */
  carried = NO_CARRIED;
  /** Its first number among the slot's level cells: its captures, then one for each prop its component declares. */
  cells;
  /** Its first computation, counted from {@link LEVEL}. */
  comps;
  constructor(generation, watchers, made, info, props, emits, plain, aliases, held, cells, comps, carried = NO_CARRIED) {
    this.carried = carried;
    this.generation = generation;
    this.watchers = watchers;
    this.made = made;
    this.info = info;
    this.props = props;
    this.emits = emits;
    this.plain = plain;
    this.aliases = aliases;
    this.held = held;
    this.cells = cells;
    this.comps = comps;
  }
  get linked() {
    return this.info.linked;
  }
  get module() {
    return this.info.module;
  }
  get declaration() {
    return this.info.declaration;
  }
  get ns() {
    return this.info.ns;
  }
  get state() {
    return NO_LEVEL_STATE;
  }
  /** How many level cells it may use: its captures, then one for each prop its component declares. */
  get cellCount() {
    const made = this.made;
    return (made === void 0 ? 0 : made.captures.length) + this.info.props;
  }
};
var levelComps = (level) => level.plain.length + (level.held === void 0 ? 0 : 1);
function entryOf(instance2, hole) {
  if (instance2.holes[hole] !== ENTRY) {
    return void 0;
  }
  const entries = instance2.entries;
  for (let index = 0; index < entries.length; index += 1) {
    if (entries[index].hole === hole) {
      return index;
    }
  }
  return void 0;
}
var NEW_ID = 0;
var NEW_GENERATION = 0;
var NO_SLOT = -1;
var Pages = class _Pages {
  pages = [];
  /** The generation that may write each page in place. */
  owners = [];
  length = 0;
  fork() {
    const copy = new _Pages();
    copy.pages = this.pages.slice();
    copy.owners = this.owners.slice();
    copy.length = this.length;
    return copy;
  }
  get(index) {
    return index < this.length ? this.pages[index >> 8][index & 255] : void 0;
  }
  /** The page of `index`, to write. */
  page(index, generation) {
    const at = index >> 8;
    let page = this.pages[at];
    if (page === void 0) {
      page = [];
      this.pages[at] = page;
      this.owners[at] = generation;
    } else if (this.owners[at] !== generation) {
      page = page.slice();
      this.pages[at] = page;
      this.owners[at] = generation;
      pageCopy();
    }
    return page;
  }
  set(index, value, generation, fill2) {
    while (this.length <= index) {
      this.page(this.length, generation)[this.length & 255] = fill2;
      this.length += 1;
    }
    this.page(index, generation)[index & 255] = value;
  }
};
var generations = 0;
var cloneCell = (cell) => ({ value: cell.value, readers: copyRefs(cell.readers) });
var cloneMade = (made) => made.captures.length === 0 ? made : { ...made, captures: made.captures.map(([slot, cell]) => [slot, cloneCell(cell)]) };
var clonePlain = (plain) => plain.slice();
function cloneSlot(slot, generation) {
  const base = { generation, watchers: copyRefs(slot.watchers) };
  if (slot.levels !== void 0) {
    return { ...slot, ...base, levels: Array.isArray(slot.levels) ? slot.levels.slice() : slot.levels };
  }
  switch (slot.kind) {
    case "root":
      return { ...slot, ...base, args: slot.args.map(([index, cell]) => [index, cloneCell(cell)]) };
    case "row":
      return { ...slot, ...base, item: cloneCell(slot.item), index: cloneCell(slot.index) };
    case "realized":
      return { ...slot, ...base, args: slot.args.map(([index, cell]) => [index, cloneCell(cell)]) };
    default:
      return { ...slot, ...base };
  }
}
function copyOwn(slot, generation) {
  slot.ownGeneration = generation;
  if (slot.kind === "instance") {
    slot.made = cloneMade(slot.made);
    slot.plain = clonePlain(slot.plain);
    slot.holes = slot.holes.slice();
    if (slot.entries.length > 0) {
      slot.entries = slot.entries.slice();
    }
  } else {
    if (slot.made !== void 0) {
      slot.made = cloneMade(slot.made);
    }
    slot.props = slot.props.map(cloneCell);
    slot.state = slot.state.map(cloneCell);
    slot.emits = slot.emits.slice();
    slot.plain = clonePlain(slot.plain);
  }
  partCopy();
}
function cloneLevel(level, generation) {
  partCopy();
  return new LevelW(generation, copyRefs(level.watchers), level.made === void 0 ? void 0 : cloneMade(level.made), level.info, level.props.map(cloneCell), level.emits.slice(), clonePlain(level.plain), level.aliases, level.held, level.cells, level.comps, level.carried);
}
var Live = class _Live {
  #generation;
  #slots;
  /** How many times each slot id was removed. */
  #generations;
  #free;
  #freeShared;
  /** The instance that owns each node id. */
  #owners;
  #runs;
  #runsShared;
  /** The slot of each realized item, by the item's id. */
  #items;
  /** The item ids below the table's length that no item holds, ascending. */
  #itemsFree;
  #itemsFreeShared;
  liveNodes = 0;
  /** The rows of for blocks and the items of leaves: what `maxLiveItems` bounds. */
  liveItems = 0;
  /** The sequence number of the next batch. */
  sequence = 0;
  /** The slot whose computation is running. */
  running;
  /**
   * Whether a reserved slot was ever inserted in this tree or the trees it was forked from: until
   * one is, {@link buildInto} inserts with no lookup of its owner.
   */
  #reserving = false;
  constructor(from8) {
    generations += 1;
    this.#generation = generations;
    if (from8 === void 0) {
      this.#slots = new Pages();
      this.#generations = new Pages();
      this.#free = [];
      this.#freeShared = false;
      this.#owners = new Pages();
      this.#runs = new NodeRuns();
      this.#runsShared = false;
      this.#items = new Pages();
      this.#itemsFree = [];
      this.#itemsFreeShared = false;
      this.#slots.set(ROOT, {
        kind: "root",
        id: ROOT,
        generation: this.#generation,
        parent: void 0,
        ordinal: 0,
        watchers: NO_REFS,
        args: [],
        child: void 0
      }, this.#generation, void 0);
      this.#generations.set(ROOT, 0, this.#generation, 0);
      return;
    }
    this.#slots = from8.#slots.fork();
    this.#generations = from8.#generations.fork();
    this.#free = from8.#free;
    this.#freeShared = true;
    this.#owners = from8.#owners.fork();
    this.#runs = from8.#runs;
    this.#runsShared = true;
    this.#items = from8.#items.fork();
    this.#itemsFree = from8.#itemsFree;
    this.#itemsFreeShared = true;
    this.#kept = from8.#kept;
    this.#keptShared = true;
    this.liveNodes = from8.liveNodes;
    this.liveItems = from8.liveItems;
    this.sequence = from8.sequence;
    this.running = from8.running;
    this.#reserving = from8.#reserving;
  }
  #kept = new KeptStore();
  #keptShared = false;
  /**
   * The results kept across calls, with the revision of each root value of the environment, to
   * read: the store may be the last flushed tree's too, so the view has no member that writes.
   */
  get kept() {
    return this.#kept;
  }
  /** The kept results, to write: copied whole the first time a call writes them. */
  keptMut() {
    if (this.#keptShared) {
      this.#kept = new KeptStore(this.#kept);
      this.#keptShared = false;
      wholeCopy();
    }
    return this.#kept;
  }
  /** A tree that holds what this one holds and shares its pages. This one is not written again. */
  fork() {
    return new _Live(this);
  }
  /**
   * What the tree holds now, for a step of the call that may fail and be taken back: a fork, which
   * shares every page. This tree goes on under a new generation, so what it writes from here it
   * copies first, and the snapshot keeps what it was given.
   */
  snapshot() {
    const held = new _Live(this);
    generations += 1;
    this.#generation = generations;
    this.#freeShared = true;
    this.#itemsFreeShared = true;
    return held;
  }
  /**
   * Puts back what {@link snapshot} took, but for the node id runs and the kept results, which stay
   * as the step left them: the runs it took stay taken until the batch is written, and what it kept
   * is the call's.
   */
  restore(held) {
    this.#generation = held.#generation;
    this.#slots = held.#slots;
    this.#generations = held.#generations;
    this.#free = held.#free;
    this.#freeShared = true;
    this.#owners = held.#owners;
    this.#items = held.#items;
    this.#itemsFree = held.#itemsFree;
    this.#itemsFreeShared = true;
    this.liveNodes = held.liveNodes;
    this.liveItems = held.liveItems;
    this.sequence = held.sequence;
    this.running = held.running;
  }
  // ------------------------------------------------------------------------------------ reading
  get(id) {
    return this.#slots.get(id);
  }
  holds(id) {
    return this.#slots.get(id) !== void 0;
  }
  parentOf(id) {
    return this.#slots.get(id)?.parent;
  }
  /** How many slot ids the tree has given. */
  get size() {
    return this.#slots.length;
  }
  block(id) {
    const slot = id === void 0 ? void 0 : this.#slots.get(id);
    return slot?.kind === "block" ? slot : void 0;
  }
  instance(id) {
    const slot = id === void 0 ? void 0 : this.#slots.get(id);
    return slot?.kind === "instance" ? slot : void 0;
  }
  component(id) {
    const slot = id === void 0 ? void 0 : this.#slots.get(id);
    return slot?.kind === "component" ? slot : void 0;
  }
  row(id) {
    const slot = id === void 0 ? void 0 : this.#slots.get(id);
    return slot?.kind === "row" ? slot : void 0;
  }
  realized(id) {
    const slot = id === void 0 ? void 0 : this.#slots.get(id);
    return slot?.kind === "realized" ? slot : void 0;
  }
  // ----------------------------------------------------------------------------- realized items
  /** The slot of realized item `item`. */
  itemSlot(item) {
    const found = this.#items.get(item);
    return found === void 0 || found === NO_SLOT ? void 0 : found;
  }
  /** The realized items, in ascending id, each with its slot. */
  itemSlots() {
    const out = [];
    for (let item = 0; item < this.#items.length; item += 1) {
      const slot = this.#items.get(item);
      if (slot !== NO_SLOT) {
        out.push([item, slot]);
      }
    }
    return out;
  }
  /** The first realized item, in ascending id. */
  firstItem() {
    for (let item = 0; item < this.#items.length; item += 1) {
      const slot = this.#items.get(item);
      if (slot !== NO_SLOT) {
        return slot;
      }
    }
    return void 0;
  }
  /** The lowest item id that is not realized. */
  freeItem() {
    return this.#itemsFree[0] ?? this.#items.length;
  }
  #freeItems() {
    if (this.#itemsFreeShared) {
      this.#itemsFree = this.#itemsFree.slice();
      this.#itemsFreeShared = false;
      wholeCopy();
    }
    return this.#itemsFree;
  }
  holdItem(item, slot) {
    const known = this.#items.length;
    if (item < known) {
      const free2 = this.#freeItems();
      const at = free2.indexOf(item);
      if (at >= 0) {
        free2.splice(at, 1);
      }
    } else if (item > known) {
      const free2 = this.#freeItems();
      for (let id = known; id < item; id += 1) {
        free2.push(id);
      }
    }
    this.#items.set(item, slot, this.#generation, NO_SLOT);
  }
  /** Lets go of item id `item` when `slot` holds it. */
  letItem(item, slot) {
    if (this.itemSlot(item) !== slot) {
      return;
    }
    this.#items.set(item, NO_SLOT, this.#generation, NO_SLOT);
    const free2 = this.#freeItems();
    let at = 0;
    while (at < free2.length && free2[at] < item) {
      at += 1;
    }
    free2.splice(at, 0, item);
  }
  get root() {
    return this.#slots.get(ROOT);
  }
  made(id) {
    const slot = this.#slots.get(id);
    return slot?.kind === "instance" || slot?.kind === "component" ? slot.made : void 0;
  }
  generation(id) {
    return this.#generations.get(id) ?? 0;
  }
  scopeRef(id, body) {
    return { id, generation: this.generation(id), body, level: OWN };
  }
  /** The scope of a slot's own part or of one of its levels. */
  scopeRefAt(at, body) {
    const id = atId(at);
    return { id, generation: this.generation(id), body, level: levelOf(at) };
  }
  // ------------------------------------------------------------------------------------- levels
  /** The levels slot `id` holds, outermost first, as a list: for what is no step of a flush (a census, a reload, identity). */
  levels(id) {
    const levels = this.#slots.get(id)?.levels;
    return levels === void 0 ? NO_LEVELS : Array.isArray(levels) ? levels : [levels];
  }
  /** How many levels slot `id` holds. */
  levelCount(id) {
    const slot = this.#slots.get(id);
    return slot === void 0 ? 0 : levelCount(slot);
  }
  level(at) {
    const index = (at & 255) - 1;
    if (index < 0) {
      return void 0;
    }
    const levels = this.#slots.get((at - index - 1) / 256)?.levels;
    return levels === void 0 ? void 0 : Array.isArray(levels) ? levels[index] : index === 0 ? levels : void 0;
  }
  /** What the slot's parent sees of slot `id`: its outermost level, or its own part. */
  outer(id) {
    return this.#slots.get(id)?.levels === void 0 ? atOwn(id) : atLevel(id, 0);
  }
  /**
   * The place a walk upward goes to from `at`: from the own part to the innermost level, from a
   * level to the one outside it, and from the outermost level, or the own part of a slot with no
   * levels, to the slot's parent.
   */
  up(at) {
    const slot = this.#slots.get(atId(at));
    return slot === void 0 ? void 0 : upFrom(slot, at);
  }
  /** The place that holds position `position` of slot `id`: level `position` while there is one, and the own part otherwise. */
  position(id, position) {
    return position < this.levelCount(id) ? atLevel(id, position) : atOwn(id);
  }
  /** The component instance or the level `at` names. */
  componentAt(at) {
    if ((at & 255) !== 0) {
      return this.level(at);
    }
    const slot = this.#slots.get(at / 256);
    return slot?.kind === "component" ? slot : void 0;
  }
  /** The fragment a level or an own part was placed from. */
  madeAt(at) {
    return isLevel(at) ? this.level(at)?.made : this.made(atId(at));
  }
  /** The first computation index of `at`: 0 for an own part, and from {@link LEVEL} for a level. */
  compBase(at) {
    const level = this.level(at);
    return level === void 0 ? 0 : LEVEL2 + level.comps;
  }
  /** The held record of the position that holds `at`, a level or an own part. */
  heldCompAt(at) {
    if (isLevel(at)) {
      const level = this.level(at);
      return level?.held === void 0 ? void 0 : compRef(atId(at), LEVEL2 + level.comps + level.plain.length);
    }
    const id = atId(at);
    const slot = this.#slots.get(id);
    if (slot?.kind === "instance" && slot.held !== void 0) {
      return compRef(id, slot.plain.length + slot.entries.length);
    }
    if (slot?.kind === "component" && slot.held !== void 0) {
      return compRef(id, slot.plain.length);
    }
    return void 0;
  }
  /** What the position that holds `at` keeps of its leaf. */
  heldAt(at) {
    if (isLevel(at)) {
      return this.level(at)?.held;
    }
    const slot = this.#slots.get(atId(at));
    return slot?.kind === "instance" || slot?.kind === "component" ? slot.held : void 0;
  }
  /** What slot `id`'s outer position keeps of its leaf, when a construction is held there. */
  held(id) {
    return this.heldAt(this.outer(id));
  }
  /** Sets what the position that holds `at` keeps of its leaf. */
  setHeld(at, held) {
    if (isLevel(at)) {
      this.writableLevel(at).held = held;
      return;
    }
    const slot = this.writable(atId(at));
    if (slot.kind === "instance" || slot.kind === "component") {
      slot.held = held;
    }
  }
  /** The cell a read of prop `index` of `at` reads: an alias's source, or the prop's own cell. */
  propRef(at, index) {
    const component = this.componentAt(at);
    return component?.aliases[index] ?? this.propCellRef(at, index);
  }
  /** The cell prop `index` of `at` holds itself, whether or not the prop reads an alias. */
  propCellRef(at, index) {
    const level = this.level(at);
    if (level === void 0) {
      return cellRef(CellKind.prop, atId(at), index);
    }
    const captures = level.made === void 0 ? 0 : level.made.captures.length;
    return cellRef(CellKind.level, atId(at), level.cells + captures + index);
  }
  /** The cell of capture `index` of `at`. */
  captureRef(at, index) {
    const level = this.level(at);
    return level === void 0 ? cellRef(CellKind.capture, atId(at), index) : cellRef(CellKind.level, atId(at), level.cells + index);
  }
  alive(scope) {
    return this.#slots.get(scope.id) !== void 0 && this.generation(scope.id) === scope.generation;
  }
  /** The instance that owns node `node`. */
  owner(node) {
    const found = this.#owners.get(node);
    return found === void 0 || found === NO_SLOT ? void 0 : found;
  }
  /** Every slot id in use, ascending. */
  *ids() {
    for (let id = 0; id < this.#slots.length; id += 1) {
      if (this.#slots.get(id) !== void 0) {
        yield id;
      }
    }
  }
  /** @internal What the tree holds, for a test to compare two points; nothing in the guarded build. */
  static internals = false ? {
    dump(live) {
      const slots = [];
      for (const id of live.ids()) {
        slots.push(dumpSlot(live.#slots.get(id), live.generation(id)));
      }
      return {
        slots,
        liveNodes: live.liveNodes,
        liveItems: live.liveItems,
        sequence: live.sequence,
        runs: NodeRuns.internals.dump(live.#runs),
        free: [...live.#free],
        kept: KeptStore.internals.dump(live.#kept),
        items: live.itemSlots(),
        itemsFree: [...live.#itemsFree]
      };
    }
  } : void 0;
  // ------------------------------------------------------------------------------------ writing
  /**
   * The slot `id`, to write: the write barrier. A slot of an older generation is copied first,
   * and its page before it, so the trees this one was forked from keep theirs.
   */
  writable(id) {
    const slot = this.#slots.get(id);
    if (slot === void 0) {
      throw new Error("A slot of the live tree is gone.");
    }
    if (slot.generation === this.#generation) {
      return slot;
    }
    const copy = cloneSlot(slot, this.#generation);
    slotCopy();
    this.#slots.page(id, this.#generation)[id & 255] = copy;
    return copy;
  }
  writableBlock(id) {
    return this.writable(id);
  }
  writableRow(id) {
    return this.writable(id);
  }
  /** Template instance `id`, to write its own part: the own part's barrier, past the shell's. */
  writableInstance(id) {
    const found = this.#slots.get(id);
    if (found !== void 0 && found.generation === this.#generation && found.ownGeneration === this.#generation) {
      return found;
    }
    const slot = this.writable(id);
    if (slot.ownGeneration !== this.#generation) {
      copyOwn(slot, this.#generation);
    }
    return slot;
  }
  /** Component instance `id`, to write its own part: the own part's barrier, past the shell's. */
  writableComponent(id) {
    const slot = this.writable(id);
    if (slot.ownGeneration !== this.#generation) {
      copyOwn(slot, this.#generation);
    }
    return slot;
  }
  /** Level `at`, to write: the level's barrier, past the shell's. The slot's other levels and its own part are not copied. */
  writableLevel(at) {
    const index = (at & 255) - 1;
    const id = (at - index - 1) / 256;
    const found = this.#slots.get(id);
    if (found !== void 0 && found.generation === this.#generation) {
      const levels = found.levels;
      const level2 = Array.isArray(levels) ? levels[index] : index === 0 ? levels : void 0;
      if (level2 !== void 0 && level2.generation === this.#generation) {
        return level2;
      }
    }
    const slot = this.writable(id);
    const level = levelAt(slot, index);
    if (level === void 0) {
      throw new Error("A level of the live tree is gone.");
    }
    if (level.generation === this.#generation) {
      return level;
    }
    const copy = cloneLevel(level, this.#generation);
    if (Array.isArray(slot.levels)) {
      slot.levels[index] = copy;
    } else {
      slot.levels = copy;
    }
    return copy;
  }
  /** The component instance or the level `at` names, to write. */
  writableComponentAt(at) {
    return (at & 255) !== 0 ? this.writableLevel(at) : this.writableComponent(at / 256);
  }
  writableRealized(id) {
    return this.writable(id);
  }
  get writableRoot() {
    return this.writable(ROOT);
  }
  #freeList() {
    if (this.#freeShared) {
      this.#free = this.#free.slice();
      this.#freeShared = false;
      wholeCopy();
    }
    return this.#free;
  }
  /** The node id runs, to allocate from or release to. */
  get writableRuns() {
    if (this.#runsShared) {
      this.#runs = this.#runs.clone();
      this.#runsShared = false;
      wholeCopy();
    }
    return this.#runs;
  }
  /** Adds a slot under `parent`, and returns its id. */
  insert(parent, slot) {
    const free2 = this.#freeList();
    const id = free2.length > 0 ? free2.pop() : this.#slots.length;
    slot.id = id;
    slot.generation = this.#generation;
    if (slot.kind === "instance" || slot.kind === "component") {
      slot.ownGeneration = this.#generation;
    } else if (slot.kind === "reserved") {
      this.#reserving = true;
    }
    slot.parent = parent;
    this.#slots.set(id, slot, this.#generation, void 0);
    if (id >= this.#generations.length) {
      this.#generations.set(id, 0, this.#generation, 0);
    }
    return id;
  }
  /**
   * Makes `slot` the content of a position under `owner`: built into `owner` when it is a reserved
   * slot, as its own part (D10, *The slot a body makes*), and a new slot under it otherwise.
   */
  buildInto(owner, slot) {
    if (!this.#reserving || this.#slots.get(owner)?.kind !== "reserved") {
      return this.insert(owner, slot);
    }
    const shell = this.writable(owner);
    slot.id = owner;
    slot.generation = this.#generation;
    if (slot.kind === "instance" || slot.kind === "component") {
      slot.ownGeneration = this.#generation;
    }
    slot.parent = shell.parent;
    slot.ordinal = shell.ordinal;
    slot.watchers = shell.watchers;
    if (shell.levels !== void 0) {
      slot.levels = shell.levels;
    }
    this.#slots.page(owner, this.#generation)[owner & 255] = slot;
    return owner;
  }
  /**
   * Adds a level for `part`, a placement whose declaration declares `props` props, to reserved slot
   * `id`, after its other levels: its cells and computations are numbered after theirs.
   */
  addLevel(id, made, info) {
    const slot = this.writable(id);
    const count = levelCount(slot);
    const last = count === 0 ? void 0 : levelAt(slot, count - 1);
    const cells = last === void 0 ? 0 : last.cells + last.cellCount;
    const comps = last === void 0 ? 0 : last.comps + levelComps(last);
    const level = new LevelW(this.#generation, NO_REFS, made, info, NO_LEVEL_CELLS, NO_LEVEL_EMITS, NO_LEVEL_PLAIN, NO_LEVEL_ALIASES, void 0, cells, comps);
    if (slot.levels === void 0) {
      slot.levels = level;
    } else if (Array.isArray(slot.levels)) {
      slot.levels.push(level);
    } else {
      slot.levels = [slot.levels, level];
    }
    return atLevel(id, count);
  }
  /** Removes a slot, and returns what it held. Its id is free at once, with a new generation. */
  remove(id) {
    const slot = this.#slots.get(id);
    if (slot === void 0) {
      return void 0;
    }
    this.#slots.page(id, this.#generation)[id & 255] = void 0;
    this.#generations.set(id, this.generation(id) + 1, this.#generation, 0);
    this.#freeList().push(id);
    return slot;
  }
  /** Gives the `count` node ids from `base` to `instance`, or to none. */
  own(base, count, instance2) {
    for (let node = base; node < base + count; node += 1) {
      if (instance2 !== void 0) {
        this.#owners.set(node, instance2, this.#generation, NO_SLOT);
      } else if (node < this.#owners.length) {
        this.#owners.set(node, NO_SLOT, this.#generation, NO_SLOT);
      }
    }
  }
  // -------------------------------------------------------------------------------------- cells
  #cells(slot, kind) {
    return slot === void 0 ? void 0 : cellsOf(slot, kind);
  }
  cell(cell) {
    const kind = cellKind(cell);
    const slot = this.#slots.get(kind === CellKind.arg ? ROOT : cellId(cell));
    if (slot === void 0) {
      return void 0;
    }
    switch (kind) {
      case CellKind.arg:
        return slot.kind === "root" ? slot.args[cellIndex(cell)]?.[1] : void 0;
      case CellKind.capture:
        return (slot.kind === "instance" || slot.kind === "component" ? slot.made : void 0)?.captures[cellIndex(cell)]?.[1];
      case CellKind.item:
        return slot.kind === "row" ? slot.item : void 0;
      case CellKind.index:
        return slot.kind === "row" ? slot.index : void 0;
      case CellKind.param:
        return slot.kind === "realized" ? slot.args[cellIndex(cell)]?.[1] : void 0;
      case CellKind.level:
        return levelCellOf(slot, cellIndex(cell));
      default:
        return this.#cells(slot, kind)?.[cellIndex(cell)];
    }
  }
  /** The cell `cell` of a slot made writable, through the barrier of the part that holds it. */
  #cellW(cell) {
    const kind = cellKind(cell);
    const id = kind === CellKind.arg ? ROOT : cellId(cell);
    if (kind === CellKind.level) {
      const slot = this.#slots.get(id);
      const n = cellIndex(cell);
      const index = slot === void 0 ? -1 : levelCellIndex(slot, n);
      if (index < 0) {
        return void 0;
      }
      const level = this.writableLevel(atLevel(id, index));
      const at = n - level.cells;
      const captures = level.made === void 0 ? NO_CAPTURES : level.made.captures;
      return at < captures.length ? captures[at][1] : level.props[at - captures.length];
    }
    if (this.cell(cell) === void 0) {
      return void 0;
    }
    switch (kind) {
      case CellKind.prop:
      case CellKind.state:
        this.writableComponent(id);
        break;
      case CellKind.capture:
        if (this.#slots.get(id).kind === "instance") {
          this.writableInstance(id);
        } else {
          this.writableComponent(id);
        }
        break;
      default:
        this.writable(id);
    }
    return this.cell(cell);
  }
  /** Sets the value of a cell, whoever reads it. */
  setCell(cell, value) {
    const held = this.#cellW(cell);
    if (held !== void 0) {
      held.value = value;
    }
  }
  // ------------------------------------------------------------------------------- computations
  compOf(at) {
    const slot = this.#slots.get(compSlot(at));
    const index = compIndex(at);
    if (index >= LEVEL2) {
      const level = slot === void 0 ? void 0 : levelComp(slot, index - LEVEL2);
      if (level === void 0) {
        return void 0;
      }
      const local = index - LEVEL2 - level.comps;
      return local < level.plain.length ? level.plain[local].comp : level.held?.comp;
    }
    switch (slot?.kind) {
      case "block":
        return index === 0 ? slot.comp : slot.content.kind === "provide" ? slot.content.comps[index - 1] : void 0;
      case "instance": {
        const plain = slot.plain.length;
        if (index < plain) {
          return slot.plain[index].comp;
        }
        const entries = plain + slot.entries.length;
        return index < entries ? slot.entries[index - plain].comp : index === entries ? slot.held?.comp : void 0;
      }
      case "component":
        return index < slot.plain.length ? slot.plain[index].comp : index === slot.plain.length ? slot.held?.comp : void 0;
      case "realized":
        return index === 0 ? slot.comp : void 0;
      default:
        return void 0;
    }
  }
  #setComp(at, comp) {
    const id = compSlot(at);
    const index = compIndex(at);
    if (index >= LEVEL2) {
      const place2 = this.compPlace(at);
      if (!isLevel(place2)) {
        return;
      }
      const level = this.writableLevel(place2);
      const local = index - LEVEL2 - level.comps;
      const plain = level.plain[local];
      if (plain !== void 0) {
        level.plain[local] = { comp, values: plain.values };
      } else if (local === level.plain.length && level.held !== void 0) {
        const held = level.held;
        level.held = {
          comp,
          value: held.value,
          ctx: held.ctx,
          listed: held.listed,
          within: held.within,
          linked: held.linked,
          declaration: held.declaration
        };
      }
      return;
    }
    const found = this.#slots.get(id);
    const slot = found?.kind === "instance" ? this.writableInstance(id) : found?.kind === "component" ? this.writableComponent(id) : this.writable(id);
    if (slot.kind === "block") {
      if (index === 0) {
        slot.comp = comp;
      } else if (slot.content.kind === "provide") {
        const comps = slot.content.comps.slice();
        comps[index - 1] = comp;
        slot.content = { ...slot.content, comps };
      }
    } else if (slot.kind === "instance" || slot.kind === "component") {
      const plain = slot.plain[index];
      if (plain !== void 0) {
        slot.plain[index] = { comp, values: plain.values };
        return;
      }
      const at2 = index - slot.plain.length;
      const entries = slot.kind === "instance" ? slot.entries : NO_ENTRIES;
      if (at2 < entries.length) {
        const entry = entries[at2];
        entries[at2] = { hole: entry.hole, comp, value: entry.value, placed: entry.placed, listed: entry.listed, branches: entry.branches };
      } else if (at2 === entries.length && slot.held !== void 0) {
        const held = slot.held;
        slot.held = {
          comp,
          value: held.value,
          ctx: held.ctx,
          listed: held.listed,
          within: held.within,
          linked: held.linked,
          declaration: held.declaration
        };
      }
    } else if (slot.kind === "realized" && index === 0) {
      slot.comp = comp;
    }
  }
  /** The place that holds computation `at`: one of its slot's levels, or the own part. */
  compPlace(at) {
    const id = compSlot(at);
    const index = compIndex(at);
    if (index < LEVEL2) {
      return atOwn(id);
    }
    const levels = this.#slots.get(id)?.levels;
    if (levels === void 0) {
      return atOwn(id);
    }
    const n = index - LEVEL2;
    if (!Array.isArray(levels)) {
      const level = levels;
      return n >= level.comps && n < level.comps + levelComps(level) ? atLevel(id, 0) : atOwn(id);
    }
    for (let k = 0; k < levels.length; k += 1) {
      const level = levels[k];
      if (n >= level.comps && n < level.comps + levelComps(level)) {
        return atLevel(id, k);
      }
    }
    return atOwn(id);
  }
  /** The level whose computations hold `at`, an index from {@link LEVEL}, read in one lookup of its slot. */
  levelOfComp(at) {
    const slot = this.#slots.get(compSlot(at));
    if (slot === void 0) {
      return void 0;
    }
    const levels = slot.levels;
    if (levels === void 0) {
      return void 0;
    }
    const n = compIndex(at) - LEVEL2;
    if (!Array.isArray(levels)) {
      const level = levels;
      return n >= level.comps && n < level.comps + levelComps(level) ? level : void 0;
    }
    return levelComp(slot, n);
  }
  /**
   * How many items of the stream the content at a block position is: a block's, a held template
   * instance's one node, or a held component's body's. The levels of a slot add nothing: every
   * position of the slot holds what its own part holds.
   */
  lenOf(id) {
    const slot = id === void 0 ? void 0 : this.#slots.get(id);
    switch (slot?.kind) {
      case "block":
        return slot.len;
      case "instance":
        return 1;
      case "component":
        return this.lenOf(slot.body);
      default:
        return 0;
    }
  }
  /** Whether the content at a block position is a list whatever it holds, as the slot's parent reads it: position 0 of the slot. */
  listedOf(id) {
    return id === void 0 ? true : this.listedAt(id, 0);
  }
  /**
   * Whether position `position` of slot `id` is a list whatever it holds (D10, *Which position a
   * slot answers for*): position 0 is the slot's outer position, and position `k + 1` the body
   * position of level `k`. A level's position answers by the flag of its held record; the own
   * part's by a block's flag, or by its held record's.
   */
  listedAt(id, position) {
    const slot = this.#slots.get(id);
    const level = slot === void 0 ? void 0 : levelAt(slot, position);
    if (level !== void 0) {
      return level.held === void 0 || level.held.listed;
    }
    switch (slot?.kind) {
      case "block":
        return slot.listed;
      case "instance":
      case "component":
        return slot.held === void 0 || slot.held.listed;
      default:
        return true;
    }
  }
  /** How many items of the stream stream hole `hole` of `instance` holds: its value entry's item, or its block's. */
  holeLen(instance2, hole) {
    const entry = entryOf(instance2, hole);
    if (entry !== void 0) {
      return instance2.entries[entry].placed === void 0 ? 0 : 1;
    }
    return this.lenOf(instance2.holes[hole]);
  }
  /** Names `child` as the content of block position `parent`: the root's, a row's, a component's body, an if block's branch or a provide scope's body. */
  setChild(parent, child) {
    const slot = this.writable(parent);
    switch (slot.kind) {
      case "root":
        slot.child = child;
        return;
      case "row":
      case "component":
      case "realized":
        slot.body = child;
        return;
      case "block":
        if (slot.content.kind === "if" || slot.content.kind === "provide") {
          slot.content = { ...slot.content, body: child };
        }
        return;
      default:
        return;
    }
  }
  /** How many computations the levels of slot `id` hold, numbered from {@link LEVEL} (review RF56). */
  levelComputations(id) {
    const slot = this.#slots.get(id);
    const count = slot === void 0 ? 0 : levelCount(slot);
    const last = count === 0 ? void 0 : levelAt(slot, count - 1);
    return last === void 0 ? 0 : last.comps + levelComps(last);
  }
  /** How many computations the own part of slot `id` holds, numbered from 0. */
  computations(id) {
    const slot = this.#slots.get(id);
    switch (slot?.kind) {
      case "instance":
        return slot.plain.length + slot.entries.length + (slot.held === void 0 ? 0 : 1);
      case "component":
        return slot.plain.length + (slot.held === void 0 ? 0 : 1);
      case "block":
        return slot.content.kind === "provide" ? slot.content.comps.length + 1 : 1;
      case "realized":
        return 1;
      default:
        return 0;
    }
  }
  /** The watchers of a slot's own part or of a level. */
  watchersOf(source) {
    return isLevel(source) ? this.level(source)?.watchers : this.#slots.get(atId(source))?.watchers;
  }
  /** Makes `at` a watcher of `source`, or no more of one. */
  #watch(source, at, watching) {
    if (isLevel(source)) {
      if (this.level(source) === void 0) {
        return;
      }
      const level = this.writableLevel(source);
      if (watching) {
        level.watchers = joined(level.watchers, at);
      } else {
        refsLeave(level.watchers, at);
      }
      return;
    }
    if (this.#slots.get(atId(source)) === void 0) {
      return;
    }
    const slot = this.writable(atId(source));
    if (watching) {
      slot.watchers = joined(slot.watchers, at);
    } else {
      refsLeave(slot.watchers, at);
    }
  }
  /**
   * The slots and levels whose environment the computation `at` reads, nearest first, and how many
   * of them supply the overrides a handler or a fragment made there captures. A level stands where
   * its placement slot stood, between the own part and the slot's parent.
   */
  #sourcesOf(at) {
    const sources = [];
    let around = 0;
    let aroundOpen = true;
    let layersOpen = true;
    let whole = false;
    const first = this.#slots.get(compSlot(at));
    if (first === void 0) {
      return [sources, around];
    }
    const place2 = this.compPlace(at);
    const own = (isLevel(place2) || first.kind === "instance" || first.kind === "component") && this.heldCompAt(place2) !== at;
    let below = place2;
    let next = own ? place2 : this.up(place2);
    while (next !== void 0) {
      const pos = next;
      const id = atId(pos);
      const slot = this.#slots.get(id);
      if (slot === void 0) {
        break;
      }
      if (isLevel(pos)) {
        if (layersOpen) {
          sources.push(pos);
          if (aroundOpen) {
            if (whole || !levelBody(pos, below)) {
              around = sources.length;
            }
            aroundOpen = whole;
          }
        }
        below = pos;
        next = upFrom(slot, pos);
        continue;
      }
      if (slot.kind === "root") {
        sources.push(pos);
        break;
      }
      if (slot.kind === "realized") {
        if (aroundOpen) {
          whole = true;
        }
      } else if (layersOpen) {
        switch (slot.kind) {
          case "block":
            if (slot.content.kind === "provide" && slot.content.body === atId(below) && atId(below) !== id) {
              sources.push(pos);
              if (aroundOpen) {
                around = sources.length;
              }
            }
            break;
          case "instance":
            sources.push(pos);
            if (aroundOpen) {
              around = sources.length;
              aroundOpen = whole;
            }
            if (slot.made.isData) {
              layersOpen = false;
            }
            break;
          case "component":
            sources.push(pos);
            if (aroundOpen) {
              if (whole || slot.body !== atId(below) || atId(below) === id) {
                around = sources.length;
              }
              aroundOpen = whole;
            }
            break;
          default:
            break;
        }
      }
      below = pos;
      next = upFrom(slot, pos);
    }
    return [sources, around];
  }
  /**
   * Records what the computation `at` read: it leaves the cells it reads no more and joins those
   * it reads now, and watches the slots that supply its environment when it read any of it.
   */
  record(at, cells, inputs, overridden, captured, verified) {
    const old = this.compOf(at);
    if (old === void 0) {
      return;
    }
    for (const cell of old.cells) {
      if (!cells.includes(cell)) {
        const held = this.#cellW(cell);
        if (held !== void 0) {
          refsLeave(held.readers, at);
        }
      }
    }
    for (const cell of cells) {
      if (!old.cells.includes(cell)) {
        const held = this.#cellW(cell);
        if (held !== void 0) {
          held.readers = joined(held.readers, at);
        }
      }
    }
    let sources = NO_SOURCES;
    let around = 0;
    if (overridden || captured || inputs.length > 0) {
      [sources, around] = this.#sourcesOf(at);
    }
    const watched = old.sources;
    if (sources.length !== watched.length || sources.some((source, index) => source !== watched[index])) {
      for (const source of watched) {
        const watching = this.watchersOf(source);
        if (watching !== void 0 && refsHave(watching, at)) {
          this.#watch(source, at, false);
        }
      }
      for (const source of sources) {
        this.#watch(source, at, true);
      }
    }
    const nothing = cells.length === 0 && inputs.length === 0 && verified === 0 && !overridden && !captured && sources.length === 0;
    if (nothing && old === NO_COMP) {
      return;
    }
    this.#setComp(at, nothing ? NO_COMP : { cells, inputs, verified, overridden, captured, sources, around });
  }
  /** Marks the record of `at` as found to hold at revision `verified`. */
  verify(at, verified) {
    const comp = this.compOf(at);
    if (comp !== void 0 && comp.verified !== verified) {
      this.#setComp(at, { ...comp, verified });
    }
  }
  /** Takes a computation that is gone, whose record was `comp`, out of what it read. */
  forget(at, comp) {
    for (const cell of comp.cells) {
      const held = this.cell(cell);
      if (held !== void 0 && refsHave(held.readers, at)) {
        refsLeave(this.#cellW(cell).readers, at);
      }
    }
    for (const source of comp.sources) {
      const watching = this.watchersOf(source);
      if (watching !== void 0 && refsHave(watching, at)) {
        this.#watch(source, at, false);
      }
    }
  }
};
function upFrom(slot, at) {
  const levels = slot.levels;
  if (levels !== void 0) {
    const level = levelOf(at);
    if (level === OWN) {
      return atLevel(slot.id, Array.isArray(levels) ? levels.length - 1 : 0);
    }
    if (level > 0) {
      return at - 1;
    }
  }
  const parent = slot.parent;
  return parent === void 0 ? void 0 : atOwn(parent);
}
function levelCount(slot) {
  const levels = slot.levels;
  return levels === void 0 ? 0 : Array.isArray(levels) ? levels.length : 1;
}
function levelAt(slot, index) {
  const levels = slot.levels;
  return levels === void 0 ? void 0 : Array.isArray(levels) ? levels[index] : index === 0 ? levels : void 0;
}
function levelCellIndex(slot, n) {
  const levels = slot.levels;
  if (levels === void 0) {
    return -1;
  }
  if (!Array.isArray(levels)) {
    return n >= levels.cells && n < levels.cells + levels.cellCount ? 0 : -1;
  }
  for (let index = 0; index < levels.length; index += 1) {
    const level = levels[index];
    if (n >= level.cells && n < level.cells + level.cellCount) {
      return index;
    }
  }
  return -1;
}
function levelCell(slot, n) {
  const index = levelCellIndex(slot, n);
  return index < 0 ? void 0 : levelAt(slot, index);
}
function levelComp(slot, n) {
  const levels = slot.levels;
  if (levels === void 0) {
    return void 0;
  }
  if (!Array.isArray(levels)) {
    return n >= levels.comps && n < levels.comps + levelComps(levels) ? levels : void 0;
  }
  for (let index = 0; index < levels.length; index += 1) {
    const level = levels[index];
    if (n >= level.comps && n < level.comps + levelComps(level)) {
      return level;
    }
  }
  return void 0;
}
var NO_CAPTURES = [];
function levelCellOf(slot, n) {
  const level = levelCell(slot, n);
  if (level === void 0) {
    return void 0;
  }
  const at = n - level.cells;
  const captures = level.made === void 0 ? NO_CAPTURES : level.made.captures;
  return at < captures.length ? captures[at][1] : level.props[at - captures.length];
}
function bodyOf(body, below, id) {
  return body === atId(below) && atId(below) !== id;
}
function levelBody(at, below) {
  if (atId(below) !== atId(at)) {
    return false;
  }
  const level = levelOf(below);
  return level === OWN || level > levelOf(at);
}
function cellsOf(slot, kind) {
  if (slot.kind !== "component") {
    return void 0;
  }
  return kind === CellKind.prop ? slot.props : kind === CellKind.state ? slot.state : void 0;
}
function scopeAt(live, id) {
  for (let at = id; at !== void 0; ) {
    const slot = live.get(at);
    if (slot === void 0) {
      break;
    }
    switch (slot.kind) {
      case "row":
      case "component":
      case "realized":
        return live.scopeRef(at, true);
      case "instance":
        return live.scopeRef(at, false);
      case "root":
        return live.scopeRef(ROOT, true);
      default:
        break;
    }
    const levels = slot.levels;
    if (levels !== void 0) {
      return live.scopeRefAt(atLevel(at, Array.isArray(levels) ? levels.length - 1 : 0), true);
    }
    at = slot.parent;
  }
  return live.scopeRef(ROOT, true);
}
function creatorAt(live, at, made) {
  const creator = made.creator;
  if (creator !== BODY) {
    return creator;
  }
  const above = live.up(at);
  return above === void 0 ? void 0 : live.scopeRefAt(above, true);
}
function sameScope(left, right) {
  return left === right || left !== void 0 && right !== void 0 && left.id === right.id && left.generation === right.generation && left.body === right.body && left.level === right.level;
}
function depthOf(live, id, kind) {
  let depth = 0;
  for (let at = id; at !== void 0; ) {
    const slot = live.get(at);
    if (slot === void 0) {
      break;
    }
    if (slot.kind === kind) {
      depth += 1;
    }
    if (kind === "component") {
      depth += levelCount(slot);
    }
    at = slot.parent;
  }
  return depth;
}
function environmentOf(live, child, own) {
  return environmentUnder(live, own ? child : live.up(child), child);
}
function environmentUnder(live, start2, child) {
  let layers;
  let whole;
  let below = child;
  let at = start2;
  while (at !== void 0) {
    const pos = at;
    const id = atId(pos);
    const slot = live.get(id);
    if (slot === void 0) {
      break;
    }
    if (isLevel(pos)) {
      const level = live.level(pos);
      if (level !== void 0) {
        if (levelBody(pos, below) && level.carried.length > 0) {
          (layers ??= []).push(level.carried);
        }
        if (level.made !== void 0 && level.made.stamps.length > 0) {
          (layers ??= []).push(level.made.stamps);
        }
      }
      below = pos;
      at = upFrom(slot, pos);
      continue;
    }
    if (slot.kind === "block") {
      const content = slot.content;
      if (content.kind === "provide" && bodyOf(content.body, below, id)) {
        for (let index = content.entries.length - 1; index >= 0; index -= 1) {
          if (content.entries[index].length > 0) {
            (layers ??= []).push(content.entries[index]);
          }
        }
      }
    } else if (slot.kind === "instance") {
      if (slot.made.stamps.length > 0) {
        (layers ??= []).push(slot.made.stamps);
      }
      if (slot.made.isData) {
        whole = slot.made.environment;
        break;
      }
    } else if (slot.kind === "component") {
      if (bodyOf(slot.body, below, id) && slot.carried.length > 0) {
        (layers ??= []).push(slot.carried);
      }
      if (slot.made !== void 0 && slot.made.stamps.length > 0) {
        (layers ??= []).push(slot.made.stamps);
      }
    }
    below = pos;
    at = upFrom(slot, pos);
  }
  if (layers === void 0) {
    return whole === void 0 || whole.length === 0 ? EMPTY : [...whole];
  }
  const entries = whole === void 0 ? [] : [...whole];
  for (let index = layers.length - 1; index >= 0; index -= 1) {
    entries.push(...layers[index]);
  }
  return entries;
}
function aroundOf(live, child, own) {
  return aroundUnder(live, own ? child : live.up(child), child);
}
function aroundUnder(live, start2, child) {
  const layers = [];
  let base;
  let item;
  let below = child;
  let at = start2;
  scan: while (at !== void 0) {
    const pos = at;
    const id = atId(pos);
    const slot = live.get(id);
    if (slot === void 0) {
      break;
    }
    if (isLevel(pos)) {
      if (!levelBody(pos, below)) {
        base = live.level(pos)?.made?.around;
      }
      break;
    }
    switch (slot.kind) {
      case "block": {
        const content = slot.content;
        if (content.kind === "provide" && bodyOf(content.body, below, id)) {
          for (let index = content.entries.length - 1; index >= 0; index -= 1) {
            layers.push(content.entries[index]);
          }
        }
        break;
      }
      case "instance":
        base = slot.made.around;
        break scan;
      case "component":
        if (!bodyOf(slot.body, below, id)) {
          base = slot.made?.around;
        }
        break scan;
      case "realized":
        item = id;
        break scan;
      case "root":
        break scan;
      default:
        break;
    }
    below = pos;
    at = upFrom(slot, pos);
  }
  if (item !== void 0) {
    base = environmentOf(live, live.outer(item), false);
  }
  if (layers.length === 0) {
    return base ?? EMPTY;
  }
  const entries = base === void 0 ? [] : [...base];
  for (let index = layers.length - 1; index >= 0; index -= 1) {
    entries.push(...layers[index]);
  }
  return entries;
}
var EMPTY = [];

// dist/src/session/meter.js
var SiteKind = { template: 0, hole: 1, node: 2, component: 3, function: 4, value: 5 };
var NO_SITE = { module: 0, kind: SiteKind.value, index: 0, hole: 0 };
function site(module, kind, index) {
  return { module, kind, index, hole: 0 };
}
function holeSite(module, template, hole) {
  return { module, kind: SiteKind.hole, index: template, hole };
}
var Meter = class {
  #limit;
  #left;
  /** The counts by site; `undefined` in the guarded build, which has no such table. */
  #counts;
  /** The site of the computation running: where a loop iteration outside any function is counted. */
  #site = NO_SITE;
  constructor(maxFuel) {
    this.#limit = maxFuel;
    this.#left = maxFuel;
    this.#counts = false ? /* @__PURE__ */ new Map() : void 0;
  }
  /** Starts a call: its whole fuel, under `maxFuel`. The counts by site stay until they are taken. */
  begin(maxFuel) {
    this.#limit = maxFuel;
    this.#left = maxFuel;
    this.#site = NO_SITE;
  }
  /** The counts by site as they are now, for a call that may fail; `undefined` in the guarded build. */
  saveCounts() {
    if (true) {
      return void 0;
    }
    const saved = /* @__PURE__ */ new Map();
    for (const [key, held] of this.#counts) {
      saved.set(key, { ...held });
    }
    return saved;
  }
  /** Puts back the counts {@link saveCounts} gave: a call that failed counted nothing. */
  restoreCounts(saved) {
    if (false) {
      const counts = this.#counts;
      counts.clear();
      for (const [key, held] of saved) {
        counts.set(key, held);
      }
    }
  }
  /** Forgets the counts by site. */
  clearCounts() {
    this.#counts?.clear();
  }
  /** Makes `at` the site of the computation running, and returns the one it replaces. */
  enter(at) {
    const outer = this.#site;
    this.#site = at;
    return outer;
  }
  get site() {
    return this.#site;
  }
  /** The fuel the call has spent. A charge that was refused is not counted. */
  get spent() {
    return this.#limit - this.#left;
  }
  #spend(units) {
    if (units > this.#left) {
      this.#left = 0;
      failLimit({ name: "maxFuel", value: this.#limit }, `The call ran out of fuel: it made more than the ${this.#limit} costed events maxFuel allows.`);
    }
    this.#left -= units;
  }
  instantiation(at) {
    this.#spend(1);
    if (false) {
      count(this.#counts, at, MeterEvent.instantiation);
    }
  }
  holeRun(at) {
    this.#spend(1);
    if (false) {
      count(this.#counts, at, MeterEvent.holeRun);
    }
  }
  derivedRun(at) {
    this.#spend(1);
    if (false) {
      count(this.#counts, at, MeterEvent.derivedRun);
    }
  }
  component(at) {
    this.#spend(1);
    if (false) {
      count(this.#counts, at, MeterEvent.component);
    }
  }
  call(at) {
    this.#spend(1);
    if (false) {
      count(this.#counts, at, MeterEvent.call);
    }
  }
  iteration(at) {
    this.#spend(1);
    if (false) {
      count(this.#counts, at, MeterEvent.iteration);
    }
  }
  /** A key matched: `units` of fuel, and one event. */
  key(at, units) {
    this.#spend(units);
    if (false) {
      count(this.#counts, at, MeterEvent.key);
    }
  }
  handlerRun(at) {
    this.#spend(1);
    if (false) {
      count(this.#counts, at, MeterEvent.handlerRun);
    }
  }
  /**
   * The report of a call that returned, which wrote a batch of `ops` ops and `cells` cells. Sites
   * are sorted by module in link order, then kind, index, hole and name; a site of a declaration
   * is named and sorts by its name. The guarded build reports nothing.
   */
  report(names, ops, cells) {
    return false ? reportOf(this.#counts, names, ops, cells) : void 0;
  }
};
function compareCodePoints(left, right) {
  const length = Math.min(left.length, right.length);
  for (let index = 0; index < length; index += 1) {
    const a = left.charCodeAt(index);
    const b = right.charCodeAt(index);
    if (a !== b) {
      const high = (unit) => unit >= 55296 && unit <= 57343 ? unit + 8192 : unit >= 57344 ? unit - 2048 : unit;
      return high(a) - high(b);
    }
  }
  return left.length - right.length;
}

// dist/src/session/static-reads.js
var INEXACT = /* @__PURE__ */ Symbol("inexact");
var TEXT_TYPES = {
  boolean: "boolean",
  float64: "number",
  int: "number",
  int32: "number",
  int64: "number"
};
var hasOwn = Object.prototype.hasOwnProperty;
function exactRead(linked, node) {
  return derive2(linked, node, MAX_EXACT_DEPTH);
}
function exactCondition(linked, node) {
  const image = linked.module.artifact;
  if (node === NX_IR_NONE || node >= image.entryCount("nodes")) {
    return void 0;
  }
  const entry = image.entry("nodes", node);
  if (entry[0] !== nodeKinds.if) {
    return void 0;
  }
  const read = derive2(linked, entry[1], MAX_EXACT_DEPTH);
  if (read === void 0) {
    return void 0;
  }
  return { read, then: entry[2], otherwise: entry[3] === NX_IR_NONE ? void 0 : entry[3] };
}
var MAX_EXACT_DEPTH = 32;
function derive2(linked, node, depth) {
  const image = linked.module.artifact;
  if (depth === 0 || node === NX_IR_NONE || node >= image.entryCount("nodes")) {
    return void 0;
  }
  const entry = image.entry("nodes", node);
  switch (entry[0]) {
    case nodeKinds.bool: {
      const value = entry[1] !== 0;
      return { slots: [], depth: 1, run: () => value };
    }
    case nodeKinds.string: {
      const value = image.string(entry[1]);
      return { slots: [], depth: 1, run: () => value };
    }
    case nodeKinds.number: {
      const value = constant(linked, entry[1]);
      return value === void 0 ? void 0 : { slots: [], depth: 1, run: () => value };
    }
    case nodeKinds.slot: {
      const slot = entry[1];
      return {
        slots: [slot],
        depth: 1,
        run: (frame) => {
          const value = frame[slot];
          return value === void 0 ? INEXACT : value;
        }
      };
    }
    case nodeKinds.member: {
      const base = derive2(linked, entry[1], depth - 1);
      if (base === void 0) {
        return void 0;
      }
      const name = image.string(entry[2]);
      const read = base.run;
      return {
        slots: base.slots,
        depth: base.depth + 1,
        run: (frame) => {
          const value = read(frame);
          if (typeof value !== "object" || value === null || Array.isArray(value) || value instanceof NxFragment || !hasOwn.call(value, name)) {
            return INEXACT;
          }
          const record = value;
          return record.$type === contentTypeName ? INEXACT : record[name];
        }
      };
    }
    case nodeKinds.text: {
      const operand = derive2(linked, entry[1], depth - 1);
      const carried = TEXT_TYPES[image.string(entry[2])];
      if (operand === void 0 || carried === void 0) {
        return void 0;
      }
      const read = operand.run;
      return {
        slots: operand.slots,
        depth: operand.depth + 1,
        run: (frame) => {
          const value = read(frame);
          return typeof value === carried ? String(value) : INEXACT;
        }
      };
    }
    case nodeKinds.unary: {
      const operand = derive2(linked, entry[2], depth - 1);
      if (operand === void 0) {
        return void 0;
      }
      const read = operand.run;
      switch (unaryOperators[entry[1]]) {
        case "neg":
          return {
            slots: operand.slots,
            depth: operand.depth + 1,
            run: (frame) => {
              const value = read(frame);
              return typeof value === "number" ? -value : INEXACT;
            }
          };
        case "not":
          return {
            slots: operand.slots,
            depth: operand.depth + 1,
            run: (frame) => {
              const value = read(frame);
              return typeof value === "boolean" ? !value : INEXACT;
            }
          };
        default:
          return void 0;
      }
    }
    case nodeKinds.binary: {
      const operator = binaryOperators[entry[1]];
      const combine = operator === void 0 ? void 0 : BINARY[operator];
      if (combine === void 0) {
        return void 0;
      }
      const left = derive2(linked, entry[2], depth - 1);
      const right = left === void 0 ? void 0 : derive2(linked, entry[3], depth - 1);
      if (left === void 0 || right === void 0) {
        return void 0;
      }
      const readLeft = left.run;
      const readRight = right.run;
      return {
        slots: [.../* @__PURE__ */ new Set([...left.slots, ...right.slots])].sort((one, other) => one - other),
        depth: Math.max(left.depth, right.depth) + 1,
        run: (frame) => {
          const lhs = readLeft(frame);
          if (lhs === INEXACT) {
            return INEXACT;
          }
          const rhs = readRight(frame);
          return rhs === INEXACT ? INEXACT : combine(lhs, rhs);
        }
      };
    }
    default:
      return void 0;
  }
}
function numeric(combine) {
  return (lhs, rhs) => typeof lhs === "number" && typeof rhs === "number" ? combine(lhs, rhs) : INEXACT;
}
function equality(equal) {
  return (lhs, rhs) => {
    const type = typeof lhs;
    if (type !== typeof rhs || type !== "string" && type !== "number" && type !== "boolean") {
      return INEXACT;
    }
    return lhs === rhs === equal;
  };
}
var BINARY = {
  add: numeric((lhs, rhs) => lhs + rhs),
  sub: numeric((lhs, rhs) => lhs - rhs),
  mul: numeric((lhs, rhs) => lhs * rhs),
  lt: numeric((lhs, rhs) => lhs < rhs),
  le: numeric((lhs, rhs) => lhs <= rhs),
  gt: numeric((lhs, rhs) => lhs > rhs),
  ge: numeric((lhs, rhs) => lhs >= rhs),
  eq: equality(true),
  ne: equality(false)
};
function constant(linked, index) {
  const image = linked.module.artifact;
  if (index >= image.entryCount("constants")) {
    return void 0;
  }
  const entry = image.entry("constants", index);
  switch (entry[0]) {
    case constantKinds.int:
      return (entry[2] | 0) * 4294967296 + entry[1];
    case constantKinds.float:
      float64Cells[littleEndian ? 0 : 1] = entry[1];
      float64Cells[littleEndian ? 1 : 0] = entry[2];
      return float64View[0];
    default:
      return void 0;
  }
}

// dist/src/session/engine.js
var TEMPLATES = "nx-ir-templates";
var SCALAR = 1;
var ALIAS = 2;
var shortcutCheck = false ? {
  /** Whether each value made with no run is made again by the run and compared. */
  on: false,
  /** Held fragments and exact props compared. */
  fragments: 0,
  props: 0,
  /** Exact props whose value normalizing to the prop's type made another value than the one read. */
  propsNormalized: 0,
  /** Held fragments made while kept results stood: of markup under `$env` entries, forgetting them, of data. */
  kept: 0,
  keptPlaced: 0,
  keptForgot: 0,
  keptData: 0
} : void 0;
var differenceOf = false ? function differenceOf2(a, b, path) {
  if (Object.is(a, b)) {
    return void 0;
  }
  if (typeof a !== "object" || typeof b !== "object" || a === null || b === null) {
    return path;
  }
  if (Array.isArray(a) || Array.isArray(b)) {
    if (!Array.isArray(a) || !Array.isArray(b) || a.length !== b.length) {
      return `${path}.length`;
    }
    for (let index = 0; index < a.length; index += 1) {
      const found = differenceOf2(a[index], b[index], `${path}[${index}]`);
      if (found !== void 0) {
        return found;
      }
    }
    return void 0;
  }
  if (Object.getPrototypeOf(a) !== Object.getPrototypeOf(b)) {
    return `${path} (kind)`;
  }
  const keys = /* @__PURE__ */ new Set([...Object.keys(a), ...Object.keys(b)]);
  for (const key of keys) {
    const found = differenceOf2(a[key], b[key], `${path}.${key}`);
    if (found !== void 0) {
      return found;
    }
  }
  return void 0;
} : void 0;
var NAMESPACES = Object.keys(Namespace).length;
var NO_READS = { cells: [], inputs: [], overridden: false, captured: false };
var NO_ORIGINS = [];
function internal(message) {
  return fail(TEMPLATES, message);
}
var Class = {
  /** Ordinary evaluation. */
  plain: 0,
  /** A construction that yields a fragment. */
  lazy: 1,
  /** The expression of a value or items hole on a stream node: one hole run at the hole's site. */
  hole: 2,
  /** A nested block position: one hole run at the node's own site. */
  block: 3
};
function onlyHole(parts) {
  const only = parts.parts.length === 1 ? parts.parts[0] : void 0;
  return only !== void 0 && "hole" in only ? only.hole : void 0;
}
function propertiesOf(image, node) {
  const entry = image.entry("nodes", node);
  let at;
  switch (entry[0]) {
    case nodeKinds.element:
    case nodeKinds.record:
    case nodeKinds.component:
      at = 3;
      break;
    case nodeKinds.unionCase:
      at = 4;
      break;
    default:
      return void 0;
  }
  const count = entry[at];
  const properties = [];
  for (let index = 0; index < count; index += 1) {
    const name = image.string(entry[at + 1 + 2 * index]);
    properties.push([name === "$spread" ? void 0 : name, entry[at + 2 + 2 * index]]);
  }
  return { properties, content: entry[at + 1 + 2 * count] };
}
function constructed(linked, node) {
  const image = linked.module.artifact;
  const entry = image.entry("nodes", node);
  const kind = entry[0];
  if (kind !== nodeKinds.record && kind !== nodeKinds.unionCase && kind !== nodeKinds.component) {
    return void 0;
  }
  let found;
  try {
    found = resolveReference(linked, entry[1], image.string(entry[2]));
  } catch {
    return void 0;
  }
  const declared = found.declaration.kind;
  if (kind === nodeKinds.record && declared.tag === "record") {
    return { ...found, fields: declared.fields, props: false };
  }
  if (kind === nodeKinds.component && declared.tag === "component") {
    return { ...found, fields: declared.props, props: true };
  }
  if (kind === nodeKinds.unionCase && declared.tag === "union") {
    const name = image.string(entry[3]);
    const unionCase = declared.cases.find((candidate) => candidate.name === name);
    return unionCase === void 0 ? void 0 : { ...found, fields: unionCase.fields, props: false };
  }
  return void 0;
}
function firstHole(source, ir) {
  switch (source.kind) {
    case "hole":
    case "spreadField":
      return source.hole;
    case "component":
    case "inlineRecord":
      return ir.nodes[source.tnode]?.holeStart ?? 4294967295;
    case "merged":
      return source.sources.reduce((least, each) => Math.min(least, firstHole(each, ir)), 4294967295);
    case "static":
      return 4294967295;
  }
}
function streamInfo(linked, schema, ir, template) {
  const image = linked.module.artifact;
  const broken = () => internal(`Module '${linked.module.identity}': a derived template names a node out of range`);
  const nodes = [];
  const childNs = [];
  let addressable = 0;
  const offsets = [];
  for (const tnode of template.tnodes) {
    nodes.push((ir.nodes[tnode.irTnode] ?? broken()).node);
    const type = schema.get(tnode.type);
    const around = tnode.parent === void 0 ? template.ns : childNs[tnode.parent] ?? broken();
    childNs.push(type.kind !== TypeKind.element ? around : type.ns === Namespace.svg && type.name === "foreignObject" ? Namespace.html : type.ns);
    if (tnode.addressable) {
      offsets.push(addressable);
      addressable += 1;
    } else {
      offsets.push(void 0);
    }
  }
  const lists = /* @__PURE__ */ new Map();
  const listed = (tnode, field) => {
    const key = `${tnode},${field}`;
    let found = lists.get(key);
    if (found === void 0) {
      found = [];
      lists.set(key, found);
    }
    return found;
  };
  template.tnodes.forEach((tnode, index) => {
    for (const [field, position] of tnode.statics) {
      if (position !== void 0) {
        listed(index, field).push([position, void 0]);
      }
    }
    if (tnode.parent !== void 0 && tnode.field !== void 0 && tnode.position !== void 0) {
      listed(tnode.parent, tnode.field).push([tnode.position, void 0]);
    }
  });
  template.holes.forEach((hole, index) => {
    if (hole.position !== void 0) {
      listed(hole.tnode, hole.field).push([hole.position, index]);
    }
  });
  for (const entries of lists.values()) {
    entries.sort((left, right) => left[0] - right[0]);
  }
  const plain = [];
  const groups = /* @__PURE__ */ new Map();
  const holes = [];
  for (const hole of template.holes) {
    const tnode = template.tnodes[hole.tnode] ?? broken();
    const construction = nodes[hole.tnode];
    const type = schema.get(tnode.type);
    const field = type.fields[hole.field] ?? broken();
    const made = constructed(linked, construction);
    const at = made?.fields.findIndex((declared2) => declared2.name === field.name) ?? -1;
    const declared = made === void 0 || at < 0 ? void 0 : { ...made, field: at };
    let src;
    let scalar = false;
    const source = hole.source;
    if (source.kind === "hole") {
      const found = ir.holes[source.hole] ?? broken();
      if (found.kind === IrHoleKind.default) {
        plain.push({
          kind: "default",
          hole: source.hole,
          node: found.node === NX_IR_NONE ? void 0 : found.node,
          field: declared ?? broken(),
          construction
        });
        src = { kind: "plain", plain: plain.length - 1, at: 0 };
      } else {
        scalar = (found.extra & SCALAR) !== 0 && (found.kind === IrHoleKind.value || found.kind === IrHoleKind.items) && found.node !== NX_IR_NONE;
        src = { kind: "block", hole: source.hole, node: found.node };
      }
    } else if (source.kind === "component") {
      src = { kind: "component", tnode: source.tnode, node: (ir.nodes[source.tnode] ?? broken()).node };
    } else if (source.kind === "inlineRecord") {
      src = { kind: "inline", node: (ir.nodes[source.tnode] ?? broken()).node };
    } else {
      const properties = (propertiesOf(image, construction) ?? broken()).properties;
      let group = groups.get(hole.tnode);
      if (group === void 0) {
        plain.push({
          kind: "group",
          hole: firstHole(source, ir),
          entries: properties.filter(([name]) => name === void 0).map(([, node]) => [void 0, node]),
          fields: []
        });
        group = plain.length - 1;
        groups.set(hole.tnode, group);
      }
      const sources = source.kind === "merged" ? source.sources : [source];
      let conditional;
      for (const each of sources) {
        if (each.kind === "hole" && ir.holes[each.hole]?.kind === IrHoleKind.default) {
          const node = ir.holes[each.hole].node;
          conditional = { hole: each.hole, node: node === NX_IR_NONE ? void 0 : node };
          break;
        }
      }
      const info = plain[group];
      if (info.kind !== "group") {
        return broken();
      }
      const index = info.fields.length;
      info.fields.push({ name: field.name, field: declared, default: conditional });
      const merged = [];
      for (const [name, node] of properties) {
        if (name === void 0) {
          merged.push([void 0, node]);
        } else if (name === field.name) {
          merged.push([index, node]);
        } else {
          const known = info.entries.find(([target, held]) => target !== void 0 && held === node);
          if (known !== void 0) {
            merged.push(known);
          }
        }
      }
      info.entries = merged;
      src = { kind: "plain", plain: group, at: index };
    }
    holes.push({
      hint: field.declared,
      wraps: type.kind === TypeKind.element && field.content,
      layout: hole.position !== void 0 && hole.kind === StreamHoleKind.items,
      list: hole.position !== void 0 && hole.kind === StreamHoleKind.items ? listOf(lists, hole.tnode, hole.field, hole.position) : void 0,
      field: declared,
      src,
      scalar
    });
  }
  const first = template.holes.map((hole) => firstHole(hole.source, ir));
  const order = first.map((_, index) => index).sort((left, right) => first[left] - first[right]);
  return { template, childNs, offsets, holes, plain, order, first, addressable };
}
function listOf(lists, tnode, field, position) {
  const found = lists.get(`${tnode},${field}`);
  const at = found?.findIndex(([held]) => held === position) ?? -1;
  return found === void 0 || at < 0 ? void 0 : { entries: found.map(([, entry]) => entry), at };
}
function componentSources(source, out) {
  if (source.kind === "component") {
    out.push(source.tnode);
  } else if (source.kind === "merged") {
    for (const each of source.sources) {
      componentSources(each, out);
    }
  }
}
function streamKey(module, template, tnode, ns) {
  return `${module},${template},${tnode},${ns}`;
}
function register(streams, linked, schema, module, template, ns, ir, derived, tnode) {
  const root = derived.root;
  if (root.kind === "template") {
    const components = [];
    for (const hole of root.template.holes) {
      componentSources(hole.source, components);
    }
    for (const component of components) {
      streams.set(streamKey(module, template, component, ns), "component");
    }
    streams.set(streamKey(module, template, tnode, ns), streamInfo(linked, schema, ir, root.template));
  } else if (root.kind === "componentBody") {
    streams.set(streamKey(module, template, tnode, ns), "component");
  }
  for (const [at, content] of derived.content) {
    register(streams, linked, schema, module, template, ns, ir, content, at);
  }
}
function holdsNoCapture(linked, ty) {
  switch (ty.kind) {
    case "primitive":
      return ty.name !== "object";
    case "constrained":
      return true;
    case "seq":
      return holdsNoCapture(linked, ty.item);
    case "nominal":
      try {
        const kind = resolveReference(linked, ty.slot, ty.name).declaration.kind;
        return kind.tag === "union" && kind.bases.length === 0 && kind.cases.every((entry) => entry.isConstant);
      } catch {
        return false;
      }
    default:
      return false;
  }
}
function capturesAround(linked, node) {
  const seen = /* @__PURE__ */ new Set();
  const pending = [[linked, node]];
  const follow = (from8, slot, name) => {
    const references = [[from8, slot, name]];
    while (references.length > 0) {
      const [at, atSlot, atName] = references.pop();
      let found;
      try {
        found = resolveReference(at, atSlot, atName);
      } catch {
        return false;
      }
      if (seen.has(found.declaration)) {
        continue;
      }
      seen.add(found.declaration);
      const target = found.linked;
      const defaults2 = (fields) => {
        for (const field of fields) {
          if (field.default >= 0) {
            pending.push([target, field.default]);
          }
        }
      };
      const bases = (list) => {
        for (const base of list) {
          references.push([target, base.slot, base.name]);
        }
      };
      const kind = found.declaration.kind;
      switch (kind.tag) {
        case "function":
          pending.push([target, kind.body]);
          for (const param of kind.params) {
            if (param.default >= 0) {
              pending.push([target, param.default]);
            }
          }
          break;
        case "value":
          pending.push([target, kind.value]);
          break;
        case "record":
          defaults2(kind.fields);
          bases(kind.bases);
          break;
        case "component":
          defaults2(kind.props);
          break;
        case "union":
          for (const entry of kind.cases) {
            defaults2(entry.fields);
          }
          bases(kind.bases);
          break;
        case "environment":
          if (!holdsNoCapture(target, kind.ty)) {
            return false;
          }
          break;
        default:
          break;
      }
    }
    return true;
  };
  while (pending.length > 0) {
    const [at, index] = pending.pop();
    const image = at.module.artifact;
    if (index >= image.entryCount("nodes")) {
      return true;
    }
    const entry = image.entry("nodes", index);
    let followed = true;
    switch (entry[0]) {
      case nodeKinds.actionHandler:
        if (entry.length > 10) {
          return true;
        }
        break;
      case nodeKinds.envContent:
        return true;
      case nodeKinds.call:
      case nodeKinds.namedCall:
        if (image.entry("nodes", entry[1])[0] !== nodeKinds.reference) {
          return true;
        }
        break;
      case nodeKinds.reference:
      case nodeKinds.envRead:
      case nodeKinds.record:
      case nodeKinds.component:
      case nodeKinds.unionCase:
        followed = follow(at, entry[1], image.string(entry[2]));
        break;
      default:
        break;
    }
    if (!followed) {
      return true;
    }
    for (const child of nodeChildren(image, index)) {
      pending.push([at, child]);
    }
  }
  return false;
}
var FOLD_BOUNDS = { levels: 255, cells: 65536, comps: LEVEL2 };
var loweredBounds;
var Statics = class {
  program;
  /** Whether each component declaration folds (D10), found when it is first placed from a fragment. */
  #folds = /* @__PURE__ */ new Map();
  /** What the levels of each component declaration share, by namespace. */
  #levelInfos = /* @__PURE__ */ new Map();
  order;
  linked;
  schema;
  #indexes = /* @__PURE__ */ new Map();
  #classes = [];
  streams = /* @__PURE__ */ new Map();
  #templates = [];
  #shapes = [];
  /** Whether what each construction node makes can capture the overrides written around it. */
  #captures = /* @__PURE__ */ new Map();
  /** The exact read each node is, and the exact condition each `if` node has (`static-reads.ts`). */
  #exact = /* @__PURE__ */ new Map();
  #conditions = /* @__PURE__ */ new Map();
  /** The slots each lazy node reads, in ascending order. */
  #slots = /* @__PURE__ */ new Map();
  /** How each component template node gives its props. */
  props = /* @__PURE__ */ new Map();
  /** The authored component each name stands for: the entry module's, or the first linked module's that declares one. */
  components = /* @__PURE__ */ new Map();
  constructor(program) {
    this.program = program;
    this.order = linkOrder(program);
    this.linked = this.order.map((module) => module === program.entry.module ? program.entry : program.modulesByIdentity.get(module.identity));
    this.linked.forEach((linked, index) => this.#indexes.set(linked, index));
    for (const module of this.order) {
      if (module.artifact.templatesSection === void 0) {
        fail(TEMPLATES, `Module '${module.identity}' has no templates section, so the program cannot be rendered by the template engine.`);
      }
    }
    this.schema = Schema.fromModules(this.order);
    this.order.forEach((module, index) => {
      const linked = this.linked[index];
      const image = module.artifact;
      const count = image.entryCount("nodes");
      const table = { kind: new Uint8Array(count), template: new Uint32Array(count), tnode: new Uint32Array(count) };
      const shapes = elementShapes(module);
      this.#shapes.push(shapes);
      const templates = [];
      this.#templates.push(templates);
      const holes = [];
      for (let template = 0; template < image.templateCount; template += 1) {
        const ir = readIrTemplate(module, template);
        templates.push(ir);
        const derived = derive(this.schema, module, shapes, ir, Namespace.html);
        classify(derived, 0, template, ir, table, holes);
        register(this.streams, linked, this.schema, index, template, Namespace.html, ir, derived, 0);
      }
      for (const [node, kind, template, hole] of holes) {
        setClass(table, node, kind, template, hole);
        if (kind === Class.hole) {
          blocks(image, node, table);
        }
      }
      this.#classes.push(table);
    });
  }
  /** The index of a linked module in link order. */
  index(linked) {
    const index = this.#indexes.get(linked);
    if (index !== void 0) {
      return index;
    }
    const found = this.linked.findIndex((known) => known.module === linked.module);
    if (found < 0) {
      return internal(`Module '${linked.module.identity}' is not in the program.`);
    }
    this.#indexes.set(linked, found);
    return found;
  }
  classes(linked) {
    return this.#classes[this.index(linked)];
  }
  classOf(module, node) {
    return this.#classes[module]?.kind[node] ?? Class.plain;
  }
  template(module, template) {
    return this.#templates[module]?.[template];
  }
  shapes(module) {
    return this.#shapes[module];
  }
  captures(linked, node) {
    let known = this.#captures.get(linked);
    if (known === void 0) {
      known = /* @__PURE__ */ new Map();
      this.#captures.set(linked, known);
    }
    let found = known.get(node);
    if (found === void 0) {
      found = capturesAround(linked, node);
      known.set(node, found);
    }
    return found;
  }
  /** The exact read node `node` of `linked` is, if it is one: found from the image once. */
  exact(linked, node) {
    let known = this.#exact.get(linked);
    if (known === void 0) {
      known = /* @__PURE__ */ new Map();
      this.#exact.set(linked, known);
    }
    if (!known.has(node)) {
      known.set(node, exactRead(linked, node));
    }
    return known.get(node);
  }
  /** The exact condition `if` node `node` of `linked` has, if it has one: found from the image once. */
  condition(linked, node) {
    let known = this.#conditions.get(linked);
    if (known === void 0) {
      known = /* @__PURE__ */ new Map();
      this.#conditions.set(linked, known);
    }
    if (!known.has(node)) {
      known.set(node, exactCondition(linked, node));
    }
    return known.get(node);
  }
  /** What every level of component declaration `declaration` of `linked` at namespace `ns` shares (D10). */
  levelInfo(linked, declaration, ns) {
    let known = this.#levelInfos.get(declaration);
    if (known === void 0) {
      known = [];
      this.#levelInfos.set(declaration, known);
    }
    let found = known[ns];
    if (found === void 0) {
      const kind = declaration.kind;
      found = { linked, module: this.index(linked), declaration, ns, props: kind.tag === "component" ? kind.props.length : 0, body: void 0 };
      known[ns] = found;
    }
    return found;
  }
  /**
   * The fold of component declaration `declaration` of `linked`, or `undefined` when its
   * placements keep their slots (D10, *Which placements fold*): its walk follows each body held
   * directly that constructs a stateless authored component with a body, and meets a declaration
   * already on the walk, or ends at an own part that takes {@link LEVEL} computations or more.
   */
  fold(linked, declaration) {
    let found = this.#folds.get(declaration);
    if (found === void 0) {
      found = this.#walkFold(linked, declaration) ?? null;
      this.#folds.set(declaration, found);
    }
    return found ?? void 0;
  }
  #walkFold(linked, declaration) {
    const seen = /* @__PURE__ */ new Set();
    let levels = 0;
    let props = 0;
    let comps = 0;
    let at = linked;
    let decl = declaration;
    for (; ; ) {
      if (seen.has(decl)) {
        return void 0;
      }
      seen.add(decl);
      const kind = decl.kind;
      if (kind.tag !== "component" || kind.state.length > 0) {
        return void 0;
      }
      levels += 1;
      props += kind.props.length;
      if (kind.body < 0) {
        return void 0;
      }
      const step = this.#foldStep(at, kind.body);
      if (!step.next) {
        return step.comps < LEVEL2 ? { levels, props, comps } : void 0;
      }
      comps += step.comps;
      at = step.linked;
      decl = step.declaration;
    }
  }
  /** Where a component's body node `body` of `linked` leads the fold walk. */
  #foldStep(linked, body) {
    const module = this.index(linked);
    const table = this.#classes[module];
    const image = linked.module.artifact;
    const entry = image.entry("nodes", body);
    if (table.kind[body] !== Class.lazy) {
      return { next: false, comps: entry[0] === nodeKinds.envProvide ? provideCells(entry).overrides.length + 1 : 1 };
    }
    const template = table.template[body];
    const tnode = table.tnode[body];
    const ir = this.template(module, template);
    const holes = ir === void 0 ? 0 : ir.holes.length;
    const levelComps2 = (ir?.nodes[tnode]?.holeCount ?? 0) + 2;
    const authored = this.streams.get(streamKey(module, template, tnode, Namespace.html)) === "component";
    if (entry[0] !== nodeKinds.component || !authored) {
      return { next: false, comps: holes * 2 + 1 };
    }
    const target = linked.slots[entry[1]];
    const found = target?.module.declarationsByName.get(image.string(entry[2]));
    if (target === void 0 || found === void 0) {
      return { next: false, comps: 0 };
    }
    const kind = found.kind;
    if (kind.tag === "component" && kind.body >= 0 && !kind.isAbstract) {
      return kind.state.length === 0 ? { next: true, linked: target, declaration: found, comps: levelComps2 } : { next: false, comps: levelComps2 };
    }
    return { next: false, comps: 0 };
  }
  slots(linked, node) {
    let known = this.#slots.get(linked);
    if (known === void 0) {
      known = /* @__PURE__ */ new Map();
      this.#slots.set(linked, known);
    }
    let found = known.get(node);
    if (found === void 0) {
      found = [...new Set(slotsRead(linked, node).map(([slot]) => slot))].sort((left, right) => left - right);
      known.set(node, found);
    }
    return found;
  }
};
var staticsOf = /* @__PURE__ */ new WeakMap();
function statics(program) {
  let found = staticsOf.get(program);
  if (found === void 0) {
    found = new Statics(program);
    staticsOf.set(program, found);
  }
  return found;
}
function setClass(table, node, kind, template, tnode) {
  if (node < table.kind.length && table.kind[node] === Class.plain) {
    table.kind[node] = kind;
    table.template[node] = template;
    table.tnode[node] = tnode;
  }
}
function classify(derived, root, index, ir, table, holes) {
  const lazy = (tnode) => {
    const node = ir.nodes[tnode]?.node;
    if (node !== void 0) {
      setClass(table, node, Class.lazy, index, tnode);
    }
  };
  const source = (from8) => {
    switch (from8.kind) {
      case "hole": {
        const found = ir.holes[from8.hole];
        if (found !== void 0 && (found.kind === IrHoleKind.value || found.kind === IrHoleKind.items) && found.node !== NX_IR_NONE) {
          holes.push([found.node, Class.hole, index, from8.hole]);
        }
        break;
      }
      case "merged":
        from8.sources.forEach(source);
        break;
      case "component":
        lazy(from8.tnode);
        break;
      case "inlineRecord": {
        const node = ir.nodes[from8.tnode]?.node;
        if (node !== void 0) {
          holes.push([node, Class.block, 0, 0]);
        }
        break;
      }
      default:
        break;
    }
  };
  if (derived.root.kind === "template") {
    lazy(root);
    for (const tnode of derived.root.template.tnodes) {
      lazy(tnode.irTnode);
    }
    for (const hole of derived.root.template.holes) {
      source(hole.source);
    }
  } else if (derived.root.kind === "componentBody") {
    lazy(root);
  }
  for (const [tnode, content] of derived.content) {
    classify(content, tnode, index, ir, table, holes);
  }
}
function blocks(image, node, table) {
  const stack = [node];
  while (stack.length > 0) {
    const index = stack.pop();
    for (const child of nested(image, index)) {
      if (image.entry("nodes", child)[0] === nodeKinds.envContent) {
        continue;
      }
      setClass(table, child, Class.block, 0, 0);
      stack.push(child);
    }
  }
}
function nested(image, index) {
  const entry = image.entry("nodes", index);
  switch (entry[0]) {
    case nodeKinds.if:
      return entry[3] === NX_IR_NONE ? [entry[2]] : [entry[2], entry[3]];
    case nodeKinds.ifIs: {
      const out = [];
      let position = 3;
      for (let arm = 0; arm < entry[2]; arm += 1) {
        const patterns = entry[position];
        out.push(entry[position + 1 + patterns]);
        position += patterns + 2;
      }
      if (entry[position] !== NX_IR_NONE) {
        out.push(entry[position]);
      }
      return out;
    }
    case nodeKinds.for:
    case nodeKinds.forRange:
      return [entry[6]];
    case nodeKinds.array:
      return Array.from(entry.subarray(2, 2 + entry[1]));
    case nodeKinds.envProvide:
      return [provideCells(entry).body];
    default:
      return [];
  }
}
var EMPTY2 = [];
var NO_EXTRA = [];
var NO_CELLS = [];
var NO_INPUTS = [];
var NO_MEMO = /* @__PURE__ */ new Map();
var samePlace = (old, now) => old === now || old.length === 0 && now.length === 0;
function truncate(held, size) {
  if (held.size <= size) {
    return;
  }
  let at = 0;
  for (const key of [...held.keys()]) {
    if (at >= size) {
      held.delete(key);
    }
    at += 1;
  }
}
var Engine = class {
  program;
  limits;
  evaluation;
  bodies;
  forcing = 0;
  statics;
  meter;
  /** The schema, which is the program's until the build meets an element type or field its templates did not name. */
  #schema;
  #ownSchema = false;
  /** The derivations made outside the HTML namespace, and the templates and namespaces they were made for. */
  #streams = /* @__PURE__ */ new Map();
  #derived = /* @__PURE__ */ new Set();
  /** The namespace context of the instantiation whose nodes are being evaluated. */
  keyNs = Namespace.html;
  /** The scope of the computation running. */
  current;
  /** The cells the slots of the running computation's frame came from, and the cells it read besides. */
  #origins = [];
  #extra = [];
  /** What the last computation to end read. */
  reads = NO_READS;
  /** The live tree the call works on. */
  live = new Live();
  /** The items of leaves being placed, innermost last: an instance made under one is numbered among those the item placed. */
  placing = [];
  /** The node id runs the call freed, which the next batch gives back. */
  released = [];
  /** The node id runs the call took, in order: each run's base and then its length. */
  taken = [];
  /** The runs taken for content that failed and was put back: no op names them, and they are released when the batch is written. */
  orphans = [];
  /** The `ITEM_INDEX` ops of the batch, in visit order, and the realized items it releases, each by its chain of ids. */
  itemIndex = [];
  itemRelease = [];
  /** The element fields whose value the call changed, by node and field, in the order they were first changed. */
  touched = /* @__PURE__ */ new Set();
  touchedLog = [];
  /** The realized items that failed in the flush, in visit order. */
  itemFailures = [];
  /** The environment of the computation running, and how many entries of what a handler would capture now were captured before it started. */
  #scopePlace = EMPTY2;
  #scopeBefore = 0;
  /** Whether the evaluation under way made a fragment or a handler that captures the overrides around it, data, or anything that belongs to its scope. */
  flags = { captured: false, madeData: false, madeScoped: false };
  tables = new Journaled();
  ops = [];
  /** Whether the call keeps derived results and takes the ones kept: a build or a flush does, a handler does not. */
  keeping = true;
  /** What the call found of each variant at the place it stands at. */
  #memo = NO_MEMO;
  /** The revision at which the call found each variant valid, which the store takes when the call ends. */
  #verified = /* @__PURE__ */ new Map();
  /** The records the call wrote or dropped: the computation, the inputs it held and the ones it holds now. */
  links = [];
  #place = EMPTY2;
  #around = EMPTY2;
  #lastLinked;
  #lastTable;
  /**
   * How many holes and conditions answered as exact reads (`exact` below, an exact prop among
   * them), which the metered build alone counts, for the package's tests.
   */
  exactReads = 0;
  /** How many held constructions' fragments were made with no run ({@link heldFragment}), counted as {@link exactReads} is. */
  heldFragments = 0;
  /**
   * The construction being placed to be held directly at a block position: its parent and what the
   * slot made for it keeps, which the first slot made under the parent takes (`place.ts`, `adopt`).
   */
  holding = void 0;
  /** The held records {@link shareHeld} gave last, by a round of four: most positions of one list are alike. */
  #sharedHeld = [void 0, void 0, void 0, void 0];
  #sharedNext = 0;
  /**
   * A held record with no fragment (D10) alike in every field to `held`: one given before, which is
   * shared, since a record is replaced whole and never changed; or `held`, kept to share from here.
   * So the positions of the rows of one list, which read nothing and keep no fragment, hold one record.
   */
  shareHeld(held) {
    const shared2 = this.#sharedHeld;
    for (let index = 0; index < shared2.length; index += 1) {
      const found = shared2[index];
      if (found !== void 0 && found.comp === held.comp && found.value === held.value && found.ctx === held.ctx && found.listed === held.listed && found.within === held.within && found.linked === held.linked && found.declaration === held.declaration) {
        return found;
      }
    }
    shared2[this.#sharedNext] = held;
    this.#sharedNext = this.#sharedNext + 1 & 3;
    return held;
  }
  /** The per-slot bounds a chain of levels is held to (D10, *References to a level*): those of every build, or what a test lowered them to. */
  get foldBounds() {
    return loweredBounds ?? FOLD_BOUNDS;
  }
  /** Whether the flush under way makes every run a write deferred, as a flush that failed is run again (`flush.ts`). */
  runDeferred = false;
  /** Whether a write has deferred a run since the session last cleared this: a call that fails after is run again. */
  owedRuns = false;
  constructor(program, limits, evaluation, bodies) {
    this.program = program;
    this.limits = limits;
    this.evaluation = evaluation;
    this.bodies = bodies;
    this.statics = statics(program);
    this.#schema = this.statics.schema;
    this.meter = new Meter(limits.maxFuel);
  }
  get schema() {
    return this.#schema;
  }
  /**
   * Counts `count` more live nodes, created at once: one for a node of data, a template instance's
   * nodes together. The count is checked each time it rises, so the call fails while creating what
   * takes it above `maxLiveNodes`, as the Rust runtime's does.
   */
  count(count) {
    this.live.liveNodes += count;
    if (this.live.liveNodes > this.limits.maxLiveNodes) {
      pastLimit("maxLiveNodes", this.limits.maxLiveNodes, "live nodes");
    }
  }
  /** Counts `count` more live items, created at once: a row of a for block, or the items of a leaf. */
  countItems(count) {
    this.live.liveItems += count;
    if (this.live.liveItems > this.limits.maxLiveItems) {
      pastLimit("maxLiveItems", this.limits.maxLiveItems, "live items");
    }
  }
  /** Adds an op to the batch. */
  emit(op) {
    this.ops.push(op);
  }
  /** Starts the output of a call: no op, nothing freed, taken or released, and no item touched or failed. */
  beginOutput() {
    this.ops = [];
    this.frees = [];
    this.released = [];
    this.taken = [];
    this.orphans = [];
    this.itemIndex = [];
    this.itemRelease = [];
    this.touched = /* @__PURE__ */ new Set();
    this.touchedLog = [];
    this.itemFailures = [];
    this.placing = [];
  }
  /** Notes that the call changed field `field` of node `node`. */
  touch(node, field) {
    const key = node * 65536 + field;
    if (!this.touched.has(key)) {
      this.touched.add(key);
      this.touchedLog.push(key);
    }
  }
  /** Whether the call changed field `field` of node `node`. */
  isTouched(node, field) {
    return this.touched.has(node * 65536 + field);
  }
  /** The schema as the build may add to it: a copy of the program's, made at the first addition. */
  #writable() {
    if (!this.#ownSchema) {
      this.#schema = this.#schema.clone();
      this.#ownSchema = true;
    }
    return this.#schema;
  }
  /**
   * Notes the schema and the derivations in force, for a call that may fail: Rust's session gives
   * each call a copy of its caches and takes them back only when the call succeeds. The schema is
   * no longer this engine's to write, so a call that extends it copies it first, and the noted one
   * stays as it was.
   */
  noteCaches() {
    this.#ownSchema = false;
    return { schema: this.#schema, streams: this.#streams.size, derived: this.#derived.size };
  }
  /** Puts back what {@link noteCaches} noted: a call that failed extended nothing. */
  restoreCaches(mark) {
    this.#schema = mark.schema;
    this.#ownSchema = false;
    truncate(this.#streams, mark.streams);
    truncate(this.#derived, mark.derived);
  }
  /**
   * @internal What a dump says of the caches, in the metered build: each type the schema holds
   * beyond the program's, or with more fields than the program's has, and the derivations made; and
   * how a copy of a session takes another engine's caches.
   */
  static internals = false ? {
    /**
     * Gives `engine` the caches of `other`, for a copy of a session: the schema shared until
     * either extends it, the derivations copied, and the counts by site.
     */
    copyCaches(engine, other) {
      other.#ownSchema = false;
      engine.#schema = other.#schema;
      engine.#ownSchema = false;
      for (const [key, stream] of other.#streams) {
        engine.#streams.set(key, stream);
      }
      for (const key of other.#derived) {
        engine.#derived.add(key);
      }
      engine.meter.restoreCounts(other.meter.saveCounts());
    },
    dump(engine) {
      const program = engine.statics.schema.types;
      const extended = [];
      engine.#schema.types.forEach((type, key) => {
        const known = program[key];
        if (known === void 0 || known.fields.length !== type.fields.length) {
          extended.push([key, type.ns, type.name, type.fields.map((field) => field.name)]);
        }
      });
      return { extended, streams: [...engine.#streams.keys()].sort(), derived: [...engine.#derived].sort(), reloading: engine.reload !== void 0 };
    }
  } : void 0;
  elementType(ns, tag) {
    return this.#schema.findElementType(ns, tag) ?? this.#writable().elementType(ns, tag);
  }
  elementField(key, name) {
    return this.#schema.fieldIndex(key, name) ?? this.#writable().elementField(key, name);
  }
  module(linked) {
    return this.statics.index(linked);
  }
  // ------------------------------------------------------------------------ the evaluator's side
  intercept(index, context) {
    let table = this.#lastTable;
    if (context.linked !== this.#lastLinked) {
      table = this.statics.classes(context.linked);
      this.#lastLinked = context.linked;
      this.#lastTable = table;
    }
    return table.kind[index] === Class.lazy ? this.#fragment(context, index, table.template[index], table.tnode[index]) : void 0;
  }
  /**
   * The fragment a lazy node yields: what it constructs, the scope it is made in, the slots its
   * nodes read, as they stand, and the overrides written around it. A fragment that is data, a
   * record or a union case, also takes the whole environment it is made in.
   */
  #fragment(context, index, template, tnode) {
    const image = context.linked.module.artifact;
    const entry = image.entry("nodes", index);
    let typeName;
    let isData = false;
    switch (entry[0]) {
      case nodeKinds.element:
      case nodeKinds.component:
        typeName = image.string(entry[2]);
        break;
      case nodeKinds.record:
        typeName = image.string(entry[2]);
        isData = true;
        break;
      case nodeKinds.unionCase:
        typeName = `${image.string(entry[2])}.${image.string(entry[3])}`;
        isData = true;
        break;
      default:
        return internal("A template node is not a construction.");
    }
    const around = capturedOverrides(context.evaluation.env);
    this.flags.madeScoped = true;
    if (this.statics.captures(context.linked, index)) {
      this.flags.captured = true;
    }
    let environment2 = EMPTY2;
    if (isData) {
      this.flags.madeData = true;
      const place2 = this.#scopePlace;
      const before = this.#scopeBefore;
      environment2 = around.length > before ? [...place2, ...around.slice(before)] : place2;
    }
    const frame = [];
    const held = context.frame;
    const through = this.current !== void 0 && held === context.evaluation.renderFrame;
    const origins = through ? this.#origins : NO_ORIGINS;
    for (const slot of this.statics.slots(context.linked, index)) {
      if (origins[slot] !== void 0) {
        continue;
      }
      if (slot < held.length && held[slot] !== void 0) {
        frame[slot] = held[slot];
      }
    }
    return new NxFragment(context.linked, context.declaration, context.depth, index, template, tnode, typeName, isData, frame, around, environment2, EMPTY2, tnode !== 0 ? this.keyNs : void 0, void 0, this.current, through).value;
  }
  /**
   * An `envContent` node: one hole run at the node's own site, and then its body, which is the
   * root of a template of its own and so yields a fragment. Inside a forced fragment it is what
   * ordinary evaluation makes of it, a markup formula, and no event.
   */
  content(context, nodeIndex, body) {
    if (this.forcing > 0) {
      return captureContent(context, nodeIndex, body);
    }
    const module = this.module(context.linked);
    const value = this.body({ what: "content", module, node: body, sites: [false ? site(module, SiteKind.node, nodeIndex) : NO_SITE] }, context);
    return value instanceof NxFragment ? value.with({ deferred: nodeIndex }).value : value;
  }
  call(_context, _nodeIndex, linked, declaration) {
    if (false) {
      const at = site(this.module(linked), SiteKind.function, declaration.index);
      this.meter.call(at);
      return this.meter.enter(at);
    }
    this.meter.call(NO_SITE);
    return void 0;
  }
  leave(outer) {
    if (false) {
      this.meter.enter(outer);
    }
  }
  iteration(_context, _nodeIndex) {
    this.meter.iteration(false ? this.meter.site : NO_SITE);
  }
  derived(_context, linked, declaration, work) {
    if (true) {
      this.meter.derivedRun(NO_SITE);
      return work();
    }
    const at = site(this.module(linked), SiteKind.value, declaration.index);
    this.meter.derivedRun(at);
    const outer = this.meter.enter(at);
    try {
      return work();
    } finally {
      this.meter.enter(outer);
    }
  }
  madeHandler(capturesOverrides) {
    this.flags.madeScoped = true;
    if (capturesOverrides) {
      this.flags.captured = true;
    }
    return this.current;
  }
  /**
   * A fragment evaluated as ordinary evaluation evaluates its construction. Markup is evaluated in
   * the environment of the operation that forces it, with the overrides stamped on it since
   * inside, as a markup formula is run; data is evaluated in the environment it was made in.
   * Either way the stamps go on the result, and a handler made on the way captures the overrides
   * the fragment was made under.
   */
  forced(context, fragment) {
    const inner = {
      program: this.program,
      linked: fragment.linked,
      declaration: fragment.declaration,
      frame: this.fragmentFrame(fragment),
      evaluation: context.evaluation,
      depth: fragment.depth
    };
    const result = forcing(context.evaluation, () => fragment.isData ? this.inEnvironment(inner, fragment.node, fragment.environment, fragment.around, () => evalPlain(fragment.node, inner)) : withRunEnvironment(inner, fragment.node, fragment.stamps, fragment.around, () => evalPlain(fragment.node, inner)));
    return stampEnvironment(inner, fragment.node, result, fragment.stamps, environmentIndex(this.program));
  }
  /**
   * The frame a fragment's nodes read: what it captured, and for the slots it left to its scope
   * the scope's cells as they stand, each a read of the computation running.
   */
  fragmentFrame(fragment) {
    const frame = [...fragment.frame];
    const scope = fragment.scope;
    if (scope === void 0 || !fragment.through) {
      return frame;
    }
    if (!this.live.alive(scope)) {
      return internal("A fragment outlived the scope it was made in.");
    }
    const framed = frameOf(this.live, scope);
    for (const slot of this.statics.slots(fragment.linked, fragment.node)) {
      if (frame[slot] !== void 0) {
        continue;
      }
      const value = framed.frame[slot];
      if (value !== void 0) {
        frame[slot] = value;
        const cell = framed.origins[slot];
        if (cell !== void 0 && this.current !== void 0) {
          if (this.#extra === NO_EXTRA) {
            this.#extra = [];
          }
          this.#extra.push(cell);
        }
      }
    }
    return frame;
  }
  /** The nodes the call detached, which its batch frees. */
  frees = [];
  /** Creates a data node; `place.ts` sets it. */
  create = () => internal("No data node can be created.");
  /**
   * Adds the keys of the environment values `entries` set to `keys`, and returns whether every
   * entry was understood.
   */
  entryKeys(_entries, _keys) {
    return false;
  }
  /**
   * The keys of the root values that differ between two environments of the host, or `undefined`
   * when the two are the same as written.
   */
  changedRoots(old, now) {
    const index = environmentIndex(this.program);
    const keys = /* @__PURE__ */ new Set();
    const held = new Map(old.roots);
    const given = new Map(now.roots);
    for (const [name, value] of given) {
      if (!held.has(name) || !sameWritten(held.get(name), value)) {
        keys.add(environmentByHostName(index, name).key);
      }
    }
    for (const name of held.keys()) {
      if (!given.has(name)) {
        keys.add(environmentByHostName(index, name).key);
      }
    }
    return keys.size === 0 ? void 0 : keys;
  }
  /** Whether the record of a computation marked to be checked still holds in the environment of its place. */
  recordHolds(at, comp) {
    const live = this.live;
    const id = compSlot(at);
    const slot = live.get(id);
    const place2 = live.compPlace(at);
    let found;
    if (isLevel(place2) || slot?.kind === "instance" || slot?.kind === "component") {
      const made = live.madeAt(place2);
      const own = live.heldCompAt(place2) !== at;
      found = made === void 0 ? void 0 : { linked: made.linked, declaration: made.declaration, node: made.node, own };
    } else if (slot?.kind === "block") {
      found = { linked: slot.linked, declaration: slot.declaration, node: slot.node, own: false };
    }
    if (found === void 0) {
      return false;
    }
    const evaluation = this.evaluation;
    const context = {
      program: this.program,
      linked: found.linked,
      declaration: found.declaration,
      frame: [],
      evaluation,
      depth: 0
    };
    const environment2 = environmentOf(live, place2, found.own);
    const around = aroundOf(live, place2, found.own);
    return this.outside(() => this.inEnvironment(context, found.node, environment2, around, () => comp.inputs.every((input) => this.#inputHolds(evaluation, input, comp.verified) === "valid")));
  }
  /** Writes a cell during a flush; the flush sets it. */
  write = () => internal("A cell was written outside a flush.");
  /** Marks the readers of the environment entries a slot or a level supplies; the flush sets it. */
  markEntries = () => void 0;
  /**
   * The build of a reload, while one runs on this engine: what the old tree held, by reload path.
   * Set and taken by `Session.reload` around its build only (add-typescript-hot-reload D2), since
   * this engine lives across calls and no later flush may seed an instance from the old tree.
   */
  reload;
  /** The state a component instance starts from in place of its defaults: in a reload's build, what the old tree held for it. */
  seeded(id, state) {
    return this.reload?.stateOf(this, id, state);
  }
  /** Records what the last computation to end read as the record of `at`, and clears its mark. */
  record(at) {
    const reads = this.reads;
    const old = this.live.compOf(at);
    if (old === void 0) {
      return;
    }
    if (old.inputs.length > 0 || reads.inputs.length > 0) {
      this.links.push([at, old.inputs, reads.inputs]);
    }
    this.tables.clearMark(at);
    this.live.record(at, reads.cells, reads.inputs, reads.overridden, reads.captured, this.live.kept.revision);
  }
  // ------------------------------------------------------------------------------- kept results
  /** Runs `work` in the environment `environment` names, with the kept results found valid for that place. */
  inEnvironment(context, node, environment2, around, work) {
    const outerPlace = this.#place;
    const outerAround = this.#around;
    this.#moveTo(environment2, around);
    try {
      return inEnvironment(context, node, environment2, around, work);
    } finally {
      this.#moveTo(outerPlace, outerAround);
    }
  }
  /**
   * Moves the build to the place whose `$env` entries are `place` and whose computations capture
   * `around`. What it found valid at another place is forgotten.
   */
  #moveTo(place2, around) {
    if (!samePlace(this.#place, place2) || !samePlace(this.#around, around)) {
      this.#memo = NO_MEMO;
    }
    this.#place = place2;
    this.#around = around;
  }
  /** Notes what a kept variant was found to be at the place the build stands at. */
  #remember(id, validity) {
    if (this.#memo === NO_MEMO) {
      this.#memo = /* @__PURE__ */ new Map();
    }
    this.#memo.set(id, validity);
  }
  /** Whether the call has pushed a provide of its own around where it stands. */
  #providesItsOwn(evaluation) {
    return evaluation.env.provided.length > evaluation.env.providedBase;
  }
  /**
   * The kept variant of `key` this use may take, entered into the call's own reuse, or `undefined`
   * when the session keeps none valid here or the call keeps nothing.
   */
  takeKept(evaluation, key, start2) {
    if (!this.keeping) {
      return void 0;
    }
    const state = evaluation.env;
    for (const id of this.live.kept.variantsOf(key).slice()) {
      const leaves = this.live.kept.leaves(id);
      if (pushedTouches(state, leaves, start2)) {
        continue;
      }
      const found = this.live.kept.variant(id);
      const scope = found?.scope;
      if (scope !== void 0 && !sameScope(scope, this.current)) {
        continue;
      }
      const around = found?.inputs.some((input) => input.kind === "around") === true;
      const place2 = found?.inputs.some((input) => input.kind === "place") === true;
      if ((around || place2) && this.#providesItsOwn(evaluation)) {
        continue;
      }
      if (this.#validityHere(evaluation, id) !== "valid") {
        continue;
      }
      const variant = this.live.kept.variant(id);
      if (variant === void 0) {
        continue;
      }
      const hold = !(around || place2 || scope !== void 0);
      enterKept(evaluation, key, start2, variant.value, id, leaves, hold);
      if (!hold) {
        this.flags.captured ||= around;
        this.flags.madeData ||= place2;
        this.flags.madeScoped ||= scope !== void 0;
      }
      return { value: variant.value };
    }
    return void 0;
  }
  /**
   * Whether variant `id` holds at the place the call stands at: found once per call and place, at
   * the place itself, with what is under way set aside when the call is in the middle of something.
   */
  #validityHere(evaluation, id) {
    const known = this.#memo.get(id);
    if (known !== void 0) {
      return known;
    }
    const state = evaluation.env;
    if (state.layers.length === state.base && state.tracks.length === 0 && state.evaluating.length === 0) {
      return this.#validate(evaluation, id);
    }
    return this.#atPlace(evaluation, () => this.#validate(evaluation, id));
  }
  /**
   * Runs `work` at the place the call stands at, with nothing of the evaluation under way around
   * it: the layers the call pushed, the derived results it is evaluating, what tracks them, the
   * provides around it and the call's own reuse are set aside for the length of it, as Rust's
   * forked machine holds none of them. What `work` spends is the call's.
   */
  #atPlace(evaluation, work) {
    const state = evaluation.env;
    const layers = state.layers.splice(state.base);
    const evaluating = state.evaluating.splice(0);
    const tracks = state.tracks.splice(0);
    const provided = state.provided;
    const providedBase = state.providedBase;
    const derived = state.derived;
    const flags = { ...this.flags };
    state.provided = [];
    state.providedBase = 0;
    state.derived = /* @__PURE__ */ new Map();
    this.flags.captured = false;
    this.flags.madeData = false;
    this.flags.madeScoped = false;
    try {
      return work();
    } finally {
      state.layers.length = state.base;
      state.layers.push(...layers);
      state.evaluating.length = 0;
      state.evaluating.push(...evaluating);
      state.tracks.length = 0;
      state.tracks.push(...tracks);
      state.provided = provided;
      state.providedBase = providedBase;
      state.derived = derived;
      Object.assign(this.flags, flags);
    }
  }
  /**
   * Validates variant `id` here, at the place: its inputs in the order they were read, each
   * classified at the place first, stopping at the first that does not hold.
   */
  #validate(evaluation, id) {
    const known = this.#memo.get(id);
    if (known !== void 0) {
      return known;
    }
    const variant = this.live.kept.variant(id);
    if (variant === void 0) {
      return "other";
    }
    const verified = this.#verified.get(id) ?? variant.verified;
    const inputs = variant.inputs;
    let validity = "valid";
    for (let position = 0; position < inputs.length; position += 1) {
      validity = this.#inputHolds(evaluation, inputs[position], verified);
      if (validity === "stale") {
        if (!inputs.slice(position + 1).every((input) => this.#classifiedAsRecorded(evaluation, input))) {
          validity = "other";
        }
      }
      if (validity !== "valid") {
        break;
      }
    }
    if (validity === "valid") {
      this.#verified.set(id, this.live.kept.revision);
    }
    this.#remember(id, validity);
    return validity;
  }
  /**
   * Whether a read is classified at the place as it was recorded: a root read where no layer of
   * the place sets the value, and an override-supplied read where one does. An edge and a read
   * beneath the call's own overrides are classified by what they lead to.
   */
  #classifiedAsRecorded(evaluation, input) {
    switch (input.kind) {
      case "root":
        return !placeSets(evaluation.env, input.key);
      case "override":
        return placeSets(evaluation.env, input.key);
      default:
        return true;
    }
  }
  /** Whether one input of a record found valid at revision `verified` holds at the place the call stands at. */
  #inputHolds(evaluation, input, verified) {
    const state = evaluation.env;
    switch (input.kind) {
      case "root": {
        if (placeSets(state, input.key)) {
          return "other";
        }
        if (this.live.kept.rootRevision(input.key) > verified) {
          return "stale";
        }
        for (const edge of input.edges) {
          const holds = this.#edgeHolds(evaluation, edge, verified);
          if (holds !== "valid") {
            return holds;
          }
        }
        return "valid";
      }
      case "edge":
        return this.#edgeHolds(evaluation, input.id, verified);
      case "override":
        if (!placeSets(state, input.key)) {
          return "other";
        }
        return this.#lookupEquals(evaluation, input.key, input.value) ? "valid" : "other";
      case "unchecked":
        return "stale";
      case "around":
        return input.value === this.#around || sameWritten(input.value, this.#around) ? "valid" : "other";
      case "place":
        return input.value === this.#place || sameWritten(input.value, this.#place) ? "valid" : "other";
    }
  }
  /**
   * Whether the edge to variant `edge` of a record found valid at revision `verified` holds: the
   * variant validated first, evaluated again here with the cutoff when it is stale, and then
   * changed no later than the record was found valid.
   */
  #edgeHolds(evaluation, edge, verified) {
    const unchanged = () => {
      const changed = this.live.kept.variant(edge)?.changed;
      return changed !== void 0 && changed <= verified ? "valid" : "stale";
    };
    switch (this.#validate(evaluation, edge)) {
      case "valid":
        return unchanged();
      case "other":
        return "other";
      case "stale": {
        const variant = this.live.kept.variant(edge);
        if (variant === void 0) {
          return "other";
        }
        if (variant.scope !== void 0) {
          return "stale";
        }
        const flags = { ...this.flags };
        try {
          derivedOf(this.program, evaluation, variant.key, variant.source, 0);
        } catch (error) {
          if (!(error instanceof NxIrRuntimeError) || error.diagnostics.some((each) => each.code === "nx-ir-resource-limit")) {
            throw error;
          }
          Object.assign(this.flags, flags);
          return "stale";
        }
        if (resolvedVariant(evaluation.env, variant.key) !== edge) {
          return "other";
        }
        return unchanged();
      }
    }
  }
  /**
   * Keeps the result of `key` just evaluated, with the direct inputs it read, when the call keeps
   * results: in place of a stale variant for the same place, with the cutoff, or as a new variant.
   * Returns the variant.
   */
  #keep(key, source, value, inputs, scope) {
    if (!this.keeping || source === void 0) {
      return void 0;
    }
    const held = this.live.kept;
    const target = held.variantsOf(key).find((id2) => {
      const owner = held.variant(id2)?.scope;
      return !(owner !== void 0 && !sameScope(owner, scope)) && this.#memo.get(id2) === "stale";
    });
    let id;
    if (target === void 0) {
      id = this.live.keptMut().add(key, source, value, inputs, scope);
    } else {
      id = target;
      const old = held.variant(id);
      const same = old !== void 0 && sameWritten(old.value, value);
      this.live.keptMut().replace(id, value, same, inputs, scope);
      this.#verified.delete(id);
    }
    this.#remember(id, "valid");
    return id;
  }
  /** Starts a call: what an earlier call found valid at its places is forgotten. */
  beginCall(keeping) {
    this.keeping = keeping;
    this.#memo = NO_MEMO;
    this.#verified = /* @__PURE__ */ new Map();
    this.links = [];
    this.#place = EMPTY2;
    this.#around = EMPTY2;
  }
  /**
   * Ends a call that keeps results: the store takes the revisions the call found variants valid at
   * and the records it wrote or dropped, and drops every variant nothing holds an edge to. A call
   * that fails does not come here, and its tree, with what it kept, is dropped.
   */
  endCall() {
    if (!this.keeping) {
      return;
    }
    if (this.#verified.size === 0 && this.links.length === 0 && this.live.kept.swept) {
      return;
    }
    const store = this.live.keptMut();
    for (const [id, verified] of this.#verified) {
      store.verify(id, verified);
    }
    for (const [at, old, now] of this.links) {
      const user = computationUser(at);
      store.unlink(user, old);
      store.link(user, now);
    }
    this.links = [];
    this.#verified = /* @__PURE__ */ new Map();
    store.sweep();
  }
  /** A new revision of the environment, in which the root values of `keys` changed. */
  changeRoots(keys) {
    this.live.keptMut().changeRoots(keys);
  }
  /**
   * Whether what the lookup of `key` gives at the place is the same as `recorded` as a host would
   * see it written. A check stands at the place itself, so the lookup is the place's. A lookup that
   * fails is not the same.
   */
  #lookupEquals(evaluation, key, recorded) {
    const flags = { ...this.flags };
    try {
      const context = {
        program: this.program,
        linked: this.program.entry,
        declaration: this.program.entry.module.declarations[0],
        frame: [],
        evaluation,
        depth: 0
      };
      return sameWritten(environmentValueOf(context, key), recorded);
    } catch (error) {
      if (error instanceof NxIrRuntimeError && !error.diagnostics.some((each) => each.code === "nx-ir-resource-limit")) {
        Object.assign(this.flags, flags);
        return false;
      }
      throw error;
    }
  }
  beginDerived() {
    const outer = { ...this.flags };
    this.flags.captured = false;
    this.flags.madeData = false;
    this.flags.madeScoped = false;
    return outer;
  }
  endDerived(mark, evaluation, key, source, value, track, passed) {
    const outer = mark;
    const { captured, madeData: data2, madeScoped: scoped } = this.flags;
    this.flags.captured ||= outer.captured;
    this.flags.madeData ||= outer.madeData;
    this.flags.madeScoped ||= outer.madeScoped;
    const scope = scoped ? this.current : void 0;
    const placed = !((captured || data2) && this.#providesItsOwn(evaluation)) && !(scoped && scope === void 0);
    if (placed && captured) {
      track.inputs.push({ kind: "around", value: capturedOverrides(evaluation.env) });
    }
    if (placed && data2) {
      track.inputs.push({ kind: "place", value: this.#place });
    }
    const variant = passed === void 0 && placed ? this.#keep(key, source, value, track.inputs.slice(), scope) : void 0;
    return { variant, reusable: !captured && !data2 && !scoped };
  }
  // ----------------------------------------------------------------------------- derivations
  /**
   * The stream a node derives to and its key, as {@link stream} and {@link streamKey} give them,
   * the same objects each time for a stream of the program's own, so that a template placed many
   * times builds no key and looks up no string.
   */
  streamOf(module, template, tnode, ns) {
    const byTemplate = this.#byNode[module] ??= [];
    const byNode = byTemplate[template] ??= [];
    const at = tnode * NAMESPACES + ns;
    const known = byNode[at];
    if (known !== void 0) {
      return known;
    }
    const key = streamKey(module, template, tnode, ns);
    const stream = this.stream(module, template, tnode, ns);
    const found = { stream, key };
    if (this.statics.streams.get(key) === stream) {
      byNode[at] = found;
    }
    return found;
  }
  /** {@link streamOf}'s streams, by module, template and node. */
  #byNode = [];
  /** {@link propsOf}'s answers, by module, template and node. */
  #propsByNode = [];
  /** What the node `(template, tnode)` of module `module` derives to in the namespace context `ns`. */
  stream(module, template, tnode, ns) {
    const key = streamKey(module, template, tnode, ns);
    const known = this.statics.streams.get(key) ?? this.#streams.get(key);
    if (known !== void 0) {
      return known;
    }
    const derivedKey = `${module},${template},${ns}`;
    if (ns !== Namespace.html && !this.#derived.has(derivedKey)) {
      this.#derived.add(derivedKey);
      const ir = this.statics.template(module, template);
      if (ir === void 0) {
        return internal(`Module '${this.statics.order[module]?.identity}': a fragment names no template`);
      }
      const schema = this.#writable();
      const derived = derive(schema, this.statics.order[module], this.statics.shapes(module), ir, ns);
      register(this.#streams, this.statics.linked[module], schema, module, template, ns, ir, derived, 0);
    }
    return this.#streams.get(key) ?? internal("A fragment was placed whose node derives to no stream template.");
  }
  /** How the component template node `tnode` of template `template`, whose construction is `node`, gives its props. */
  propsOf(linked, template, tnode, node) {
    const module = this.module(linked);
    const byNode = (this.#propsByNode[module] ??= [])[template] ??= [];
    const known = byNode[tnode];
    if (known !== void 0) {
      return known;
    }
    const key = `${module},${template},${tnode}`;
    let found = this.statics.props.get(key);
    if (found === void 0) {
      found = deriveProps(linked, this.statics.template(module, template), tnode, node) ?? "whole";
      this.statics.props.set(key, found);
    }
    byNode[tnode] = found;
    return found;
  }
  // --------------------------------------------------------------------------------- running
  /** Charges one hole run at each of a body's sites, and runs it. */
  body(body, context) {
    for (const at of body.sites) {
      this.meter.holeRun(at);
    }
    return this.bodies.run(body, context, this);
  }
  /**
   * Runs an exact read over the cells of `scope`, at the place of the block `block`, and leaves
   * its reads as {@link run} would: the cells of the slots it reads, known from the
   * image, and nothing else, since it reads no environment value and makes nothing. Returns
   * {@link INEXACT}, with nothing changed, wherever ordinary evaluation must decide; the caller
   * then runs the node with {@link run}.
   *
   * <para>It builds no frame and no context and holds no track of what is read, which is most of
   * what a computation costs a first build (the design's *As built (part C1)*).</para>
   */
  exact(read, scope, block, own = false) {
    const evaluation = this.evaluation;
    if (evaluation.remaining !== Infinity || evaluation.nesting + read.depth > MAX_EXPRESSION_NESTING) {
      return INEXACT;
    }
    const length = read.slots.length === 0 ? 0 : walkScopes(this.live, scope, read.slots);
    let value;
    let cells;
    try {
      value = read.run(scratchFrame);
      if (value !== INEXACT) {
        const slots = read.slots;
        const first = slots.length === 0 ? void 0 : scratchOrigins[slots[0]];
        if (slots.length === 1) {
          if (first !== void 0) {
            cells = [first];
          }
        } else if (slots.length === 2 && first !== void 0 && scratchOrigins[slots[1]] !== void 0) {
          cells = [first, scratchOrigins[slots[1]]];
        } else {
          for (let index = 0; index < slots.length; index += 1) {
            const cell = scratchOrigins[slots[index]];
            if (cell !== void 0) {
              if (cells === void 0) {
                cells = [cell];
              } else {
                cells.push(cell);
              }
            }
          }
        }
      }
    } finally {
      clearScratch(length);
    }
    if (value === INEXACT) {
      return INEXACT;
    }
    if (this.#memo !== NO_MEMO && (!samePlace(this.#place, environmentOf(this.live, block, own)) || !samePlace(this.#around, aroundOf(this.live, block, own)))) {
      this.#memo = NO_MEMO;
    }
    this.reads = cells === void 0 ? NO_READS : { cells, inputs: NO_INPUTS, overridden: false, captured: false };
    if (false) {
      this.exactReads += 1;
    }
    return value;
  }
  /**
   * Whether the construction `node` of `linked`, held directly at the body position of a level
   * under `parent` whose content is `below`, can be placed from its derived `Made` with no fragment
   * (D10): where {@link heldFragment} would make its fragment with no run. Leaves the reads as that
   * would, and forgets the kept results as it would, so the position's record is the same.
   */
  heldBody(linked, node, parent, below) {
    const evaluation = this.evaluation;
    if (this.forcing !== 0 || evaluation.engine === void 0 || evaluation.remaining !== Infinity || evaluation.nesting >= MAX_EXPRESSION_NESTING) {
      return false;
    }
    if (this.#memo !== NO_MEMO) {
      const environment2 = environmentUnder(this.live, parent, below);
      if (!samePlace(this.#place, environment2) || !samePlace(this.#around, EMPTY2)) {
        this.#memo = NO_MEMO;
      }
    }
    this.reads = this.statics.captures(linked, node) ? { cells: NO_CELLS, inputs: NO_INPUTS, overridden: false, captured: true } : NO_READS;
    return true;
  }
  /**
   * The fragment the construction `node`, held directly at a block position under `parent` whose
   * content is `below`, makes in `scope`, with the overrides `around`, at namespace `ns`, made with no run,
   * and leaves its reads as {@link run} would: it reads no cell and no environment value, and it
   * captures no slot, since every slot it reads is a cell of the scope. Returns {@link INEXACT},
   * with nothing changed, where ordinary evaluation must decide (a forcing, an operation budget,
   * the nesting limit, a node that is no lazy construction); the caller then runs the node with
   * {@link run}.
   */
  heldFragment(scope, linked, declaration, node, parent, below, around, ns) {
    const evaluation = this.evaluation;
    if (this.forcing !== 0 || evaluation.engine === void 0 || evaluation.remaining !== Infinity || evaluation.nesting >= MAX_EXPRESSION_NESTING) {
      return INEXACT;
    }
    const table = this.statics.classes(linked);
    if (table.kind[node] !== Class.lazy) {
      return INEXACT;
    }
    const image = linked.module.artifact;
    const entry = image.entry("nodes", node);
    let typeName;
    let isData = false;
    switch (entry[0]) {
      case nodeKinds.element:
      case nodeKinds.component:
        typeName = image.string(entry[2]);
        break;
      case nodeKinds.record:
        typeName = image.string(entry[2]);
        isData = true;
        break;
      case nodeKinds.unionCase:
        typeName = `${image.string(entry[2])}.${image.string(entry[3])}`;
        isData = true;
        break;
      default:
        return INEXACT;
    }
    let environment2;
    if (this.#memo !== NO_MEMO) {
      environment2 = environmentUnder(this.live, parent, below);
      const forgets = !samePlace(this.#place, environment2) || !samePlace(this.#around, around);
      if (forgets) {
        this.#memo = NO_MEMO;
      }
      if (false) {
        shortcutCheck.kept += 1;
        shortcutCheck.keptPlaced += !isData && environment2.length > 0 ? 1 : 0;
        shortcutCheck.keptForgot += forgets ? 1 : 0;
        shortcutCheck.keptData += isData ? 1 : 0;
      }
    }
    if (isData) {
      environment2 ??= environmentUnder(this.live, parent, below);
    }
    const tnode = table.tnode[node];
    const fragment = new NxFragment(linked, declaration, 0, node, table.template[node], tnode, typeName, isData, EMPTY2, around, isData ? environment2 : EMPTY2, EMPTY2, tnode !== 0 ? ns : void 0, void 0, scope, true).value;
    this.reads = isData || this.statics.captures(linked, node) ? { cells: NO_CELLS, inputs: NO_INPUTS, overridden: isData, captured: this.statics.captures(linked, node) } : NO_READS;
    if (false) {
      this.heldFragments += 1;
    }
    return fragment;
  }
  /**
   * In the metered build under {@link shortcutCheck}, the state a value made with no run begins
   * in, which {@link recheck} takes; elsewhere `undefined`.
   */
  checkMark() {
    return false ? { memo: this.#memo, reads: this.reads } : void 0;
  }
  /**
   * Makes `made`, a value made with no run from the state `mark` holds, again by `run` from that
   * state and compares the two field by field, with the reads each leaves and whether each forgot
   * the kept results found at another place; a difference fails. The state the value made with no
   * run left stands after, even when the run throws, so that the check changes nothing the session
   * does. For an exact prop, `read` is the value read before it was normalized to the prop's type,
   * counted in `propsNormalized` where normalizing changed it.
   */
  recheck(mark, what, made, run, read) {
    if (true) {
      return;
    }
    const after = { memo: this.#memo, reads: this.reads };
    this.#memo = mark.memo;
    this.reads = mark.reads;
    let differs;
    try {
      const ran = run();
      differs = differenceOf(made, ran, "value") ?? differenceOf(after.reads, this.reads, "reads") ?? (after.memo === this.#memo ? void 0 : "the kept results found at another place");
    } finally {
      this.#memo = after.memo;
      this.reads = after.reads;
    }
    if (differs !== void 0) {
      internal(`A value made with no run (${what}) is not the run's: ${differs} differs.`);
    }
    shortcutCheck[what] += 1;
    if (what === "props" && differenceOf(read, made, "value") !== void 0) {
      shortcutCheck.propsNormalized += 1;
    }
  }
  /**
   * Runs `work` as a computation of `scope` in `environment`, at `at`, over a copy of the scope's
   * frame.
   */
  run(where, scope, environment2, around, at, ns, work) {
    const framed = frameOf(this.live, scope);
    const evaluation = this.evaluation;
    const context = {
      program: this.program,
      linked: where.linked,
      declaration: where.declaration,
      frame: framed.frame,
      evaluation,
      depth: 0
    };
    const outerCurrent = this.current;
    const outerOrigins = this.#origins;
    const outerExtra = this.#extra;
    this.current = scope;
    this.#origins = framed.origins;
    this.#extra = NO_EXTRA;
    const outerSite = false ? this.meter.enter(at) : void 0;
    const outerNs = this.keyNs;
    this.keyNs = ns;
    const outerPlace = this.#scopePlace;
    const outerBefore = this.#scopeBefore;
    this.#scopePlace = environment2;
    this.#scopeBefore = around.length;
    const flags = this.flags;
    const outerCaptured = flags.captured;
    const outerMadeData = flags.madeData;
    const outerMadeScoped = flags.madeScoped;
    flags.captured = false;
    flags.madeData = false;
    flags.madeScoped = false;
    const outerFrame = evaluation.renderFrame;
    const outerRead = evaluation.renderRead;
    const outerState = evaluation.renderState;
    evaluation.renderFrame = framed.frame;
    evaluation.renderRead = new Array(framed.frame.length);
    evaluation.renderState = framed.state;
    const tracks = evaluation.env.tracks;
    const track = newTrack("render");
    tracks?.push(track);
    const depth = tracks?.length;
    try {
      const value = this.inEnvironment(context, where.node, environment2, around, work);
      const read = evaluation.renderRead;
      let cells;
      for (let slot = 0; slot < read.length; slot += 1) {
        if (read[slot] === true) {
          const cell = framed.origins[slot];
          if (cell !== void 0) {
            if (cells === void 0) {
              cells = [cell];
            } else {
              cells.push(cell);
            }
          }
        }
      }
      for (const cell of this.#extra) {
        if (cells === void 0 || !cells.includes(cell)) {
          (cells ??= []).push(cell);
        }
      }
      this.reads = {
        cells: cells ?? NO_CELLS,
        inputs: track.hasInputs ? track.inputs : NO_INPUTS,
        overridden: track.low !== void 0 || flags.madeData,
        captured: flags.captured
      };
      return value;
    } finally {
      if (tracks !== void 0 && depth !== void 0) {
        tracks.length = depth - 1;
      }
      evaluation.renderFrame = outerFrame;
      evaluation.renderRead = outerRead;
      evaluation.renderState = outerState;
      flags.captured = outerCaptured;
      flags.madeData = outerMadeData;
      flags.madeScoped = outerMadeScoped;
      this.#scopePlace = outerPlace;
      this.#scopeBefore = outerBefore;
      this.keyNs = outerNs;
      if (outerSite !== void 0) {
        this.meter.enter(outerSite);
      }
      this.current = outerCurrent;
      this.#origins = outerOrigins;
      this.#extra = outerExtra;
    }
  }
  /** Runs `work` as no computation: what it makes belongs to no scope. */
  outside(work) {
    const outer = this.current;
    this.current = void 0;
    try {
      return work();
    } finally {
      this.current = outer;
    }
  }
};
function frameOf(live, scope) {
  const length = walkScopes(live, scope);
  const frame = new Array(length);
  const origins = new Array(length);
  for (let slot = 0; slot < length; slot += 1) {
    const value = scratchFrame[slot];
    if (value !== void 0) {
      frame[slot] = value;
      scratchFrame[slot] = void 0;
    }
    const origin = scratchOrigins[slot];
    if (origin !== void 0) {
      origins[slot] = origin;
      scratchOrigins[slot] = void 0;
    }
  }
  return { frame, origins, state: walkedState };
}
var NO_STATE = [0, 0];
function clearScratch(length) {
  for (let slot = 0; slot < length; slot += 1) {
    scratchFrame[slot] = void 0;
    scratchOrigins[slot] = void 0;
  }
}
var walkedState = NO_STATE;
var scratchFrame = [];
var scratchOrigins = [];
function walkScopes(live, scope, need) {
  let length = 0;
  let under = false;
  let state = NO_STATE;
  let at = scope;
  for (; ; ) {
    if (need !== void 0 && length > 0) {
      let bound = true;
      for (let index = 0; index < need.length; index += 1) {
        if (scratchFrame[need[index]] === void 0) {
          bound = false;
          break;
        }
      }
      if (bound) {
        break;
      }
    }
    const id = at.id;
    const slot = live.get(id);
    if (slot === void 0) {
      clearScratch(length);
      return internal("A scope of the live tree is gone.");
    }
    if (at.level !== OWN) {
      const level = levelAt(slot, at.level);
      if (level === void 0) {
        clearScratch(length);
        return internal("A scope of the live tree is gone.");
      }
      const made2 = level.made;
      if (at.body) {
        const props = level.props;
        const aliases = level.aliases;
        const first = level.cells + (made2 === void 0 ? 0 : made2.captures.length);
        for (let index = 0; index < props.length; index += 1) {
          const source = aliases.length === 0 ? void 0 : aliases[index];
          if (source === void 0) {
            length = bind(index, props[index], cellRef(CellKind.level, id, first + index), under, length);
          } else {
            length = bind(index, live.cell(source) ?? internal("An alias's cell is gone."), source, under, length);
          }
        }
        break;
      }
      if (made2 === void 0) {
        break;
      }
      const captures2 = made2.captures;
      for (let position = 0; position < captures2.length; position += 1) {
        const capture = captures2[position];
        length = bind(capture[0], capture[1], cellRef(CellKind.level, id, level.cells + position), under, length);
      }
      if (!made2.through) {
        break;
      }
      const creator2 = made2.creator === BODY ? { id, generation: at.generation, body: true, level: at.level - 1 } : made2.creator;
      if (creator2 === void 0) {
        break;
      }
      at = creator2;
      continue;
    }
    if (slot.kind === "root" || slot.kind === "realized") {
      const kind = slot.kind === "root" ? CellKind.arg : CellKind.param;
      const args = slot.args;
      for (let position = 0; position < args.length; position += 1) {
        const arg = args[position];
        length = bind(arg[0], arg[1], cellRef(kind, slot.kind === "root" ? 0 : id, position), under, length);
      }
      break;
    }
    if (slot.kind === "row") {
      length = bind(slot.itemSlot, slot.item, cellRef(CellKind.item, id, 0), under, length);
      if (slot.indexSlot !== void 0) {
        length = bind(slot.indexSlot, slot.index, cellRef(CellKind.index, id, 0), under, length);
      }
      if (slot.parent === void 0) {
        break;
      }
      at = scopeAt(live, slot.parent);
      under = true;
      continue;
    }
    if (slot.kind === "component" && at.body) {
      const props = slot.props;
      const aliases = slot.aliases;
      for (let index = 0; index < props.length; index += 1) {
        const source = aliases.length === 0 ? void 0 : aliases[index];
        if (source === void 0) {
          length = bind(index, props[index], cellRef(CellKind.prop, id, index), under, length);
        } else {
          length = bind(index, live.cell(source) ?? internal("An alias's cell is gone."), source, under, length);
        }
      }
      const first = props.length;
      const held = slot.state;
      for (let index = 0; index < held.length; index += 1) {
        length = bind(first + index, held[index], cellRef(CellKind.state, id, index), under, length);
      }
      if (state[0] === state[1]) {
        state = [first, first + held.length];
      }
      break;
    }
    if (slot.kind === "block" || slot.kind === "reserved") {
      clearScratch(length);
      return internal("A block is no scope.");
    }
    const made = slot.made;
    if (made === void 0) {
      break;
    }
    const captures = made.captures;
    for (let position = 0; position < captures.length; position += 1) {
      const capture = captures[position];
      length = bind(capture[0], capture[1], cellRef(CellKind.capture, id, position), under, length);
    }
    if (!made.through) {
      break;
    }
    const creator = made.creator === BODY ? { id, generation: at.generation, body: true, level: levelCount(slot) - 1 } : made.creator;
    if (creator === void 0) {
      break;
    }
    at = creator;
  }
  walkedState = state;
  return length;
}
function bind(slot, cell, origin, under, length) {
  const value = cell.value;
  if (under && value === void 0) {
    return length;
  }
  if (scratchFrame[slot] === void 0) {
    scratchFrame[slot] = value;
    scratchOrigins[slot] = origin;
  }
  return slot >= length ? slot + 1 : length;
}
function sameAsItself(value) {
  if (typeof value !== "object" || value === null) {
    return value === value;
  }
  if (value instanceof NxFragment) {
    return false;
  }
  if (Array.isArray(value)) {
    for (let index = 0; index < value.length; index += 1) {
      const item = value[index];
      if (typeof item === "object" ? !sameAsItself(item) : item !== item) {
        return false;
      }
    }
    return true;
  }
  if (isFunctionReference(value) || isActionHandler(value)) {
    return true;
  }
  for (const key in value) {
    const part = value[key];
    if (typeof part === "object" ? !sameAsItself(part) : part !== part) {
      return false;
    }
  }
  return true;
}
function sameWritten(left, right) {
  if (left === right) {
    if (typeof left !== "object" || left === null) {
      return typeof left !== "number" || left !== 0 || Object.is(left, right);
    }
    if (sameAsItself(left)) {
      return true;
    }
  }
  if (Array.isArray(left) || Array.isArray(right)) {
    if (!Array.isArray(left) || !Array.isArray(right) || left.length !== right.length) {
      return false;
    }
    return left.every((item, index) => sameWritten(item, right[index]));
  }
  if (!isObject(left) || !isObject(right) || isFunctionReference(left) || isFunctionReference(right)) {
    return isFunctionReference(left) && isFunctionReference(right) && left.declaration === right.declaration;
  }
  if (isActionHandler(left) || isActionHandler(right)) {
    return isActionHandler(left) && isActionHandler(right) && sameHandler(left, right);
  }
  if (left instanceof NxFragment || right instanceof NxFragment) {
    return false;
  }
  const keys = Object.keys(left);
  if (keys.length !== Object.keys(right).length) {
    return false;
  }
  return keys.every((key) => Object.prototype.hasOwnProperty.call(right, key) && sameWritten(left[key], right[key]));
}
function deriveProps(linked, ir, tnode, node) {
  const found = ir?.nodes[tnode];
  if (ir === void 0 || found === void 0) {
    return void 0;
  }
  const image = linked.module.artifact;
  const entry = image.entry("nodes", node);
  if (entry[0] !== nodeKinds.component) {
    return internal("A component's template node is no component construction.");
  }
  const target = resolveReference(linked, entry[1], image.string(entry[2]));
  const component = target.declaration.kind;
  if (component.tag !== "component") {
    return internal("A component construction names no component.");
  }
  const written3 = propertiesOf(image, node);
  const contentProp = written3.content === 0 ? -1 : component.props.findIndex((field) => field.isContent);
  const parts = component.props.map(() => []);
  const emits = component.emits.map(() => void 0);
  const holes = [];
  for (let offset = 0; offset < found.holeCount; offset += 1) {
    const hole = ir.holes[found.holeStart + offset];
    if (hole === void 0) {
      break;
    }
    let reads = false;
    const handler = hole.field !== NX_IR_NONE && (hole.field & HANDLER_FIELD) !== 0;
    const index = (hole.field & ~HANDLER_FIELD) >>> 0;
    let targeted;
    if (hole.kind === IrHoleKind.value && handler) {
      if (index >= emits.length) {
        return void 0;
      }
      emits[index] = offset;
      targeted = { emit: index };
    } else if (!handler && (hole.kind === IrHoleKind.value || hole.kind === IrHoleKind.items || hole.kind === IrHoleKind.default)) {
      const field = component.props[index];
      const entries = parts[index];
      if (field === void 0 || entries === void 0) {
        return void 0;
      }
      if (hole.kind === IrHoleKind.default) {
        const fallback = hole.node !== NX_IR_NONE ? hole.node : field.default >= 0 ? field.default : void 0;
        if (fallback === void 0) {
          return void 0;
        }
        const slots = slotsRead(target.linked, fallback);
        if (hole.extra !== 0 || slots.some(([slot]) => slot >= index)) {
          return void 0;
        }
        reads = slots.length > 0;
      }
      entries.push([hole.position, { hole: offset }]);
      targeted = { prop: index };
    } else {
      return void 0;
    }
    holes.push({
      node: hole.node,
      default: hole.kind === IrHoleKind.default,
      reads,
      target: targeted,
      alias: hole.kind === IrHoleKind.value && !handler && (hole.extra & ALIAS) !== 0
    });
  }
  const fixed = [];
  const add = (field, position, at) => {
    const entries = parts[field];
    if (entries === void 0) {
      return false;
    }
    entries.push([position, { fixed: fixed.length }]);
    fixed.push(at);
    return true;
  };
  for (let index = 0; index < found.staticCount; index += 1) {
    const held = ir.statics[found.staticStart + index];
    if (held !== void 0 && !add(held.field, held.position, held.node)) {
      return void 0;
    }
  }
  for (const child of ir.nodes) {
    if (child.parent === tnode && !add(child.field, child.position, child.node)) {
      return void 0;
    }
  }
  const props = [];
  for (let index = 0; index < parts.length; index += 1) {
    const entries = parts[index];
    const content = contentProp === index;
    if (entries.length > 1 && !content) {
      return void 0;
    }
    entries.sort((left, right) => left[0] - right[0]);
    props.push({ parts: entries.map(([, part]) => part), content });
  }
  return { first: found.holeStart, holes, fixed, props, emits };
}
function pastLimit(name, value, what) {
  failLimit({ name, value }, `The output holds more than the ${value} ${what} ${name} allows.`);
}

// dist/src/session/bodies.js
function fieldOf(at) {
  return at.fields[at.field] ?? internal("A template names a field its declaration does not hold.");
}
function normalized(engine, at, items, value) {
  const field = fieldOf(at);
  const context = {
    program: engine.program,
    linked: at.linked,
    declaration: at.declaration,
    frame: [],
    evaluation: engine.evaluation,
    depth: 0
  };
  const ty = !items ? field.ty : { kind: "seq", item: field.ty.kind === "seq" ? field.ty.item : field.ty, mayBeEmpty: true, mayBeMany: true };
  const name = at.declaration.name;
  return normalizeValue(context, ty, value, at.props ? `${name} props.${field.name}` : `${name}.${field.name}`);
}
function defaultValue(engine, context, at, written3, construction) {
  const field = fieldOf(at);
  const node = written3 ?? (field.default >= 0 ? field.default : internal("A default hole's field declares no default."));
  if (slotsRead(at.linked, node).length === 0) {
    const declared = {
      program: engine.program,
      linked: at.linked,
      declaration: at.declaration,
      frame: [],
      evaluation: engine.evaluation,
      depth: 0
    };
    try {
      return normalized(engine, at, false, evalNode(node, declared));
    } catch (error) {
      engine.evaluation.defaultFailed = true;
      throw error;
    }
  }
  const whole = forcing(engine.evaluation, () => evalPlain(construction, context));
  if (!isObject(whole)) {
    return internal("A construction gave no record.");
  }
  return Object.prototype.hasOwnProperty.call(whole, field.name) ? whole[field.name] : [];
}
function finishProp(engine, at, content, values) {
  let value;
  if (content) {
    const items = [];
    for (const each of values) {
      if (Array.isArray(each)) {
        items.push(...each);
      } else {
        items.push(each);
      }
    }
    value = items.length === 1 && !admitsMany(fieldOf(at).ty) ? items[0] : items;
  } else {
    value = values.length > 0 ? values[0] : [];
  }
  return normalized(engine, at, false, value);
}
function loopItems(context, node, entry, iterable) {
  if (entry[0] === nodeKinds.forRange) {
    const range = integerRange(iterable);
    if (range === void 0) {
      fail("nx-ir-for", "For expression iterable must evaluate to a Range record with integer bounds.", context, node);
    }
    const limit = context.evaluation.maxRangeLength;
    if (range.count > limit) {
      failLimit({ name: "maxRangeLength", value: limit }, `Iterating this range would run the loop body ${range.count} times, above the maxRangeLength limit of ${limit}.`, context, node);
    }
    const start2 = range.start;
    return { count: range.count, item: (position) => start2 + position, listed: true };
  }
  if (Array.isArray(iterable)) {
    return { count: iterable.length, item: (position) => iterable[position], listed: true };
  }
  return isEmptyValue(iterable) ? { count: 0, item: () => [], listed: true } : { count: 1, item: () => iterable, listed: false };
}
var irBodies = {
  run(body, context, engine) {
    const image = context.linked.module.artifact;
    switch (body.what) {
      case "condition":
        return takenBranch(context, image.entry("nodes", body.node), body.node);
      case "items": {
        const entry = image.entry("nodes", body.node);
        const looped = loopItems(context, body.node, entry, evalNode(entry[5], context));
        let keys;
        if (entry.length > 7) {
          keys = [];
          const itemSlot = entry[1];
          const indexSlot = entry[3];
          const keyNode = entry[7];
          const frame = context.frame;
          const evaluation = context.evaluation;
          let read = engine.bodies === irBodies && evaluation.remaining === Infinity ? engine.statics.exact(context.linked, keyNode) : void 0;
          if (read !== void 0 && (evaluation.nesting + read.depth > MAX_EXPRESSION_NESTING || !read.slots.every((slot) => slot === itemSlot || slot === indexSlot))) {
            read = void 0;
          }
          if (read !== void 0 && looped.count > 0 && frame === evaluation.renderFrame) {
            for (const slot of read.slots) {
              evaluation.renderRead[slot] = true;
            }
          }
          for (let position = 0; position < looped.count; position += 1) {
            frame[itemSlot] = looped.item(position);
            if (indexSlot !== NX_IR_NONE) {
              frame[indexSlot] = position;
            }
            const found = read === void 0 ? INEXACT : read.run(frame);
            keys.push(force(context, found === INEXACT ? evalNode(keyNode, context) : found));
          }
        }
        return { ...looped, keys };
      }
      case "block":
        return void 0;
      case "override": {
        const override = provideCells(image.entry("nodes", body.node)).overrides[body.index];
        return override === void 0 ? internal("A provide scope has no such override.") : overrideEntry(context, body.node, override);
      }
      case "leaf":
      case "content":
        return evalNode(body.node, context);
      case "entry": {
        let node = body.node;
        for (; ; ) {
          const entry = image.entry("nodes", node);
          if (entry[0] !== nodeKinds.if && entry[0] !== nodeKinds.ifIs) {
            return evalNode(node, context);
          }
          const taken2 = takenBranch(context, entry, node);
          body.branches.push(taken2 ?? NX_IR_NONE);
          if (taken2 === void 0) {
            return [];
          }
          node = taken2;
        }
      }
      case "default":
        return defaultValue(engine, context, body.field, body.default, body.construction);
      case "group": {
        const { entries, fields } = body.info;
        const values = fields.map(() => void 0);
        for (const [target, node] of entries) {
          const value = evalNode(node, context);
          if (target !== void 0) {
            values[target] = value;
            continue;
          }
          if (!isObject(value) || value instanceof NxFragment) {
            fail("nx-ir-type", "Expected a property binding bag.");
          }
          for (const [name, held] of Object.entries(value)) {
            if (name === "$type") {
              continue;
            }
            const at = fields.findIndex((field) => field.name === name);
            if (at >= 0) {
              values[at] = held;
            }
          }
        }
        fields.forEach((field, index) => {
          const set = values[index];
          values[index] = void 0;
          if (set !== void 0) {
            if (field.field === void 0) {
              values[index] = set;
              return;
            }
            const fitted = normalized(engine, field.field, false, set);
            if (!(admitsEmpty(fieldOf(field.field).ty) && isEmptyValue(fitted))) {
              values[index] = fitted;
            }
          } else if (field.field !== void 0 && field.default !== void 0) {
            values[index] = engine.body({
              what: "default",
              module: body.module,
              node: body.node,
              sites: [false ? holeSite(body.module, body.template, field.default.hole) : NO_SITE],
              field: field.field,
              default: field.default.node,
              construction: body.construction
            }, context);
          }
        });
        return values;
      }
      case "prop": {
        const hole = body.holes.holes[body.index] ?? internal("A component's template node has no such hole.");
        const component = body.target.declaration.kind;
        if (component.tag !== "component") {
          return internal("A component instance's declaration is no component.");
        }
        if ("emit" in hole.target) {
          const emit = component.emits[hole.target.emit] ?? internal("A template names an emit its component does not declare.");
          const key = `on${emit.name}`;
          const value2 = evalNode(hole.node, context);
          return splitHandlerProperties(body.target.linked, body.target.declaration, { [key]: value2 }, `${body.target.declaration.name} props`).handlers.get(key);
        }
        const prop = hole.target.prop;
        const at = { ...body.target, fields: component.props, field: prop, props: true };
        if (hole.default) {
          const written3 = hole.node !== NX_IR_NONE ? hole.node : void 0;
          if (!hole.reads) {
            return defaultValue(engine, context, at, written3, body.construction);
          }
          const field = fieldOf(at);
          const node = written3 ?? (field.default >= 0 ? field.default : internal("A default hole's field declares no default."));
          const declared = { ...context, linked: at.linked, declaration: at.declaration };
          try {
            return normalized(engine, at, false, evalNode(node, declared));
          } catch (error) {
            engine.evaluation.defaultFailed = true;
            throw error;
          }
        }
        const value = evalNode(hole.node, context);
        const parts = body.holes.props[prop];
        return parts !== void 0 && onlyHole(parts) !== void 0 ? finishProp(engine, at, parts.content, [value]) : value;
      }
      case "fixed":
        return body.nodes.map((node) => evalNode(node, context));
      case "props":
        return evalPlain(body.node, context);
      case "state": {
        const declaration = body.component;
        const component = declaration.kind;
        if (component.tag !== "component") {
          return internal("A component instance names no component.");
        }
        const frame = context.frame;
        const first = component.props.length;
        frame.length = first;
        normalizeFields(context.program, context.linked, declaration, component.state, {}, frame, `${declaration.name} state`, false, context.evaluation);
        const state = [];
        for (let index = 0; index < component.state.length; index += 1) {
          const value = forceHeld(context, frame[first + index] ?? [], true);
          state.push(forcing(context.evaluation, () => settleValue(context, value)));
        }
        return state;
      }
      case "arguments": {
        const declaration = body.function;
        const kind = declaration.kind;
        if (kind.tag !== "function") {
          return internal("The root names no function.");
        }
        const read = readNamedHostArguments(body.arguments, kind.params, context.evaluation);
        return bindParameters(context.program, context.linked, declaration, read, context.evaluation, 0, true).frame;
      }
      case "parameters":
        return bindParameters(context.program, context.linked, body.function, body.values, context.evaluation, 0, false).frame;
    }
  }
};

// dist/src/session/commit.js
import { encodeBatch } from "@nx-lang/value-stream";
var SV_ABSENT = { tag: "absent" };
var SV_EMPTY = { tag: "empty" };
var TYPE_ENTRY = "$type";
var unencodable = (message) => fail("nx-ir-templates", message);
function compareNames(left, right) {
  const a = Array.from(left, (character) => character.codePointAt(0));
  const b = Array.from(right, (character) => character.codePointAt(0));
  const length = Math.min(a.length, b.length);
  for (let index = 0; index < length; index += 1) {
    if (a[index] !== b[index]) {
      return a[index] - b[index];
    }
  }
  return a.length - b.length;
}
function numberValue(value, hint) {
  return writesAsInt(value, hint) ? { tag: "int", value: BigInt(value) } : { tag: "float", value };
}
var checked = /* @__PURE__ */ new WeakMap();
function typeStatic(schema, value, hint) {
  switch (value.tag) {
    case "bool":
      return value;
    case "int":
      return value;
    case "float":
      return numberValue(value.value, hint);
    case "string": {
      const found = schema.resolveCase(value.value, hint);
      return found === void 0 ? value : { tag: "case", type: found[0], index: found[1] };
    }
    case "array":
      return value.items.length === 0 ? SV_EMPTY : { tag: "list", items: value.items.map((item) => typeStatic(schema, item, hint)) };
    case "record": {
      const key = schema.resolveType(value.typeName, hint);
      if (key === void 0) {
        const entries = [[TYPE_ENTRY, { tag: "string", value: value.typeName }]];
        for (const [name, held] of value.properties) {
          entries.push([name, typeStatic(schema, held, DECLARED_ANY)]);
        }
        entries.sort((left, right) => compareNames(left[0], right[0]));
        return { tag: "open", entries };
      }
      const type = schema.get(key);
      const fields = value.properties.map(([name, held]) => {
        const index = schema.fieldIndex(key, name);
        if (index === void 0) {
          return unencodable(`${type.name} has no field ${name}`);
        }
        return [index, typeStatic(schema, held, type.fields[index].declared)];
      });
      fields.sort((left, right) => left[0] - right[0]);
      return { tag: "record", type: key, fields };
    }
  }
}
function eachString(value, visit2) {
  switch (value.tag) {
    case "string":
      visit2(value.value);
      return;
    case "function":
      visit2(value.module);
      visit2(value.name);
      return;
    case "list":
      for (const item of value.items) {
        eachString(item, visit2);
      }
      return;
    case "record":
      for (const [, held] of value.fields) {
        eachString(held, visit2);
      }
      return;
    case "open":
      for (const [name, held] of value.entries) {
        visit2(name);
        eachString(held, visit2);
      }
      return;
    default:
      return;
  }
}
var NO_TOKENS = /* @__PURE__ */ new Map();
var NO_DEFS = [];
var Walk = class {
  schema;
  sent;
  bytes;
  defining;
  strings = [];
  types = [];
  templates = [];
  defs;
  tokens;
  /** The op being walked. */
  at = 0;
  #inProgress = /* @__PURE__ */ new Set();
  /** Whether the strings being numbered are a type's or a template's, which are never freed. */
  #pinning = false;
  /**
   * With `bytes` the walk writes wire entries, and without it only numbers. Without `bytes`,
   * `defining` says whether it also lists what it defined, for a sink that is told each type and
   * template.
   */
  constructor(schema, sent, bytes, defining = !bytes) {
    this.schema = schema;
    this.sent = sent;
    this.bytes = bytes;
    this.defining = defining;
    this.#checking = !bytes && !defining;
  }
  /**
   * Whether the walk only checks, for a render whose value sink reads the schema itself: nothing
   * receives a string's id, so no string is numbered, and a template found encodable against this
   * schema is not walked again. Types and handler tokens are numbered as on the other paths.
   */
  #checking;
  string(text, pinning = this.#pinning) {
    if (this.#checking) {
      return 0;
    }
    const [id, given] = this.sent.stringId(text, pinning);
    if (given) {
      this.strings.push(text);
    }
    return id;
  }
  /**
   * The wire id of a type, given on its first use. A type gets its id after the types its entry
   * names: its union, then the action type of each field in field order. The entry's strings then
   * get theirs: the module, the name, each field's name and each case.
   */
  type(key) {
    const sent = this.sent.typeId(key);
    if (sent !== void 0) {
      return sent;
    }
    const type = this.schema.get(key);
    if (this.#inProgress.has(key)) {
      return unencodable(`type ${type.name} names itself through its union or an action type`);
    }
    this.#inProgress.add(key);
    if (type.union !== void 0) {
      this.type(type.union);
    }
    for (const field of type.fields) {
      if (field.action !== void 0) {
        this.type(field.action);
      }
    }
    const id = this.sent.addType(key);
    const named = (other) => this.sent.typeId(other) ?? unencodable(`type ${this.schema.get(other).name} is named before it was sent`);
    const union = type.union === void 0 ? null : named(type.union);
    if (this.bytes) {
      const module = type.module === void 0 ? null : this.string(type.module, true);
      const name = this.string(type.name, true);
      const fields = type.fields.map((field) => ({
        name: this.string(field.name, true),
        valueKind: field.valueKind,
        occurrence: field.occurrence,
        flags: field.content ? 1 : 0,
        actionType: field.action === void 0 ? null : named(field.action)
      }));
      const cases = type.cases.map((entry) => this.string(entry, true));
      this.types.push({ id, kind: type.kind, flags: type.update ? 1 : 0, module, name, ns: type.ns, union, case: type.case ?? null, fields, cases });
    } else {
      if (type.module !== void 0) {
        this.string(type.module, true);
      }
      this.string(type.name, true);
      for (const field of type.fields) {
        this.string(field.name, true);
      }
      for (const entry of type.cases) {
        this.string(entry, true);
      }
    }
    if (!this.bytes && this.defining) {
      (this.defs ??= []).push({
        at: this.at,
        type: {
          id,
          kind: type.kind,
          flags: type.update ? 1 : 0,
          module: type.module ?? null,
          name: type.name,
          ns: type.ns,
          union,
          case: type.case ?? null,
          fields: type.fields.map((field) => ({
            name: field.name,
            valueKind: field.valueKind,
            occurrence: field.occurrence,
            flags: field.content ? 1 : 0,
            actionType: field.action === void 0 ? null : named(field.action)
          })),
          cases: type.cases
        }
      });
    }
    this.#inProgress.delete(key);
    return id;
  }
  handler(handle) {
    const token = this.sent.sendHandler(handle);
    (this.tokens ??= /* @__PURE__ */ new Map()).set(handle, token);
    return token;
  }
  /** A value as the wire carries it. */
  value(value) {
    switch (value.tag) {
      case "absent":
      case "empty":
      case "bool":
      case "int":
      case "float":
      case "node":
        return value;
      case "string":
        return { tag: "string", id: this.string(value.value) };
      case "case":
        return { tag: "case", type: this.type(value.type), index: value.index };
      case "list":
        return { tag: "list", items: value.items.map((item) => this.value(item)) };
      case "record": {
        const type = this.type(value.type);
        return { tag: "record", type, fields: this.fields(value.fields) };
      }
      case "open":
        return { tag: "open", entries: this.named(value.entries) };
      case "handler": {
        const token = this.handler(value.handle);
        return { tag: "handler", token, side: 0, action: this.type(value.action) };
      }
      case "function": {
        const module = this.string(value.module);
        return { tag: "function", module, name: this.string(value.name) };
      }
    }
  }
  /**
   * Numbers what a value uses, for a sink: its strings, its types and its handlers, in the order
   * the wire writes them ({@link value}), with nothing allocated.
   */
  number(value) {
    switch (value.tag) {
      case "string":
        this.string(value.value);
        return;
      case "function":
        this.string(value.module);
        this.string(value.name);
        return;
      case "case":
        this.type(value.type);
        return;
      case "list":
        for (const item of value.items) {
          this.number(item);
        }
        return;
      case "record":
        this.type(value.type);
        for (const [, held] of value.fields) {
          this.number(held);
        }
        return;
      case "open":
        for (const [name, held] of value.entries) {
          this.string(name);
          this.number(held);
        }
        return;
      case "handler":
        this.handler(value.handle);
        this.type(value.action);
        return;
      default:
        return;
    }
  }
  fields(fields) {
    return fields.map(([index, value]) => [index, this.value(value)]);
  }
  named(entries) {
    return entries.map(([name, value]) => {
      const id = this.string(name);
      return [id, this.value(value)];
    });
  }
  /** The id of a stream template, given on its first instantiation, after the types and strings its entry names. */
  template(key, template) {
    const sent = this.sent.templateId(key);
    if (sent !== void 0) {
      return sent;
    }
    const outer = this.#pinning;
    this.#pinning = true;
    let id;
    try {
      if (this.bytes) {
        const tnodes = template.tnodes.map((tnode) => {
          const type = this.type(tnode.type);
          const statics2 = tnode.statics.map(([field, position, value]) => ({
            field,
            position: position ?? null,
            value: this.value(typeStatic(this.schema, value, this.schema.get(tnode.type).fields[field]?.declared ?? DECLARED_ANY))
          }));
          return {
            type,
            addressable: tnode.addressable,
            parent: tnode.parent ?? null,
            field: tnode.field ?? null,
            position: tnode.position ?? null,
            statics: statics2
          };
        });
        const holes = template.holes.map((hole) => ({ tnode: hole.tnode, field: hole.field, position: hole.position ?? null, kind: hole.kind }));
        id = this.sent.addTemplate(key);
        this.templates.push({ id, tnodes, holes });
      } else if (!this.defining) {
        let passed = checked.get(this.schema);
        if (passed === void 0) {
          passed = /* @__PURE__ */ new WeakSet();
          checked.set(this.schema, passed);
        }
        if (!passed.has(template)) {
          for (const tnode of template.tnodes) {
            this.type(tnode.type);
            const fields = this.schema.get(tnode.type).fields;
            for (const [field, , value] of tnode.statics) {
              this.number(typeStatic(this.schema, value, fields[field]?.declared ?? DECLARED_ANY));
            }
          }
          passed.add(template);
        }
        id = this.sent.addTemplate(key);
      } else {
        const tnodes = template.tnodes.map((tnode) => {
          const type = this.type(tnode.type);
          const statics2 = tnode.statics.map(([field, position, value]) => {
            const typed = typeStatic(this.schema, value, this.schema.get(tnode.type).fields[field]?.declared ?? DECLARED_ANY);
            this.number(typed);
            return { field, position: position ?? null, value: typed };
          });
          return {
            type,
            addressable: tnode.addressable,
            parent: tnode.parent ?? null,
            field: tnode.field ?? null,
            position: tnode.position ?? null,
            statics: statics2
          };
        });
        const holes = template.holes.map((hole) => ({ tnode: hole.tnode, field: hole.field, position: hole.position ?? null, kind: hole.kind }));
        id = this.sent.addTemplate(key);
        (this.defs ??= []).push({ at: this.at, template: { id, tnodes, holes } });
      }
    } finally {
      this.#pinning = outer;
    }
    return id;
  }
  op(op) {
    switch (op.op) {
      case "root":
        return { op: "root", value: this.value(op.value) };
      case "create": {
        const type = this.type(op.type);
        return { op: "create", node: op.node, type, fields: this.fields(op.fields) };
      }
      case "createOpen":
        return { op: "create", node: op.node, type: null, fields: this.named(op.named) };
      case "instance": {
        const template = this.template(op.key, op.template);
        return { op: "instance", base: op.base, template, values: op.values.map((value) => this.value(value)) };
      }
      case "set":
        return { op: "set", node: op.node, field: op.field, value: this.value(op.value) };
      case "listSplice":
        return {
          op: "listSplice",
          node: op.node,
          field: op.field,
          position: op.position,
          remove: op.remove,
          values: op.values.map((value) => this.value(value))
        };
      case "listSet":
        return { op: "listSet", node: op.node, field: op.field, position: op.position, value: this.value(op.value) };
      case "listMove":
        return op;
      case "free":
        return op;
      case "itemRealize":
        return { op: "itemRealize", node: op.node, field: op.field, item: op.item, index: op.index, value: this.value(op.value) };
      case "itemIndex":
        return op;
      case "itemRelease":
        return op;
    }
  }
  /** Numbers what an op uses, for a sink. */
  numberOp(op) {
    switch (op.op) {
      case "root":
      case "set":
      case "listSet":
      case "itemRealize":
        this.number(op.value);
        return;
      case "create":
        this.type(op.type);
        for (const [, value] of op.fields) {
          this.number(value);
        }
        return;
      case "createOpen":
        for (const [name, value] of op.named) {
          this.string(name);
          this.number(value);
        }
        return;
      case "instance":
        this.template(op.key, op.template);
        for (const value of op.values) {
          this.number(value);
        }
        return;
      case "listSplice":
        for (const value of op.values) {
          this.number(value);
        }
        return;
      default:
        return;
    }
  }
};
function commit(schema, sent, ops, header, bytes, defining = !bytes) {
  const walk = new Walk(schema, sent, bytes, defining);
  if (!bytes) {
    for (let at = 0; at < ops.length; at += 1) {
      walk.at = at;
      walk.numberOp(ops[at]);
    }
    const unheld = sent.freeStrings();
    sent.freeReleased();
    const says = header.reset || ops.length > 0 || unheld.length > 0;
    return { batch: void 0, says, defs: walk.defs ?? NO_DEFS, tokens: walk.tokens ?? NO_TOKENS };
  }
  const firstId = sent.nextString;
  const encoded = new Array(ops.length);
  for (let at = 0; at < ops.length; at += 1) {
    walk.at = at;
    encoded[at] = walk.op(ops[at]);
  }
  const freed = sent.freeStrings();
  const frees = [];
  for (const id of freed) {
    const last = frees[frees.length - 1];
    if (last !== void 0 && last[0] + last[1] === id) {
      last[1] += 1;
    } else {
      frees.push([id, 1]);
    }
  }
  sent.freeReleased();
  const tokens = walk.tokens ?? NO_TOKENS;
  if (!header.reset && encoded.length === 0 && walk.strings.length === 0 && walk.types.length === 0 && walk.templates.length === 0 && frees.length === 0) {
    return { batch: void 0, says: false, defs: NO_DEFS, tokens };
  }
  const batch = {
    header: { reset: header.reset, direction: 0, epoch: header.epoch, sequence: header.sequence },
    strings: { firstId, strings: walk.strings },
    types: walk.types,
    templates: walk.templates,
    ops: encoded,
    frees
  };
  return { batch: encodeBatch(batch), says: true, defs: NO_DEFS, tokens };
}

// dist/src/session/mirror-value.js
import { FIELD_FLAG_CONTENT, HostMirror, Occurrence as Occurrence2, TYPE_FLAG_UPDATE, TypeKind as TypeKind2 } from "@nx-lang/value-stream";

// dist/src/session/options.js
var NX_DEFAULT_MAX_FUEL = 1e7;
var NX_DEFAULT_MAX_INSTANCE_DEPTH = 500;
var NX_DEFAULT_MAX_COMPONENT_DEPTH = 100;
var NX_DEFAULT_MAX_LIVE_NODES = 1e6;
var NX_DEFAULT_MAX_LIVE_ITEMS = 4e6;
var NX_DEFAULT_MAX_BATCH_CELLS = 1 << 24;
var defaults = {
  maxFuel: NX_DEFAULT_MAX_FUEL,
  maxInstanceDepth: NX_DEFAULT_MAX_INSTANCE_DEPTH,
  maxComponentDepth: NX_DEFAULT_MAX_COMPONENT_DEPTH,
  maxLiveNodes: NX_DEFAULT_MAX_LIVE_NODES,
  maxLiveItems: NX_DEFAULT_MAX_LIVE_ITEMS,
  maxBatchCells: NX_DEFAULT_MAX_BATCH_CELLS,
  maxCallDepth: NX_DEFAULT_MAX_CALL_DEPTH,
  maxRangeLength: NX_DEFAULT_MAX_RANGE_LENGTH
};
function readSessionLimits(options) {
  const read = (name) => {
    const value = options[name];
    if (value !== void 0 && !(typeof value === "number" && Number.isSafeInteger(value) && value >= 0)) {
      fail("nx-ir-options", `The ${name} option must be a non-negative safe integer, got ${String(value)}.`);
    }
    return value;
  };
  return {
    maxFuel: read("maxFuel") ?? defaults.maxFuel,
    maxInstanceDepth: read("maxInstanceDepth") ?? defaults.maxInstanceDepth,
    maxComponentDepth: read("maxComponentDepth") ?? defaults.maxComponentDepth,
    maxLiveNodes: read("maxLiveNodes") ?? defaults.maxLiveNodes,
    maxLiveItems: read("maxLiveItems") ?? defaults.maxLiveItems,
    maxBatchCells: read("maxBatchCells") ?? defaults.maxBatchCells,
    maxCallDepth: read("maxCallDepth") ?? defaults.maxCallDepth,
    maxRangeLength: read("maxRangeLength") ?? defaults.maxRangeLength,
    maxInputSize: read("maxInputSize")
  };
}

// dist/src/session/identity.js
function quoted(text) {
  let out = '"';
  for (const char of text) {
    const code = char.codePointAt(0);
    switch (char) {
      case '"':
        out += '\\"';
        break;
      case "\\":
        out += "\\\\";
        break;
      case "\n":
        out += "\\n";
        break;
      case "\r":
        out += "\\r";
        break;
      case "	":
        out += "\\t";
        break;
      case "\0":
        out += "\\0";
        break;
      default:
        out += code < 32 || code >= 127 && code < 160 ? `\\u{${code.toString(16)}}` : char;
    }
  }
  return `${out}"`;
}
var floatBits = new DataView(new ArrayBuffer(8));
function signature(value, moduleOf) {
  if (value === null || value === void 0) {
    return "[]";
  }
  switch (typeof value) {
    case "boolean":
      return String(value);
    case "number": {
      if (Number.isInteger(value) && !Object.is(value, -0)) {
        return String(value);
      }
      floatBits.setFloat64(0, value);
      return `f${floatBits.getBigUint64(0).toString(16)}`;
    }
    case "string":
      return quoted(value);
    default:
  }
  if (Array.isArray(value)) {
    return `[${value.map((item) => `${signature(item, moduleOf)},`).join("")}]`;
  }
  const held = value;
  if (held instanceof NxFragment) {
    const captures = held.frame.filter((slot) => slot !== void 0).map((slot) => `${signature(slot, moduleOf)},`).join("");
    return `<${moduleOf(held.linked)}.${held.template}.${held.tnode}(${captures})>`;
  }
  if (isFunctionReference(held)) {
    return `fn ${held.linked.module.identity}::${held.declaration.name}`;
  }
  if (isActionHandler(held)) {
    return `h ${held.linked.module.identity}::${held.node}`;
  }
  const record = value;
  const type = typeof record.$type === "string" ? record.$type : "";
  const fields = Object.entries(record).filter(([name]) => name !== "$type").map(([name, field]) => `${name}=${signature(field, moduleOf)},`);
  return `${type}{${fields.join("")}}`;
}
var Ordinals = class {
  #next = /* @__PURE__ */ new Map();
  /** The step of the next instance of a component with these keys. */
  step(module, name, keys) {
    const kind = JSON.stringify([module, name, keys]);
    const ordinal = this.#next.get(kind) ?? 0;
    this.#next.set(kind, ordinal + 1);
    return { module, name, keys, ordinal };
  }
};
function writtenReloadPath(path, qualified) {
  return path.map((step) => {
    const name = qualified(step.name) ? `${step.module}::${step.name}` : step.name;
    const keys = step.keys.length === 0 ? "" : `[${step.keys.join(",")}]`;
    return `${name}${keys}#${step.ordinal}`;
  }).join("/");
}
function reloadStates(live, moduleOf) {
  const out = [];
  const enter = (at, component, under, keys) => {
    const step = under.ordinals.step(component.linked.module.identity, component.declaration.name, keys.slice());
    const inside = { path: [...under.path, step], ordinals: new Ordinals() };
    out.push({ id: at, path: inside.path, module: component.module, index: component.declaration.index, state: component.state.map((cell) => cell.value) });
    return inside;
  };
  const walk = (id, under, keys) => {
    const levels = id === void 0 ? [] : live.levels(id);
    if (levels.length === 0) {
      own(id, under, keys);
      return;
    }
    let inside = enter(atLevel(id, 0), levels[0], under, keys);
    for (let index = 1; index < levels.length; index += 1) {
      inside = enter(atLevel(id, index), levels[index], inside, []);
    }
    own(id, inside, []);
  };
  const own = (id, under, keys) => {
    const slot = id === void 0 ? void 0 : live.get(id);
    switch (slot?.kind) {
      case void 0:
      case "reserved":
        return;
      case "root":
        walk(slot.child, under, keys);
        return;
      case "component": {
        const inside = enter(atOwn(slot.id), slot, under, keys);
        walk(slot.body, inside, []);
        return;
      }
      // The realized items of an instance are not walked: they take no part in a reload.
      case "instance":
        for (const hole of slot.holes) {
          walk(hole, under, keys);
        }
        return;
      case "realized":
        return;
      case "block": {
        const content = slot.content;
        switch (content.kind) {
          case "leaf": {
            const placed = [];
            for (const item of content.items) {
              placedSlots(item.placed, placed);
            }
            for (const inner of placed) {
              walk(inner, under, keys);
            }
            return;
          }
          case "if":
          case "provide":
            walk(content.body, under, keys);
            return;
          case "for":
            for (const row of content.rows) {
              walk(row, under, keys);
            }
            return;
          case "seq":
            for (const element2 of content.elements) {
              walk(element2, under, keys);
            }
            return;
        }
        return;
      }
      case "row":
        if (slot.key !== void 0) {
          keys.push(signature(slot.key, moduleOf));
        }
        walk(slot.body, under, keys);
        if (slot.key !== void 0) {
          keys.pop();
        }
    }
  };
  walk(ROOT, { path: [], ordinals: new Ordinals() }, []);
  return out;
}
function enclosingInstance(live, id, moduleOf) {
  const keys = [];
  const slotId = atId(id);
  if (isLevel(id) || live.levelCount(slotId) > 0) {
    const inner = live.position(slotId, isLevel(id) ? levelOf(id) : Number.MAX_SAFE_INTEGER);
    const above = live.up(inner);
    if (above !== void 0 && atId(above) === slotId) {
      return [above, keys];
    }
  }
  let found;
  for (let at = live.get(slotId)?.parent; at !== void 0; ) {
    const slot = live.get(at);
    if (slot === void 0) {
      break;
    }
    if (slot.levels !== void 0 && slot.kind !== "component") {
      found = atLevel(at, live.levelCount(at) - 1);
      break;
    }
    if (slot.kind === "component") {
      found = atOwn(at);
      break;
    }
    if (slot.kind === "row" && slot.key !== void 0) {
      keys.push(signature(slot.key, moduleOf));
    }
    at = slot.parent;
  }
  return [found, keys.reverse()];
}

// dist/src/session/items.js
var ITEM = "nx-session-item";
var WHOLE_CALL = ["maxFuel", "maxLiveNodes", "maxLiveItems", "maxBatchCells"];
function wholeCall(error) {
  return error.diagnostics.some((diagnostic) => diagnostic.limit !== void 0 && WHOLE_CALL.includes(diagnostic.limit.name));
}
function hitLimit(error) {
  return error.diagnostics.some((diagnostic) => diagnostic.limit !== void 0);
}
function contextAt(engine, linked, declaration) {
  return { program: engine.program, linked, declaration, frame: [], evaluation: engine.evaluation, depth: 0 };
}
function forced(engine, value) {
  const held = value;
  if (!(held instanceof NxFragment)) {
    return value;
  }
  return engine.forced(contextAt(engine, held.linked, held.declaration), held);
}
function targetOf(engine, value) {
  const held = value;
  if (!isFunctionReference(held) || held.declaration.kind.tag !== "function") {
    return fail("nx-ir-function-value", "the template field names no function of the program.");
  }
  return { linked: held.linked, module: engine.module(held.linked), declaration: held.declaration };
}
function sameFunction(left, right) {
  const first = left;
  const second = right;
  return isFunctionReference(first) && isFunctionReference(second) && first.declaration === second.declaration;
}
function paramsOf(declaration) {
  const kind = declaration.kind;
  return kind.tag === "function" ? kind.params : internal("A realized item names no function.");
}
function heldAt(live, id) {
  const value = heldValue(live, live.outer(id));
  return value === void 0 ? void 0 : { value };
}
function blockValues(live, id, out) {
  const content = live.levelCount(id) === 0 ? live.block(id)?.content : void 0;
  if (content === void 0) {
    const held = heldAt(live, id);
    if (held !== void 0) {
      out.push(held.value);
    }
    return;
  }
  switch (content.kind) {
    case "leaf":
      for (const item of content.items) {
        out.push(item.value);
      }
      return;
    case "if":
    case "provide":
      if (content.body !== void 0) {
        blockValues(live, content.body, out);
      }
      return;
    case "seq":
      for (const element2 of content.elements) {
        blockValues(live, element2, out);
      }
      return;
    case "for":
      for (const row of content.rows) {
        const body = live.row(row)?.body;
        if (body !== void 0) {
          blockValues(live, body, out);
        }
      }
      return;
    default:
      return;
  }
}
function holeValues(engine, instance2, hole) {
  const out = [];
  const block = engine.live.instance(instance2)?.holes[hole];
  if (block !== void 0) {
    blockValues(engine.live, block, out);
  }
  return out;
}
function blockValue(live, id, position) {
  const content = live.levelCount(id) === 0 ? live.block(id)?.content : void 0;
  if (content === void 0) {
    const held = heldAt(live, id);
    return held === void 0 ? 0 : position === 0 ? { value: held.value } : 1;
  }
  let before = 0;
  const inner = (below) => {
    if (below === void 0) {
      return void 0;
    }
    const found = blockValue(live, below, position - before);
    if (typeof found === "number") {
      before += found;
      return void 0;
    }
    return found;
  };
  switch (content.kind) {
    case "leaf": {
      const item = content.items[position];
      return item === void 0 ? content.items.length : { value: item.value };
    }
    case "if":
    case "provide": {
      const found = inner(content.body);
      if (found !== void 0) {
        return found;
      }
      break;
    }
    case "seq":
      for (const element2 of content.elements) {
        const found = inner(element2);
        if (found !== void 0) {
          return found;
        }
      }
      break;
    case "for":
      for (const row of content.rows) {
        const found = inner(live.row(row)?.body);
        if (found !== void 0) {
          return found;
        }
      }
      break;
  }
  return before;
}
function holeValueAt(engine, instance2, hole, position) {
  const block = engine.live.instance(instance2)?.holes[hole];
  return block === void 0 ? 0 : blockValue(engine.live, block, position);
}
function templateFunction(engine, instance2, hole) {
  const first = holeValueAt(engine, instance2, hole, 0);
  if (typeof first === "number" || typeof holeValueAt(engine, instance2, hole, 1) !== "number") {
    return void 0;
  }
  const held = first.value;
  return isFunctionReference(held) ? first.value : void 0;
}
function nodeAt(engine, node) {
  const live = engine.live;
  const id = live.owner(node);
  const instance2 = live.instance(id);
  if (id === void 0 || instance2 === void 0 || node < instance2.base) {
    return void 0;
  }
  const tnode = instance2.info.offsets.indexOf(node - instance2.base);
  return tnode < 0 ? void 0 : [id, tnode];
}
function elementOf(engine, instance2, tnode, template, items) {
  const slot = engine.live.instance(instance2) ?? internal("A template instance of the live tree is gone.");
  const info = slot.info;
  const found = info.template.tnodes[tnode] ?? internal("A stream template has no such node.");
  const type = engine.schema.get(found.type);
  if (type.kind !== TypeKind.element && type.kind !== TypeKind.externalComponent) {
    fail(ITEM, `The node is a ${type.name}, not an element.`);
  }
  const field = (name) => engine.schema.fieldIndex(found.type, name) ?? fail(ITEM, `${type.name} has no field '${name}'.`);
  const templateField = field(template);
  const itemsField = field(items);
  const hole = (at2, name) => {
    const index = info.template.holes.findIndex((each) => each.tnode === tnode && each.field === at2);
    return index < 0 ? fail(ITEM, `The field '${name}' is not set by an expression.`) : index;
  };
  const templateHole = hole(templateField, template);
  const itemsHole = hole(itemsField, items);
  const at = info.holes[templateHole]?.field ?? fail(ITEM, `The field '${template}' has no declared type.`);
  const declared = at.fields[at.field] ?? internal("A template names a field its declaration does not hold.");
  const ty = declared.ty.kind === "seq" ? declared.ty.item : declared.ty;
  if (ty.kind !== "function" && ty.kind !== "anyFunction") {
    fail(ITEM, `The field '${template}' is not declared with a function type.`);
  }
  const offset = info.offsets[tnode];
  if (offset === void 0) {
    return internal("An element with a hole has no id.");
  }
  return {
    instance: instance2,
    tnode,
    node: slot.base + offset,
    ns: info.childNs[tnode] ?? Namespace.html,
    template: templateField,
    items: itemsField,
    templateHole,
    itemsHole,
    params: ty.kind === "function" ? ty.params : void 0,
    declared: { linked: at.linked, declaration: at.declaration }
  };
}
var itemKeys = /* @__PURE__ */ new WeakMap();
function keyInfo(engine, module, name) {
  let known = itemKeys.get(engine);
  if (known === void 0) {
    known = /* @__PURE__ */ new Map();
    itemKeys.set(engine, known);
  }
  const at = `${module}\0${name}`;
  if (known.has(at)) {
    return known.get(at);
  }
  let first;
  let own;
  engine.statics.linked.some((linked, index) => {
    for (const skeleton of linked.module.nominalShapeSkeletons.get(name) ?? []) {
      const declaration = linked.module.declarationsByName.get(skeleton.declarationName);
      const kind = declaration?.kind;
      if (declaration === void 0 || kind?.tag !== "record" || kind.keyFields.length === 0) {
        continue;
      }
      let declaring = [index, declaration.index];
      for (const base of kind.bases) {
        try {
          const target = resolveReference(linked, base.slot, base.name);
          if (target.declaration.kind.tag === "record" && target.declaration.kind.keyFields.length > 0) {
            declaring = [engine.module(target.linked), target.declaration.index];
          }
        } catch (error) {
          if (!(error instanceof NxIrRuntimeError)) {
            throw error;
          }
        }
      }
      const fields = [];
      for (const field of kind.keyFields) {
        const held = kind.fields[field];
        if (held !== void 0) {
          fields.push(held.name);
        }
      }
      const info2 = { declaring, fields };
      if (index === module) {
        own = info2;
        return true;
      }
      first ??= info2;
    }
    return false;
  });
  const info = own ?? first;
  known.set(at, info);
  return info;
}
function isRecord(value) {
  const held = value;
  return isObject(held) && !Array.isArray(held) && !(held instanceof NxFragment) && !isFunctionReference(held) && !isActionHandler(held);
}
function itemKey(engine, cx, element2, item, position) {
  const held = forced(engine, item);
  let declaring;
  let value = position;
  if (isRecord(held) && typeof held.$type === "string") {
    const info = keyInfo(engine, cx.module, held.$type);
    if (info !== void 0) {
      const values = info.fields.map((field) => Object.prototype.hasOwnProperty.call(held, field) ? held[field] : []);
      declaring = info.declaring;
      value = forced(engine, values.length === 1 ? values[0] : values);
    }
  }
  engine.meter.key(false ? site(cx.module, SiteKind.function, cx.declaration.index) : NO_SITE, keyCost(value));
  const text = `${declaring === void 0 ? "P" : `K${declaring[0]}.${declaring[1]}|`}${signature(value, (linked) => engine.module(linked))}`;
  return { declaring, value, text, sort: `${element2[0]}.${element2[1]}.${element2[2]}/${text}` };
}
function lowerBound(entries, wanted) {
  let low = 0;
  let high = entries.length;
  while (low < high) {
    const middle = low + high >> 1;
    if (entries[middle][0] < wanted) {
      low = middle + 1;
    } else {
      high = middle;
    }
  }
  return low;
}
function keyedItem(engine, instance2, key) {
  const live = engine.live;
  const keyed = live.instance(instance2)?.keyed;
  if (keyed === void 0) {
    return void 0;
  }
  for (let at = lowerBound(keyed, key.sort); at < keyed.length && keyed[at][0] === key.sort; at += 1) {
    const slot = keyed[at][1];
    if (live.realized(slot)?.releasing === false) {
      return slot;
    }
  }
  return void 0;
}
function indexItem(engine, instance2, item, sort, slot) {
  const live = engine.live;
  live.holdItem(item, slot);
  if (live.instance(instance2) !== void 0) {
    const found = live.writableInstance(instance2);
    const realized = found.realized.slice();
    realized.splice(lowerBound(realized, item), 0, [item, slot]);
    found.realized = realized;
    const keyed = found.keyed.slice();
    keyed.splice(lowerBound(keyed, sort), 0, [sort, slot]);
    found.keyed = keyed;
  }
}
function unindexItem(engine, slot) {
  const live = engine.live;
  const realized = live.realized(slot);
  const parent = realized?.parent;
  if (realized === void 0 || parent === void 0 || live.instance(parent) === void 0) {
    return;
  }
  const instance2 = live.writableInstance(parent);
  const at = lowerBound(instance2.realized, realized.item);
  if (instance2.realized[at]?.[1] === slot) {
    instance2.realized = instance2.realized.filter((held) => held[1] !== slot);
  }
  if (instance2.keyed.some((held) => held[1] === slot)) {
    instance2.keyed = instance2.keyed.filter((held) => held[1] !== slot);
  }
}
function written(value) {
  if (typeof value === "string") {
    return JSON.stringify(value);
  }
  if (Array.isArray(value)) {
    return `[${value.map(written).join(", ")}]`;
  }
  if (isRecord(value)) {
    const fields = Object.entries(value).filter(([name]) => name !== "$type").map(([name, held]) => ` ${name}=${written(held)}`);
    return `${typeof value.$type === "string" ? value.$type : "record"} {${fields.join("")} }`;
  }
  return value === null ? "[]" : typeof value === "object" ? "a value" : String(value);
}
function duplicateItemKey(engine, cx, key, first, second) {
  const kind = cx.declaration.kind;
  return fail("nx-ir-duplicate-key", `The items at ${first} and ${second} of this list have the key ${written(key)}, which is the key of their type. Realized items are matched by key, so a key must not repeat.`, contextAt(engine, cx.linked, cx.declaration), kind.tag === "function" ? kind.body : void 0);
}
function bindItem(engine, fn, itemParam, indexParam, item, index) {
  const target = targetOf(engine, fn);
  const params = paramsOf(target.declaration);
  const positional = params.map((param) => param.name === itemParam ? item : param.name === indexParam ? index : void 0);
  const at = false ? site(target.module, SiteKind.function, target.declaration.index) : NO_SITE;
  const outer = false ? engine.meter.enter(at) : void 0;
  let frame;
  try {
    frame = engine.bodies.run({ what: "parameters", module: target.module, node: NX_IR_NONE, sites: [], function: target.declaration, values: positional }, contextAt(engine, target.linked, target.declaration), engine);
  } finally {
    if (outer !== void 0) {
      engine.meter.enter(outer);
    }
  }
  const args = [];
  frame.forEach((value, slot) => {
    if (value !== void 0) {
      args.push([slot, newCell(value)]);
    }
  });
  const arg = (wanted) => {
    const slot = wanted === void 0 ? -1 : params.findIndex((param) => param.name === wanted);
    const position = slot < 0 ? -1 : args.findIndex(([found]) => found === slot);
    return position < 0 ? void 0 : position;
  };
  return { ...target, args, itemArg: arg(itemParam), indexArg: arg(indexParam) };
}
function buildItem(engine, id) {
  const realized = engine.live.realized(id) ?? internal("A realized item is gone.");
  const block = itemBlock(engine, id, realized.linked, realized.module, realized.declaration, realized.ns);
  engine.live.writableRealized(id).body = block;
  fill(engine, block);
}
function admit(engine, element2, fn, request, item) {
  if (request.indexParam === request.item) {
    fail(ITEM, `The item and the index are both bound to '${request.item}'.`);
  }
  const params = element2.params ?? paramsOf(targetOf(engine, fn).declaration).map((param) => ({
    name: param.name,
    ty: param.ty,
    isContent: param.isContent,
    isOptional: param.isOptional || param.default >= 0
  }));
  const find = (name) => params.find((param) => param.name === name) ?? fail(ITEM, `The template's function type has no parameter '${name}'.`);
  const itemParam = find(request.item);
  if (itemParam.isContent) {
    fail(ITEM, `'${request.item}' is a content parameter.`);
  }
  const context = contextAt(engine, element2.declared.linked, element2.declared.declaration);
  const indexParam = request.indexParam;
  if (indexParam !== void 0) {
    const index = find(indexParam);
    try {
      normalizeValue(context, index.ty, request.index, `parameter '${indexParam}'`);
    } catch (error) {
      if (!(error instanceof NxIrRuntimeError) || hitLimit(error)) {
        throw error;
      }
      fail(ITEM, `The parameter '${indexParam}' does not take an int.`);
    }
  }
  const required = params.find((param) => !param.isOptional && param.name !== request.item && param.name !== indexParam);
  if (required !== void 0) {
    fail(ITEM, `The template's function type requires the parameter '${required.name}'.`);
  }
  try {
    normalizeValue(context, itemParam.ty, item, `parameter '${request.item}'`);
  } catch (error) {
    if (!(error instanceof NxIrRuntimeError) || hitLimit(error)) {
      throw error;
    }
    fail(ITEM, error.message);
  }
}
function realizeItem(engine, request) {
  const found = nodeAt(engine, request.node) ?? fail(ITEM, `Node ${request.node} is not a live element.`);
  const element2 = elementOf(engine, found[0], found[1], request.template, request.items);
  const [item, slot] = realizeIn(engine, element2, request, void 0, true);
  if (slot !== void 0) {
    engine.tables.markSlot(engine.live, slot);
    return [item, true];
  }
  return [item, false];
}
function realizeIn(engine, element2, request, id, pending) {
  const live = engine.live;
  const fn = templateFunction(engine, element2.instance, element2.templateHole) ?? fail(ITEM, `The field '${request.template}' holds no function.`);
  const at = holeValueAt(engine, element2.instance, element2.itemsHole, request.index);
  if (typeof at === "number") {
    return fail(ITEM, `Index ${request.index} is outside the ${at} items of '${request.items}'.`);
  }
  const item = at.value;
  admit(engine, element2, fn, request, item);
  const bound = bindItem(engine, fn, request.item, request.indexParam, item, request.index);
  const key = itemKey(engine, bound, [element2.tnode, element2.template, element2.items], item, request.index);
  const held = live.realized(keyedItem(engine, element2.instance, key));
  if (held !== void 0) {
    if (held.index === request.index) {
      return [held.item, void 0];
    }
    return duplicateItemKey(engine, bound, key.value, held.index, request.index);
  }
  const itemId = id ?? live.freeItem();
  const chain = [itemId];
  for (let above = live.get(element2.instance); above !== void 0; above = above.parent === void 0 ? void 0 : live.get(above.parent)) {
    if (above.kind === "realized") {
      chain.push(above.item);
    }
  }
  chain.reverse();
  const slot = live.insert(element2.instance, {
    id: NEW_ID,
    generation: NEW_GENERATION,
    parent: void 0,
    ordinal: 0,
    watchers: NO_WATCHERS,
    kind: "realized",
    item: itemId,
    tnode: element2.tnode,
    node: element2.node,
    template: element2.template,
    items: element2.items,
    templateHole: element2.templateHole,
    itemsHole: element2.itemsHole,
    itemParam: request.item,
    indexParam: request.indexParam,
    function: fn,
    linked: bound.linked,
    module: bound.module,
    declaration: bound.declaration,
    key,
    index: request.index,
    args: bound.args,
    itemArg: bound.itemArg,
    indexArg: bound.indexArg,
    body: void 0,
    ns: element2.ns,
    chain,
    pending: void 0,
    written: false,
    releasing: false,
    failed: false,
    dirty: false,
    comp: NO_COMP
  });
  indexItem(engine, element2.instance, itemId, key.sort, slot);
  const first = engine.ops.length;
  buildItem(engine, slot);
  if (pending) {
    const ops = engine.ops.splice(first);
    live.writableRealized(slot).pending = ops;
  }
  return [itemId, slot];
}
function releaseItem(engine, item) {
  const live = engine.live;
  const slot = live.itemSlot(item);
  const realized = live.realized(slot);
  if (slot === void 0 || realized === void 0 || realized.releasing) {
    return false;
  }
  live.writableRealized(slot).releasing = true;
  engine.tables.markSlot(live, slot);
  return true;
}
function guarded(engine, work) {
  guard();
  const live = engine.live;
  const snapshot = live.snapshot();
  const undo = engine.tables.position;
  const marks = [
    engine.ops.length,
    engine.frees.length,
    engine.released.length,
    engine.links.length,
    engine.itemIndex.length,
    engine.itemRelease.length,
    engine.taken.length,
    engine.itemFailures.length,
    engine.placing.length,
    engine.touchedLog.length
  ];
  const nesting = engine.evaluation.nesting;
  try {
    return { ok: true, value: work() };
  } catch (thrown) {
    const error = thrown instanceof RangeError ? engineLimit(thrown) : thrown;
    if (!(error instanceof NxIrRuntimeError) || wholeCall(error)) {
      throw thrown;
    }
    engine.evaluation.nesting = nesting;
    engine.tables.undoTo(undo);
    live.restore(snapshot);
    for (const entry of engine.touchedLog.splice(marks[9])) {
      engine.touched.delete(entry);
    }
    engine.ops.length = marks[0];
    engine.frees.length = marks[1];
    engine.released.length = marks[2];
    engine.links.length = marks[3];
    engine.itemIndex.length = marks[4];
    engine.itemRelease.length = marks[5];
    const taken2 = engine.taken.splice(marks[6]);
    for (let at = 0; at < taken2.length; at += 2) {
      engine.orphans.push([taken2[at], taken2[at + 1]]);
    }
    engine.itemFailures.length = marks[7];
    engine.placing.length = marks[8];
    return { ok: false, error };
  }
}
function failItem(engine, id, error) {
  const live = engine.live;
  if (live.realized(id) === void 0) {
    return;
  }
  const realized = live.writableRealized(id);
  realized.pending = void 0;
  const was = realized.failed;
  realized.failed = true;
  realized.dirty = !(was && realized.written);
  const body = realized.body;
  const comp = realized.comp;
  realized.body = void 0;
  realized.comp = NO_COMP;
  const at = compRef(id, 0);
  forget(engine, at, comp);
  if (body !== void 0) {
    dropSlot(engine, body, realized.written);
  }
  const cells = realized.args.map((_, index) => cellRef(CellKind.param, id, index));
  engine.tables.clearMark(at);
  live.record(at, cells, [], true, false, live.kept.revision);
  engine.itemFailures.push([realized.item, error]);
}
function rebuildItem(engine, id, fn) {
  const live = engine.live;
  if (live.realized(id) === void 0) {
    return;
  }
  const realized = live.writableRealized(id);
  realized.pending = void 0;
  const instance2 = realized.parent;
  const body = realized.body;
  const comp = realized.comp;
  realized.body = void 0;
  realized.comp = NO_COMP;
  forget(engine, compRef(id, 0), comp);
  if (body !== void 0) {
    dropSlot(engine, body, realized.written);
  }
  const { itemParam, indexParam, itemsHole, index } = realized;
  const built = guarded(engine, () => {
    if (fn !== void 0 && instance2 !== void 0) {
      const values = holeValues(engine, instance2, itemsHole);
      if (index >= values.length) {
        return internal("A realized item has no item.");
      }
      const bound = bindItem(engine, fn, itemParam, indexParam, values[index], index);
      const slot = live.writableRealized(id);
      slot.function = fn;
      slot.linked = bound.linked;
      slot.module = bound.module;
      slot.declaration = bound.declaration;
      slot.args = bound.args;
      slot.itemArg = bound.itemArg;
      slot.indexArg = bound.indexArg;
    }
    buildItem(engine, id);
  });
  if (built.ok) {
    const slot = live.writableRealized(id);
    slot.failed = false;
    slot.dirty = true;
    return;
  }
  if (fn !== void 0) {
    live.writableRealized(id).function = fn;
  }
  failItem(engine, id, built.error);
}
function releaseNow(engine, slot) {
  unindexItem(engine, slot);
  dropSlot(engine, slot, true);
}
function dropRealized(engine, id, realized) {
  engine.live.letItem(realized.item, id);
  forget(engine, compRef(id, 0), realized.comp);
  if (realized.body !== void 0) {
    dropSlot(engine, realized.body, realized.written);
  }
  if (realized.written) {
    engine.itemRelease.push(realized.chain);
  }
}
function dropItems(engine) {
  for (let slot = engine.live.firstItem(); slot !== void 0; slot = engine.live.firstItem()) {
    releaseNow(engine, slot);
  }
  engine.itemIndex = [];
  engine.itemRelease = [];
}
function visitItems(engine, id) {
  const live = engine.live;
  const held = live.instance(id)?.realized;
  if (held === void 0 || held.length === 0) {
    return;
  }
  for (const [, slot] of held.slice()) {
    if (live.realized(slot)?.releasing === true) {
      releaseNow(engine, slot);
    }
  }
  matchItems(engine, id);
  for (const [, slot] of (live.instance(id)?.realized ?? []).slice()) {
    visitItem(engine, slot);
  }
}
function matchItems(engine, id) {
  const live = engine.live;
  const instance2 = live.instance(id);
  if (instance2 === void 0) {
    return;
  }
  const groups = [];
  for (const [, slot] of instance2.realized) {
    const realized = live.realized(slot);
    if (realized === void 0) {
      continue;
    }
    const group = groups.find((each) => each.tnode === realized.tnode && each.template === realized.template && each.items === realized.items);
    if (group !== void 0) {
      group.slots.push(slot);
    } else {
      groups.push({ tnode: realized.tnode, template: realized.template, items: realized.items, slots: [slot] });
    }
  }
  for (const group of groups) {
    const first = live.realized(group.slots[0]);
    if (first === void 0) {
      continue;
    }
    const templateChanged = engine.isTouched(first.node, group.template);
    const itemsChanged = engine.isTouched(first.node, group.items);
    if (!templateChanged && !itemsChanged) {
      continue;
    }
    const { templateHole, itemsHole } = first;
    const slots = itemsChanged ? matchKeysOf(engine, itemsHole, id, group.slots) : group.slots;
    if (templateChanged) {
      const fn = templateFunction(engine, id, templateHole);
      for (const slot of slots) {
        const held = live.realized(slot)?.function;
        if (held === void 0) {
          continue;
        }
        if (fn === void 0) {
          releaseNow(engine, slot);
        } else if (!sameFunction(fn, held)) {
          rebuildItem(engine, slot, fn);
        }
      }
    }
  }
}
function matchKeysOf(engine, itemsHole, instance2, slots) {
  const live = engine.live;
  const first = live.realized(slots[0]);
  if (first === void 0) {
    return slots.slice();
  }
  const cx = { linked: first.linked, module: first.module, declaration: first.declaration };
  const element2 = [first.tnode, first.template, first.items];
  const values = holeValues(engine, instance2, itemsHole);
  const positions = /* @__PURE__ */ new Map();
  values.forEach((value, position) => {
    const key = itemKey(engine, cx, element2, value, position);
    const earlier = positions.get(key.sort);
    if (earlier !== void 0) {
      duplicateItemKey(engine, cx, key.value, earlier, position);
    }
    positions.set(key.sort, position);
  });
  const kept = [];
  for (const slot of slots) {
    const realized = live.realized(slot);
    if (realized === void 0) {
      continue;
    }
    const position = positions.get(realized.key.sort);
    if (position === void 0) {
      releaseNow(engine, slot);
      continue;
    }
    kept.push(slot);
    const raw = values[position];
    const { item, itemArg, indexArg, written: sent } = realized;
    if (position !== realized.index) {
      live.writableRealized(slot).index = position;
      if (sent) {
        engine.itemIndex.push({ op: "itemIndex", item, index: position });
      }
    }
    let admitted = raw;
    let refused;
    if (itemArg !== void 0) {
      const params = paramsOf(realized.declaration);
      const bound = realized.args[itemArg];
      const param = bound === void 0 ? void 0 : params[bound[0]];
      if (param === void 0) {
        return internal("A realized item's parameter is gone.");
      }
      try {
        admitted = normalizeValue(contextAt(engine, realized.linked, realized.declaration), param.ty, raw, `parameter '${param.name}' of '${realized.declaration.name}'`);
      } catch (error) {
        if (!(error instanceof NxIrRuntimeError) || wholeCall(error)) {
          throw error;
        }
        refused = error;
      }
    }
    if (itemArg !== void 0) {
      write(engine, cellRef(CellKind.param, slot, itemArg), admitted);
    }
    if (indexArg !== void 0) {
      write(engine, cellRef(CellKind.param, slot, indexArg), position);
    }
    if (refused !== void 0) {
      failItem(engine, slot, refused);
      engine.tables.markSlot(live, slot);
    }
  }
  return kept;
}
function visitItem(engine, id) {
  const live = engine.live;
  const tables = engine.tables;
  const at = compRef(id, 0);
  const found = live.realized(id);
  const runs = tables.isBelow(id);
  if (found === void 0 || !(tables.isMarked(id) || runs || found.dirty)) {
    return;
  }
  tables.clearMarked(id);
  const failed = found.failed;
  const heal = takeMark(engine, at);
  if (failed) {
    if (heal) {
      rebuildItem(engine, id, live.realized(id)?.function);
      if (live.realized(id)?.failed === false) {
        live.writableRealized(id).comp = NO_COMP;
      }
      tables.clearMark(at);
    }
  } else {
    const work = () => {
      const pending = live.realized(id)?.pending;
      if (pending !== void 0) {
        engine.ops.push(...pending);
      }
      for (const child of children(engine, id)) {
        visit(engine, child);
      }
    };
    let failure;
    if (runs) {
      const visited = guarded(engine, work);
      failure = visited.ok ? void 0 : visited.error;
    } else {
      work();
    }
    if (failure !== void 0) {
      failItem(engine, id, failure);
    } else if (live.realized(id)?.pending !== void 0) {
      const slot2 = live.writableRealized(id);
      slot2.pending = void 0;
      slot2.dirty = true;
    }
  }
  tables.clearMarked(id);
  tables.clearBelow(id);
  if (live.realized(id)?.dirty !== true) {
    return;
  }
  const slot = live.writableRealized(id);
  slot.dirty = false;
  slot.written = true;
  const value = slot.body === void 0 ? SV_EMPTY : compose(engine, slot.body);
  const op = { op: "itemRealize", node: slot.node, field: slot.template, item: slot.item, index: slot.index, value };
  engine.ops.push(op);
}

// dist/src/session/flush.js
function attach(engine) {
  engine.write = (cell, value) => {
    write(engine, cell, value);
  };
  engine.markEntries = (id, old, now, around) => markEntries(engine, id, old, now, around);
}
function write(engine, cell, value) {
  const live = engine.live;
  const held = live.cell(cell);
  if (held === void 0) {
    return internal("A cell of the live tree is gone.");
  }
  if (sameWritten(held.value, value)) {
    return false;
  }
  const old = held.value;
  if (refsCount(held.readers) === 0) {
    live.setCell(cell, value);
    return true;
  }
  const readers = refsSorted(held.readers);
  live.setCell(cell, value);
  const tables = engine.tables;
  const exact = !engine.runDeferred && engine.bodies === irBodies && engine.evaluation.remaining === Infinity;
  let deferred;
  for (const reader of readers) {
    if (exact && tables.markOf(reader) === Mark.clean && runsToSame(engine, reader, cell, old, value)) {
      (deferred ??= []).push(reader);
    } else {
      tables.mark(live, reader, Mark.run);
    }
  }
  if (deferred !== void 0) {
    tables.defer(deferred);
    engine.owedRuns = true;
  }
  return true;
}
var exactFrame = [];
function runsToSame(engine, reader, cell, old, now) {
  const live = engine.live;
  const id = compSlot(reader);
  const slot = live.get(id);
  if (slot === void 0 || live.running === id) {
    return false;
  }
  const index = compIndex(reader);
  if (index >= LEVEL2) {
    const level = live.levelOfComp(reader);
    return level !== void 0 && propRunsToSame(engine, level, index - LEVEL2 - level.comps, cell, old, now);
  }
  switch (slot.kind) {
    case "block":
      return compIndex(reader) === 0 && blockRunsToSame(engine, slot, cell, old, now);
    case "instance":
      return entryRunsToSame(engine, slot, compIndex(reader) - slot.plain.length, cell, old, now);
    case "component":
      return propRunsToSame(engine, slot, compIndex(reader), cell, old, now);
    default:
      return false;
  }
}
function answers(engine, read, cells, cell, old, now) {
  const live = engine.live;
  const slots = read.slots;
  const count = slots.length;
  if (count === 0 || cells.length !== count) {
    return void 0;
  }
  let written3 = -1;
  let bound = true;
  for (let index = 0; index < count; index += 1) {
    const ref = cells[index];
    if (ref === cell) {
      written3 = index;
    } else {
      const other = live.cell(ref);
      if (other === void 0) {
        bound = false;
        break;
      }
      exactFrame[slots[index]] = other.value;
    }
  }
  let before = INEXACT;
  let after = INEXACT;
  if (bound && written3 >= 0) {
    exactFrame[slots[written3]] = old;
    before = read.run(exactFrame);
    if (before !== INEXACT) {
      exactFrame[slots[written3]] = now;
      after = read.run(exactFrame);
    }
  }
  for (let index = 0; index < count; index += 1) {
    exactFrame[slots[index]] = void 0;
  }
  return before === INEXACT || after === INEXACT ? void 0 : [before, after];
}
function sameAnswer(found, held) {
  const [before, after] = found;
  switch (typeof before) {
    case "string":
    case "boolean":
      return before === after && held === before;
    case "number":
      return Object.is(before, after) && before === before && Object.is(held, before);
    default:
      return false;
  }
}
function blockRunsToSame(engine, block, cell, old, now) {
  const content = block.content;
  let read;
  let condition;
  if (content.kind === "if") {
    condition = engine.statics.condition(block.linked, block.node);
    read = condition?.read;
  } else if (content.kind === "leaf" && !block.listed && content.items.length === 1 && content.items[0].placed.kind === "inline") {
    read = engine.statics.exact(block.linked, block.node);
  }
  const found = read === void 0 ? void 0 : answers(engine, read, block.comp.cells, cell, old, now);
  if (found === void 0) {
    return false;
  }
  if (condition !== void 0 && content.kind === "if") {
    const [before, after] = found;
    return typeof before === "boolean" && before === after && (before ? condition.then : condition.otherwise) === content.taken;
  }
  return content.kind === "leaf" && sameAnswer(found, content.items[0].value);
}
function entryRunsToSame(engine, instance2, entry, cell, old, now) {
  const found = entry < 0 ? void 0 : instance2.entries[entry];
  const src = found === void 0 ? void 0 : instance2.info.holes[found.hole]?.src;
  if (found === void 0 || src?.kind !== "block") {
    return false;
  }
  const linked = instance2.made.linked;
  const exact = engine.statics.exact(linked, src.node);
  if (exact !== void 0) {
    if (found.placed === void 0 || found.listed) {
      return false;
    }
    const answer2 = answers(engine, exact, found.comp.cells, cell, old, now);
    return answer2 !== void 0 && sameAnswer(answer2, found.value);
  }
  const condition = engine.statics.condition(linked, src.node);
  if (condition === void 0 || found.branches.length !== 1 || !literal(engine, linked, condition.then) || !literal(engine, linked, condition.otherwise)) {
    return false;
  }
  const answer = answers(engine, condition.read, found.comp.cells, cell, old, now);
  if (answer === void 0) {
    return false;
  }
  const [before, after] = answer;
  return typeof before === "boolean" && before === after && (before ? condition.then : condition.otherwise ?? NX_IR_NONE) === found.branches[0];
}
function literal(engine, linked, node) {
  if (node === void 0) {
    return true;
  }
  const read = engine.statics.exact(linked, node);
  return read !== void 0 && read.slots.length === 0;
}
function propRunsToSame(engine, component, index, cell, old, now) {
  const made = component.made;
  const plain = component.plain[index];
  if (made === void 0 || plain === void 0) {
    return false;
  }
  const holes = engine.propsOf(made.linked, made.template, made.tnode, made.node);
  const hole = holes === "whole" ? void 0 : holes.holes[index];
  if (hole === void 0 || hole.default || !("prop" in hole.target) || hole.node === NX_IR_NONE) {
    return false;
  }
  const exact = engine.statics.exact(made.linked, hole.node);
  const held = plain.values[0];
  if (exact === void 0 || held === void 0) {
    return false;
  }
  const answer = answers(engine, exact, plain.comp.cells, cell, old, now);
  return answer !== void 0 && sameAnswer(answer, held);
}
function chargeDeferred(engine) {
  const tables = engine.tables;
  if (tables.deferredCount === 0) {
    return;
  }
  for (const at of tables.takeDeferred()) {
    const site2 = deferredSite(engine, at);
    if (site2 !== void 0) {
      engine.meter.holeRun(site2);
    }
    if (false) {
      engine.exactReads += 1;
    }
  }
}
function deferredSite(engine, at) {
  const live = engine.live;
  const slot = live.get(compSlot(at));
  if (compIndex(at) >= LEVEL2) {
    const level = live.levelOfComp(at);
    const made = level?.made;
    if (level === void 0 || made === void 0) {
      return internal("A computation owed a run is gone.");
    }
    if (true) {
      return NO_SITE;
    }
    const holes = engine.propsOf(made.linked, made.template, made.tnode, made.node);
    if (holes === "whole") {
      return internal("A computation owed a run is gone.");
    }
    return holeSite(made.module, made.template, holes.first + compIndex(at) - LEVEL2 - level.comps);
  }
  switch (slot?.kind) {
    case "block":
      return slot.content.kind === "if" ? slot.site : leafSite(engine, slot);
    case "instance": {
      const entry = slot.entries[compIndex(at) - slot.plain.length];
      const src = entry === void 0 ? void 0 : slot.info.holes[entry.hole]?.src;
      if (src?.kind !== "block") {
        break;
      }
      return false ? holeSite(slot.made.module, slot.made.template, src.hole) : NO_SITE;
    }
    case "component": {
      const made = slot.made;
      const holes = made === void 0 ? "whole" : engine.propsOf(made.linked, made.template, made.tnode, made.node);
      if (made === void 0 || holes === "whole") {
        break;
      }
      return false ? holeSite(made.module, made.template, holes.first + compIndex(at)) : NO_SITE;
    }
    default:
      break;
  }
  return internal("A computation owed a run is gone.");
}
function markEntries(engine, source, old, now, around) {
  const keys = /* @__PURE__ */ new Set();
  const known = engine.entryKeys(old, keys) && engine.entryKeys(now, keys);
  engine.tables.markWatchers(engine.live, source, true, known ? keys : void 0, around);
}
function hasWork(engine, id) {
  return engine.tables.isMarked(id) || engine.tables.isBelow(id);
}
function update(engine) {
  const tables = engine.tables;
  const all = engine.runDeferred || engine.live.firstItem() !== void 0;
  if (all && tables.deferredCount > 0) {
    tables.markDeferred(engine.live);
  }
  const was = engine.runDeferred;
  engine.runDeferred = all;
  try {
    visit(engine, ROOT);
    chargeDeferred(engine);
  } finally {
    engine.runDeferred = was;
  }
  if (hasWork(engine, ROOT)) {
    return internal("A flush left a computation marked.");
  }
}
function visit(engine, id) {
  const tables = engine.tables;
  if (engine.live.realized(id) !== void 0) {
    visitItem(engine, id);
    return;
  }
  if (!hasWork(engine, id) || !engine.live.holds(id)) {
    return;
  }
  const found = engine.live.instance(id);
  const entries = found !== void 0 && found.entries.length > 0;
  const marked = tables.clearMarked(id);
  if (marked) {
    engine.live.running = id;
    try {
      rerun(engine, id);
    } finally {
      engine.live.running = void 0;
    }
    if (!entries && tables.holdsMark(engine.live, id)) {
      return internal("A flush left a computation of a slot it ran marked.");
    }
  }
  if (entries) {
    const info = found.info;
    for (const hole of info.order) {
      const instance2 = engine.live.instance(id);
      const child = instance2?.holes[hole];
      if (instance2 === void 0 || child === void 0) {
        continue;
      }
      if (child !== ENTRY) {
        visit(engine, child);
        continue;
      }
      if (!marked) {
        continue;
      }
      const entry = entryOf(instance2, hole);
      if (entry === void 0) {
        return internal("A template instance has no such value entry.");
      }
      engine.live.running = id;
      try {
        if (takeMark(engine, compRef(id, instance2.plain.length + entry))) {
          rerunEntry(engine, id, info, entry);
        }
      } finally {
        engine.live.running = void 0;
      }
    }
    if (tables.holdsMark(engine.live, id)) {
      return internal("A flush left a computation of a slot it ran marked.");
    }
  }
  const under = children(engine, id);
  if (!entries) {
    for (const child of under) {
      visit(engine, child);
    }
  }
  visitItems(engine, id);
  if (under.some((child) => hasWork(engine, child)) || tables.isMarked(id)) {
    return internal("A flush marked a computation it had already passed.");
  }
  tables.clearBelow(id);
}
function placedSlots(placed, out) {
  switch (placed.kind) {
    case "inline":
      return;
    case "instance":
    case "component":
      out.push(placed.id);
      return;
    case "list":
      placed.items.forEach((item) => placedSlots(item, out));
      return;
    case "data":
      placed.fields.forEach(([, held]) => placedSlots(held, out));
      placed.named.forEach(([, held]) => placedSlots(held, out));
  }
}
function children(engine, id) {
  const slot = engine.live.get(id);
  if (slot === void 0) {
    return [];
  }
  const one = (child) => child === void 0 ? [] : [child];
  switch (slot.kind) {
    case "reserved":
      return [];
    case "root":
      return one(slot.child);
    case "component":
    case "row":
    case "realized":
      return one(slot.body);
    case "instance": {
      const out = [];
      for (const hole of slot.info.order) {
        const block = slot.holes[hole];
        if (block !== void 0 && block !== ENTRY) {
          out.push(block);
        }
      }
      return out;
    }
    case "block": {
      const content = slot.content;
      switch (content.kind) {
        case "leaf": {
          const out = [];
          for (const item of content.items) {
            placedSlots(item.placed, out);
          }
          return out;
        }
        case "if":
        case "provide":
          return one(content.body);
        case "for":
          return content.rows.slice();
        case "seq":
          return content.elements.slice();
      }
    }
  }
}
function takeMark(engine, at) {
  const mark = engine.tables.clearMark(at);
  const comp = engine.live.compOf(at);
  if (mark !== Mark.check) {
    return mark === Mark.run && comp !== void 0;
  }
  if (comp === void 0 || comp.inputs.length === 0) {
    return false;
  }
  const holds = engine.recordHolds(at, comp);
  if (holds) {
    engine.live.verify(at, engine.live.kept.revision);
  }
  return !holds;
}
function rerun(engine, id) {
  const live = engine.live;
  const levels = live.levelCount(id);
  for (let index = 0; index < levels; index += 1) {
    const at = atLevel(id, index);
    const held2 = live.heldCompAt(at);
    if (held2 !== void 0 && takeMark(engine, held2)) {
      rerunHeld(engine, at);
    }
    rerunComponent(engine, at, live.level(at)?.plain.length ?? 0);
  }
  const own = atOwn(id);
  const held = live.heldCompAt(own);
  if (held !== void 0 && takeMark(engine, held)) {
    rerunHeld(engine, own);
  }
  const slot = live.get(id);
  switch (slot?.kind) {
    case "block":
      rerunBlock(engine, id);
      return;
    case "instance": {
      const count = slot.plain.length;
      for (let index = 0; index < count; index += 1) {
        if (takeMark(engine, compRef(id, index))) {
          rerunPlain(engine, id, slot.info, index);
        }
      }
      return;
    }
    case "component":
      rerunComponent(engine, own, slot.plain.length);
      return;
    default:
      return;
  }
}
function rerunComponent(engine, id, count) {
  if (count === 0) {
    return;
  }
  const holes = propsAt(engine, id);
  if (holes === "whole") {
    if (takeMark(engine, compRef(atId(id), engine.live.compBase(id)))) {
      setProps(engine, id, runProps(engine, id));
    }
    return;
  }
  rerunProps(engine, id, holes, count);
}
function defaultOf(holes, prop) {
  const parts = holes.props[prop].parts;
  const only = parts.length === 1 ? parts[0] : void 0;
  return only !== void 0 && "hole" in only && holes.holes[only.hole]?.default === true ? only.hole : void 0;
}
function rerunProps(engine, id, holes, count) {
  const base = engine.live.compBase(id);
  const slot = atId(id);
  const changed = holes.props.map(() => false);
  let emits = false;
  for (let index = 0; index < count; index += 1) {
    const hole = holes.holes[index];
    if (hole?.default === true || !takeMark(engine, compRef(slot, base + index))) {
      continue;
    }
    runProp(engine, id, holes, index);
    if (hole === void 0) {
      holes.props.forEach((parts, prop) => {
        changed[prop] ||= parts.parts.some((part) => "fixed" in part);
      });
    } else if ("prop" in hole.target) {
      changed[hole.target.prop] = true;
    } else {
      emits = true;
    }
  }
  holes.props.forEach((_, prop) => {
    let now = changed[prop];
    const fallback = defaultOf(holes, prop);
    if (fallback !== void 0 && takeMark(engine, compRef(slot, base + fallback))) {
      runProp(engine, id, holes, fallback);
      now = true;
    }
    if (now) {
      const value = propValue(engine, id, holes, prop);
      write(engine, engine.live.propCellRef(id, prop), value);
    }
  });
  if (emits) {
    setEmits(engine, id, holes);
  }
}
function rerunPlain(engine, id, info, index) {
  const live = engine.live;
  const values = runPlain(engine, id, info, index);
  const slot = live.writableInstance(id);
  const old = slot.plain[index].values;
  slot.plain[index] = { comp: slot.plain[index].comp, values };
  info.holes.forEach((shape, hole) => {
    const src = shape.src;
    if (src.kind !== "plain" || src.plain !== index) {
      return;
    }
    const now = values[src.at];
    const was = old[src.at];
    if (now === void 0 ? was === void 0 : was !== void 0 && sameWritten(was, now)) {
      return;
    }
    const block = live.instance(id)?.holes[hole];
    const found = live.block(block);
    if (block === void 0 || found === void 0) {
      return;
    }
    const [items, listed] = now === void 0 ? [[], true] : itemsOf(engine, found, found.ctx, now, false);
    const changed = reconcile(engine, block, found.ctx, items, listed);
    if (!changed && now === void 0 !== (was === void 0)) {
      changedAt(engine, block, []);
    }
  });
}
function rerunBlock(engine, id) {
  const live = engine.live;
  const block = live.block(id);
  if (block === void 0) {
    return;
  }
  const content = block.content;
  switch (content.kind) {
    case "seq":
      return;
    case "leaf": {
      if (!takeMark(engine, compRef(id, 0))) {
        return;
      }
      const value = runLeaf(engine, id);
      const [values, listed] = itemsOf(engine, live.block(id), block.ctx, value, true);
      reconcile(engine, id, block.ctx, values, listed);
      return;
    }
    case "if": {
      if (!takeMark(engine, compRef(id, 0))) {
        return;
      }
      const next = runIf(engine, id);
      if (next === content.taken) {
        return;
      }
      const removed = live.lenOf(content.body);
      buildBranch(engine, id, next);
      const insert = [];
      blockRefs(engine, id, insert);
      adjust(engine, id, insert.length - removed);
      if (removed > 0 || insert.length > 0) {
        changedAt(engine, id, [{ k: "splice", at: 0, remove: removed, insert }]);
      }
      if (content.body !== void 0) {
        dropSlot(engine, content.body, true);
      }
      return;
    }
    case "for":
      if (takeMark(engine, compRef(id, 0))) {
        rerunFor(engine, id);
      }
      return;
    case "provide": {
      const count = content.comps.length;
      for (let index = 0; index < count; index += 1) {
        if (!takeMark(engine, compRef(id, index + 1))) {
          continue;
        }
        const entry = runOverride(engine, id, index);
        const now = live.block(id).content;
        const held = now.kind === "provide" ? now.entries[index]?.[0] : void 0;
        if (held !== void 0 && sameWritten(held, entry)) {
          continue;
        }
        setEntry(engine, id, index, [entry]);
        markEntries(engine, atOwn(id), held === void 0 ? [] : [held], [entry], true);
      }
    }
  }
}
function rerunFor(engine, id) {
  const live = engine.live;
  const looped = runFor(engine, id);
  const content = live.block(id).content;
  if (content.kind !== "for") {
    return internal("A for block holds no rows.");
  }
  const old = content.rows;
  if (sameRows(engine, old, looped)) {
    for (let position = 0; position < old.length; position += 1) {
      const row = old[position];
      write(engine, cellRef(CellKind.item, row, 0), looped.item(position));
    }
    if (live.block(id).listed !== looped.listed) {
      live.writableBlock(id).listed = looped.listed;
    }
    return;
  }
  let matched;
  if (looped.keys !== void 0) {
    const byPlain = /* @__PURE__ */ new Map();
    const byKey2 = /* @__PURE__ */ new Map();
    old.forEach((row, position) => {
      const key = live.row(row)?.key;
      if (key === void 0) {
        return;
      }
      if (plainKey(key)) {
        byPlain.set(key, position);
      } else {
        byKey2.set(signature2(engine, key), position);
      }
    });
    matched = looped.keys.map((key) => plainKey(key) ? byPlain.get(key) : byKey2.get(signature2(engine, key)));
  }
  const fromOf = (position) => matched !== void 0 ? matched[position] : position < old.length ? position : void 0;
  const rows = [];
  const isNew = [];
  const stays = old.map(() => false);
  for (let position = 0; position < looped.count; position += 1) {
    const item = looped.item(position);
    const key = looped.keys?.[position];
    const from8 = fromOf(position);
    if (from8 !== void 0) {
      const row = old[from8];
      stays[from8] = true;
      write(engine, cellRef(CellKind.item, row, 0), item);
      write(engine, cellRef(CellKind.index, row, 0), position);
      if (!sameKey(live.row(row)?.key, key)) {
        live.writableRow(row).key = key;
      }
      rows.push(row);
      isNew.push(false);
    } else {
      rows.push(buildRow(engine, id, position, item, key));
      isNew.push(true);
    }
  }
  const lens = /* @__PURE__ */ new Map();
  for (const row of old) {
    lens.set(row, rowLen(engine, row));
  }
  for (const row of rows) {
    lens.set(row, rowLen(engine, row));
  }
  const lenOf = (row) => lens.get(row) ?? 0;
  const changes = [];
  const current = [];
  const dropped = [];
  let at = 0;
  let run = 0;
  let removedAny = false;
  old.forEach((row, position) => {
    if (stays[position] === true) {
      if (removedAny && run > 0) {
        changes.push({ k: "splice", at, remove: run, insert: [] });
      }
      removedAny = false;
      run = 0;
      at += lenOf(row);
      current.push(row);
    } else {
      removedAny = true;
      run += lenOf(row);
      dropped.push(row);
    }
  });
  if (removedAny && run > 0) {
    changes.push({ k: "splice", at, remove: run, insert: [] });
  }
  const kept = rows.filter((_, index) => isNew[index] !== true);
  const oldRank = /* @__PURE__ */ new Map();
  current.forEach((row, rank) => oldRank.set(row, rank));
  const staying = increasing(kept.map((row) => oldRank.get(row) ?? 0));
  kept.forEach((row, place2) => {
    if (staying[place2] !== false) {
      return;
    }
    const now = current.indexOf(row);
    if (now < 0) {
      return;
    }
    current.splice(now, 1);
    let target = 0;
    if (place2 > 0) {
      const found = current.indexOf(kept[place2 - 1]);
      target = found < 0 ? 0 : found + 1;
    }
    let from8 = 0;
    for (let index = 0; index < now && index < current.length; index += 1) {
      from8 += lenOf(current[index]);
    }
    let to = 0;
    for (let index = 0; index < target && index < current.length; index += 1) {
      to += lenOf(current[index]);
    }
    const count = lenOf(row);
    current.splice(Math.min(target, current.length), 0, row);
    for (let item = 0; item < count; item += 1) {
      if (to > from8) {
        changes.push({ k: "move", from: from8, to: to + count - 1 });
      } else if (to < from8) {
        changes.push({ k: "move", from: from8 + item, to: to + item });
      }
    }
  });
  at = 0;
  let insert = [];
  let start2 = 0;
  rows.forEach((row, index) => {
    if (isNew[index] === true) {
      if (insert.length === 0) {
        start2 = at;
      }
      const body = live.row(row)?.body;
      if (body !== void 0) {
        blockRefs(engine, body, insert);
      }
    } else if (insert.length > 0) {
      changes.push({ k: "splice", at: start2, remove: 0, insert });
      insert = [];
    }
    at += lenOf(row);
  });
  if (insert.length > 0) {
    changes.push({ k: "splice", at: start2, remove: 0, insert });
  }
  let before = 0;
  for (const row of old) {
    before += lenOf(row);
  }
  const block = live.writableBlock(id);
  block.content = { kind: "for", rows };
  block.listed = looped.listed;
  block.len = at;
  adjust(engine, id, at - before);
  if (changes.length > 0) {
    changedAt(engine, id, changes);
  }
  for (const row of dropped) {
    dropSlot(engine, row, true);
  }
}
function sameKey(held, key) {
  return held === key && (typeof key !== "object" || key === null) && (typeof key !== "number" || key !== 0 || Object.is(held, key));
}
function sameRows(engine, old, looped) {
  if (looped.count !== old.length) {
    return false;
  }
  const keys = looped.keys;
  const live = engine.live;
  for (let position = 0; position < old.length; position += 1) {
    const held = live.row(old[position])?.key;
    if (keys === void 0 ? held !== void 0 : keys[position] === void 0 || !sameKey(held, keys[position])) {
      return false;
    }
  }
  return true;
}
function increasing(ranks) {
  const tails = [];
  const before = [];
  ranks.forEach((rank, index) => {
    let low = 0;
    let high = tails.length;
    while (low < high) {
      const middle = low + high >> 1;
      if (ranks[tails[middle]] < rank) {
        low = middle + 1;
      } else {
        high = middle;
      }
    }
    before.push(low > 0 ? tails[low - 1] : void 0);
    tails[low] = index;
  });
  const stays = ranks.map(() => false);
  let next = tails.length > 0 ? tails[tails.length - 1] : void 0;
  while (next !== void 0) {
    stays[next] = true;
    next = before[next];
  }
  return stays;
}
function keptInstance(engine, old, now, ns) {
  const placed = old.placed;
  if (placed.kind !== "instance" && placed.kind !== "component" || !(now instanceof NxFragment)) {
    return void 0;
  }
  const at = engine.live.outer(placed.id);
  return keptMade(engine, at, now, ns) ? at : void 0;
}
function keptMade(engine, id, now, ns) {
  const made = engine.live.madeAt(id);
  if (made === void 0) {
    return false;
  }
  let captured = 0;
  now.frame.forEach((value) => {
    if (value !== void 0) {
      captured += 1;
    }
  });
  const same = made.linked === now.linked && made.template === now.template && made.tnode === now.tnode && sameScope(creatorAt(engine.live, id, made), now.scope) && made.through === now.through && made.ns === (now.ns ?? ns) && made.captures.length === captured && made.captures.every(([slot]) => now.frame[slot] !== void 0);
  return same;
}
function carry(engine, id, fragment) {
  const live = engine.live;
  const first = live.madeAt(id);
  if (first === void 0) {
    return;
  }
  first.captures.map(([slot]) => slot).forEach((slot, index) => {
    const value = fragment.frame[slot];
    if (value !== void 0) {
      write(engine, live.captureRef(id, index), value);
    }
  });
  const made = live.madeAt(id);
  const sameStamps = sameWritten(made.stamps, fragment.stamps) && sameWritten(made.environment, fragment.environment);
  const sameAround = sameWritten(made.around, fragment.around);
  if (sameStamps && sameAround) {
    return;
  }
  const now = { ...made, around: fragment.around, environment: fragment.environment, stamps: fragment.stamps };
  if (isLevel(id)) {
    live.writableLevel(id).made = now;
  } else {
    const slot = live.get(atId(id));
    if (slot?.kind === "instance") {
      live.writableInstance(atId(id)).made = now;
    } else if (slot?.kind === "component") {
      live.writableComponent(atId(id)).made = now;
    }
  }
  if (!sameStamps) {
    if (made.isData) {
      engine.tables.markWatchers(live, id, true, void 0, false);
    } else {
      markEntries(engine, id, made.stamps, fragment.stamps, false);
    }
  }
  if (!sameAround) {
    engine.tables.markWatchers(live, id, false, void 0, true);
    if (!isLevel(id)) {
      carryAround(engine, atId(id), fragment.around);
    }
  }
}
function carryAround(engine, id, around) {
  const live = engine.live;
  const instance2 = live.instance(id);
  if (instance2 === void 0) {
    return;
  }
  const uses = [];
  instance2.info.holes.forEach((hole, at) => {
    const block = instance2.holes[at];
    const content = live.block(block)?.content;
    if (hole.src.kind !== "component" || block === void 0 || content?.kind !== "leaf") {
      return;
    }
    content.items.forEach((item, index) => {
      if (item.value instanceof NxFragment && item.placed.kind === "component") {
        uses.push([block, index, item.placed.id, item.value]);
      }
    });
  });
  for (const [block, index, component, fragment] of uses) {
    const now = new NxFragment(fragment.linked, fragment.declaration, fragment.depth, fragment.node, fragment.template, fragment.tnode, fragment.typeName, fragment.isData, fragment.frame, around, fragment.environment, fragment.stamps, fragment.ns, fragment.deferred, fragment.scope, fragment.through);
    carry(engine, live.outer(component), now);
    const written3 = live.writableBlock(block);
    if (written3.content.kind === "leaf") {
      const items = written3.content.items.slice();
      items[index] = { value: now.value, placed: items[index].placed };
      written3.content = { kind: "leaf", items };
    }
  }
}
function reconcile(engine, id, ctx, given, listed) {
  const live = engine.live;
  const block = live.writableBlock(id);
  if (block.content.kind !== "leaf") {
    return internal("A leaf holds no items.");
  }
  const wasListed = block.listed;
  const oldLen = block.len;
  let old = block.content.items.slice();
  let values = given.slice();
  block.content = { kind: "leaf", items: [] };
  const tail = [];
  if (sinkOf(engine, id).k === "value") {
    while (old.length > 0 && values.length > 0) {
      const was = old[old.length - 1];
      if (was.placed.kind !== "inline" || !sameWritten(was.value, values[values.length - 1])) {
        break;
      }
      tail.push(old.pop());
      values.pop();
    }
    tail.reverse();
  }
  const items = [];
  const changes = [];
  const dropped = [];
  let offset = 0;
  const shared2 = Math.min(old.length, values.length);
  for (let index = 0; index < shared2; index += 1) {
    const was = old[index];
    const value = values[index];
    const kept = keptInstance(engine, was, value, ctx.ns);
    if (kept !== void 0) {
      carry(engine, kept, value);
      offset += placedLen(engine, was.placed);
      items.push({ value, placed: was.placed });
      continue;
    }
    if (sameWritten(was.value, value)) {
      offset += placedLen(engine, was.placed);
      items.push(was);
      continue;
    }
    engine.countItems(1);
    const placed = placeItem(engine, id, items.length, value, ctx.hint, ctx.ns);
    const removed2 = placedLen(engine, was.placed);
    const added = placedLen(engine, placed);
    const insert2 = [];
    refsInto(engine, placed, insert2);
    if (removed2 === 1 && insert2.length === 1) {
      changes.push({ k: "set", at: offset, value: insert2[0] });
    } else {
      changes.push({ k: "splice", at: offset, remove: removed2, insert: insert2 });
    }
    offset += added;
    dropped.push(was.placed);
    items.push({ value, placed });
  }
  old = old.slice(shared2);
  values = values.slice(shared2);
  let removed = 0;
  for (const was of old) {
    removed += placedLen(engine, was.placed);
    dropped.push(was.placed);
  }
  const insert = [];
  for (const value of values) {
    engine.countItems(1);
    const placed = placeItem(engine, id, items.length, value, ctx.hint, ctx.ns);
    refsInto(engine, placed, insert);
    items.push({ value, placed });
  }
  const at = offset;
  offset += insert.length;
  if (removed > 0 || insert.length > 0) {
    changes.push({ k: "splice", at, remove: removed, insert });
  }
  offset += tail.length;
  items.push(...tail);
  const written3 = live.writableBlock(id);
  written3.content = { kind: "leaf", items };
  written3.len = offset;
  written3.listed = listed;
  adjust(engine, id, offset - oldLen);
  const changed = changes.length > 0;
  if (changed || wasListed !== listed) {
    changedAt(engine, id, changes);
  }
  live.liveItems = Math.max(0, live.liveItems - dropped.length);
  for (const placed of dropped) {
    dropPlaced(engine, placed, true);
  }
  return changed;
}
function adjust(engine, id, delta) {
  if (delta === 0) {
    return;
  }
  const live = engine.live;
  let at = live.get(id)?.parent;
  while (at !== void 0) {
    const slot = live.get(at);
    if (slot === void 0 || slot.kind === "instance" || slot.kind === "root" || slot.kind === "realized") {
      break;
    }
    if (slot.kind === "block") {
      const block = live.writableBlock(at);
      block.len = Math.max(0, block.len + delta);
    }
    at = slot.parent;
  }
}
function sinkOf(engine, id) {
  const live = engine.live;
  let offset = 0;
  let at = id;
  for (; ; ) {
    const parent = live.get(at)?.parent;
    if (parent === void 0) {
      return { k: "root" };
    }
    const slot = live.get(parent);
    if (slot === void 0) {
      return internal("A slot's parent is gone.");
    }
    switch (slot.kind) {
      case "root":
        return { k: "root" };
      case "realized":
        return { k: "item", item: parent };
      case "component":
      case "reserved":
        break;
      case "row": {
        const above = slot.parent;
        if (above === void 0) {
          return internal("A row has no for block.");
        }
        const content = live.block(above)?.content;
        if (content?.kind === "for") {
          for (const row of content.rows) {
            if (row === parent) {
              break;
            }
            offset += rowLen(engine, row);
          }
        }
        at = above;
        continue;
      }
      case "block": {
        const content = slot.content;
        if (content.kind === "seq") {
          for (const element2 of content.elements) {
            if (element2 === at) {
              break;
            }
            offset += live.lenOf(element2);
          }
        } else if (content.kind === "leaf") {
          let found = false;
          for (const item of content.items) {
            const placed = item.placed;
            if ((placed.kind === "instance" || placed.kind === "component") && placed.id === at) {
              found = true;
              break;
            }
            const inside = [];
            placedSlots(placed, inside);
            if (inside.includes(at)) {
              return internal("The content of a component held by data changed.");
            }
            offset += placedLen(engine, placed);
          }
          if (!found) {
            return internal("A leaf does not hold the item placed under it.");
          }
        }
        break;
      }
      case "instance": {
        const info = slot.info;
        const hole = slot.holes.indexOf(at);
        if (hole < 0) {
          return internal("A template instance does not hold its hole's block.");
        }
        const shape = info.holes[hole];
        const found = info.template.holes[hole];
        if (shape === void 0 || found === void 0) {
          return internal("A stream template has no such hole.");
        }
        const list = shape.list;
        if (list === void 0) {
          return { k: "value", instance: parent, hole, offset };
        }
        for (let index = 0; index < list.at; index += 1) {
          const entry = list.entries[index];
          offset += entry === void 0 ? 1 : live.holeLen(slot, entry);
        }
        const node = info.offsets[found.tnode];
        if (node === void 0) {
          return internal("A hole's node has no id.");
        }
        return { k: "list", node: slot.base + node, field: found.field, offset };
      }
    }
    at = parent;
  }
}
function changedAt(engine, id, changes) {
  const live = engine.live;
  const sink = sinkOf(engine, id);
  switch (sink.k) {
    case "root":
      if (live.root.child !== void 0) {
        engine.emit({ op: "root", value: rootValue(engine) });
      }
      return;
    case "item":
      if (live.realized(sink.item) !== void 0) {
        live.writableRealized(sink.item).dirty = true;
      }
      return;
    case "value": {
      const instance2 = live.instance(sink.instance);
      if (instance2 === void 0) {
        return;
      }
      const info = instance2.info;
      const shape = info.template.holes[sink.hole];
      if (shape === void 0) {
        return;
      }
      const offset = info.offsets[shape.tnode];
      if (offset === void 0) {
        return internal("A hole's node has no id.");
      }
      const node = instance2.base + offset;
      engine.touch(node, shape.field);
      const len = live.block(instance2.holes[sink.hole])?.len ?? 0;
      let was = len;
      for (const change of changes) {
        if (change.k === "splice") {
          was = was - change.insert.length + change.remove;
        }
      }
      if (changes.length > 0 && len >= 2 && was >= 2) {
        listOps(engine, node, shape.field, sink.offset, changes);
      } else {
        engine.emit({ op: "set", node, field: shape.field, value: holeValue(engine, sink.instance, sink.hole) });
      }
      return;
    }
    case "list":
      engine.touch(sink.node, sink.field);
      listOps(engine, sink.node, sink.field, sink.offset, changes);
  }
}
function listOps(engine, node, field, offset, changes) {
  for (const change of changes) {
    let op;
    switch (change.k) {
      case "set":
        op = { op: "listSet", node, field, position: offset + change.at, value: change.value };
        break;
      case "splice":
        op = { op: "listSplice", node, field, position: offset + change.at, remove: change.remove, values: change.insert };
        break;
      case "move":
        op = { op: "listMove", node, field, from: offset + change.from, to: offset + change.to };
        break;
    }
    engine.emit(op);
  }
}
function forget(engine, at, comp) {
  if (comp.inputs.length > 0) {
    engine.links.push([at, comp.inputs, []]);
  }
  engine.tables.clearMark(at);
  engine.live.forget(at, comp);
}
function free(engine, node, run, nodes, top) {
  if (top) {
    engine.frees.push(node);
  }
  if (run > 0) {
    engine.released.push([node, run]);
  }
  engine.live.liveNodes = Math.max(0, engine.live.liveNodes - nodes);
}
function release(engine, value) {
  switch (value.tag) {
    case "string":
      engine.tables.releaseString(value.value);
      return;
    case "int":
    case "float":
    case "bool":
    case "empty":
    case "absent":
    case "node":
      return;
    default:
      eachString(value, (text) => engine.tables.releaseString(text));
      releaseHandlers(engine, value);
  }
}
function releaseHandlers(engine, value) {
  switch (value.tag) {
    case "handler":
      engine.tables.release(value.handle);
      return;
    case "list":
      value.items.forEach((item) => releaseHandlers(engine, item));
      return;
    case "record":
      value.fields.forEach(([, held]) => releaseHandlers(engine, held));
      return;
    case "open":
      value.entries.forEach(([, held]) => releaseHandlers(engine, held));
      return;
    default:
      return;
  }
}
function dropPlaced(engine, placed, top) {
  switch (placed.kind) {
    case "inline":
      release(engine, placed.value);
      return;
    case "data":
      free(engine, placed.node, 1, 1, top);
      for (const [, held] of placed.fields) {
        dropPlaced(engine, held, false);
      }
      for (const [name, held] of placed.named) {
        engine.tables.releaseString(name);
        dropPlaced(engine, held, false);
      }
      return;
    case "list":
      for (const item of placed.items) {
        dropPlaced(engine, item, top);
      }
      return;
    case "instance":
    case "component":
      dropSlot(engine, placed.id, top);
  }
}
function forgetHeld(engine, at, comp) {
  forget(engine, at, comp);
  engine.live.liveItems = Math.max(0, engine.live.liveItems - 1);
}
function dropSlot(engine, id, top) {
  const live = engine.live;
  if (!live.holds(id)) {
    return;
  }
  engine.tables.clearSlot(live, id);
  const slot = live.remove(id);
  for (let index = 0; slot !== void 0 && index < levelCount(slot); index += 1) {
    const level = levelAt(slot, index);
    const first = LEVEL2 + level.comps;
    if (level.held !== void 0) {
      forgetHeld(engine, compRef(id, first + level.plain.length), level.held.comp);
    }
    level.plain.forEach((plain, index2) => forget(engine, compRef(id, first + index2), plain.comp));
  }
  switch (slot?.kind) {
    case "row":
      live.liveItems = Math.max(0, live.liveItems - 1);
      if (slot.body !== void 0) {
        dropSlot(engine, slot.body, top);
      }
      return;
    case "component":
      if (slot.held !== void 0) {
        forgetHeld(engine, compRef(id, slot.plain.length), slot.held.comp);
      }
      slot.plain.forEach((plain, index) => forget(engine, compRef(id, index), plain.comp));
      if (slot.body !== void 0) {
        dropSlot(engine, slot.body, top);
      }
      return;
    case "instance": {
      const plains = slot.plain.length;
      if (slot.held !== void 0) {
        forgetHeld(engine, compRef(id, plains + slot.entries.length), slot.held.comp);
      }
      slot.plain.forEach((plain, index) => forget(engine, compRef(id, index), plain.comp));
      if (slot.base !== 4294967295) {
        live.own(slot.base, slot.info.addressable, void 0);
        free(engine, slot.base, slot.info.addressable, slot.info.template.tnodes.length, top);
      }
      slot.holes.forEach((block, hole) => {
        if (block !== ENTRY) {
          dropSlot(engine, block, false);
          return;
        }
        const entry = entryOf(slot, hole);
        if (entry === void 0) {
          return;
        }
        const found = slot.entries[entry];
        forget(engine, compRef(id, plains + entry), found.comp);
        if (found.placed !== void 0) {
          live.liveItems = Math.max(0, live.liveItems - 1);
          release(engine, found.placed);
        }
      });
      for (const [, item] of slot.realized) {
        dropSlot(engine, item, true);
      }
      return;
    }
    case "realized":
      dropRealized(engine, id, slot);
      return;
    case "block": {
      forget(engine, compRef(id, 0), slot.comp);
      const content = slot.content;
      switch (content.kind) {
        case "leaf":
          live.liveItems = Math.max(0, live.liveItems - content.items.length);
          for (const item of content.items) {
            dropPlaced(engine, item.placed, top);
          }
          return;
        case "if":
          if (content.body !== void 0) {
            dropSlot(engine, content.body, top);
          }
          return;
        case "provide":
          content.comps.forEach((comp, index) => forget(engine, compRef(id, index + 1), comp));
          if (content.body !== void 0) {
            dropSlot(engine, content.body, top);
          }
          return;
        case "for":
          for (const row of content.rows) {
            dropSlot(engine, row, top);
          }
          return;
        case "seq":
          for (const element2 of content.elements) {
            dropSlot(engine, element2, top);
          }
      }
      return;
    }
    default:
      return;
  }
}
function againPlaced(engine, placed) {
  switch (placed.kind) {
    case "inline":
      holdPlaced(engine, placed);
      return placed;
    case "list":
      return { kind: "list", items: placed.items.map((item) => againPlaced(engine, item)) };
    case "data": {
      const fields = placed.fields.map(([index, held]) => [index, againPlaced(engine, held)]);
      const named = placed.named.map(([name, held]) => {
        engine.tables.holdString(name);
        return [name, againPlaced(engine, held)];
      });
      return engine.create(placed.type, fields, named);
    }
    case "instance":
      againInstance(engine, placed.id);
      return placed;
    case "component":
      againBlock(engine, placed.id);
      return placed;
  }
}
function againInstance(engine, id) {
  const instance2 = engine.live.instance(id);
  if (instance2 === void 0) {
    return internal("A template instance of the live tree is gone.");
  }
  instance2.holes.forEach((block, hole) => {
    if (block !== ENTRY) {
      againBlock(engine, block);
      return;
    }
    const entry = entryOf(instance2, hole);
    const placed = entry === void 0 ? void 0 : instance2.entries[entry].placed;
    if (placed !== void 0) {
      holdPlaced(engine, { kind: "inline", value: placed });
    }
  });
  emitInstance(engine, id);
}
function againBlock(engine, id) {
  const live = engine.live;
  const slot = live.get(id);
  if (slot?.kind === "instance") {
    againInstance(engine, id);
    return;
  }
  if (slot?.kind === "component") {
    if (slot.body !== void 0) {
      againBlock(engine, slot.body);
    }
    return;
  }
  const content = slot?.kind === "block" ? slot.content : void 0;
  switch (content?.kind) {
    case "leaf": {
      const items = content.items.map((item) => ({ value: item.value, placed: againPlaced(engine, item.placed) }));
      live.writableBlock(id).content = { kind: "leaf", items };
      return;
    }
    case "if":
    case "provide":
      if (content.body !== void 0) {
        againBlock(engine, content.body);
      }
      return;
    case "seq":
      content.elements.forEach((element2) => againBlock(engine, element2));
      return;
    case "for":
      for (const row of content.rows) {
        const body = live.row(row)?.body;
        if (body !== void 0) {
          againBlock(engine, body);
        }
      }
      return;
    default:
      return;
  }
}
function reset(engine) {
  const live = engine.live;
  dropItems(engine);
  engine.ops = [];
  engine.frees = [];
  engine.released = [];
  engine.orphans = [];
  live.writableRuns.clear();
  live.liveNodes = 0;
  live.sequence = 0;
  engine.tables.reset();
  const child = live.root.child;
  if (child === void 0) {
    return internal("The root has no content.");
  }
  const component = live.component(child);
  const body = component !== void 0 ? component.body : child;
  if (body !== void 0) {
    againBlock(engine, body);
  }
  engine.emit({ op: "root", value: rootValue(engine) });
}
function setArguments(engine, root, args) {
  const program = engine.program;
  const live = engine.live;
  let changed = false;
  const found = program.functionEntrypoints.get(root);
  if (found !== void 0 && found.kind.tag === "function") {
    const cells = rootArguments(engine, found, args);
    const held = live.root.args;
    if (held.length !== cells.length || held.some(([slot], index) => slot !== cells[index][0])) {
      return internal("The root's parameters do not bind the slots they did.");
    }
    cells.forEach(([, cell], position) => {
      changed = write(engine, cellRef(CellKind.arg, 0, position), cell.value) || changed;
    });
    return changed;
  }
  const component = program.componentEntrypoints.get(root);
  if (component === void 0 || component.kind.tag !== "component") {
    fail("nx-ir-missing-entrypoint", `Root entrypoint '${root}' was not found.`);
  }
  const child = live.root.child;
  if (child === void 0) {
    return internal("The root has no content.");
  }
  rootProps(engine, root, component, args).forEach((value, slot) => {
    changed = write(engine, cellRef(CellKind.prop, child, slot), value) || changed;
  });
  return changed;
}
function finish(engine) {
  const ops = engine.ops;
  ops.push(...engine.itemIndex);
  engine.itemIndex = [];
  const releases = engine.itemRelease.slice().sort((left, right) => {
    const shared2 = Math.min(left.length, right.length);
    for (let index = 0; index < shared2; index += 1) {
      if (left[index] !== right[index]) {
        return left[index] - right[index];
      }
    }
    return right.length - left.length;
  });
  engine.itemRelease = [];
  for (const chain of releases) {
    ops.push({ op: "itemRelease", item: chain[chain.length - 1] });
  }
  const frees = [...new Set(engine.frees)].sort((left, right) => left - right);
  for (const node of frees) {
    ops.push({ op: "free", node });
  }
  engine.released.push(...engine.orphans);
  engine.orphans = [];
  return ops;
}

// dist/src/session/lean.js
var SCALAR2 = "nx-ir-templates-scalar";
function holdsDirectly(engine, spec) {
  if (spec.node === NX_IR_NONE || engine.statics.classOf(spec.module, spec.node) !== Class.lazy) {
    return false;
  }
  switch (spec.linked.module.artifact.entry("nodes", spec.node)[0]) {
    case nodeKinds.element:
    case nodeKinds.component:
    case nodeKinds.record:
    case nodeKinds.unionCase:
      return true;
    default:
      return false;
  }
}
function buildPosition(engine, parent, spec, fill2) {
  const live = engine.live;
  const owner = atId(parent);
  const names = !isLevel(parent);
  if (!holdsDirectly(engine, spec)) {
    const block = newBlock(engine, owner, spec);
    if (names) {
      live.setChild(owner, block);
    }
    fill2(engine, block);
    return block;
  }
  let below;
  if (names) {
    live.setChild(owner, PENDING);
    below = atOwn(PENDING);
  } else {
    below = atOwn(owner);
  }
  const within = spec.within ?? spec.site;
  if (!names) {
    const body = (live.level(parent) ?? internal("A level is gone.")).info.body;
    if (body !== void 0 && body.node === spec.node && body.linked === spec.linked && engine.bodies === irBodies && engine.heldBody(spec.linked, spec.node, parent, below)) {
      return holdBody(engine, parent, owner, spec, within, body);
    }
  }
  const value = runHeld(engine, parent, below, spec.linked, spec.declaration, spec.node, spec.ctx, within);
  const reads = engine.reads;
  const [values, listed] = itemsOf(engine, { id: owner, level: levelOf(parent), linked: spec.linked, declaration: spec.declaration }, spec.ctx, value, true);
  const only = values.length === 1 ? values[0] : void 0;
  if (!(only instanceof NxFragment) || engine.module(only.linked) !== spec.module || only.node !== spec.node) {
    const block = newBlock(engine, owner, spec);
    if (names) {
      live.setChild(owner, block);
    }
    engine.reads = reads;
    engine.record(compRef(block, 0));
    fillLeaf(engine, block, spec.ctx, values, listed);
    return block;
  }
  engine.countItems(1);
  const held = plainHeld(only, spec.ctx.ns) ? engine.shareHeld({ comp: NO_COMP, value: void 0, ctx: spec.ctx, listed, within, linked: spec.linked, declaration: spec.declaration }) : { comp: NO_COMP, value: only, ctx: spec.ctx, listed, within, linked: spec.linked, declaration: spec.declaration };
  engine.holding = { parent, held };
  let placed;
  let unclaimed;
  try {
    placed = place(engine, owner, only, spec.ctx.hint, spec.ctx.ns);
  } finally {
    unclaimed = engine.holding !== void 0;
    engine.holding = void 0;
  }
  if (unclaimed || placed.kind !== "instance" && placed.kind !== "component") {
    return internal("A construction held directly made no slot of its own.");
  }
  const holder = names ? live.outer(placed.id) : live.position(placed.id, levelOf(parent) + 1);
  const at = live.heldCompAt(holder) ?? internal("A slot held directly holds no computation.");
  engine.reads = reads;
  engine.record(at);
  if (false) {
    sameRebuilt(heldValue(live, holder), only);
  }
  return placed.id;
}
function holdBody(engine, parent, owner, spec, within, body) {
  const live = engine.live;
  const reads = engine.reads;
  engine.countItems(1);
  const held = engine.shareHeld({ comp: NO_COMP, value: void 0, ctx: spec.ctx, listed: false, within, linked: spec.linked, declaration: spec.declaration });
  engine.holding = { parent, held };
  let placed;
  let unclaimed;
  try {
    placed = placeBody(engine, owner, body, spec.ctx.ns);
  } finally {
    unclaimed = engine.holding !== void 0;
    engine.holding = void 0;
  }
  if (unclaimed || placed.kind !== "instance" && placed.kind !== "component") {
    return internal("A construction held directly made no slot of its own.");
  }
  const at = live.heldCompAt(live.position(placed.id, levelOf(parent) + 1)) ?? internal("A slot held directly holds no computation.");
  engine.reads = reads;
  engine.record(at);
  return placed.id;
}
function adopt(engine, at, owner) {
  const holding = engine.holding;
  if (holding === void 0 || atId(holding.parent) !== owner) {
    return;
  }
  engine.holding = void 0;
  const live = engine.live;
  live.setHeld(at, holding.held);
  if (!isLevel(holding.parent)) {
    live.setChild(owner, atId(at));
  }
}
function runHeld(engine, parent, below, linked, declaration, node, ctx, within) {
  const live = engine.live;
  const scope = isLevel(parent) ? live.scopeRefAt(parent, true) : scopeAt(live, atId(parent));
  const around = aroundUnder(live, parent, below);
  if (engine.bodies === irBodies) {
    const mark = false ? engine.checkMark() : void 0;
    const made = engine.heldFragment(scope, linked, declaration, node, parent, below, around, ctx.ns);
    if (made !== INEXACT) {
      if (false) {
        engine.recheck(mark, "fragments", made, () => runLeaf2(engine, parent, below, scope, around, linked, declaration, node, ctx, within));
      }
      return made;
    }
  }
  return runLeaf2(engine, parent, below, scope, around, linked, declaration, node, ctx, within);
}
function runLeaf2(engine, parent, below, scope, around, linked, declaration, node, ctx, within) {
  const module = engine.module(linked);
  return engine.run({ linked, declaration, node }, scope, environmentUnder(engine.live, parent, below), around, within, ctx.ns, (context) => engine.bodies.run({ what: "leaf", module, node, sites: [] }, context, engine));
}
function rerunHeld(engine, at) {
  const live = engine.live;
  const parent = live.up(at);
  const made = live.madeAt(at);
  const held = live.heldAt(at);
  const comp = live.heldCompAt(at);
  if (parent === void 0 || made === void 0 || held === void 0 || comp === void 0) {
    return internal("A slot held directly is gone.");
  }
  const value = runHeld(engine, parent, at, made.linked, made.declaration, made.node, held.ctx, held.within);
  engine.record(comp);
  const [values, listed] = itemsOf(engine, { id: atId(parent), level: levelOf(parent), linked: held.linked, declaration: held.declaration }, held.ctx, value, true);
  const fragment = values.length === 1 ? values[0] : void 0;
  if (!(fragment instanceof NxFragment)) {
    return internal("A construction held directly gave no fragment.");
  }
  if (!keptMade(engine, at, fragment, held.ctx.ns)) {
    return internal("A construction held directly gave the fragment of another place.");
  }
  carry(engine, at, fragment);
  const after = engine.live.heldAt(at);
  if (after !== void 0) {
    engine.live.setHeld(at, { ...after, value: plainHeld(fragment, held.ctx.ns) ? void 0 : fragment, listed });
  }
}
function plainHeld(fragment, ns) {
  return fragment.depth === 0 && fragment.deferred === void 0 && fragment.through && fragment.frame.length === 0 && fragment.stamps.length === 0 && fragment.ns === (fragment.tnode !== 0 ? ns : void 0);
}
function heldValue(live, at) {
  const held = live.heldAt(at);
  if (held === void 0 || held.value !== void 0) {
    return held?.value;
  }
  const made = live.madeAt(at) ?? internal("A held position has no construction.");
  const image = made.linked.module.artifact;
  const entry = image.entry("nodes", made.node);
  const typeName = entry[0] === nodeKinds.unionCase ? `${image.string(entry[2])}.${image.string(entry[3])}` : image.string(entry[2]);
  return new NxFragment(made.linked, made.declaration, 0, made.node, made.template, made.tnode, typeName, made.isData, EMPTY_FRAME, made.around, made.environment, EMPTY_FRAME, made.tnode !== 0 ? made.ns : void 0, void 0, creatorAt(live, at, made), true).value;
}
var EMPTY_FRAME = [];
function aliasesOf(engine, id, declaration, holes, fragment) {
  const kind = declaration.kind;
  if (kind.tag !== "component" || kind.state.length > 0) {
    return void 0;
  }
  let aliases;
  const image = fragment.linked.module.artifact;
  holes.props.forEach((parts, prop) => {
    const only = onlyHole(parts);
    const found = only === void 0 ? void 0 : holes.holes[only];
    if (found === void 0 || !found.alias || found.default || found.node === NX_IR_NONE) {
      return;
    }
    const entry = image.entry("nodes", found.node);
    if (entry[0] !== nodeKinds.slot) {
      return;
    }
    const source = originOf(engine, id, entry[1]);
    if (source !== void 0) {
      (aliases ??= holes.props.map(() => void 0))[prop] = source;
    }
  });
  return aliases;
}
function originOf(engine, id, slot) {
  const live = engine.live;
  const made = live.madeAt(id);
  if (made === void 0) {
    return void 0;
  }
  const captured = made.captures.findIndex(([found]) => found === slot);
  if (captured >= 0) {
    return live.captureRef(id, captured);
  }
  const creator = creatorAt(live, id, made);
  if (creator === void 0 || !made.through) {
    return void 0;
  }
  let scope = creator;
  for (; ; ) {
    const at = scope.id;
    const found = live.get(at);
    if (found === void 0) {
      return void 0;
    }
    const place2 = atOf(at, scope.level);
    const level = live.level(place2);
    if (level !== void 0) {
      if (scope.body) {
        const props = Math.max(level.props.length, level.aliases.length);
        return slot < props ? live.propRef(place2, slot) : void 0;
      }
      const held = level.made;
      if (held === void 0) {
        return void 0;
      }
      const index = held.captures.findIndex(([each]) => each === slot);
      if (index >= 0) {
        return live.captureRef(place2, index);
      }
      const above = creatorAt(live, place2, held);
      if (above === void 0 || !held.through) {
        return void 0;
      }
      scope = above;
      continue;
    }
    switch (found.kind) {
      case "root": {
        const index = found.args.findIndex(([held]) => held === slot);
        return index < 0 ? void 0 : cellRef(CellKind.arg, 0, index);
      }
      case "realized": {
        const index = found.args.findIndex(([held]) => held === slot);
        return index < 0 ? void 0 : cellRef(CellKind.param, at, index);
      }
      case "row":
        if (found.itemSlot === slot) {
          return cellRef(CellKind.item, at, 0);
        }
        if (found.indexSlot === slot) {
          return cellRef(CellKind.index, at, 0);
        }
        if (found.parent === void 0) {
          return void 0;
        }
        scope = scopeAt(live, found.parent);
        break;
      case "block":
      case "reserved":
        return void 0;
      case "component":
      case "instance": {
        if (found.kind === "component" && scope.body) {
          const props = Math.max(found.props.length, found.aliases.length);
          if (slot < props) {
            return live.propRef(atOwn(at), slot);
          }
          const state = slot - props;
          return state < found.state.length ? cellRef(CellKind.state, at, state) : void 0;
        }
        const held = found.made;
        if (held === void 0) {
          return void 0;
        }
        const index = held.captures.findIndex(([each]) => each === slot);
        if (index >= 0) {
          return cellRef(CellKind.capture, at, index);
        }
        const above = creatorAt(live, atOwn(at), held);
        if (above === void 0 || !held.through) {
          return void 0;
        }
        scope = above;
        break;
      }
    }
  }
}
var NO_BRANCHES = [];
function buildEntry(engine, id, info, hole, ctx) {
  const live = engine.live;
  const slot = live.writableInstance(id);
  slot.holes.push(ENTRY);
  const entry = { hole, comp: NO_COMP, value: [], placed: void 0, listed: true, branches: NO_BRANCHES };
  if (slot.entries === NO_ENTRIES) {
    slot.entries = [entry];
  } else {
    slot.entries.push(entry);
  }
  const index = slot.entries.length - 1;
  const run = runEntry(engine, id, info, index, ctx);
  engine.countItems(run.values.length);
  const value = run.values[0];
  const placed = value === void 0 ? void 0 : placeScalar(engine, info.holes[hole], value);
  const written3 = live.writableInstance(id);
  const found = written3.entries[index];
  written3.entries[index] = {
    hole,
    comp: found.comp,
    value: value === void 0 ? found.value : value,
    placed,
    listed: run.listed,
    branches: run.branches
  };
}
function placeScalar(engine, shape, value) {
  const placed = place(engine, ENTRY, value, shape.hint, 0);
  holdPlaced(engine, placed);
  return placed.kind === "inline" ? placed.value : internal("A value entry placed a node.");
}
function runEntry(engine, id, info, entry, ctx) {
  const live = engine.live;
  const instance2 = live.instance(id) ?? internal("A template instance is gone.");
  const found = instance2.entries[entry] ?? internal("A template instance has no such value entry.");
  const shape = info.holes[found.hole] ?? internal("A stream template has no such hole.");
  const src = shape.src;
  if (src.kind !== "block") {
    return internal("A value entry's hole is no value or items hole.");
  }
  const made = instance2.made;
  const site2 = false ? holeSite(made.module, made.template, src.hole) : NO_SITE;
  engine.meter.holeRun(site2);
  const at = compRef(id, instance2.plain.length + entry);
  let value = INEXACT;
  let branches = NO_BRANCHES;
  const scope = live.scopeRef(id, false);
  if (engine.bodies === irBodies) {
    const exact = engine.statics.exact(made.linked, src.node);
    if (exact !== void 0) {
      value = engine.exact(exact, scope, atOwn(id), true);
    } else {
      const condition = engine.statics.condition(made.linked, src.node);
      if (condition !== void 0) {
        value = exactBranch(engine, condition.read, condition.then, condition.otherwise, made.linked, scope, id);
        if (value !== INEXACT) {
          branches = [taken];
        }
      }
    }
  }
  if (value === INEXACT) {
    const noted = [];
    value = engine.run(made, scope, environmentOf(live, atOwn(id), true), aroundOf(live, atOwn(id), true), site2, ctx.ns, (context) => engine.bodies.run({ what: "entry", module: made.module, node: src.node, sites: [site2], branches: noted }, context, engine));
    branches = noted.length === 0 ? NO_BRANCHES : noted;
  }
  engine.record(at);
  const [values, listed] = itemsOf(engine, { id, linked: made.linked, declaration: made.declaration }, ctx, value, true);
  let scalar = true;
  for (const each of values) {
    const type = typeof each;
    if (type !== "boolean" && type !== "number" && type !== "string" && type !== "bigint") {
      scalar = false;
    }
  }
  const one = values.length === 0 ? !shape.layout : values.length === 1 && !listed;
  if (!scalar || !one) {
    fail(SCALAR2, `Template ${made.template} marks hole ${src.hole} scalar, but its value is not one scalar.`);
  }
  return { values, listed, branches };
}
var taken = NX_IR_NONE;
function exactBranch(engine, read, then, otherwise, linked, scope, id) {
  const literal2 = (node) => {
    if (node === void 0) {
      return [];
    }
    const branch = engine.statics.exact(linked, node);
    return branch === void 0 || branch.slots.length > 0 ? INEXACT : branch.run([]);
  };
  const yes = literal2(then);
  const no = literal2(otherwise);
  if (yes === INEXACT || no === INEXACT) {
    return INEXACT;
  }
  const condition = engine.exact(read, scope, atOwn(id), true);
  if (typeof condition !== "boolean") {
    return INEXACT;
  }
  taken = condition ? then : otherwise ?? NX_IR_NONE;
  return condition ? yes : no;
}
function rerunEntry(engine, id, info, entry) {
  const live = engine.live;
  const instance2 = live.instance(id) ?? internal("A value entry is gone.");
  const old = instance2.entries[entry] ?? internal("A value entry is gone.");
  const hole = old.hole;
  const shape = info.holes[hole];
  const run = runEntry(engine, id, info, entry, holeCtx(info, hole));
  const next = run.values[0];
  const oldCount = old.placed === void 0 ? 0 : 1;
  const newCount = next === void 0 ? 0 : 1;
  const branched = !sameBranches(old.branches, run.branches);
  const same = old.placed === void 0 ? next === void 0 : next !== void 0 && !branched && sameWritten(old.value, next);
  let placed = old.placed;
  let value = old.value;
  let change;
  let dropped;
  if (!same) {
    if (next !== void 0) {
      engine.countItems(1);
      const sv = placeScalar(engine, shape, next);
      change = old.placed !== void 0 && !branched ? { k: "set", at: 0, value: sv } : { k: "splice", at: 0, remove: oldCount, insert: [sv] };
      placed = sv;
      value = next;
    } else {
      change = { k: "splice", at: 0, remove: oldCount, insert: [] };
      placed = void 0;
      value = [];
    }
    dropped = old.placed;
  }
  const written3 = live.writableInstance(id);
  const now = written3.entries[entry];
  written3.entries[entry] = { hole, comp: now.comp, value, placed, listed: run.listed, branches: run.branches };
  const wrote = branched ? oldCount > 0 || newCount > 0 : change !== void 0 || old.listed !== run.listed;
  if (wrote) {
    entryChanged(engine, id, info, hole, change);
  }
  if (dropped !== void 0) {
    live.liveItems = Math.max(0, live.liveItems - 1);
    release(engine, dropped);
  }
}
function sameBranches(left, right) {
  if (left.length !== right.length) {
    return false;
  }
  for (let index = 0; index < left.length; index += 1) {
    if (left[index] !== right[index]) {
      return false;
    }
  }
  return true;
}
function entryChanged(engine, instance2, info, hole, change) {
  const live = engine.live;
  const found = live.instance(instance2);
  if (found === void 0) {
    return;
  }
  const shape = info.holes[hole];
  let offset = 0;
  const list = shape.list;
  if (list !== void 0) {
    for (let index = 0; index < list.at; index += 1) {
      const each = list.entries[index];
      offset += each === void 0 ? 1 : live.holeLen(found, each);
    }
  }
  const stream = info.template.holes[hole];
  if (stream === void 0) {
    return;
  }
  const at = info.offsets[stream.tnode];
  if (at === void 0) {
    return internal("A hole's node has no id.");
  }
  const node = found.base + at;
  engine.touch(node, stream.field);
  if (shape.layout) {
    listOps(engine, node, stream.field, offset, change === void 0 ? [] : [change]);
  } else {
    engine.emit({ op: "set", node, field: stream.field, value: entryValue(engine, instance2, hole) ?? SV_ABSENT });
  }
}
function entryValue(engine, instance2, hole) {
  const found = engine.live.instance(instance2);
  if (found === void 0) {
    return void 0;
  }
  const index = entryOf(found, hole);
  if (index === void 0) {
    return void 0;
  }
  const entry = found.entries[index];
  const shape = found.info.holes[hole];
  const placed = entry.placed;
  if (shape.layout) {
    return placed === void 0 ? SV_EMPTY : { tag: "list", items: [placed] };
  }
  if (placed === void 0) {
    const declared = shape.field?.fields[shape.field.field];
    return declared !== void 0 && admitsEmpty(declared.ty) ? SV_ABSENT : SV_EMPTY;
  }
  if (entry.listed) {
    return { tag: "list", items: [placed] };
  }
  return placed.tag !== "list" && placed.tag !== "empty" && shape.wraps ? { tag: "list", items: [placed] } : placed;
}

// dist/src/session/place.js
var EMPTY3 = [];
var NONE2 = 4294967295;
var NO_SITES = [];
var ONE_SITE = [NO_SITE];
var nodeSite = (module, node) => false ? site(module, SiteKind.node, node) : NO_SITE;
var holeAt = (module, template, hole) => false ? holeSite(module, template, hole) : NO_SITE;
function ids(engine, count) {
  const base = engine.live.writableRuns.allocate(count);
  if (base === void 0 || base + count >= NONE2) {
    return internal("The session ran out of node ids.");
  }
  engine.taken.push(base, count);
  return base;
}
function newBlock(engine, parent, spec) {
  return engine.live.buildInto(parent, {
    id: NEW_ID,
    generation: NEW_GENERATION,
    parent: void 0,
    ordinal: 0,
    watchers: NO_WATCHERS,
    kind: "block",
    linked: spec.linked,
    module: spec.module,
    declaration: spec.declaration,
    node: spec.node,
    site: spec.site,
    within: spec.within,
    body: spec.body,
    ctx: spec.ctx,
    comp: NO_COMP,
    content: EMPTY_LEAF,
    len: 0,
    listed: false
  });
}
var itemsCtx = /* @__PURE__ */ new WeakMap();
function asItems(ctx) {
  if (ctx.items) {
    return ctx;
  }
  let found = itemsCtx.get(ctx);
  if (found === void 0) {
    found = { ...ctx, items: true };
    itemsCtx.set(ctx, found);
  }
  return found;
}
function childBlock(engine, parent, spec, node, items) {
  const kind = engine.statics.classOf(spec.module, node);
  return engine.live.insert(parent, {
    id: NEW_ID,
    generation: NEW_GENERATION,
    parent: void 0,
    ordinal: 0,
    watchers: NO_WATCHERS,
    kind: "block",
    linked: spec.linked,
    module: spec.module,
    declaration: spec.declaration,
    node,
    site: kind === Class.block || kind === Class.hole ? nodeSite(spec.module, node) : void 0,
    within: void 0,
    body: false,
    ctx: items ? asItems(spec.ctx) : spec.ctx,
    comp: NO_COMP,
    content: EMPTY_LEAF,
    len: 0,
    listed: false
  });
}
function itemBlock(engine, id, linked, module, declaration, ns) {
  const kind = declaration.kind;
  if (kind.tag !== "function") {
    return internal("A realized item names no function.");
  }
  return newBlock(engine, id, {
    linked,
    module,
    declaration,
    node: kind.body,
    site: nodeSite(module, kind.body),
    within: false ? site(module, SiteKind.function, declaration.index) : NO_SITE,
    body: true,
    ctx: { hint: DECLARED_ANY, ns, field: void 0, result: { linked, declaration }, items: false }
  });
}
function blockAt(engine, id) {
  return engine.live.block(id) ?? internal("A block of the live tree is gone.");
}
function childSpec(engine, spec, node, items) {
  const kind = engine.statics.classOf(spec.module, node);
  return {
    linked: spec.linked,
    module: spec.module,
    declaration: spec.declaration,
    node,
    site: kind === Class.block || kind === Class.hole ? nodeSite(spec.module, node) : void 0,
    within: void 0,
    body: false,
    ctx: items ? asItems(spec.ctx) : spec.ctx
  };
}
function contextAt2(engine, linked, declaration) {
  return { program: engine.program, linked, declaration, frame: [], evaluation: engine.evaluation, depth: 0 };
}
function runBlock(engine, block, at, what, charged = false) {
  const sites = at === void 0 ? NO_SITES : false ? [at] : ONE_SITE;
  if (at !== void 0 && !charged) {
    engine.meter.holeRun(at);
  }
  const body = typeof what === "string" ? { what, module: block.module, node: block.node, sites } : { what: "override", index: what.override, module: block.module, node: block.node, sites };
  const live = engine.live;
  return engine.run(block, scopeAt(live, block.id), environmentOf(live, atOwn(block.id), false), aroundOf(live, atOwn(block.id), false), block.within ?? at ?? block.site, block.ctx.ns, (context) => engine.bodies.run(body, context, engine));
}
function runExact(engine, block, at, read) {
  if (at !== void 0) {
    engine.meter.holeRun(at);
  }
  return engine.exact(read, scopeAt(engine.live, block.id), atOwn(block.id));
}
function chargeBlock(engine, block) {
  if (block.site !== void 0) {
    engine.meter.holeRun(block.site);
    engine.bodies.run({ what: "block", module: block.module, node: block.node, sites: [block.site] }, contextAt2(engine, block.linked, block.declaration), engine);
  }
}
function runIf(engine, id) {
  const block = blockAt(engine, id);
  const exact = engine.bodies === irBodies ? engine.statics.condition(block.linked, block.node) : void 0;
  if (exact !== void 0) {
    const value = runExact(engine, block, block.site, exact.read);
    if (typeof value === "boolean") {
      engine.record(compRef(id, 0));
      return value ? exact.then : exact.otherwise;
    }
  }
  const taken2 = runBlock(engine, block, block.site, "condition", exact !== void 0);
  engine.record(compRef(id, 0));
  return taken2;
}
function buildBranch(engine, id, taken2) {
  const spec = blockAt(engine, id);
  const block = engine.live.writableBlock(id);
  block.content = { kind: "if", taken: taken2, body: void 0 };
  block.len = 0;
  block.listed = true;
  if (taken2 !== void 0) {
    const body = buildPosition(engine, atOwn(id), childSpec(engine, spec, taken2, false), fill);
    const live = engine.live;
    const after = live.writableBlock(id);
    after.len = live.lenOf(body);
    after.listed = live.listedOf(body);
  }
}
function runFor(engine, id) {
  const block = blockAt(engine, id);
  const looped = runBlock(engine, block, block.site, "items");
  engine.record(compRef(id, 0));
  if (looped.keys !== void 0) {
    matchKeys(engine, block, looped, looped.keys);
  }
  return looped;
}
function buildRow(engine, id, position, item, key) {
  const block = blockAt(engine, id);
  const entry = block.linked.module.artifact.entry("nodes", block.node);
  const row = engine.live.insert(id, {
    id: NEW_ID,
    generation: NEW_GENERATION,
    parent: void 0,
    ordinal: 0,
    watchers: NO_WATCHERS,
    kind: "row",
    itemSlot: entry[1],
    indexSlot: entry[3] === NX_IR_NONE ? void 0 : entry[3],
    item: newCell(item),
    index: newCell(position),
    key,
    body: void 0
  });
  engine.countItems(1);
  engine.meter.iteration(block.site ?? (false ? engine.meter.site : NO_SITE));
  buildPosition(engine, atOwn(row), childSpec(engine, block, entry[6], true), fill);
  return row;
}
function rowLen(engine, row) {
  return engine.live.lenOf(engine.live.row(row)?.body);
}
function runOverride(engine, id, index) {
  const block = blockAt(engine, id);
  const cells = provideCells(block.linked.module.artifact.entry("nodes", block.node));
  const at = nodeSite(block.module, cells.overrides[index].value);
  const value = runBlock(engine, block, at, { override: index });
  engine.record(compRef(id, index + 1));
  return value;
}
function leafSite(engine, block) {
  const kind = engine.statics.classOf(block.module, block.node);
  return block.body || kind === Class.block || kind === Class.hole ? block.site : void 0;
}
function runLeaf(engine, id) {
  const block = blockAt(engine, id);
  const at = leafSite(engine, block);
  const exact = engine.bodies === irBodies ? engine.statics.exact(block.linked, block.node) : void 0;
  if (exact !== void 0) {
    const found = runExact(engine, block, at, exact);
    if (found !== INEXACT) {
      engine.record(compRef(id, 0));
      return found;
    }
  }
  const value = runBlock(engine, block, at, "leaf", exact !== void 0);
  engine.record(compRef(id, 0));
  return value;
}
function blockKind(block) {
  if (block.node === NX_IR_NONE) {
    return "leaf";
  }
  switch (block.linked.module.artifact.entry("nodes", block.node)[0]) {
    case nodeKinds.if:
    case nodeKinds.ifIs:
      return "if";
    case nodeKinds.for:
    case nodeKinds.forRange:
      return "for";
    case nodeKinds.array:
      return "seq";
    case nodeKinds.envProvide:
      return "provide";
    default:
      return "leaf";
  }
}
function fill(engine, id) {
  const spec = blockAt(engine, id);
  const image = spec.linked.module.artifact;
  const live = engine.live;
  switch (blockKind(spec)) {
    case "if":
      buildBranch(engine, id, runIf(engine, id));
      return;
    case "for": {
      const looped = runFor(engine, id);
      const block = live.writableBlock(id);
      const rows = [];
      block.content = { kind: "for", rows };
      block.listed = looped.listed;
      for (let position = 0; position < looped.count; position += 1) {
        const row = buildRow(engine, id, position, looped.item(position), looped.keys?.[position]);
        rows.push(row);
        block.len += rowLen(engine, row);
      }
      return;
    }
    case "seq": {
      chargeBlock(engine, spec);
      const block = live.writableBlock(id);
      const elements = [];
      block.content = { kind: "seq", elements };
      block.listed = true;
      for (const element2 of nested(image, spec.node)) {
        const child = childBlock(engine, id, spec, element2, true);
        fill(engine, child);
        elements.push(child);
        block.len += blockAt(engine, child).len;
      }
      return;
    }
    case "provide": {
      chargeBlock(engine, spec);
      const cells = provideCells(image.entry("nodes", spec.node));
      const count = cells.overrides.length;
      const entries = [];
      const comps = [];
      for (let index = 0; index < count; index += 1) {
        entries.push([]);
        comps.push(NO_COMP);
      }
      live.writableBlock(id).content = { kind: "provide", entries, comps, body: void 0 };
      for (let index = 0; index < count; index += 1) {
        const entry = runOverride(engine, id, index);
        setEntry(engine, id, index, [entry]);
      }
      const child = buildPosition(engine, atOwn(id), childSpec(engine, spec, cells.body, false), fill);
      const block = live.writableBlock(id);
      block.len = live.lenOf(child);
      block.listed = live.listedOf(child);
      return;
    }
    default: {
      const value = runLeaf(engine, id);
      const [values, listed] = itemsOf(engine, blockAt(engine, id), spec.ctx, value, true);
      fillLeaf(engine, id, spec.ctx, values, listed);
    }
  }
}
function setEntry(engine, id, index, entry) {
  const block = engine.live.writableBlock(id);
  if (block.content.kind === "provide") {
    const entries = block.content.entries.slice();
    entries[index] = entry;
    block.content = { ...block.content, entries };
  }
}
function matchKeys(engine, block, looped, keys) {
  const at = block.site ?? (false ? engine.meter.site : NO_SITE);
  const plain = /* @__PURE__ */ new Set();
  const seen = /* @__PURE__ */ new Set();
  for (let index = 0; index < keys.length; index += 1) {
    const key = keys[index];
    let repeated;
    if (plainKey(key)) {
      repeated = plain.has(key);
      plain.add(key);
    } else {
      const text = signature2(engine, key);
      repeated = seen.has(text);
      seen.add(text);
    }
    if (repeated) {
      fail("nx-ir-duplicate-key", duplicateKey(block, looped.item(index), key), contextAt2(engine, block.linked, block.declaration), block.node);
    }
    engine.meter.key(at, keyCost(key));
  }
}
function plainKey(value) {
  switch (typeof value) {
    case "string":
    case "boolean":
      return true;
    case "number":
      return value === value && (value !== 0 || !Object.is(value, -0));
    default:
      return false;
  }
}
function keyCost(value) {
  if (typeof value === "string") {
    return lengthCost(value) + 1;
  }
  if (Array.isArray(value)) {
    return value.reduce((cost, item) => cost + keyCost(item), 1);
  }
  if (isObject(value) && !isActionHandler(value) && !isFunctionReference(value) && !(value instanceof NxFragment)) {
    let cost = 1;
    for (const [name, held] of Object.entries(value)) {
      cost += name === "$type" ? typeof held === "string" ? lengthCost(held) : 0 : lengthCost(name) * 2 + keyCost(held);
    }
    return cost;
  }
  return 1;
}
var bits = new DataView(new ArrayBuffer(8));
function signature2(engine, value) {
  if (value === null) {
    return "[]";
  }
  switch (typeof value) {
    case "boolean":
      return String(value);
    case "number":
      if (Number.isInteger(value) && !Object.is(value, -0)) {
        return String(value);
      }
      bits.setFloat64(0, value);
      return `f${bits.getBigUint64(0).toString(16)}`;
    case "string":
      return JSON.stringify(value);
    default:
      break;
  }
  if (Array.isArray(value)) {
    return `[${value.map((item) => `${signature2(engine, item)},`).join("")}]`;
  }
  if (value instanceof NxFragment) {
    const captured = value.frame.filter((held) => held !== void 0).map((held) => `${signature2(engine, held)},`).join("");
    return `<${engine.module(value.linked)}.${value.template}.${value.tnode}(${captured})>`;
  }
  if (isActionHandler(value)) {
    return `h ${value.linked.module.identity}::${value.body}`;
  }
  if (isFunctionReference(value)) {
    return `fn ${value.linked.module.identity}::${value.declaration.name}`;
  }
  const record = value;
  const fields = Object.entries(record).filter(([name]) => name !== "$type").map(([name, held]) => `${name}=${signature2(engine, held)},`);
  return `${typeof record.$type === "string" ? record.$type : ""}{${fields.join("")}}`;
}
function written2(value) {
  if (typeof value === "string") {
    return JSON.stringify(value);
  }
  if (Array.isArray(value)) {
    return `[${value.map(written2).join(", ")}]`;
  }
  if (isObject(value) && !isActionHandler(value) && !isFunctionReference(value) && !(value instanceof NxFragment)) {
    const fields = Object.entries(value).filter(([name]) => name !== "$type").map(([name, held]) => ` ${name}=${written2(held)}`);
    return `${typeof value.$type === "string" ? value.$type : "record"} {${fields.join("")} }`;
  }
  return value === null ? "[]" : typeof value === "object" ? "a value" : String(value);
}
function duplicateKey(block, item, key) {
  const itemType = item instanceof NxFragment ? item.typeName : isObject(item) && typeof item.$type === "string" ? item.$type : void 0;
  const image = block.linked.module.artifact;
  const entry = image.entry("nodes", block.node);
  const loop = image.nodeSpan(block.node);
  const own = entry.length > 7 ? image.nodeSpan(entry[7]) : void 0;
  const same = loop === void 0 || own === void 0 ? void 0 : loop[0] === own[0] && loop[1] === own[1];
  let whose;
  if (same === true) {
    whose = itemType === void 0 ? "the key of their type" : `the key of their type '${itemType}'`;
  } else if (same === false) {
    whose = "which the loop wrote";
  } else {
    whose = itemType === void 0 ? "which is the loop's key or the key of the items' type" : `which is the loop's key or the key of the type '${itemType}'`;
  }
  return `Two items of this loop have the key ${written2(key)}, ${whose}. A loop's rows are matched by key, so a key must not repeat. To match the rows by position, write \`key i\` on the loop with an index binding \`i\`, as in \`for item, i in items key i\`.`;
}
function itemsOf(engine, block, ctx, value, normalize) {
  let fitted = value;
  if (normalize && ctx.field !== void 0) {
    fitted = normalized(engine, ctx.field, ctx.items, value);
  } else if (normalize && ctx.result !== void 0 && !ctx.items) {
    const kind = ctx.result.declaration.kind;
    if (kind.tag === "function" && kind.result !== void 0) {
      fitted = normalizeValue(contextAt2(engine, ctx.result.linked, ctx.result.declaration), kind.result, value, `return value for '${ctx.result.declaration.name}'`);
    }
  }
  const listed = Array.isArray(fitted) || fitted === null;
  if (!listed && !isFormula(fitted)) {
    return [[fitted], false];
  }
  const items = [];
  splice(engine, block, fitted, items);
  return [items, listed];
}
function splice(engine, block, value, out) {
  if (value === null) {
    return;
  }
  if (Array.isArray(value)) {
    for (const item of value) {
      splice(engine, block, item, out);
    }
  } else if (isFormula(value)) {
    splice(engine, block, formula(engine, block, value), out);
  } else {
    out.push(value);
  }
}
function isFormula(value) {
  return isObject(value) && value.$type === contentTypeName && !(value instanceof NxFragment);
}
function formula(engine, block, held) {
  const open2 = openContent(contextAt2(engine, block.linked, block.declaration), void 0, held);
  const environment2 = [...environmentOf(engine.live, atOf(block.id, block.level ?? OWN), false), ...open2.stamps];
  const value = engine.outside(() => engine.inEnvironment(open2.run, open2.node, environment2, open2.around, () => evalNode(open2.body, open2.run)));
  return stampEnvironment(open2.run, open2.node, value, open2.stamps, environmentIndex(engine.program));
}
function fillLeaf(engine, id, ctx, values, listed) {
  engine.countItems(values.length);
  let items;
  let len = 0;
  if (values.length === 1) {
    const value = values[0];
    const placed = placeItem(engine, id, 0, value, ctx.hint, ctx.ns);
    len = placedLen(engine, placed);
    items = [{ value, placed }];
  } else {
    items = [];
    for (const value of values) {
      const placed = placeItem(engine, id, items.length, value, ctx.hint, ctx.ns);
      len += placedLen(engine, placed);
      items.push({ value, placed });
    }
  }
  const block = engine.live.writableBlock(id);
  block.content = { kind: "leaf", items };
  block.len = len;
  block.listed = listed;
}
function placeItem(engine, owner, index, value, hint, ns) {
  engine.placing.push({ leaf: owner, index, value, next: 0 });
  let placed;
  try {
    placed = place(engine, owner, value, hint, ns);
  } finally {
    engine.placing.pop();
  }
  holdPlaced(engine, placed);
  return placed;
}
function number(engine, id, owner) {
  const entry = engine.placing[engine.placing.length - 1];
  if (entry === void 0 || entry.leaf !== owner) {
    return;
  }
  const ordinal = entry.next;
  entry.next = ordinal + 1;
  if (ordinal !== 0) {
    engine.live.writable(id).ordinal = ordinal;
  }
}
function holdPlaced(engine, placed) {
  const tables = engine.tables;
  switch (placed.kind) {
    case "inline": {
      const value = placed.value;
      switch (value.tag) {
        case "string":
          tables.holdString(value.value);
          return;
        case "int":
        case "float":
        case "bool":
        case "empty":
        case "absent":
        case "node":
          return;
        default:
          eachString(value, (text) => tables.holdString(text));
          return;
      }
    }
    case "data":
      for (const [, held] of placed.fields) {
        holdPlaced(engine, held);
      }
      for (const [name, held] of placed.named) {
        tables.holdString(name);
        holdPlaced(engine, held);
      }
      return;
    case "list":
      for (const item of placed.items) {
        holdPlaced(engine, item);
      }
      return;
    default:
      return;
  }
}
function placedLen(engine, placed) {
  if (placed.kind !== "component") {
    return 1;
  }
  const live = engine.live;
  return live.levelCount(placed.id) > 0 ? live.lenOf(placed.id) : live.lenOf(live.component(placed.id)?.body);
}
var inline = (value) => ({ kind: "inline", value });
function place(engine, owner, value, hint, ns) {
  if (value === null) {
    return inline(SV_EMPTY);
  }
  switch (typeof value) {
    case "boolean":
      return inline({ tag: "bool", value });
    case "number":
      return inline(numberValue(value, hint));
    case "string": {
      const found = engine.schema.resolveCase(value, hint);
      return inline(found === void 0 ? { tag: "string", value } : { tag: "case", type: found[0], index: found[1] });
    }
    default:
      break;
  }
  if (Array.isArray(value)) {
    const placed = [];
    for (const item of value) {
      const each = place(engine, owner, item, hint, ns);
      if (each.kind === "inline" && each.value.tag === "empty") {
        continue;
      }
      if (each.kind === "inline" && each.value.tag === "list") {
        for (const held of each.value.items) {
          placed.push(inline(held));
        }
      } else if (each.kind === "list") {
        placed.push(...each.items);
      } else {
        placed.push(each);
      }
    }
    if (placed.every((item) => item.kind === "inline")) {
      const items = placed.map((item) => item.value);
      return inline(items.length === 0 ? SV_EMPTY : { tag: "list", items });
    }
    return { kind: "list", items: placed };
  }
  if (value instanceof NxFragment) {
    return instantiateAt(engine, owner, value, value.ns ?? ns, ns, void 0);
  }
  if (isFunctionReference(value)) {
    return inline({ tag: "function", module: value.linked.module.identity, name: value.declaration.name });
  }
  if (isActionHandler(value)) {
    const name2 = value.action.declaration.name;
    const action = engine.schema.resolveType(name2, DECLARED_ANY);
    if (action === void 0) {
      return internal(`A handler accepts '${name2}', which the schema does not hold.`);
    }
    return inline({ tag: "handler", action, handle: engine.tables.hold(value) });
  }
  const record = value;
  const name = typeof record.$type === "string" ? record.$type : void 0;
  if (name === contentTypeName) {
    return place(engine, owner, formula(engine, blockAt(engine, owner), record), hint, ns);
  }
  if (name !== void 0 && environmentIndex(engine.program).componentNames.has(name)) {
    return descriptor(engine, owner, record, name, ns);
  }
  return data(engine, owner, record, name, hint, ns);
}
function refs(engine, placed) {
  switch (placed.kind) {
    case "inline":
      return placed.value;
    case "data":
      return { tag: "node", id: placed.node };
    case "instance":
      return { tag: "node", id: engine.live.instance(placed.id)?.base ?? NONE2 };
    case "component": {
      if (engine.live.levelCount(placed.id) > 0) {
        return composeAt(engine, placed.id, 1);
      }
      const body = engine.live.component(placed.id)?.body;
      return body === void 0 ? SV_EMPTY : compose(engine, body);
    }
    case "list": {
      const out = [];
      for (const item of placed.items) {
        refsInto(engine, item, out);
      }
      return out.length === 0 ? SV_EMPTY : { tag: "list", items: out };
    }
  }
}
function refsInto(engine, placed, out) {
  if (placed.kind === "component") {
    if (engine.live.levelCount(placed.id) > 0) {
      blockRefs(engine, placed.id, out);
      return;
    }
    const body = engine.live.component(placed.id)?.body;
    if (body !== void 0) {
      blockRefs(engine, body, out);
    }
  } else {
    out.push(refs(engine, placed));
  }
}
function blockRefs(engine, id, out) {
  const live = engine.live;
  const slot = live.get(id);
  if (slot?.kind === "instance") {
    out.push({ tag: "node", id: slot.base });
    return;
  }
  if (slot?.kind === "component") {
    if (slot.body !== void 0) {
      blockRefs(engine, slot.body, out);
    }
    return;
  }
  const content = slot?.kind === "block" ? slot.content : void 0;
  switch (content?.kind) {
    case "leaf":
      for (const item of content.items) {
        refsInto(engine, item.placed, out);
      }
      break;
    case "if":
    case "provide":
      if (content.body !== void 0) {
        blockRefs(engine, content.body, out);
      }
      break;
    case "seq":
      for (const element2 of content.elements) {
        blockRefs(engine, element2, out);
      }
      break;
    case "for":
      for (const row of content.rows) {
        const body = live.row(row)?.body;
        if (body !== void 0) {
          blockRefs(engine, body, out);
        }
      }
      break;
    default:
      break;
  }
}
function compose(engine, id) {
  return composeAt(engine, id, 0);
}
function composeAt(engine, id, position) {
  const items = [];
  blockRefs(engine, id, items);
  if (items.length === 0) {
    return SV_EMPTY;
  }
  return items.length === 1 && !engine.live.listedAt(id, position) ? items[0] : { tag: "list", items };
}
function create(engine, type, fields, named) {
  engine.count(1);
  const node = ids(engine, 1);
  if (type === void 0) {
    engine.emit({ op: "createOpen", node, named: named.map(([name, placed]) => [name, refs(engine, placed)]) });
  } else {
    engine.emit({ op: "create", node, type, fields: fields.map(([index, placed]) => [index, refs(engine, placed)]) });
  }
  return { kind: "data", node, type, fields, named };
}
function attachPlace(engine) {
  engine.create = (type, fields, named) => create(engine, type, fields, named);
}
function data(engine, owner, record, name, hint, ns) {
  if (name === void 0) {
    return open(engine, owner, void 0, record, ns);
  }
  const schema = engine.schema;
  const key = schema.resolveType(name, hint);
  if (key === void 0) {
    return schema.isElementTag(name) ? element(engine, owner, name, record, ns) : open(engine, owner, name, record, ns);
  }
  const type = schema.get(key);
  const fields = [];
  for (const [field, value] of Object.entries(record)) {
    if (field === "$type") {
      continue;
    }
    const index = schema.fieldIndex(key, field);
    if (index === void 0) {
      return internal(`${name} has no field ${field}.`);
    }
    const declared = field === environmentField ? DECLARED_ANY : type.fields[index].declared;
    fields.push([index, place(engine, owner, value, declared, ns)]);
  }
  fields.sort((left, right) => left[0] - right[0]);
  if (schema.isNodeKind(key) || fields.some(([, placed]) => placed.kind !== "inline")) {
    return create(engine, key, fields, []);
  }
  return inline({
    tag: "record",
    type: key,
    fields: fields.map(([index, placed]) => [index, placed.value])
  });
}
function element(engine, owner, tag, record, around) {
  const ns = tag === "svg" ? Namespace.svg : tag === "math" ? Namespace.mathml : around;
  const childNs = ns === Namespace.svg && tag === "foreignObject" ? Namespace.html : ns;
  const key = engine.elementType(ns, tag);
  const fields = [];
  for (const [field, value] of Object.entries(record)) {
    if (field === "$type") {
      continue;
    }
    const index = engine.elementField(key, field);
    let placed = place(engine, owner, value, DECLARED_ANY, childNs);
    if (engine.schema.get(key).fields[index]?.content === true) {
      if (placed.kind === "inline") {
        if (placed.value.tag !== "list" && placed.value.tag !== "empty") {
          placed = inline({ tag: "list", items: [placed.value] });
        }
      } else if (placed.kind !== "list") {
        placed = { kind: "list", items: [placed] };
      }
    }
    fields.push([index, placed]);
  }
  fields.sort((left, right) => left[0] - right[0]);
  return create(engine, key, fields, []);
}
function open(engine, owner, name, record, ns) {
  const entries = [];
  if (name !== void 0) {
    entries.push([TYPE_ENTRY, inline({ tag: "string", value: name })]);
  }
  for (const [field, value] of Object.entries(record)) {
    if (field === "$type" && name !== void 0) {
      continue;
    }
    entries.push([field, place(engine, owner, value, DECLARED_ANY, ns)]);
  }
  entries.sort((left, right) => compareCodePoints(left[0], right[0]));
  if (entries.some(([, placed]) => placed.kind !== "inline")) {
    return create(engine, void 0, [], entries);
  }
  return inline({
    tag: "open",
    entries: entries.map(([field, placed]) => [field, placed.value])
  });
}
var NO_CAPTURES2 = [];
function madeOf(engine, fragment, ns) {
  const frame = fragment.frame;
  let count = 0;
  for (let slot = 0; slot < frame.length; slot += 1) {
    if (frame[slot] !== void 0) {
      count += 1;
    }
  }
  let captures = NO_CAPTURES2;
  if (count > 0) {
    captures = new Array(count);
    let position = 0;
    for (let slot = 0; slot < frame.length; slot += 1) {
      const value = frame[slot];
      if (value !== void 0) {
        captures[position] = [slot, newCell(value)];
        position += 1;
      }
    }
  }
  return {
    linked: fragment.linked,
    module: engine.module(fragment.linked),
    declaration: fragment.declaration,
    node: fragment.node,
    template: fragment.template,
    tnode: fragment.tnode,
    ns,
    creator: fragment.scope,
    through: fragment.through,
    captures,
    stamps: fragment.stamps,
    around: fragment.around,
    environment: fragment.environment,
    isData: fragment.isData
  };
}
function atLevelBody(engine, owner) {
  const holding = engine.holding;
  return holding !== void 0 && isLevel(holding.parent) && atId(holding.parent) === owner;
}
function derivedMade(engine, owner, fragment, ns) {
  const holding = engine.holding;
  const scope = fragment.scope;
  if (fragment.isData || !fragment.through || fragment.stamps.length > 0 || fragment.around.length > 0 || fragment.environment.length > 0 || scope === void 0 || scope.id !== owner || scope.level !== levelOf(holding.parent) || !scope.body || scope.generation !== engine.live.generation(owner)) {
    return void 0;
  }
  const frame = fragment.frame;
  for (let slot = 0; slot < frame.length; slot += 1) {
    if (frame[slot] !== void 0) {
      return void 0;
    }
  }
  const info = (engine.live.level(holding.parent) ?? internal("A level is gone.")).info;
  const known = info.body;
  if (known === void 0) {
    const made = {
      linked: fragment.linked,
      module: engine.module(fragment.linked),
      declaration: fragment.declaration,
      node: fragment.node,
      template: fragment.template,
      tnode: fragment.tnode,
      ns,
      creator: BODY,
      through: true,
      captures: NO_CAPTURES2,
      stamps: EMPTY3,
      around: EMPTY3,
      environment: EMPTY3,
      isData: false
    };
    info.body = made;
    return made;
  }
  return known.linked === fragment.linked && known.declaration === fragment.declaration && known.node === fragment.node && known.template === fragment.template && known.tnode === fragment.tnode && known.ns === ns ? known : void 0;
}
function placeBody(engine, owner, made, ns) {
  return instantiateAt(engine, owner, made, made.ns, ns, made);
}
function instantiateAt(engine, owner, fragment, keyNs, ns, made) {
  const module = engine.module(fragment.linked);
  const { stream, key } = engine.streamOf(module, fragment.template, fragment.tnode, keyNs);
  const limit = engine.limits.maxInstanceDepth;
  if (depthOf(engine.live, owner, "instance") >= limit) {
    failLimit({ name: "maxInstanceDepth", value: limit }, `Template instances nest more than the ${limit} levels maxInstanceDepth allows.`, contextAt2(engine, fragment.linked, fragment.declaration), fragment.node);
  }
  return stream === "component" ? componentFragment(engine, owner, fragment, keyNs, ns, made) : instance(engine, owner, fragment, key, keyNs, stream, made);
}
function shared(value) {
  return Object.freeze(value);
}
var UNRUN = shared({ comp: NO_COMP, values: shared([]) });
var NO_PLAIN = shared([]);
function noPlain(count) {
  if (count === 0) {
    return NO_PLAIN;
  }
  const plain = new Array(count);
  for (let index = 0; index < count; index += 1) {
    plain[index] = UNRUN;
  }
  return plain;
}
function instance(engine, owner, fragment, key, ns, info, given) {
  const made = given ?? (atLevelBody(engine, owner) ? derivedMade(engine, owner, fragment, ns) : void 0) ?? madeOf(engine, fragment, ns);
  engine.meter.instantiation(false ? site(made.module, SiteKind.template, fragment.template) : NO_SITE);
  const live = engine.live;
  const plains = info.plain.length;
  const id = live.buildInto(owner, {
    id: NEW_ID,
    generation: NEW_GENERATION,
    parent: void 0,
    ordinal: 0,
    watchers: NO_WATCHERS,
    ownGeneration: NEW_GENERATION,
    levels: void 0,
    kind: "instance",
    made,
    key,
    info,
    base: NONE2,
    plain: noPlain(plains),
    holes: [],
    entries: NO_ENTRIES,
    held: void 0,
    realized: NO_ITEMS,
    keyed: NO_ITEMS
  });
  if (id !== owner) {
    number(engine, id, owner);
  }
  adopt(engine, atOwn(id), owner);
  const ran = plains === 0 ? void 0 : new Array(plains).fill(false);
  for (let index = 0; index < info.holes.length; index += 1) {
    if (ran !== void 0) {
      const first = info.first[index] ?? NONE2;
      const src = info.holes[index].src;
      for (let plain = 0; plain < plains; plain += 1) {
        if (info.plain[plain].hole <= first || src.kind === "plain" && src.plain === plain) {
          runOnce(engine, id, info, plain, ran);
        }
      }
    }
    if (info.holes[index].scalar) {
      buildEntry(engine, id, info, index, holeCtx(info, index));
      continue;
    }
    const block = holeBlock(engine, id, info, index);
    live.writableInstance(id).holes.push(block);
    fillHole(engine, id, info, index, block);
  }
  if (ran !== void 0) {
    for (let plain = 0; plain < plains; plain += 1) {
      runOnce(engine, id, info, plain, ran);
    }
  }
  if (info.holes.length > 0) {
    const slot = live.writableInstance(id);
    slot.holes = slot.holes.slice();
    if (slot.entries.length > 1) {
      slot.entries = slot.entries.slice();
    }
  }
  emitInstance(engine, id);
  return { kind: "instance", id };
}
function runOnce(engine, id, info, index, ran) {
  if (ran[index] !== false) {
    return;
  }
  ran[index] = true;
  const values = runPlain(engine, id, info, index);
  const slot = engine.live.writableInstance(id);
  slot.plain[index] = { comp: slot.plain[index].comp, values };
}
function emitInstance(engine, id) {
  const live = engine.live;
  const info = live.instance(id).info;
  engine.count(info.template.tnodes.length);
  const base = ids(engine, info.addressable);
  const slot = live.writableInstance(id);
  slot.base = base;
  live.own(base, info.addressable, id);
  engine.emit({
    op: "instance",
    base,
    key: slot.key,
    template: info.template,
    values: info.holes.map((_, index) => holeValue(engine, id, index))
  });
}
function holeValue(engine, id, index) {
  const slot = engine.live.instance(id);
  const info = slot.info;
  const hole = info.holes[index];
  const block = slot.holes[index];
  if (block === void 0) {
    return SV_ABSENT;
  }
  if (hole.scalar) {
    const value2 = entryValue(engine, id, index);
    if (value2 !== void 0) {
      return value2;
    }
  }
  if (hole.layout) {
    const items = [];
    blockRefs(engine, block, items);
    return items.length === 0 ? SV_EMPTY : { tag: "list", items };
  }
  const unset = hole.src.kind === "plain" && slot.plain[hole.src.plain]?.values[hole.src.at] === void 0;
  const value = compose(engine, block);
  if (value.tag === "empty") {
    if (unset) {
      return SV_ABSENT;
    }
    const declared = hole.field?.fields[hole.field.field];
    return declared !== void 0 && admitsEmpty(declared.ty) ? SV_ABSENT : value;
  }
  return value.tag !== "list" && hole.wraps ? { tag: "list", items: [value] } : value;
}
var holeCtxs = /* @__PURE__ */ new WeakMap();
function holeCtx(info, index) {
  let ctxs = holeCtxs.get(info);
  if (ctxs === void 0) {
    ctxs = [];
    holeCtxs.set(info, ctxs);
  }
  let ctx = ctxs[index];
  if (ctx === void 0) {
    const hole = info.template.holes[index];
    const shape = info.holes[index];
    ctx = {
      hint: shape.hint,
      ns: info.childNs[hole.tnode] ?? Namespace.html,
      field: shape.src.kind === "inline" ? void 0 : shape.field,
      result: void 0,
      items: shape.layout
    };
    ctxs[index] = ctx;
  }
  return ctx;
}
function holeBlock(engine, id, info, index) {
  const { linked, module, declaration, template } = engine.live.instance(id).made;
  const src = info.holes[index].src;
  let node;
  let at;
  switch (src.kind) {
    case "block":
      node = src.node;
      at = holeAt(module, template, src.hole);
      break;
    case "inline":
      node = src.node;
      at = nodeSite(module, src.node);
      break;
    default:
      node = NX_IR_NONE;
      at = void 0;
  }
  return engine.live.insert(id, {
    id: NEW_ID,
    generation: NEW_GENERATION,
    parent: void 0,
    ordinal: 0,
    watchers: NO_WATCHERS,
    kind: "block",
    linked,
    module,
    declaration,
    node,
    site: at,
    within: void 0,
    body: false,
    ctx: holeCtx(info, index),
    comp: NO_COMP,
    content: EMPTY_LEAF,
    len: 0,
    listed: false
  });
}
function holeFragment(engine, id, src) {
  const slot = engine.live.instance(id);
  const made = slot.made;
  const image = made.linked.module.artifact;
  const entry = image.entry("nodes", src.node);
  if (entry[0] !== nodeKinds.component) {
    return internal("A component hole's node is no component.");
  }
  return new NxFragment(made.linked, made.declaration, 0, src.node, made.template, src.tnode, image.string(entry[2]), false, [], made.around, EMPTY3, EMPTY3, made.ns, void 0, engine.live.scopeRef(id, false), true).value;
}
function fillHole(engine, id, info, index, block) {
  const src = info.holes[index].src;
  const ctx = blockAt(engine, block).ctx;
  switch (src.kind) {
    case "block":
    case "inline":
      fill(engine, block);
      return;
    case "component":
      fillLeaf(engine, block, ctx, [holeFragment(engine, id, src)], false);
      return;
    case "plain": {
      const value = engine.live.instance(id).plain[src.plain]?.values[src.at];
      const [values, listed] = value === void 0 ? [[], true] : itemsOf(engine, blockAt(engine, block), ctx, value, false);
      fillLeaf(engine, block, ctx, values, listed);
    }
  }
}
function runPlain(engine, id, info, index) {
  const live = engine.live;
  const made = live.instance(id).made;
  const plain = info.plain[index];
  const at = holeAt(made.module, made.template, plain.hole);
  engine.meter.holeRun(at);
  const body = plain.kind === "default" ? {
    what: "default",
    module: made.module,
    node: made.node,
    sites: [at],
    field: plain.field,
    default: plain.node,
    construction: plain.construction
  } : { what: "group", module: made.module, node: made.node, sites: [at], info: plain, template: made.template, construction: made.node };
  const value = engine.run(made, live.scopeRef(id, false), environmentOf(live, atOwn(id), true), made.around, at, made.ns, (context) => engine.bodies.run(body, context, engine));
  engine.record(compRef(id, index));
  return plain.kind === "default" ? [value] : value;
}
function newComponent(engine, owner, made, linked, declaration, name, ns, fold) {
  const component = declaration.kind;
  if (component.tag !== "component") {
    return internal("A component instance names no component.");
  }
  if (component.body < 0 || component.isAbstract) {
    fail("nx-ir-component", `Component '${name}' cannot be rendered because it has no body.`);
  }
  const limit = engine.limits.maxComponentDepth;
  if (depthOf(engine.live, owner, "component") >= limit) {
    failLimit({ name: "maxComponentDepth", value: limit }, `Component instances nest more than the ${limit} levels maxComponentDepth allows.`, contextAt2(engine, linked, declaration));
  }
  const live = engine.live;
  let at;
  if (fold) {
    const reserved = live.get(owner)?.kind === "reserved";
    const id = reserved ? owner : live.insert(owner, {
      id: NEW_ID,
      generation: NEW_GENERATION,
      parent: void 0,
      ordinal: 0,
      watchers: NO_WATCHERS,
      kind: "reserved"
    });
    at = live.addLevel(id, made ?? internal("A level has no construction."), engine.statics.levelInfo(linked, declaration, ns));
    if (!reserved) {
      number(engine, id, owner);
    }
  } else {
    const id = live.buildInto(owner, {
      id: NEW_ID,
      generation: NEW_GENERATION,
      parent: void 0,
      ordinal: 0,
      watchers: NO_WATCHERS,
      ownGeneration: NEW_GENERATION,
      levels: void 0,
      kind: "component",
      made,
      linked,
      module: engine.module(linked),
      declaration,
      ns,
      props: NO_SLOT_CELLS,
      state: NO_SLOT_CELLS,
      emits: NO_EMITS,
      plain: NO_PLAIN,
      carried: EMPTY3,
      aliases: NO_ALIASES,
      body: void 0,
      held: void 0
    });
    if (id !== owner) {
      number(engine, id, owner);
    }
    at = atOwn(id);
  }
  adopt(engine, at, owner);
  return at;
}
function folds(engine, owner, linked, declaration, fragment, captures) {
  const fold = engine.statics.fold(linked, declaration);
  if (fold === void 0) {
    return false;
  }
  if (engine.live.get(owner)?.kind === "reserved") {
    return true;
  }
  const first = (engine.statics.template(engine.module(fragment.linked), fragment.template)?.nodes[fragment.tnode]?.holeCount ?? 0) + 2;
  const bounds = engine.foldBounds;
  return fold.levels <= bounds.levels && captures + fold.props <= bounds.cells && first + fold.comps <= bounds.comps;
}
var NO_ALIASES = shared([]);
var NO_SLOT_CELLS = shared([]);
var NO_EMITS = shared([]);
var ALIASED = shared(newCell(shared([])));
function propsAt(engine, id) {
  const made = engine.live.madeAt(id) ?? internal("A component instance has no construction.");
  return engine.propsOf(made.linked, made.template, made.tnode, made.node);
}
function componentFragment(engine, owner, fragment, keyNs, ns, given) {
  const image = fragment.linked.module.artifact;
  const entry = image.entry("nodes", fragment.node);
  if (entry[0] !== nodeKinds.component) {
    return internal("A component's fragment is no component construction.");
  }
  const name = image.string(entry[2]);
  const target = resolveReference(fragment.linked, entry[1], name);
  const made = given ?? (atLevelBody(engine, owner) ? derivedMade(engine, owner, fragment, keyNs) : void 0) ?? madeOf(engine, fragment, keyNs);
  const fold = folds(engine, owner, target.linked, target.declaration, fragment, made.captures.length);
  const id = newComponent(engine, owner, made, target.linked, target.declaration, name, ns, fold);
  const live = engine.live;
  const props = engine.propsOf(fragment.linked, fragment.template, fragment.tnode, fragment.node);
  const part = live.writableComponentAt(id);
  if (props === "whole") {
    part.plain = noPlain(1);
    setProps(engine, id, runProps(engine, id));
  } else {
    const computations = props.holes.length + (props.fixed.length > 0 ? 1 : 0);
    part.plain = noPlain(computations);
    const aliases = aliasesOf(engine, id, target.declaration, props, fragment);
    if (aliases !== void 0) {
      part.aliases = aliases;
    }
    for (let index = 0; index < computations; index += 1) {
      if (props.holes[index]?.default !== true && !aliasHole(props, aliases, index)) {
        runProp(engine, id, props, index, true);
      }
    }
    const count = props.props.length;
    const cells = count === 0 ? NO_SLOT_CELLS : new Array(count);
    for (let prop = 0; prop < count; prop += 1) {
      if (aliases?.[prop] !== void 0) {
        cells[prop] = ALIASED;
        continue;
      }
      const only = onlyHole(props.props[prop]);
      if (only !== void 0 && props.holes[only]?.default === true) {
        part.props = cells.slice(0, prop);
        runProp(engine, id, props, only);
      }
      cells[prop] = newCell(propValue(engine, id, props, prop));
    }
    part.props = cells;
    setEmits(engine, id, props);
  }
  start(engine, id);
  return { kind: "component", id: atId(id) };
}
function aliasHole(props, aliases, hole) {
  if (aliases === void 0) {
    return false;
  }
  for (let prop = 0; prop < aliases.length; prop += 1) {
    if (aliases[prop] !== void 0 && onlyHole(props.props[prop]) === hole) {
      return true;
    }
  }
  return false;
}
function runProp(engine, id, holes, index, build = false) {
  const live = engine.live;
  const slot = live.componentAt(id) ?? internal("A component instance is gone.");
  const made = slot.made ?? internal("A component instance has no construction.");
  const hole = holes.holes[index];
  const scope = live.scopeRefAt(id, hole !== void 0 && hole.default && hole.reads);
  let values;
  if (hole === void 0) {
    const body = { what: "fixed", module: made.module, node: made.node, sites: [], nodes: holes.fixed };
    values = engine.run(made, scope, environmentOf(live, id, true), made.around, void 0, made.ns, (context) => engine.bodies.run(body, context, engine));
  } else {
    const at = holeAt(made.module, made.template, holes.first + index);
    engine.meter.holeRun(at);
    const mark = build && false ? engine.checkMark() : void 0;
    const given = mark !== void 0 ? {} : void 0;
    const exact = build ? exactProp(engine, slot, made.linked, holes, index, scope, id, given) : INEXACT;
    if (exact !== INEXACT) {
      if (false) {
        engine.recheck(mark, "props", exact, () => runPropHole(engine, slot, id, index, holes, at, scope), given.value);
      }
      values = [exact];
    } else {
      values = [runPropHole(engine, slot, id, index, holes, at, scope)];
    }
  }
  engine.record(compRef(atId(id), live.compBase(id) + index));
  const written3 = live.writableComponentAt(id);
  written3.plain[index] = { comp: written3.plain[index].comp, values };
}
function runPropHole(engine, slot, id, index, holes, at, scope) {
  const made = slot.made ?? internal("A component instance has no construction.");
  const body = {
    what: "prop",
    module: made.module,
    node: made.node,
    sites: [at],
    holes,
    index,
    construction: made.node,
    target: { linked: slot.linked, declaration: slot.declaration }
  };
  return engine.run(made, scope, environmentOf(engine.live, id, true), made.around, at, made.ns, (context) => engine.bodies.run(body, context, engine));
}
function exactProp(engine, slot, linked, holes, index, scope, id, given) {
  const hole = holes.holes[index];
  if (engine.bodies !== irBodies || hole.default || hole.node === NX_IR_NONE || "emit" in hole.target) {
    return INEXACT;
  }
  const prop = hole.target.prop;
  const parts = holes.props[prop];
  if (parts === void 0 || parts.content || onlyHole(parts) !== index) {
    return INEXACT;
  }
  const read = engine.statics.exact(linked, hole.node);
  if (read === void 0) {
    return INEXACT;
  }
  const value = engine.exact(read, scope, id, true);
  const type = typeof value;
  if (type !== "boolean" && type !== "number" && type !== "string") {
    if (false) {
      engine.exactReads -= 1;
    }
    return INEXACT;
  }
  const component = slot.declaration.kind;
  if (component.tag !== "component") {
    return internal("A component instance names no component.");
  }
  const at = { linked: slot.linked, declaration: slot.declaration, fields: component.props, field: prop, props: true };
  if (false) {
    given.value = value;
  }
  return normalized(engine, at, false, value);
}
function propValue(engine, id, holes, prop) {
  const slot = engine.live.componentAt(id) ?? internal("A component instance is gone.");
  const parts = holes.props[prop] ?? internal("A component's template node has no such prop.");
  const only = onlyHole(parts);
  if (only !== void 0) {
    return slot.plain[only]?.values[0] ?? [];
  }
  const given = (index, at2) => slot.plain[index]?.values[at2] ?? [];
  const values = parts.parts.map((part) => "hole" in part ? given(part.hole, 0) : given(holes.holes.length, part.fixed));
  const component = slot.declaration.kind;
  if (component.tag !== "component") {
    return internal("A component instance names no component.");
  }
  const at = { linked: slot.linked, declaration: slot.declaration, fields: component.props, field: prop, props: true };
  if (parts.parts.length === 0) {
    const field = component.props[prop];
    if (!field.isRequired && admitsEmpty(field.ty)) {
      return [];
    }
    fail("nx-ir-boundary-field", `Missing required ${slot.declaration.name} props field '${field.name}'.`);
  }
  return engine.outside(() => finishProp(engine, at, parts.content, values));
}
function setEmits(engine, id, holes) {
  const slot = engine.live.writableComponentAt(id);
  slot.emits = holes.emits.length === 0 ? NO_EMITS : holes.emits.map((hole) => {
    const given = hole === void 0 ? void 0 : slot.plain[hole]?.values[0];
    return given !== void 0 && isActionHandler(given) ? given : void 0;
  });
}
function runProps(engine, id) {
  const live = engine.live;
  const made = live.madeAt(id) ?? internal("A component instance has no construction.");
  const found = engine.statics.template(made.module, made.template)?.nodes[made.tnode];
  const sites = [];
  if (found !== void 0) {
    for (let hole = found.holeStart; hole < found.holeStart + found.holeCount; hole += 1) {
      const at = holeAt(made.module, made.template, hole);
      engine.meter.holeRun(at);
      sites.push(at);
    }
  }
  const body = { what: "props", module: made.module, node: made.node, sites };
  const value = engine.run(made, live.scopeRefAt(id, false), environmentOf(live, id, true), made.around, void 0, made.ns, (context) => engine.bodies.run(body, context, engine));
  engine.record(compRef(atId(id), live.compBase(id)));
  if (!isObject(value) || value instanceof NxFragment) {
    return internal("A component's construction gave no descriptor.");
  }
  return value;
}
function setProps(engine, id, descriptor2) {
  const live = engine.live;
  const slot = live.componentAt(id) ?? internal("A component instance is gone.");
  const component = slot.declaration.kind;
  if (component.tag !== "component") {
    return internal("A component instance names no component.");
  }
  const first = slot.props.length === 0;
  const given = (name) => Object.prototype.hasOwnProperty.call(descriptor2, name) ? descriptor2[name] : void 0;
  if (first) {
    if (component.props.length > 0) {
      live.writableComponentAt(id).props = component.props.map((field) => newCell(given(field.name) ?? []));
    }
  } else {
    component.props.forEach((field, prop) => {
      engine.write(live.propCellRef(id, prop), given(field.name) ?? []);
    });
  }
  const carried = descriptor2[environmentField];
  const entries = Array.isArray(carried) ? carried : EMPTY3;
  const written3 = live.writableComponentAt(id);
  written3.emits = component.emits.length === 0 ? NO_EMITS : component.emits.map((emit) => {
    const handler = given(`on${emit.name}`);
    return handler !== void 0 && isActionHandler(handler) ? handler : void 0;
  });
  const old = written3.carried;
  written3.carried = entries;
  if (!first && !sameWritten(old, entries)) {
    engine.markEntries(id, old, entries, false);
  }
}
function start(engine, id) {
  const live = engine.live;
  const slot = live.componentAt(id) ?? internal("A component instance is gone.");
  const component = slot.declaration.kind;
  if (component.tag !== "component" || component.body < 0) {
    return internal("A component instance has no body.");
  }
  const at = false ? site(slot.module, SiteKind.component, slot.declaration.index) : NO_SITE;
  engine.meter.component(at);
  const spec = {
    linked: slot.linked,
    module: slot.module,
    declaration: slot.declaration,
    node: component.body,
    site: nodeSite(slot.module, component.body),
    within: void 0,
    body: true,
    ctx: bodyCtx(slot.ns)
  };
  let below;
  if (isLevel(id)) {
    below = atOwn(atId(id));
  } else {
    live.setChild(atId(id), PENDING);
    below = atOwn(PENDING);
  }
  let state = NO_STATE_VALUES;
  if (component.state.length > 0) {
    const body = { what: "state", module: slot.module, node: NX_IR_NONE, sites: [], component: slot.declaration };
    state = engine.run({ linked: slot.linked, declaration: slot.declaration, node: component.body }, live.scopeRefAt(id, true), environmentUnder(live, id, below), EMPTY3, at, slot.ns, (context) => engine.bodies.run(body, context, engine));
  }
  const seeded = engine.seeded(id, state) ?? state;
  if (seeded.length > 0 && !isLevel(id)) {
    live.writableComponent(atId(id)).state = seeded.map(newCell);
  }
  buildPosition(engine, id, spec, fill);
}
var bodyCtxs = [];
function bodyCtx(ns) {
  return bodyCtxs[ns] ??= { hint: DECLARED_ANY, ns, field: void 0, result: void 0, items: false };
}
var NO_STATE_VALUES = shared([]);
function componentNamed(engine, name) {
  const known = engine.statics.components;
  if (known.has(name)) {
    return known.get(name);
  }
  let found;
  for (const linked of engine.statics.linked) {
    const declaration = linked.module.declarationsByName.get(name);
    if (declaration !== void 0 && declaration.kind.tag === "component" && declaration.kind.body >= 0) {
      found = { linked, declaration };
      break;
    }
  }
  known.set(name, found);
  return found;
}
function descriptor(engine, owner, record, name, ns) {
  const found = componentNamed(engine, name);
  if (found === void 0) {
    fail("nx-ir-component", `Component '${name}' was not found.`);
  }
  const { linked, declaration } = found;
  const component = declaration.kind;
  if (component.tag !== "component") {
    return internal("A component instance names no component.");
  }
  const context = contextAt2(engine, linked, declaration);
  const node = Math.max(component.body, 0);
  const carried = record[environmentField];
  if (carried !== void 0) {
    if (!Array.isArray(carried)) {
      fail("nx-ir-environment", "A handler's captured overrides are not a list.", context, node);
    }
    bundleEntriesOf(context, node, carried, environmentIndex(engine.program), []);
  }
  const environment2 = [...environmentOf(engine.live, atOwn(owner), true), ...Array.isArray(carried) ? carried : []];
  const path = `${name} props`;
  const supplied = {};
  for (const [field, value] of Object.entries(record)) {
    if (field !== environmentField && field !== "$type") {
      supplied[field] = value;
    }
  }
  const { fields } = splitHandlerProperties(linked, declaration, resolveParentHandlersInProps(supplied, void 0, path), path);
  const frame = [];
  engine.outside(() => engine.inEnvironment(context, node, environment2, EMPTY3, () => normalizeFields(engine.program, linked, declaration, component.props, fields, frame, path, false, engine.evaluation)));
  const id = newComponent(engine, owner, void 0, linked, declaration, name, ns, false);
  const slot = engine.live.writableComponent(atId(id));
  slot.props = component.props.map((_, index) => newCell(frame[index] ?? []));
  slot.carried = Array.isArray(carried) ? carried : EMPTY3;
  start(engine, id);
  return { kind: "component", id: atId(id) };
}
function rootArguments(engine, found, args) {
  const entry = engine.program.entry;
  const module = engine.module(entry);
  const at = false ? site(module, SiteKind.function, found.index) : NO_SITE;
  const outer = false ? engine.meter.enter(at) : void 0;
  let frame;
  try {
    frame = engine.bodies.run({ what: "arguments", module, node: NX_IR_NONE, sites: [], function: found, arguments: args }, contextAt2(engine, entry, found), engine);
  } finally {
    if (outer !== void 0) {
      engine.meter.enter(outer);
    }
  }
  const cells = [];
  frame.forEach((value, slot) => {
    if (value !== void 0) {
      cells.push([slot, newCell(value)]);
    }
  });
  return cells;
}
function rootProps(engine, root, component, args) {
  const kind = component.kind;
  if (kind.tag !== "component") {
    return internal("A component instance names no component.");
  }
  const entry = engine.program.entry;
  const path = `${root} props`;
  const read = withoutEnvironment(readHostRecord(args, path));
  const { fields } = splitHandlerProperties(entry, component, resolveParentHandlersInProps(read, void 0, path), path);
  const frame = [];
  normalizeFields(engine.program, entry, component, kind.props, fields, frame, path, false, engine.evaluation);
  return kind.props.map((_, index) => frame[index] ?? []);
}
function rootValue(engine) {
  const live = engine.live;
  const child = live.root.child;
  const component = live.component(child);
  const body = component !== void 0 && component.held === void 0 ? component.body : child;
  return body === void 0 ? SV_EMPTY : compose(engine, body);
}
function buildRoot(engine, root, args) {
  const program = engine.program;
  const entry = program.entry;
  const live = engine.live;
  const ctx = { hint: DECLARED_ANY, ns: Namespace.html, field: void 0, result: void 0, items: false };
  const module = engine.module(entry);
  const found = program.functionEntrypoints.get(root);
  const component = program.componentEntrypoints.get(root);
  if (found !== void 0 && found.kind.tag === "function") {
    const at = false ? site(module, SiteKind.function, found.index) : NO_SITE;
    live.writableRoot.args = rootArguments(engine, found, args);
    buildPosition(engine, atOwn(ROOT), {
      linked: entry,
      module,
      declaration: found,
      node: found.kind.body,
      site: nodeSite(module, found.kind.body),
      within: at,
      body: true,
      ctx: { ...ctx, result: { linked: entry, declaration: found } }
    }, fill);
  } else if (component !== void 0 && component.kind.tag === "component") {
    const props = rootProps(engine, root, component, args);
    const id = atId(newComponent(engine, ROOT, void 0, entry, component, root, Namespace.html, false));
    live.writableComponent(id).props = props.map(newCell);
    live.writableRoot.child = id;
    start(engine, atOwn(id));
  } else {
    fail("nx-ir-missing-entrypoint", `Root entrypoint '${root}' was not found.`);
  }
  engine.emit({ op: "root", value: rootValue(engine) });
}

// dist/src/session/session.js
import { decodeDispatch } from "@nx-lang/value-stream";

// dist/src/session/dispatch.js
function ownerOf(engine, scope) {
  const live = engine.live;
  let at = scope;
  while (at !== void 0) {
    if (!live.alive(at)) {
      return void 0;
    }
    if (at.level !== OWN) {
      const place2 = atOf(at.id, at.level);
      if (at.body) {
        return place2;
      }
      const made = live.madeAt(place2);
      at = made === void 0 ? void 0 : creatorAt(live, place2, made);
      continue;
    }
    const slot = live.get(at.id);
    switch (slot?.kind) {
      case "component":
        if (at.body) {
          return atOwn(at.id);
        }
        at = slot.made === void 0 ? void 0 : creatorAt(live, atOwn(at.id), slot.made);
        break;
      case "instance":
        at = creatorAt(live, atOwn(at.id), slot.made);
        break;
      case "row":
        at = slot.parent === void 0 ? void 0 : scopeAt(live, slot.parent);
        break;
      default:
        return void 0;
    }
  }
  return void 0;
}
function itemOf(engine, scope) {
  const live = engine.live;
  let at = scope;
  while (at !== void 0) {
    if (!live.alive(at)) {
      return void 0;
    }
    if (at.level !== OWN) {
      if (at.body) {
        return void 0;
      }
      const place2 = atOf(at.id, at.level);
      const made = live.madeAt(place2);
      at = made === void 0 ? void 0 : creatorAt(live, place2, made);
      continue;
    }
    const slot = live.get(at.id);
    switch (slot?.kind) {
      case "realized":
        return at.id;
      case "component":
        if (at.body) {
          return void 0;
        }
        at = slot.made === void 0 ? void 0 : creatorAt(live, atOwn(at.id), slot.made);
        break;
      case "instance":
        at = creatorAt(live, atOwn(at.id), slot.made);
        break;
      case "row":
        at = slot.parent === void 0 ? void 0 : scopeAt(live, slot.parent);
        break;
      default:
        return void 0;
    }
  }
  return void 0;
}
function runHandler(engine, handler, action, depth, effects) {
  const limit = engine.limits.maxCallDepth;
  if (depth > limit) {
    failLimit({ name: "maxCallDepth", value: limit }, `Emits nest more than the ${limit} levels maxCallDepth allows.`);
  }
  const live = engine.live;
  const scope = handler.scope;
  const owner = scope === void 0 ? void 0 : ownerOf(engine, scope);
  const context = {
    program: engine.program,
    linked: handler.linked,
    declaration: handler.declaration,
    frame: [],
    evaluation: engine.evaluation,
    depth: 0
  };
  let owned;
  if (owner !== void 0) {
    const component = live.componentAt(owner) ?? internal("A handler's owner is no component instance.");
    const body = isLevel(owner) ? void 0 : live.component(atId(owner))?.body;
    const kind = component.declaration.kind;
    if (kind.tag !== "component") {
      return internal("A component instance names no component.");
    }
    const state = {};
    kind.state.forEach((field, index) => {
      state[field.name] = component.state[index]?.value ?? [];
    });
    owned = {
      id: owner,
      declaration: component.declaration,
      state,
      environment: isLevel(owner) ? environmentUnder(live, owner, atOwn(atId(owner))) : body === void 0 ? [] : environmentUnder(live, owner, atOwn(body))
    };
  }
  const ownerSlot = owned === void 0 ? void 0 : live.componentAt(owned.id);
  const at = true ? NO_SITE : ownerSlot !== void 0 ? site(ownerSlot.module, SiteKind.component, ownerSlot.declaration.index) : site(engine.module(handler.linked), SiteKind.function, handler.declaration.index);
  engine.meter.handlerRun(at);
  const outer = engine.meter.enter(at);
  let results;
  try {
    const kind = ownerSlot?.declaration.kind;
    const key = ownerSlot === void 0 ? void 0 : `${ownerSlot.linked.module.identity}::${ownerSlot.declaration.name}`;
    const liveState = owned !== void 0 && kind?.tag === "component" && handler.owner === key ? { component: kind, state: owned.state } : void 0;
    const item = owned !== void 0 || scope === void 0 ? void 0 : itemOf(engine, scope);
    const environment2 = owned?.environment ?? (item === void 0 ? [] : environmentOf(live, live.outer(item), false));
    results = engine.outside(() => forcing(engine.evaluation, () => engine.inEnvironment(context, handler.body, environment2, [], () => invokeHandler(engine.program, handler, action, liveState, engine.evaluation))));
  } finally {
    engine.meter.enter(outer);
  }
  for (const result of results) {
    const record = result;
    if (owned === void 0 || ownerSlot === void 0) {
      effects.push([void 0, result]);
      continue;
    }
    const name = ownerSlot.declaration.name;
    const kind = ownerSlot.declaration.kind;
    if (kind.tag !== "component") {
      return internal("A component instance names no component.");
    }
    const stateKey = kind.stateRecord === void 0 ? void 0 : declarationKey(ownerSlot.linked, kind.stateRecord);
    if (stateKey !== void 0 && isUpdateRecordFor(result, engine.program, stateKey)) {
      patch(engine, atId(owned.id), record);
      continue;
    }
    const emitted = kind.emits.findIndex((emit) => {
      try {
        return resolveReference(ownerSlot.linked, emit.action.slot, emit.action.name).declaration.name === record.$type;
      } catch {
        return false;
      }
    });
    const bound = emitted < 0 ? void 0 : live.componentAt(owned.id)?.emits[emitted];
    if (bound !== void 0) {
      runHandler(engine, bound, record, depth + 1, effects);
    } else {
      effects.push([name, result]);
    }
  }
}
function patch(engine, id, update2) {
  const live = engine.live;
  const component = live.component(id) ?? internal("A patched component instance is gone.");
  const kind = component.declaration.kind;
  if (kind.tag !== "component") {
    return internal("A component instance names no component.");
  }
  const name = component.declaration.name;
  const merged = {};
  kind.state.forEach((field, index) => {
    merged[field.name] = component.state[index]?.value ?? [];
  });
  const given = Object.keys(update2).filter((key) => key !== "$type");
  for (const key of given) {
    if (!kind.state.some((field) => field.name === key)) {
      fail("nx-ir-state-field", `Unknown ${name} state field '${key}'.`);
    }
    merged[key] = update2[key];
  }
  const next = engine.outside(() => normalizeFields(engine.program, component.linked, component.declaration, kind.state, merged, propsFrame(kind), `${name} state`, true, engine.evaluation));
  const levels = /* @__PURE__ */ new Map();
  for (const key of given) {
    levelsOf(next[key] ?? [], 1, levels);
  }
  kind.state.forEach((field, position) => {
    if (given.includes(field.name)) {
      write(engine, cellRef(CellKind.state, id, position), next[field.name] ?? []);
    }
  });
}
var MAX_VALUE_NESTING = 256;
function levelsOf(value, depth, levels) {
  if (depth > MAX_VALUE_NESTING) {
    failLimit({ name: "maxValueNesting", value: MAX_VALUE_NESTING }, `A value nests more than ${MAX_VALUE_NESTING} levels deep.`);
  }
  if (typeof value !== "object" || value === null || value instanceof NxFragment || isFunctionReference(value)) {
    return 1;
  }
  if (!Array.isArray(value) && !isActionHandler(value)) {
    let flat = true;
    let fields = false;
    for (const key in value) {
      const part = value[key];
      if (typeof part === "object" && part !== null) {
        flat = false;
        break;
      }
      fields ||= key !== "$type";
    }
    if (flat) {
      if (!fields) {
        return 1;
      }
      if (depth + 1 > MAX_VALUE_NESTING) {
        failLimit({ name: "maxValueNesting", value: MAX_VALUE_NESTING }, `A value nests more than ${MAX_VALUE_NESTING} levels deep.`);
      }
      return 2;
    }
  }
  const known = levels.get(value);
  if (known !== void 0) {
    if (depth + known - 1 > MAX_VALUE_NESTING) {
      failLimit({ name: "maxValueNesting", value: MAX_VALUE_NESTING }, `A value nests more than ${MAX_VALUE_NESTING} levels deep.`);
    }
    return known;
  }
  let below = 0;
  const under = (part) => {
    below = Math.max(below, levelsOf(part, depth + 1, levels));
  };
  if (Array.isArray(value)) {
    value.forEach(under);
  } else if (isActionHandler(value)) {
    for (const captured of value.captured) {
      if (captured !== void 0) {
        under(captured);
      }
    }
    if (value.environment !== void 0) {
      under(value.environment);
    }
  } else {
    for (const key in value) {
      if (key !== "$type") {
        under(value[key]);
      }
    }
  }
  levels.set(value, below + 1);
  return below + 1;
}

// dist/src/session/reload.js
function resolved(linked, reference) {
  const target = linked.slots[reference.slot];
  const declaration = target?.module.declarationsByName.get(reference.name);
  if (target === void 0 || declaration === void 0) {
    return void 0;
  }
  return { key: `${target.module.identity}::${declaration.name}`, linked: target, declaration };
}
function byKey(left, right) {
  return left.key < right.key ? -1 : left.key > right.key ? 1 : 0;
}
function derivedOf2(program) {
  const derived = /* @__PURE__ */ new Map();
  for (const linked of program.modulesByIdentity.values()) {
    for (const declaration of linked.module.declarations) {
      const kind = declaration.kind;
      if (kind.tag !== "record" && kind.tag !== "union") {
        continue;
      }
      const key = `${linked.module.identity}::${declaration.name}`;
      for (const base of kind.bases) {
        const found = resolved(linked, base);
        if (found !== void 0) {
          let list = derived.get(found.key);
          if (list === void 0) {
            list = [];
            derived.set(found.key, list);
          }
          list.push({ key, linked, declaration });
        }
      }
    }
  }
  for (const list of derived.values()) {
    list.sort(byKey);
  }
  return derived;
}
function isComponentName(program, name) {
  for (const linked of program.modulesByIdentity.values()) {
    const kind = linked.module.declarationsByName.get(name)?.kind;
    if (kind?.tag === "component" && kind.body >= 0) {
      return true;
    }
  }
  return false;
}
function sameInterval(left, right) {
  const a = left;
  const b = right;
  const keys = /* @__PURE__ */ new Set([...Object.keys(a), ...Object.keys(b)]);
  for (const key of keys) {
    if (!Object.is(a[key], b[key])) {
      return false;
    }
  }
  return true;
}
var Compare = class _Compare {
  old;
  now;
  /** What was found the same, by the declaration's key. While a declaration is compared it is held as the same, so a cycle of types ends. */
  #same = /* @__PURE__ */ new Map();
  /** The keys added since the question being answered began. */
  #visited = [];
  #derived;
  constructor(old, now) {
    this.old = old;
    this.now = now;
  }
  /** Answers one question, and forgets what it assumed on the way when the answer is no. */
  ask(question) {
    const start2 = this.#visited.length;
    const answer = question();
    if (answer) {
      this.#visited.length = start2;
    } else {
      for (const key of this.#visited.splice(start2)) {
        this.#same.delete(key);
      }
    }
    return answer;
  }
  types(oldLinked, old, newLinked, found) {
    switch (old.kind) {
      case "primitive":
        return found.kind === "primitive" && old.name === found.name;
      case "constrained":
        return found.kind === "constrained" && old.base === found.base && sameInterval(old.interval, found.interval);
      case "nominal":
        return found.kind === "nominal" && this.references(oldLinked, old, newLinked, found);
      case "seq":
        return found.kind === "seq" && old.mayBeEmpty === found.mayBeEmpty && old.mayBeMany === found.mayBeMany && this.types(oldLinked, old.item, newLinked, found.item);
      // A function type's result is not compared: Rust's runtime type holds none (open question 3).
      case "anyFunction":
        return found.kind === "anyFunction";
      case "function":
        return found.kind === "function" && old.params.length === found.params.length && old.params.every((param, index) => {
          const other = found.params[index];
          return param.name === other.name && param.isContent === other.isContent && param.isOptional === other.isOptional && this.types(oldLinked, param.ty, newLinked, other.ty);
        });
    }
  }
  /** Whether two references name the same declaration, by module identity and name, with the same structure. */
  references(oldLinked, old, newLinked, found) {
    const a = resolved(oldLinked, old);
    const b = resolved(newLinked, found);
    return a !== void 0 && b !== void 0 && a.key === b.key && this.declared(a, b);
  }
  bases(oldLinked, old, newLinked, found) {
    return old.length === found.length && old.every((base, index) => this.references(oldLinked, base, newLinked, found[index]));
  }
  /** Whether two field lists are the same: names, types and flags, in order, since a record is addressed by index. */
  fields(oldLinked, old, newLinked, found) {
    return old.length === found.length && old.every((field, index) => {
      const other = found[index];
      return field.name === other.name && field.isContent === other.isContent && field.isRequired === other.isRequired && this.types(oldLinked, field.ty, newLinked, other.ty);
    });
  }
  /** Whether the declaration `old.key` names has the same structure in both programs, with every declaration it reaches and every one that extends it. */
  declared(old, found) {
    const key = old.key;
    const known = this.#same.get(key);
    if (known !== void 0) {
      return known;
    }
    this.#same.set(key, true);
    this.#visited.push(key);
    let same = this.#kinds(old.linked, old.declaration.kind, found.linked, found.declaration.kind);
    same = same && this.#extensions(key);
    this.#same.set(key, same);
    return same;
  }
  #kinds(oldLinked, old, newLinked, found) {
    if (old.tag === "record" && found.tag === "record") {
      const target = old.updateTarget === void 0 ? found.updateTarget === void 0 : found.updateTarget !== void 0 && this.references(oldLinked, old.updateTarget, newLinked, found.updateTarget);
      return target && old.isAbstract === found.isAbstract && old.keyFields.length === found.keyFields.length && old.keyFields.every((field, index) => field === found.keyFields[index]) && this.fields(oldLinked, old.fields, newLinked, found.fields) && this.bases(oldLinked, old.bases, newLinked, found.bases);
    }
    if (old.tag === "union" && found.tag === "union") {
      return old.cases.length === found.cases.length && old.cases.every((item, index) => {
        const other = found.cases[index];
        return item.name === other.name && item.isConstant === other.isConstant && this.fields(oldLinked, item.fields, newLinked, other.fields);
      }) && this.bases(oldLinked, old.bases, newLinked, found.bases);
    }
    if (old.tag === "component" && found.tag === "component") {
      return old.isAbstract === found.isAbstract && old.emits.length === found.emits.length && old.emits.every((emit, index) => {
        const other = found.emits[index];
        return emit.name === other.name && this.references(oldLinked, emit.action, newLinked, other.action);
      }) && this.fields(oldLinked, old.props, newLinked, found.props) && this.fields(oldLinked, old.state, newLinked, found.state);
    }
    return old.tag === found.tag;
  }
  /** Whether the declarations that extend the declaration `key` names are the same ones in both programs, with the same structure. */
  #extensions(key) {
    const [oldDerived, newDerived] = this.#derived ??= [derivedOf2(this.old), derivedOf2(this.now)];
    const old = oldDerived.get(key) ?? [];
    const found = newDerived.get(key) ?? [];
    return old.length === found.length && old.every((item, index) => item.key === found[index].key && this.declared(item, found[index]));
  }
  /** Whether a component's state declaration is unchanged: the same field names, each with a type the same by structure, in any order. */
  state(oldLinked, old, newLinked, found) {
    return old.length === found.length && found.every((field) => {
      const before = old.find((item) => item.name === field.name);
      return before !== void 0 && this.ask(() => this.types(oldLinked, before.ty, newLinked, field.ty));
    });
  }
  /** The declarations of a program that a value's `$type` may name: every record and union case shape of that name, and every component or union declared with it. */
  static named(program, name) {
    const found = /* @__PURE__ */ new Map();
    for (const shape of program.nominalShapesFor(name)) {
      const own = shape.declaration.slice(shape.linked.module.identity.length + 2);
      const declaration = shape.linked.module.declarationsByName.get(own);
      if (declaration !== void 0) {
        found.set(shape.declaration, { key: shape.declaration, linked: shape.linked, declaration });
      }
    }
    for (const linked of program.modulesByIdentity.values()) {
      const declaration = linked.module.declarationsByName.get(name);
      if (declaration !== void 0 && (declaration.kind.tag === "component" || declaration.kind.tag === "union")) {
        const key = `${linked.module.identity}::${declaration.name}`;
        found.set(key, { key, linked, declaration });
      }
    }
    return [...found.values()].sort(byKey);
  }
  /** Whether the declarations a `$type` stands for are the same in both programs. A name neither program declares is not the same. */
  name(name) {
    const old = _Compare.named(this.old, name);
    const found = _Compare.named(this.now, name);
    return old.length > 0 && old.length === found.length && this.ask(() => old.every((item, index) => item.key === found[index].key && this.declared(item, found[index])));
  }
  /**
   * The part of the value check that needs no evaluation: a kept value holds no function, handler,
   * markup or component descriptor, which name the old program, and every record it holds is
   * declared the same in both programs. A union case is a string here, as it is to a host (D11).
   */
  value(value) {
    if (value === null || typeof value !== "object") {
      return true;
    }
    if (Array.isArray(value)) {
      return value.every((item) => this.value(item));
    }
    const held = value;
    if (held instanceof NxFragment || isFunctionReference(held) || isActionHandler(held)) {
      return false;
    }
    const record = value;
    const type = record.$type;
    if (typeof type === "string") {
      if (type === contentTypeName || isComponentName(this.old, type) || isComponentName(this.now, type) || !this.name(type)) {
        return false;
      }
    }
    for (const [field, item] of Object.entries(record)) {
      if (field !== "$type" && !this.value(item)) {
        return false;
      }
    }
    return true;
  }
};
function refusedByType(error) {
  if (!(error instanceof NxIrRuntimeError)) {
    return false;
  }
  const first = error.diagnostics[0];
  return first !== void 0 && first.limit === void 0 && (first.code.startsWith("nx-ir-boundary-") || first.code === "nx-ir-function-value");
}
function declaredTwice(program, name) {
  let count = 0;
  for (const linked of program.modulesByIdentity.values()) {
    if (linked.module.declarationsByName.get(name)?.kind.tag === "component") {
      count += 1;
    }
  }
  return count > 1;
}
function entryOf2(program, path) {
  const last = path[path.length - 1];
  if (last === void 0) {
    return void 0;
  }
  return { component: last.name, module: last.module, path: writtenReloadPath(path, (name) => declaredTwice(program, name)) };
}
function pathKey(path) {
  return JSON.stringify(path.map((step) => [step.module, step.name, step.keys, step.ordinal]));
}
var Build = class {
  compare;
  #seeds = /* @__PURE__ */ new Map();
  /** The paths of the old tree's instances, in tree order. */
  #order = [];
  #placed = /* @__PURE__ */ new Map();
  #root = new Ordinals();
  #changed = [];
  #below = [];
  /** `linkedOf` gives the old program's linked module by its index, as the old engine numbers them. */
  constructor(old, now, states, linkedOf) {
    this.compare = new Compare(old, now);
    for (const state of states) {
      const linked = linkedOf(state.module);
      const declaration = linked.module.declarations[state.index];
      this.#order.push(state.path);
      this.#seeds.set(pathKey(state.path), { linked, declaration, state: state.state, taken: false });
    }
  }
  /** The lists of the report, once the build is done. */
  report() {
    const old = this.compare.old;
    const unmatched = [];
    for (const path of this.#order) {
      const seed = this.#seeds.get(pathKey(path));
      const kind = seed.declaration.kind;
      if (!seed.taken && kind.tag === "component" && kind.state.length > 0) {
        const entry = entryOf2(old, path);
        if (entry !== void 0) {
          unmatched.push(entry);
        }
      }
    }
    return { all: false, changed: this.#changed, below: this.#below, unmatched };
  }
  /**
   * The state component instance or level `id` starts with: the old tree's instance's at its reload path
   * when its declaration is unchanged, its values fit the new program and no instance above it
   * started over, and `initial` otherwise. Throws when a kept value cannot be checked against its
   * new type for another reason than the type refusing it, as when the check reaches a limit.
   */
  stateOf(engine, id, initial) {
    const slot = engine.live.componentAt(id);
    if (slot === void 0 || slot.declaration.kind.tag !== "component") {
      return initial;
    }
    const declared = slot.declaration.kind;
    const name = slot.declaration.name;
    const module = slot.linked.module.identity;
    const [parent, keys] = enclosingInstance(engine.live, id, (linked) => engine.module(linked));
    const under = parent === void 0 ? void 0 : this.#placed.get(parent);
    const above = under?.reset ?? false;
    const step = (under?.ordinals ?? this.#root).step(module, name, keys);
    const path = [...under?.path ?? [], step];
    const seed = this.#seeds.get(pathKey(path));
    let held = false;
    let candidate;
    if (seed !== void 0) {
      seed.taken = true;
      const old = seed.declaration.kind;
      if (old.tag === "component") {
        held = old.state.length > 0 || declared.state.length > 0;
        if (this.compare.state(seed.linked, old.state, slot.linked, declared.state)) {
          candidate = [];
          for (const field of declared.state) {
            const at = old.state.findIndex((item) => item.name === field.name);
            const value = at < 0 ? void 0 : seed.state[at];
            if (value === void 0 || !this.compare.ask(() => this.compare.value(value))) {
              candidate = void 0;
              break;
            }
            candidate.push(value);
          }
        }
      }
    }
    const wasMatched = seed !== void 0;
    let kept;
    if (candidate !== void 0) {
      const context = {
        program: engine.program,
        linked: slot.linked,
        declaration: slot.declaration,
        frame: [],
        evaluation: engine.evaluation,
        depth: 0
      };
      kept = [];
      for (let index = 0; index < declared.state.length; index += 1) {
        const field = declared.state[index];
        try {
          kept.push(normalizeValue(context, field.ty, candidate[index], `${name} state.${field.name}`));
        } catch (error) {
          if (refusedByType(error)) {
            kept = void 0;
            break;
          }
          throw error;
        }
      }
    }
    const own = wasMatched && kept === void 0;
    if (held && wasMatched) {
      const entry = entryOf2(this.compare.now, path);
      if (entry !== void 0) {
        if (own) {
          this.#changed.push(entry);
        } else if (above) {
          this.#below.push(entry);
        }
      }
    }
    const reset2 = above || own;
    this.#placed.set(id, { path, ordinals: new Ordinals(), reset: reset2 });
    return kept !== void 0 && !reset2 ? kept : initial;
  }
};

// dist/src/session/sink.js
function replay(sink, tables, committed, ops, header) {
  const tokens = committed.tokens;
  sink.begin({
    epoch: header.epoch,
    sequence: header.sequence,
    reset: header.reset,
    typeId: (key) => tables.typeId(key),
    token: (handle) => tokens.get(handle)
  });
  const defs = committed.defs;
  let next = 0;
  for (let at = 0; at < ops.length; at += 1) {
    while (next < defs.length && defs[next].at <= at) {
      const def = defs[next];
      next += 1;
      if (def.type !== void 0) {
        sink.type(def.type.id, def.type);
      } else if (def.template !== void 0) {
        sink.template(def.template.id, def.template);
      }
    }
    const op = ops[at];
    switch (op.op) {
      case "root":
        sink.root(op.value);
        break;
      case "create":
        sink.create(op.node, tables.typeId(op.type), op.fields);
        break;
      case "createOpen":
        sink.createOpen(op.node, op.named);
        break;
      case "instance":
        sink.instance(op.base, tables.templateId(op.key), op.values);
        break;
      case "set":
        sink.set(op.node, op.field, op.value);
        break;
      case "listSplice":
        sink.listSplice(op.node, op.field, op.position, op.remove, op.values);
        break;
      case "listSet":
        sink.listSet(op.node, op.field, op.position, op.value);
        break;
      case "listMove":
        sink.listMove(op.node, op.field, op.from, op.to);
        break;
      case "itemRealize":
        sink.itemRealize(op.item, op.node, op.field, op.index, op.value);
        break;
      case "itemIndex":
        sink.itemIndex(op.item, op.index);
        break;
      case "itemRelease":
        sink.itemRelease(op.item);
        break;
      case "free":
        sink.free(op.node);
        break;
    }
  }
  return sink.end();
}

// dist/src/session/session.js
var _a;
function discardedName(input) {
  switch (input.k) {
    case "dispatch":
      return `dispatch ${input.sequence}`;
    case "arguments":
      return "setArguments";
    case "environment":
      return "setEnvironment";
    case "item":
      return `realizeItem ${input.item}`;
    case "released":
      return `releaseItem ${input.item}`;
  }
}
function withDiscarded(error, discarded) {
  if (!(error instanceof NxIrRuntimeError) || discarded.length === 0 || error.diagnostics.length === 0) {
    return error;
  }
  const [first, ...rest] = error.diagnostics;
  const said = `Discarded inputs: ${discarded.map(discardedName).join(", ")}.`;
  const note = first.note === void 0 ? said : `${first.note} ${said}`;
  return new NxIrRuntimeError([{ ...first, note }, ...rest]);
}
function readLimits(limits) {
  const given = limits ?? {};
  if (typeof given !== "object" || given === null) {
    fail("nx-ir-options", "The limits option must be an object.");
  }
  const stack = given.maxStackBytes;
  if (stack !== void 0 && !(typeof stack === "number" && Number.isSafeInteger(stack) && stack >= 0)) {
    fail("nx-ir-options", `The maxStackBytes option must be a non-negative safe integer, got ${String(stack)}.`);
  }
  return readSessionLimits(given);
}
function dispatchValue(schema, types, value, strings) {
  const text = (id) => strings[id] ?? unfit(`string ${id} is not in the batch`);
  const type = (id) => types[id] ?? unfit(`type ${id} was not sent`);
  switch (value.tag) {
    case "empty":
    case "absent":
      return [];
    case "bool":
      return value.value;
    case "int":
      return Number(value.value);
    case "float":
      return value.value;
    case "string":
      return text(value.id);
    case "case":
      return schema.get(type(value.type)).cases[value.index] ?? unfit("a case index is out of range");
    case "list":
      return value.items.map((item) => dispatchValue(schema, types, item, strings));
    case "record": {
      const record = schema.get(type(value.type));
      const out = { $type: record.name };
      for (const [field, held] of value.fields) {
        const found = record.fields[field] ?? unfit("a field is out of range");
        out[found.name] = dispatchValue(schema, types, held, strings);
      }
      return out;
    }
    case "open": {
      const out = {};
      for (const [name, held] of value.entries) {
        const key = text(name);
        out[key] = key === "$type" && held.tag === "string" ? text(held.id) : dispatchValue(schema, types, held, strings);
      }
      return out;
    }
    default:
      return unfit("a dispatch value holds a node, handler or function");
  }
}
var Unfit = class extends Error {
};
function unfit(message) {
  throw new Unfit(message);
}
var dispatchError = (message) => fail("nx-ir-dispatch", message);
function ownEnvironment(given) {
  let roots;
  given.roots.forEach(([name, value], index) => {
    const owned = ownHostValue(value);
    if (owned !== value) {
      (roots ??= given.roots.slice())[index] = [name, owned];
    }
  });
  return roots === void 0 ? given : new NxEnvironment(roots, given.entries);
}
var Session = class {
  #program;
  #root;
  #limits;
  #keepUndo;
  #sink;
  #engine;
  #tables = new Journaled();
  #now;
  #flushed;
  #inputs = [];
  /** The realized items that failed in the last successful flush, in visit order. */
  #itemFailures = [];
  /** What `undoFlush` puts back: nothing without `keepUndo`, before the first successful flush or reset, and after an undo. */
  #undo;
  #epoch = 0;
  #inbound = 0;
  #fuel = 0;
  #disposed = false;
  /** Whether a sink threw while it was given a call's ops: every call but `reset`, `reload` and `dispose` is then refused. */
  #broken = false;
  #first;
  /** The ops and cells of each batch written since the report was last taken. */
  #flushes = [];
  /**
   * The objects of the programs the session holds, which a dump names and does not write out, with
   * the programs they were numbered for; made by a dump, in the metered build.
   */
  #opaque;
  /** The report of the last successful reload, or `undefined` for a session that was not reloaded. */
  #report;
  /**
   * The counts by site named before the session's program last changed, not yet taken: a report
   * names a count by the program it was counted under, in the metered build.
   */
  #named = [];
  constructor(program, options) {
    if (false) {
      const from8 = program.of;
      this.#program = from8.#program;
      this.#root = from8.#root;
      this.#limits = from8.#limits;
      this.#keepUndo = from8.#keepUndo;
      this.#sink = from8.#sink;
      const copyEngine = (other) => {
        const engine2 = new Engine(other.program, from8.#limits, other.evaluation, irBodies);
        attach(engine2);
        attachPlace(engine2);
        Engine.internals.copyCaches(engine2, other);
        return engine2;
      };
      this.#engine = copyEngine(from8.#engine);
      this.#tables = Journaled.internals.clone(from8.#tables);
      this.#now = from8.#now;
      this.#flushed = from8.#flushed;
      this.#inputs = [...from8.#inputs];
      this.#itemFailures = from8.#itemFailures;
      const undo = from8.#undo;
      this.#undo = undo?.kind === "reload" ? { kind: "reload", replaced: { ...undo.replaced, engine: copyEngine(undo.replaced.engine), tables: Journaled.internals.clone(undo.replaced.tables) } } : undo;
      this.#report = from8.#report;
      this.#named = [...from8.#named];
      this.#epoch = from8.#epoch;
      this.#inbound = from8.#inbound;
      this.#fuel = from8.#fuel;
      this.#broken = from8.#broken;
      this.#first = from8.#first;
      this.#flushes = from8.#flushes.map((flush) => ({ ...flush }));
      this.#member();
      return;
    }
    const source = program;
    if (typeof source !== "object" || source === null || !("entry" in source || "artifact" in source)) {
      fail("nx-ir-options", "startSession takes a prepared program or a prepared module.");
    }
    if (typeof options !== "object" || options === null) {
      fail("nx-ir-options", "startSession takes an options object.");
    }
    this.#limits = readLimits(options.limits);
    this.#keepUndo = options.keepUndo === true;
    this.#sink = options.sink;
    if (this.#keepUndo && this.#sink !== void 0) {
      fail("nx-ir-options", "The keepUndo option cannot be used with a sink: a sink's output cannot be undone.");
    }
    if (typeof options.root !== "string") {
      fail("nx-ir-options", "The root option must name the root entrypoint.");
    }
    this.#root = options.root;
    let args = options.arguments ?? {};
    let given = environment(options.environment ?? {});
    const linked = programOf(program);
    this.#program = linked;
    statics(linked);
    const live = new Live();
    let engine;
    const ops = this.#run(given, live, (input) => this.#measure(input, args, given), (evaluation) => {
      requirePlainRecord(args, "the arguments startSession is given");
      engine = new Engine(linked, this.#limits, evaluation, irBodies);
      engine.tables = this.#tables;
      attach(engine);
      attachPlace(engine);
      return engine;
    }, (built) => {
      buildRoot(built, this.#root, args);
      return finish(built);
    }, true, () => {
      args = ownHostValue(args);
      given = ownEnvironment(given);
      return given;
    });
    this.#engine = engine;
    const written3 = this.#write(live, ops, false, 0);
    this.#tables.clear();
    this.#now = { arguments: args, environment: given, live };
    this.#flushed = this.#now;
    this.#first = this.#deliver(written3, ops, false, 0, 0);
    this.#member();
  }
  /** Gives the session its `takeMeterReport` member, in the metered build. */
  #member() {
    if (false) {
      this.takeMeterReport = () => _a.internals.takeMeterReport(this);
    }
  }
  // ------------------------------------------------------------------------------------ calls
  #measure(input, args, given) {
    measureRecord(input, args);
    for (const [, value] of given.roots) {
      measureValue(input, value);
    }
  }
  /**
   * Runs `work` as one call over `live`, in the environment `given`, under the call's own fuel.
   * What it wrote to the tables is undone when it throws.
   */
  #run(given, live, input, engineOf, work, keeping = true, own, program = this.#program, tables = this.#tables) {
    const limits = this.#limits;
    const runtime = {
      maxCallDepth: limits.maxCallDepth,
      maxRangeLength: limits.maxRangeLength,
      ...limits.maxInputSize === void 0 ? {} : { maxInputSize: limits.maxInputSize },
      environment: given
    };
    const mark = tables.position;
    const held = engineOf === void 0 ? this.#engine : void 0;
    const caches = held?.noteCaches();
    let saved;
    let running;
    try {
      callEntry();
      return evaluate(runtime, input, (evaluation) => {
        const owned = own?.();
        if (owned !== void 0) {
          evaluation.environment = owned;
        }
        const engine = engineOf === void 0 ? this.#engine : engineOf(evaluation);
        engine.evaluation = evaluation;
        engine.tables = tables;
        engine.limits = this.#limits;
        engine.live = live;
        engine.beginOutput();
        engine.meter.begin(this.#limits.maxFuel);
        engine.beginCall(keeping);
        saved = engine.meter.saveCounts();
        running = engine;
        evaluation.engine = engine;
        beginEnvironment(program, evaluation);
        evaluation.env.tracks = [];
        try {
          const value = work(engine);
          engine.endCall();
          return value;
        } finally {
          this.#fuel = engine.meter.spent;
        }
      });
    } catch (error) {
      tables.undoTo(mark);
      running?.meter.restoreCounts(saved);
      if (caches !== void 0) {
        held.restoreCaches(caches);
      }
      throw error;
    }
  }
  /**
   * Runs the update of a flush or a reset over `live`, a fork of what `held` holds.
   *
   * <para>A write may have deferred runs: computations it reached that give what they hold, which
   * the flush charges and does not make (`flush.ts`, `runsToSame`). The fuel they cost is then
   * charged when the tree has been visited, and a flush that succeeds has spent what the runs
   * themselves would have and written the same. One that fails may not have failed where the
   * runs would have made it fail: they spend fuel in the order of the tree. So a flush that owed
   * runs and failed is run once more over a new fork, given by `again`, with every run it owed
   * marked to be made, and what that gives, a failure or a batch, is the call's. `#run` has by
   * then undone the tables to where the call began and put back the meter's counts and the
   * engine's caches.</para>
   */
  #updated(held, live, work, again) {
    const engine = this.#engine;
    engine.owedRuns = this.#tables.deferredCount > 0;
    try {
      return this.#run(held.environment, live, () => void 0, void 0, work);
    } catch (error) {
      if (!engine.owedRuns || !(error instanceof NxIrRuntimeError)) {
        throw error;
      }
    }
    const fork = held.live.fork();
    again(fork);
    engine.runDeferred = true;
    try {
      return this.#run(held.environment, fork, () => void 0, void 0, work);
    } finally {
      engine.runDeferred = false;
    }
  }
  /**
   * Commits the ops of a call over `live`: numbers what they use, checks them, and on the byte
   * path writes the batch and checks its size. The node id runs the call freed are free after.
   */
  #write(live, ops, reset2, epoch, engine = this.#engine, tables = this.#tables) {
    const committed = commit(engine.schema, tables, ops, { reset: reset2, epoch, sequence: live.sequence }, this.#sink === void 0);
    if (engine.released.length > 0) {
      const runs = live.writableRuns;
      for (const [base, length] of engine.released) {
        runs.release(base, length);
      }
      engine.released = [];
    }
    const batch = committed.batch;
    if (batch !== void 0) {
      const cells = batch.length / 4;
      const limit = this.#limits.maxBatchCells;
      if (cells > limit) {
        failLimit({ name: "maxBatchCells", value: limit }, `The batch holds ${cells} cells, more than the ${limit} maxBatchCells allows.`);
      }
    }
    if (committed.says) {
      live.sequence += 1;
    }
    return { batch, committed };
  }
  /** Gives a committed call's output to the host: the batch, or the ops to the sink, which may throw. */
  #deliver(written3, ops, reset2, epoch, sequence) {
    const sink = this.#sink;
    if (false) {
      this.#flushes.push({ ops: written3.committed.says ? ops.length : 0, cells: written3.batch === void 0 ? 0 : written3.batch.length / 4 });
    }
    this.#engine.ops = [];
    if (sink === void 0) {
      return written3.batch;
    }
    if (!reset2 && ops.length === 0) {
      return void 0;
    }
    try {
      return replay(sink, this.#tables, written3.committed, ops, { epoch, sequence, reset: reset2 });
    } catch (error) {
      this.#broken = true;
      const message = error instanceof Error ? error.message : String(error);
      throw new NxIrRuntimeError([{
        severity: "error",
        code: "nx-session-sink",
        message: "The sink threw while it was given the call's ops, so its output is part-applied. Call reset() or reload() to write the output again.",
        note: message
      }]);
    }
  }
  #undisposed() {
    if (this.#disposed) {
      fail("nx-session-disposed", "The session was disposed.");
    }
  }
  #open(resetting = false) {
    this.#undisposed();
    if (this.#broken && !resetting) {
      fail("nx-session-sink", "The session's sink threw, so its output is part-applied. Call reset() or reload() to write the output again.");
    }
  }
  // ----------------------------------------------------------------------------------- inputs
  get firstBatch() {
    this.#undisposed();
    return this.#first;
  }
  get nextDispatchSequence() {
    this.#open();
    return this.#inbound;
  }
  get liveNodes() {
    this.#open();
    return this.#now.live.liveNodes;
  }
  get fuelSpent() {
    this.#open();
    return this.#fuel;
  }
  setArguments(values) {
    this.#open();
    let args = values;
    const held = this.#now;
    const live = held.live.fork();
    const mark = this.#tables.position;
    const changed = this.#run(held.environment, live, (input) => this.#measure(input, args, held.environment), void 0, (engine) => {
      requirePlainRecord(args, "the arguments setArguments is given");
      return setArguments(engine, this.#root, args);
    }, false, () => {
      args = ownHostValue(args);
      return void 0;
    });
    if (changed) {
      this.#now = { arguments: args, environment: held.environment, live };
      this.#inputs.push({ k: "arguments" });
    } else {
      this.#tables.undoTo(mark);
      this.#now = { arguments: args, environment: held.environment, live: held.live };
    }
  }
  setEnvironment(values) {
    this.#open();
    let given = environment(values);
    const held = this.#now;
    const live = held.live.fork();
    const mark = this.#tables.position;
    let same = false;
    try {
      this.#run(given, live, (input) => this.#measure(input, held.arguments, given), void 0, (engine) => {
        const keys = engine.changedRoots(held.environment, given);
        if (keys === void 0) {
          same = true;
          return;
        }
        engine.changeRoots(keys);
        this.#tables.markWatchers(live, atOwn(ROOT), true, keys, false);
        setArguments(engine, this.#root, held.arguments);
      }, false, () => given = ownEnvironment(given));
    } catch (error) {
      this.#tables.undoTo(mark);
      throw error;
    }
    if (same) {
      this.#tables.undoTo(mark);
      return;
    }
    this.#now = { arguments: held.arguments, environment: given, live };
    this.#inputs.push({ k: "environment" });
  }
  dispatch(batch) {
    this.#open();
    let decoded;
    try {
      decoded = decodeDispatch(batch);
    } catch (error) {
      return dispatchError(error instanceof Error ? error.message : String(error));
    }
    const stale = [];
    if (decoded.header.epoch < this.#epoch) {
      return { effects: [], stale: decoded.dispatches.map((dispatch) => dispatch.token) };
    }
    if (decoded.header.epoch > this.#epoch) {
      dispatchError(`A dispatch from epoch ${decoded.header.epoch}, after the session's epoch ${this.#epoch}.`);
    }
    if (decoded.header.sequence !== this.#inbound) {
      dispatchError(`Expected dispatch sequence ${this.#inbound}, received ${decoded.header.sequence}.`);
    }
    const types = this.#tables.typeKeys;
    const events = [];
    decoded.dispatches.forEach((dispatch, index) => {
      const handler = this.#tables.handler(dispatch.token);
      if (handler === void 0) {
        stale.push(dispatch.token);
        return;
      }
      let value;
      try {
        value = dispatchValue(this.#engine.schema, types, dispatch.value, decoded.strings.strings);
      } catch (error) {
        if (error instanceof Unfit) {
          return dispatchError(`Dispatch ${index}: ${error.message}.`);
        }
        throw error;
      }
      this.#fits(index, dispatch.token, handler, value);
      events.push([handler, value]);
    });
    return this.#dispatched(events, stale, false);
  }
  dispatchActions(actions) {
    this.#open();
    if (!Array.isArray(actions)) {
      dispatchError("dispatchActions takes a list of dispatches.");
    }
    const stale = [];
    const events = [];
    actions.forEach((entry, index) => {
      const token = entry?.token;
      if (typeof token !== "number" || !Number.isInteger(token) || token < 0) {
        return dispatchError(`Dispatch ${index}: a token is a non-negative integer.`);
      }
      const handler = this.#tables.handler(token);
      if (handler === void 0) {
        stale.push(token);
        return;
      }
      let value;
      try {
        value = readHostValue(entry.action, `dispatch ${index}`);
      } catch (error) {
        if (error instanceof NxIrRuntimeError) {
          return dispatchError(`Dispatch ${index}: ${error.message}`);
        }
        throw error;
      }
      this.#fits(index, token, handler, value);
      events.push([handler, value]);
    });
    return this.#dispatched(events, stale, true);
  }
  #fits(index, token, handler, value) {
    const name = handler.action.declaration.name;
    const sent = typeof value === "object" && value !== null && !Array.isArray(value) ? value.$type : void 0;
    if (sent !== name) {
      dispatchError(`Dispatch ${index}: token ${token} takes a ${name} record.`);
    }
  }
  #dispatched(passed, stale, inProcess) {
    let events = passed;
    const held = this.#now;
    const sequence = this.#inbound;
    const live = held.live.fork();
    let effects;
    let taken2 = false;
    try {
      effects = this.#run(held.environment, live, (input) => {
        for (const [, value] of events) {
          measureValue(input, value);
        }
      }, void 0, (engine) => {
        taken2 = true;
        const produced = [];
        for (const [handler, value] of events) {
          runHandler(engine, handler, value, 0, produced);
        }
        return produced.map(([component, action]) => ({ component: component ?? null, action: canonicalizeRendered(action).value }));
      }, false, inProcess ? () => {
        events = events.map(([handler, value]) => [handler, ownHostValue(value)]);
        return void 0;
      } : void 0);
    } catch (error) {
      if (taken2 && error instanceof NxIrRuntimeError) {
        this.#inbound += 1;
      }
      throw error;
    }
    this.#inbound += 1;
    this.#now = { arguments: held.arguments, environment: held.environment, live };
    this.#inputs.push({ k: "dispatch", sequence });
    return { effects, stale };
  }
  realizeItem(options) {
    this.#open();
    if (this.#sink !== void 0 && this.#sink.takesItems !== true) {
      fail("nx-session-item", "The session's sink takes no realized items.");
    }
    const given = options;
    if (typeof given !== "object" || given === null) {
      fail("nx-ir-options", "realizeItem takes an options object.");
    }
    const { node, template, items, index, item, indexParam } = given;
    const id = (value, name2) => typeof value === "number" && Number.isInteger(value) && value >= 0 && value <= 4294967295 ? value : fail("nx-ir-options", `The ${name2} option must be a non-negative integer.`);
    const name = (value, option) => typeof value === "string" ? value : fail("nx-ir-options", `The ${option} option must be a string.`);
    const request = {
      node: id(node, "node"),
      template: name(template, "template"),
      items: name(items, "items"),
      index: id(index, "index"),
      item: name(item, "item"),
      indexParam: indexParam === void 0 ? void 0 : name(indexParam, "indexParam")
    };
    const held = this.#now;
    const live = held.live.fork();
    const mark = this.#tables.position;
    const [realized, isNew] = this.#run(held.environment, live, () => void 0, void 0, (engine) => realizeItem(engine, request));
    if (isNew) {
      this.#now = { arguments: held.arguments, environment: held.environment, live };
      this.#inputs.push({ k: "item", item: realized });
    } else {
      this.#tables.undoTo(mark);
    }
    return realized;
  }
  releaseItem(item) {
    this.#open();
    const held = this.#now;
    const live = held.live.fork();
    const mark = this.#tables.position;
    const found = this.#run(held.environment, live, () => void 0, void 0, (engine) => releaseItem(engine, item), false);
    if (found) {
      this.#now = { arguments: held.arguments, environment: held.environment, live };
      this.#inputs.push({ k: "released", item });
    } else {
      this.#tables.undoTo(mark);
    }
  }
  itemFailures() {
    this.#open();
    return this.#itemFailures;
  }
  undoFlush() {
    this.#open();
    callEntry();
    const undo = this.#undo;
    if (undo === void 0) {
      return fail("nx-session-undo", this.#keepUndo ? "The session has no flush to undo." : "The session was started without keepUndo, so it keeps no flush to undo.");
    }
    this.#undo = void 0;
    if (undo.kind === "reload") {
      this.#nameCounts();
      const discarded = this.#inputs;
      this.#swap(undo.replaced);
      return discarded.map(discardedName);
    }
    this.#tables.undoFlush();
    this.#now = undo.held;
    this.#flushed = undo.held;
    this.#itemFailures = undo.itemFailures;
    if (undo.reset) {
      this.#epoch = undo.epoch;
      this.#inbound = undo.inbound;
    }
    const inputs = [...undo.inputs, ...this.#inputs];
    this.#inputs = [];
    return inputs.map(discardedName);
  }
  // ------------------------------------------------------------------------------------ output
  #failFlush(error) {
    this.#now = this.#flushed;
    this.#tables.undoAll();
    const discarded = this.#inputs;
    this.#inputs = [];
    throw withDiscarded(error, discarded);
  }
  /**
   * Ends a successful flush or reset: the tables are the host's from here, `now` is what the
   * session flushed, and no input is pending. With `keepUndo`, what the session held after the
   * flush before goes into the undo slot, with the inputs the call flushed and the failures that
   * flush left; the journal keeps the call's interval. Called before a reset changes the epoch and
   * the dispatch sequence, so the slot holds the ones before it.
   */
  #settle(live, held, reset2, failures) {
    const keep = this.#keepUndo;
    this.#tables.settle(keep);
    const before = this.#flushed;
    const itemFailures = this.#itemFailures;
    this.#itemFailures = failures;
    this.#now = { arguments: held.arguments, environment: held.environment, live };
    this.#flushed = this.#now;
    const inputs = this.#inputs;
    this.#inputs = [];
    this.#undo = keep ? { kind: "flush", reset: reset2, held: before, inputs, itemFailures, epoch: this.#epoch, inbound: this.#inbound } : void 0;
  }
  flush() {
    this.#open();
    if (this.#inputs.length === 0) {
      this.#fuel = 0;
      this.#itemFailures = [];
      if (false) {
        this.#flushes.push({ ops: 0, cells: 0 });
      }
      return void 0;
    }
    const held = this.#now;
    let live = held.live.fork();
    const epoch = this.#epoch;
    const sequence = live.sequence;
    let ops;
    let written3;
    let failures = [];
    const start2 = this.#tables.position;
    const counts = this.#engine.meter.saveCounts();
    const caches = this.#engine.noteCaches();
    try {
      ops = this.#updated(held, live, (engine) => {
        update(engine);
        failures = engine.itemFailures.map(([item, error]) => ({ item, diagnostics: error.diagnostics }));
        return finish(engine);
      }, (again) => live = again);
      const mark = this.#tables.position;
      try {
        written3 = this.#write(live, ops, false, epoch);
      } catch (error) {
        this.#tables.undoTo(mark);
        throw error;
      }
    } catch (error) {
      this.#engine.meter.restoreCounts(counts);
      this.#engine.restoreCaches(caches);
      if (!(error instanceof NxIrRuntimeError)) {
        this.#tables.undoTo(start2);
        throw error;
      }
      return this.#failFlush(error);
    }
    this.#settle(live, held, false, failures);
    return this.#deliver(written3, ops, false, epoch, sequence);
  }
  reset() {
    this.#open(true);
    const held = this.#now;
    let live = held.live.fork();
    const epoch = this.#epoch + 1;
    let ops;
    let written3;
    let failures = [];
    const start2 = this.#tables.position;
    const counts = this.#engine.meter.saveCounts();
    const caches = this.#engine.noteCaches();
    try {
      ops = this.#updated(held, live, (engine) => {
        update(engine);
        failures = engine.itemFailures.map(([item, error]) => ({ item, diagnostics: error.diagnostics }));
        reset(engine);
        const all = finish(engine);
        engine.released = [];
        return all;
      }, (again) => live = again);
      const mark = this.#tables.position;
      try {
        written3 = this.#write(live, ops, true, epoch);
      } catch (error) {
        this.#tables.undoTo(mark);
        throw error;
      }
    } catch (error) {
      this.#engine.meter.restoreCounts(counts);
      this.#engine.restoreCaches(caches);
      if (!(error instanceof NxIrRuntimeError)) {
        this.#tables.undoTo(start2);
        throw error;
      }
      return this.#failFlush(error);
    }
    this.#settle(live, held, true, failures);
    this.#epoch = epoch;
    this.#inbound = 0;
    this.#broken = false;
    return this.#deliver(written3, ops, true, epoch, 0);
  }
  /**
   * Swaps `program` into the session (Rust's `Session::reload`, add-typescript-hot-reload D3).
   * Nothing of the session is touched until the build and its batch have succeeded: the update
   * that brings the tree up to date runs on a fork and puts back what it wrote, and the build runs
   * into new tables under a new engine.
   */
  reload(program, options) {
    this.#open(true);
    const source = program;
    if (typeof source !== "object" || source === null || !("entry" in source || "artifact" in source)) {
      fail("nx-ir-options", "reload takes a prepared program or a prepared module.");
    }
    const resetAll = typeof options === "object" && options !== null && options.resetAll === true;
    callEntry();
    const fuel = this.#fuel;
    try {
      const linked = programOf(program);
      statics(linked);
      const states = resetAll ? [] : this.#reloadStates();
      return this.#rebuild(linked, states, resetAll);
    } catch (error) {
      this.#fuel = fuel;
      throw error;
    }
  }
  /**
   * The state to carry: the state of the tree as a flush would leave it. An input writes cells and
   * runs no hole, so an instance a pending input adds or removes is in the tree only after an
   * update. The update runs under the old program on a fork, through the flush's own path, and
   * what it wrote to the tables, the caches and the counts are put back whether it succeeds or not.
   * When it fails, the states come from the tree as it stands: the old program may hold the very
   * fault the new one fixes.
   */
  #reloadStates() {
    const held = this.#now;
    const engine = this.#engine;
    const moduleOf = (linked) => engine.module(linked);
    if (this.#inputs.length === 0) {
      return reloadStates(held.live, moduleOf);
    }
    let live = held.live.fork();
    const start2 = this.#tables.position;
    const counts = engine.meter.saveCounts();
    const caches = engine.noteCaches();
    let updated;
    try {
      this.#updated(held, live, (running) => {
        update(running);
        return [];
      }, (again) => live = again);
      updated = live;
    } catch (error) {
      if (!(error instanceof NxIrRuntimeError)) {
        throw error;
      }
    } finally {
      this.#tables.undoTo(start2);
      engine.meter.restoreCounts(counts);
      engine.restoreCaches(caches);
      engine.beginOutput();
    }
    return reloadStates(updated ?? held.live, moduleOf);
  }
  /** Builds the new session aside, writes its batch, and swaps it in. */
  #rebuild(linked, states, resetAll) {
    const held = this.#now;
    const old = this.#engine;
    const oldProgram = this.#program;
    const epoch = this.#epoch + 1;
    const tables = new Journaled();
    const live = new Live();
    let engine;
    let build;
    const ops = this.#run(held.environment, live, () => void 0, (evaluation) => {
      engine = new Engine(linked, this.#limits, evaluation, irBodies);
      engine.tables = tables;
      attach(engine);
      attachPlace(engine);
      return engine;
    }, (built) => {
      if (!resetAll) {
        built.reload = new Build(oldProgram, linked, states, (module) => old.statics.linked[module]);
      }
      try {
        buildRoot(built, this.#root, held.arguments);
        return finish(built);
      } finally {
        build = built.reload;
        built.reload = void 0;
      }
    }, true, void 0, linked, tables);
    const written3 = this.#write(live, ops, true, epoch, engine, tables);
    tables.clear();
    const report = build?.report() ?? { all: true, changed: [], below: [], unmatched: [] };
    this.#nameCounts();
    const now = { arguments: held.arguments, environment: held.environment, live };
    const replaced = this.#swap({
      program: linked,
      engine,
      now,
      flushed: now,
      tables,
      inputs: [],
      itemFailures: [],
      epoch,
      inbound: 0,
      report
    });
    this.#undo = this.#keepUndo ? { kind: "reload", replaced } : void 0;
    this.#broken = false;
    const batch = this.#deliver(written3, ops, true, epoch, 0);
    return { batch, report };
  }
  /** Puts `next` into the session and returns what it held. */
  #swap(next) {
    const replaced = {
      program: this.#program,
      engine: this.#engine,
      now: this.#now,
      flushed: this.#flushed,
      tables: this.#tables,
      inputs: this.#inputs,
      itemFailures: this.#itemFailures,
      epoch: this.#epoch,
      inbound: this.#inbound,
      report: this.#report
    };
    this.#program = next.program;
    this.#engine = next.engine;
    this.#now = next.now;
    this.#flushed = next.flushed;
    this.#tables = next.tables;
    this.#inputs = [...next.inputs];
    this.#itemFailures = next.itemFailures;
    this.#epoch = next.epoch;
    this.#inbound = next.inbound;
    this.#report = next.report;
    return replaced;
  }
  /**
   * Names the counts not yet taken from the program they were counted under, before the session's
   * program changes, and keeps them for the next report. The engine's counts are cleared: an
   * undone reload brings that engine back, and its counts would be reported twice.
   */
  #nameCounts() {
    if (false) {
      this.#named.push(..._a.#sitesOf(this.#engine));
      this.#engine.meter.clearCounts();
    }
  }
  /** The counts by site of `engine`, named by its program. */
  static #sitesOf(engine) {
    return engine.meter.report({
      identity: (module) => engine.statics.order[module].identity,
      declaration: (module, index) => engine.statics.order[module].declarations[index].name
    }, 0, 0)?.sites ?? [];
  }
  dispose() {
    if (this.#disposed) {
      return;
    }
    this.#disposed = true;
    const released = void 0;
    this.#first = void 0;
    this.#now = released;
    this.#flushed = released;
    this.#tables = released;
    this.#engine = released;
    this.#program = released;
    this.#sink = void 0;
    this.#inputs = [];
    this.#itemFailures = [];
    this.#undo = void 0;
    this.#report = void 0;
    this.#flushes = [];
    this.#named = [];
    this.#opaque = void 0;
  }
  [Symbol.dispose]() {
    this.dispose();
  }
  // ------------------------------------------------------------------------- the metered build
  /**
   * @internal What the metered entry reads of a session, and nothing in the guarded build, which
   * holds none of it: the report, the dump, the copy and the limits.
   */
  static internals = false ? {
    takeMeterReport(session) {
      session.#open();
      const engine = session.#engine;
      const sites = [...session.#named, ..._a.#sitesOf(engine)];
      session.#named = [];
      engine.meter.clearCounts();
      const flushes = session.#flushes;
      session.#flushes = [];
      return { sites, flushes };
    },
    dump(session) {
      session.#undisposed();
      const point = (held) => ({
        arguments: held.arguments,
        environment: held.environment.roots,
        live: Live.internals.dump(held.live)
      });
      const programs = [session.#program, ...session.#undo?.kind === "reload" ? [session.#undo.replaced.program] : []];
      const named = session.#opaque;
      if (named === void 0 || named.programs.length !== programs.length || named.programs.some((held, index) => held !== programs[index])) {
        let opaque;
        for (const held of programs) {
          opaque = opaqueOf(held, opaque);
        }
        session.#opaque = { programs, opaque };
      }
      const tablesOf = (tables) => Journaled.internals.dump(tables, (handler) => ({
        action: handler.action.declaration.name,
        // How many overrides the handler captured, and their text: a dump names an object held twice by its number.
        overrides: handler.environment?.length ?? null,
        written: handler.environment === void 0 ? null : writtenOf(handler.environment)
      }));
      const undo = session.#undo;
      return plain(session.#opaque.opaque, {
        program: session.#program.entry.module.identity,
        report: session.#report ?? null,
        named: session.#named,
        now: point(session.#now),
        flushed: point(session.#flushed),
        tables: tablesOf(session.#tables),
        caches: Engine.internals.dump(session.#engine),
        inputs: session.#inputs.map(discardedName),
        itemFailures: session.#itemFailures.map((failure) => [failure.item, failure.diagnostics.map((diagnostic) => diagnostic.code)]),
        undo: undo === void 0 ? null : undo.kind === "flush" ? {
          reset: undo.reset,
          held: point(undo.held),
          inputs: undo.inputs.map(discardedName),
          itemFailures: undo.itemFailures.map((failure) => failure.item),
          epoch: undo.epoch,
          inbound: undo.inbound
        } : {
          reload: {
            program: undo.replaced.program.entry.module.identity,
            now: point(undo.replaced.now),
            flushed: point(undo.replaced.flushed),
            tables: tablesOf(undo.replaced.tables),
            caches: Engine.internals.dump(undo.replaced.engine),
            inputs: undo.replaced.inputs.map(discardedName),
            itemFailures: undo.replaced.itemFailures.map((failure) => failure.item),
            epoch: undo.replaced.epoch,
            inbound: undo.replaced.inbound,
            report: undo.replaced.report ?? null
          }
        },
        epoch: session.#epoch,
        inbound: session.#inbound,
        broken: session.#broken
      });
    },
    clone(session) {
      session.#undisposed();
      return new _a(new Copy(session), { root: session.#root });
    },
    setLimits(session, limits) {
      session.#undisposed();
      session.#limits = readLimits({ ...session.#limits, ...limits });
    },
    liveItems(session) {
      session.#undisposed();
      return session.#now.live.liveItems;
    },
    census(session) {
      session.#undisposed();
      return censusOf(session.#now.live);
    },
    identity(session) {
      session.#undisposed();
      const live = session.#now.live;
      const engine = session.#engine;
      const moduleOf = (linked) => engine.module(linked);
      const qualified = (name) => engine.statics.linked.filter((linked) => linked.module.declarationsByName.get(name)?.kind.tag === "component").length > 1;
      const found = reloadStates(live, moduleOf);
      const written3 = new Map(found.map((held) => [held.id, writtenReloadPath(held.path, qualified)]));
      return {
        states: statesWritten(live, moduleOf),
        instances: found.map((held) => [written3.get(held.id), held.state.map((value) => signature(value, moduleOf))]),
        enclosing: found.map((held) => {
          const [above, keys] = enclosingInstance(live, held.id, moduleOf);
          return [above === void 0 ? null : written3.get(above) ?? null, keys];
        })
      };
    }
  } : void 0;
};
_a = Session;
function startSession(program, options) {
  return new Session(program, options);
}
var sessionInternals = false ? {
  dump: (session) => Session.internals.dump(session),
  clone: (session) => Session.internals.clone(session),
  setLimits: (session, limits) => Session.internals.setLimits(session, limits),
  liveItems: (session) => Session.internals.liveItems(session),
  census: (session) => Session.internals.census(session),
  identity: (session) => Session.internals.identity(session),
  takeMeterReport: (session) => Session.internals.takeMeterReport(session),
  probe,
  shortcutCheck,
  /** Lowers the fold bounds of the sessions started from here on (`foldBounds` of a session script); `undefined` puts them back. */
  setFoldBounds
} : void 0;

// dist/src/session/value-sink.js
import { HoleKind, Occurrence as Occurrence3, TypeKind as TypeKind3 } from "@nx-lang/value-stream";
var plans = /* @__PURE__ */ new WeakMap();
function planOf(template) {
  let found = plans.get(template);
  if (found === void 0) {
    found = plan(template);
    plans.set(template, found);
  }
  return found;
}
function plan(template) {
  const fields = template.tnodes.map(() => /* @__PURE__ */ new Map());
  const source = (tnode, field, entry) => {
    const held = fields[tnode].get(field);
    if (held === void 0) {
      fields[tnode].set(field, [entry]);
    } else {
      held.push(entry);
    }
  };
  const depths = [];
  let next = 0;
  const offsets = template.tnodes.map((tnode, index) => {
    for (const [field, position, value] of tnode.statics) {
      source(index, field, { position, value, tnode: void 0, hole: void 0 });
    }
    if (tnode.parent !== void 0 && tnode.field !== void 0) {
      source(tnode.parent, tnode.field, { position: tnode.position, value: void 0, tnode: index, hole: void 0 });
    }
    let depth = 0;
    for (let at = tnode.parent; at !== void 0 && depth <= template.tnodes.length; at = template.tnodes[at]?.parent) {
      depth += 1;
    }
    depths.push(depth);
    if (!tnode.addressable) {
      return void 0;
    }
    next += 1;
    return next - 1;
  });
  template.holes.forEach((hole, index) => {
    source(hole.tnode, hole.field, { position: hole.position, value: void 0, tnode: void 0, hole: index });
  });
  const ascending = (left, right) => (left.position ?? -1) - (right.position ?? -1);
  return {
    tnodes: template.tnodes.map((tnode, index) => ({
      type: tnode.type,
      offset: offsets[index],
      fields: [...fields[index]].sort((left, right) => left[0] - right[0]).map(([field, sources]) => ({ field, sources: sources.sort(ascending) }))
    })),
    order: template.tnodes.map((_, index) => index).sort((left, right) => depths[right] - depths[left] || right - left),
    items: template.holes.map((hole) => hole.kind === HoleKind.items)
  };
}
function setOwn(target, name, value) {
  if (name === "__proto__") {
    Object.defineProperty(target, name, { value, enumerable: true, writable: true, configurable: true });
  } else {
    target[name] = value;
  }
}
var EMPTY4 = { tag: "empty" };
function sinkValue(schema, ops, tokens) {
  return new ValueSink(schema, tokens).read(ops);
}
var ValueSink = class {
  schema;
  tokens;
  /** The value of each node, by id. */
  #nodes = [];
  /** A template's statics typed against the schema, as the commit types them: each once for the call. */
  #typed = /* @__PURE__ */ new Map();
  constructor(schema, tokens) {
    this.schema = schema;
    this.tokens = tokens;
  }
  read(ops) {
    let root = [];
    for (let at = 0; at < ops.length; at += 1) {
      const op = ops[at];
      switch (op.op) {
        case "root":
          root = this.#read(op.value);
          break;
        case "create":
          this.#nodes[op.node] = this.#create(this.schema.get(op.type), op.fields);
          break;
        case "createOpen":
          this.#nodes[op.node] = this.#open(op.named);
          break;
        case "instance":
          this.#instance(op.base, planOf(op.template), op.values);
          break;
        default:
          return fail("nx-ir-templates", `The value sink was given '${op.op}', an op no first build writes.`);
      }
    }
    return root;
  }
  #create(type, fields) {
    const out = { $type: type.name };
    let ordered = fields;
    for (let at = 1; at < fields.length; at += 1) {
      if (fields[at][0] < fields[at - 1][0]) {
        ordered = fields.slice().sort((left, right) => left[0] - right[0]);
        break;
      }
    }
    for (let at = 0; at < ordered.length; at += 1) {
      this.#field(out, type, ordered[at][0], ordered[at][1]);
    }
    return out;
  }
  #instance(base, found, values) {
    const built = new Array(found.tnodes.length);
    for (const index of found.order) {
      const tnode = found.tnodes[index];
      const type = this.schema.get(tnode.type);
      const out = { $type: type.name };
      for (const { field, sources } of tnode.fields) {
        this.#sourced(out, type, field, sources, found, values, built);
      }
      built[index] = out;
      if (tnode.offset !== void 0) {
        this.#nodes[base + tnode.offset] = out;
      }
    }
  }
  /** A static of a template typed against the schema, as an op's value is. */
  #static(from8, type, field) {
    let typed = this.#typed.get(from8);
    if (typed === void 0) {
      typed = typeStatic(this.schema, from8.value, type.fields[field]?.declared ?? DECLARED_ANY);
      this.#typed.set(from8, typed);
    }
    return typed;
  }
  /** Sets a template node's field from its sources: the items of each that is present, or the one value at no position. */
  #sourced(out, type, field, sources, found, values, built) {
    const info = type.fields[field];
    let items;
    for (let at = 0; at < sources.length; at += 1) {
      const from8 = sources[at];
      let value;
      let node;
      let spread = false;
      if (from8.hole !== void 0) {
        value = values[from8.hole];
        if (value.tag === "absent") {
          continue;
        }
        spread = found.items[from8.hole];
      } else if (from8.tnode !== void 0) {
        node = built[from8.tnode];
      } else {
        value = this.#static(from8, type, field);
      }
      if (from8.position === void 0) {
        if (node !== void 0) {
          setOwn(out, info.name, node);
        } else {
          const whole = spread && value.tag === "list" ? value.items[0] ?? EMPTY4 : value;
          this.#field(out, type, field, whole);
        }
        return;
      }
      items ??= [];
      if (node !== void 0) {
        items.push(node);
      } else if (spread && value.tag === "list") {
        for (const item of value.items) {
          items.push(this.#read(item));
        }
      } else if (!(spread && value.tag === "empty")) {
        items.push(this.#read(value));
      }
    }
    if (items === void 0) {
      return;
    }
    if (items.length === 0) {
      if (type.update) {
        setOwn(out, info.name, null);
      } else if (!info.content) {
        setOwn(out, info.name, []);
      }
      return;
    }
    const single = type.kind === TypeKind3.element && info.content || info.occurrence === Occurrence3.one || info.occurrence === Occurrence3.optional;
    setOwn(out, info.name, single && items.length === 1 ? items[0] : items);
  }
  /** Reads one field of a record into `out`, shaped as a mirror's read shapes it. */
  #field(out, type, field, value) {
    const declared = type.fields[field];
    if (value.tag === "empty") {
      if (type.update) {
        setOwn(out, declared.name, null);
        return;
      }
      if (declared.content) {
        return;
      }
    }
    if (value.tag === "list") {
      const single = type.kind === TypeKind3.element && declared.content || declared.occurrence === Occurrence3.one || declared.occurrence === Occurrence3.optional;
      setOwn(out, declared.name, single && value.items.length === 1 ? this.#read(value.items[0]) : this.#items(value.items));
      return;
    }
    setOwn(out, declared.name, this.#read(value));
  }
  #items(items) {
    const out = new Array(items.length);
    for (let at = 0; at < items.length; at += 1) {
      out[at] = this.#read(items[at]);
    }
    return out;
  }
  #open(entries) {
    const out = {};
    for (let at = 0; at < entries.length; at += 1) {
      setOwn(out, entries[at][0], this.#read(entries[at][1]));
    }
    return out;
  }
  #read(value) {
    switch (value.tag) {
      case "absent":
        return fail("nx-ir-templates", "An op holds an absent value where a value is required.");
      case "empty":
        return [];
      case "bool":
        return value.value;
      case "int":
        return Number(value.value);
      case "float":
        return value.value;
      case "string":
        return value.value;
      case "case":
        return this.schema.get(value.type).cases[value.index];
      case "node": {
        const node = this.#nodes[value.id];
        return node === void 0 ? fail("nx-ir-templates", `An op names node ${value.id} before the op that makes it.`) : node;
      }
      case "list":
        return this.#items(value.items);
      case "record": {
        const type = this.schema.get(value.type);
        const out = { $type: type.name };
        for (let at = 0; at < value.fields.length; at += 1) {
          this.#field(out, type, value.fields[at][0], value.fields[at][1]);
        }
        return out;
      }
      case "open":
        return this.#open(value.entries);
      case "handler":
        return { $type: "ActionHandler", action: this.schema.get(value.action).name, token: String(this.tokens.get(value.handle)) };
      case "function":
        return { $type: "Function", module: value.module, name: value.name };
    }
  }
};

// dist/src/session/index.js
function clearedMeter(meter) {
  if (true) {
    return void 0;
  }
  if (typeof meter !== "object" || meter === null) {
    fail("nx-ir-options", `The meter option must be an object the runtime can write to, got ${meter === null ? "null" : typeof meter}.`);
  }
  const sink = meter;
  try {
    sink.sites = [];
    sink.flushes = [];
    delete sink.sites;
    delete sink.flushes;
  } catch {
    fail("nx-ir-options", "The meter option must be an object the runtime can write to: its members could not be set and removed.");
  }
  return sink;
}
function dropReports(options) {
  const drop = (sink, member) => {
    if (typeof sink === "object" && sink !== null) {
      try {
        delete sink[member];
      } catch {
      }
    }
  };
  drop(options.usage, "operations");
  drop(options.usage, "inputSize");
  drop(options.usage, "fuel");
  if (false) {
    drop(options.meter, "sites");
    drop(options.meter, "flushes");
  }
}
function firstBuild(program, root, args, options, bodies, limits, finish2) {
  const runtime = {
    maxCallDepth: limits.maxCallDepth,
    maxRangeLength: limits.maxRangeLength,
    ...limits.maxInputSize === void 0 ? {} : { maxInputSize: limits.maxInputSize },
    ...options.environment === void 0 ? {} : { environment: options.environment },
    ...options.usage === void 0 ? {} : { usage: options.usage }
  };
  const measured = (input) => {
    measureRecord(input, args);
    for (const [, value] of options.environment?.roots ?? []) {
      measureValue(input, value);
    }
  };
  return evaluate(runtime, measured, (evaluation) => {
    requirePlainRecord(args, "the arguments renderOnce is given");
    const linked = programOf(program);
    statics(linked);
    beginEnvironment(linked, evaluation);
    const engine = new Engine(linked, limits, evaluation, bodies);
    evaluation.engine = engine;
    evaluation.env.tracks = [];
    buildRoot(engine, root, args);
    return finish2(engine);
  });
}
function render(program, root, args, options, bodies) {
  let meter;
  let limits;
  try {
    meter = clearedMeter(options.meter);
    limits = readSessionLimits(options);
  } catch (refusal) {
    dropReports(options);
    throw refusal;
  }
  const rendered = firstBuild(program, root, args, options, bodies, limits, (engine) => {
    const committed = commit(engine.schema, engine.tables, engine.ops, FIRST, false, false);
    const batch = committed.batch;
    const cells = batch === void 0 ? 0 : batch.length / 4;
    const value = sinkValue(engine.schema, engine.ops, committed.tokens);
    const report = false ? engine.meter.report({
      identity: (module) => engine.statics.order[module].identity,
      declaration: (module, index) => engine.statics.order[module].declarations[index].name
    }, engine.ops.length, cells) : void 0;
    return {
      value,
      batch,
      fuel: engine.meter.spent,
      liveNodes: engine.live.liveNodes,
      liveItems: engine.live.liveItems,
      exactReads: false ? engine.exactReads : void 0,
      heldFragments: false ? engine.heldFragments : void 0,
      report
    };
  });
  if (options.usage !== void 0) {
    try {
      options.usage.fuel = rendered.fuel;
    } catch {
    }
  }
  if (false) {
    try {
      if (rendered.report.sites !== void 0) {
        meter.sites = rendered.report.sites;
      }
      if (rendered.report.flushes !== void 0) {
        meter.flushes = rendered.report.flushes;
      }
    } catch {
    }
  }
  return rendered;
}
var FIRST = { reset: false, epoch: 0, sequence: 0 };
function renderOnce(program, root, args = {}, options = {}) {
  return render(program, root, args, options, irBodies).value;
}
var $session = {
  render(program, root, args = {}, options = {}, bodies = irBodies) {
    return render(program, root, args, options, bodies);
  },
  bodies: irBodies,
  metered: false,
  ...false ? { mirrorValue } : void 0,
  ...sessionInternals
};
export {
  $session,
  NX_DEFAULT_MAX_BATCH_CELLS,
  NX_DEFAULT_MAX_COMPONENT_DEPTH,
  NX_DEFAULT_MAX_FUEL,
  NX_DEFAULT_MAX_INSTANCE_DEPTH,
  NX_DEFAULT_MAX_LIVE_ITEMS,
  NX_DEFAULT_MAX_LIVE_NODES,
  renderOnce,
  startSession
};
