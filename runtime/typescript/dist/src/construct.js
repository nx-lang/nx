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
import { declarationKinds, nodeKinds, occurrenceFlags, typeKinds } from "./image.js";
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
const known = Object.fromEntries(["$bindings", "$spread", "content", "boolean", "string", "object", "int", "int32", "int64", "float32", "float64"].map((name) => [name.replace("$", ""), new TextEncoder().encode(name)]));
/**
 * The names of a check, each distinct byte string numbered once.
 *
 * <para>A name is hashed and compared as bytes, so two images that spell a name alike give it the
 * same number and nothing is decoded. A string is read the first time a check names it.</para>
 */
export class Names {
    #byHash = new Map();
    #bytes = [];
    /** For each name, the name without a leading `on`: its number, `-1` without the prefix, `-2` unknown. */
    #withoutOn = [];
    /** The tag of a `$spread` binding bag, which is an element node and no construction. */
    bindings = this.#known(known.bindings);
    /** The property name of a spread. */
    spread = this.#known(known.spread);
    /** The name of an element's content. */
    content = this.#known(known.content);
    boolean = this.#known(known.boolean);
    string = this.#known(known.string);
    object = this.#known(known.object);
    int = this.#known(known.int);
    int32 = this.#known(known.int32);
    int64 = this.#known(known.int64);
    float32 = this.#known(known.float32);
    float64 = this.#known(known.float64);
    #known(bytes) {
        return this.intern(bytes, 0, bytes.length);
    }
    /**
     * The number of the name the bytes of `bytes` from `start` to `end` spell. A view of the bytes
     * is kept, so they must not change.
     */
    intern(bytes, start, end) {
        // FNV-1a.
        let hash = 0x811c9dc5;
        for (let at = start; at < end; at += 1) {
            hash = Math.imul(hash ^ bytes[at], 0x01000193);
        }
        const found = this.#byHash.get(hash);
        if (found === undefined) {
            const id = this.#add(bytes, start, end);
            this.#byHash.set(hash, id);
            return id;
        }
        if (typeof found === "number") {
            if (sameBytes(this.#bytes[found], bytes, start, end)) {
                return found;
            }
            const id = this.#add(bytes, start, end);
            this.#byHash.set(hash, [found, id]);
            return id;
        }
        for (const candidate of found) {
            if (sameBytes(this.#bytes[candidate], bytes, start, end)) {
                return candidate;
            }
        }
        const id = this.#add(bytes, start, end);
        found.push(id);
        return id;
    }
    #add(bytes, start, end) {
        this.#bytes.push(bytes.subarray(start, end));
        this.#withoutOn.push(-2);
        return this.#bytes.length - 1;
    }
    /** The name `name` without its leading `on`, or `-1` when it does not begin with `on`. */
    withoutOn(name) {
        let stripped = this.#withoutOn[name];
        if (stripped === -2) {
            const bytes = this.#bytes[name];
            stripped = bytes.length >= 2 && bytes[0] === 0x6f && bytes[1] === 0x6e ? this.intern(bytes, 2, bytes.length) : -1;
            this.#withoutOn[name] = stripped;
        }
        return stripped;
    }
    /** The name as text, for a message. Bytes that are not UTF-8 read as U+FFFD. */
    text(name) {
        return decoder.decode(this.#bytes[name]);
    }
}
/** Whether `name` is the bytes of `bytes` from `start` to `end`. */
function sameBytes(name, bytes, start, end) {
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
/** What a field's item type is, as far as a literal's eligibility needs it. */
export var ItemKind;
(function (ItemKind) {
    /** A primitive, or a constrained primitive's base. */
    ItemKind[ItemKind["Primitive"] = 0] = "Primitive";
    /** A nominal type; whether it is a union is the declaration's to say. */
    ItemKind[ItemKind["Nominal"] = 1] = "Nominal";
    ItemKind[ItemKind["Other"] = 2] = "Other";
})(ItemKind || (ItemKind = {}));
/** Where a left-out field's default comes from. */
export var FieldDefault;
(function (FieldDefault) {
    FieldDefault[FieldDefault["None"] = 0] = "None";
    /** A default node of the module being resolved. */
    FieldDefault[FieldDefault["Local"] = 1] = "Local";
    /** A linked declaration's, which a runtime resolves in the declaring module. */
    FieldDefault[FieldDefault["Linked"] = 2] = "Linked";
})(FieldDefault || (FieldDefault = {}));
/** The fields a construction addresses: a record's or a union case's fields, or a component's props and emits. */
export class Constructed {
    names;
    fields;
    emits;
    update;
    constant;
    linked;
    #byName = new Map();
    #emitByName = new Map();
    /** The content field, or `-1`. */
    contentField;
    /** Whether the content field admits many items. */
    contentMany;
    /** The fields with a declared default, in field order. */
    defaulted;
    /** The construction as a target. */
    target = { kind: "declared", declared: this };
    constructor(names, fields, 
    /** A component's emit names, in emit order; `undefined` for a record or union case. */
    emits, 
    /** Whether the record is an update record. */
    update, 
    /** Whether the union case is constant: it has no fields and is no construction. */
    constant, 
    /** Whether the declaration is of a linked module. */
    linked) {
        this.names = names;
        this.fields = fields;
        this.emits = emits;
        this.update = update;
        this.constant = constant;
        this.linked = linked;
        const defaulted = [];
        let contentField = -1;
        let contentMany = false;
        for (let index = 0; index < fields.length; index += 1) {
            const field = fields[index];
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
            const emit = emits[index];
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
    reference(name) {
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
    holds(reference) {
        const index = (reference & ~HANDLER_FIELD) >>> 0;
        if (this.emits !== undefined && (reference & HANDLER_FIELD) !== 0) {
            return index < this.emits.length;
        }
        return index < this.fields.length;
    }
    /** The field a plain reference names. */
    field(reference) {
        if ((reference & HANDLER_FIELD) !== 0) {
            return undefined;
        }
        return this.fields[reference];
    }
}
const UNSEEN = { kind: "unseen" };
/** Whether a node is a construction. */
export var NodeClass;
(function (NodeClass) {
    NodeClass[NodeClass["NotConstruction"] = 0] = "NotConstruction";
    NodeClass[NodeClass["Construction"] = 1] = "Construction";
    /** A `unionCase` node of a union the source cannot see, whose constness only the linked declaration knows. */
    NodeClass[NodeClass["Unseen"] = 2] = "Unseen";
})(NodeClass || (NodeClass = {}));
/** Why a construction node does not resolve. */
export var Unresolved;
(function (Unresolved) {
    /** The node is of no construction kind. */
    Unresolved[Unresolved["NotConstruction"] = 0] = "NotConstruction";
    /** No module the source sees declares what the node names. */
    Unresolved[Unresolved["Undeclared"] = 1] = "Undeclared";
    /** The declaration is not of the kind the node constructs, or has no such case. */
    Unresolved[Unresolved["WrongKind"] = 2] = "WrongKind";
})(Unresolved || (Unresolved = {}));
/** The resolver over one module. It reads each declaration once. */
export class Resolver {
    source;
    /** By slot, then by name; `null` for a declaration the source does not have. */
    #described = [];
    constructor(source) {
        this.source = source;
    }
    #describe(slot, name) {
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
        let found;
        if (facts === undefined) {
            found = undefined;
        }
        else if (facts.kind === "record") {
            found = { kind: "record", found: new Constructed(names, facts.fields, undefined, facts.update, false, linked) };
        }
        else if (facts.kind === "component") {
            found = { kind: "component", found: new Constructed(names, facts.props, facts.emits, false, false, linked) };
        }
        else if (facts.kind === "union") {
            const cases = new Map();
            for (const unionCase of facts.cases) {
                if (!cases.has(unionCase.name)) {
                    cases.set(unionCase.name, new Constructed(names, unionCase.fields, undefined, false, unionCase.constant, linked));
                }
            }
            found = { kind: "union", cases };
        }
        else {
            found = { kind: "other" };
        }
        bySlot.set(name, found ?? null);
        return found;
    }
    /**
     * Whether `node` is a construction: a `record` or `component` node, an `element` node that is no
     * binding bag, or a `unionCase` node of a case that is not constant.
     */
    classify(node) {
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
    #case(head) {
        const described = this.#describe(head.slot, head.name);
        return described?.kind === "union" ? described.cases.get(head.case) : undefined;
    }
    /** Whether a `unionCase` node names a constant case of a union the source sees. */
    isConstantCase(node) {
        const head = this.source.nodeHead(node);
        return head !== undefined && head.kind === nodeKinds.unionCase && this.#case(head)?.constant === true;
    }
    /** What construction node `node` builds, or why it does not resolve. */
    target(node) {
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
        if ((kind === nodeKinds.record && described.kind === "record") ||
            (kind === nodeKinds.component && described.kind === "component")) {
            return described.found.target;
        }
        if (kind === nodeKinds.unionCase && described.kind === "union") {
            return described.cases.get(caseName)?.target ?? Unresolved.WrongKind;
        }
        return Unresolved.WrongKind;
    }
}
/**
 * Whether a literal's value at the field's type is the literal itself, or at a `float32` the
 * literal rounded to the nearest `float32`, so a consumer can use it without normalizing it.
 *
 * <para>A constrained field is its base here: a literal bound to it was checked when the program
 * compiled and has no `check` node. A `float32` field takes any number literal except an integral
 * value that is not exactly a `float32`, which normalization refuses rather than rounds.</para>
 */
export function literalIsValue(names, literal, field) {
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
            return (primitive === names.int ||
                primitive === names.int64 ||
                primitive === names.float64 ||
                isObject ||
                (primitive === names.int32 && literal.value >= -2147483648n && literal.value <= 2147483647n) ||
                (primitive === names.float32 && isFloat32Value(literal.wide)));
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
export function isFloat32Value(wide) {
    // Rust's `fract` of an infinity is NaN, which differs from zero, and of a NaN is NaN.
    const integral = Number.isFinite(wide) && Math.trunc(wide) === wide;
    return !integral || Math.fround(wide) === wide;
}
// ------------------------------------------------------------------------------------ image
function cell(cells, at) {
    return cells[at] ?? NONE;
}
/** One image, with its declarations indexed by name on first use. */
export class ImageModule {
    image;
    names;
    #declarations;
    /** The number of each string a check has named, `0` for one it has not, else the name plus one. */
    #named;
    /** The string blob, and the offset of each string in it. */
    #blob;
    #offsets;
    constructor(image, names) {
        this.image = image;
        this.names = names;
        this.#named = new Uint32Array(image.stringCount);
        const strings = image.stringTable;
        this.#blob = strings.bytes;
        this.#offsets = strings.offsets;
    }
    /** The name string `index` spells. A string outside the table is the empty name. */
    name(index) {
        const found = this.#named[index];
        if (found === undefined) {
            return this.names.intern(this.#blob, 0, 0);
        }
        if (found !== 0) {
            return found - 1;
        }
        const name = this.names.intern(this.#blob, this.#offsets[index], this.#offsets[index + 1]);
        this.#named[index] = name + 1;
        return name;
    }
    /** The index of the declaration named `name`, the first of that name. */
    declarationIndex(name) {
        if (this.#declarations === undefined) {
            const count = this.image.entryCount("declarations");
            const declarations = new Map();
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
/** A counted field list at `at`: its fields, four cells each, and the cell after them. */
export function fieldCells(cells, at) {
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
export class ImageSource {
    module;
    linked;
    names;
    #pool;
    #offsets;
    #nodes;
    #head = { kind: 0, slot: 0, name: 0, case: -1 };
    /** A source that sees the image alone, or with `linked` the modules it finds for the image's slots. */
    constructor(module, linked) {
        this.module = module;
        this.linked = linked;
        this.names = module.names;
        const nodes = module.image.cells("nodes");
        this.#pool = nodes.pool;
        this.#offsets = nodes.offsets;
        this.#nodes = nodes.count;
    }
    /** The module in `slot` of `module`'s own table, which is where a type of one of its declarations names a nominal. */
    moduleFrom(module, slot) {
        return this.#moduleFrom(module, slot);
    }
    #moduleFrom(module, slot) {
        if (slot === 0) {
            return module;
        }
        return this.linked?.(module, slot);
    }
    /** Whether the nominal `name` in `slot` of `module`'s table is a union the source sees. */
    #isUnion(module, slot, name) {
        const declaring = this.#moduleFrom(module, slot);
        if (declaring === undefined) {
            return false;
        }
        const index = declaring.declarationIndex(name);
        return index !== undefined && declaring.image.entry("declarations", index)[0] === declarationKinds.union;
    }
    #fields(module, fields, local) {
        // The type table, read in place: type `index` is the cells from `offsets[index]`.
        const { count: types, offsets, pool } = module.image.cells("types");
        const facts = [];
        for (let at = 0; at + 4 <= fields.length; at += 4) {
            let type = fields[at + 1];
            let many = false;
            let empty = false;
            // Where the type's cells begin, or `-1` for no type; every type has its kind and two cells
            // more at most, which a cell past its end reads as `none`.
            let entry = type < types ? offsets[type] : -1;
            if (entry !== -1 && pool[entry] === typeKinds.seq) {
                const occurrence = entry + 2 < offsets[type + 1] ? pool[entry + 2] : 0;
                many = (occurrence & occurrenceFlags.many) !== 0;
                empty = (occurrence & occurrenceFlags.empty) !== 0;
                type = entry + 1 < offsets[type + 1] ? pool[entry + 1] : NONE;
                entry = type < types ? offsets[type] : -1;
            }
            let item = ItemKind.Other;
            let primitive = -1;
            let union = false;
            // A constraint's base, then the primitive.
            for (let step = 0; step < 2 && entry !== -1; step += 1) {
                const end = offsets[type + 1];
                const kind = entry < end ? pool[entry] : -1;
                const first = entry + 1 < end ? pool[entry + 1] : NONE;
                if (kind === typeKinds.constrained) {
                    type = first;
                    entry = type < types ? offsets[type] : -1;
                    continue;
                }
                if (kind === typeKinds.primitive) {
                    item = ItemKind.Primitive;
                    primitive = module.name(first);
                }
                else if (kind === typeKinds.nominal) {
                    // The slot is relative to this module.
                    item = ItemKind.Nominal;
                    union = this.#isUnion(module, first, module.name(entry + 2 < end ? pool[entry + 2] : NONE));
                }
                break;
            }
            const node = fields[at + 2];
            facts.push({
                name: module.name(fields[at]),
                many,
                empty,
                item,
                primitive,
                union,
                default: node === NONE ? FieldDefault.None : local ? FieldDefault.Local : FieldDefault.Linked,
                defaultNode: node,
                content: (fields[at + 3] & FIELD_CONTENT) !== 0,
            });
        }
        return facts;
    }
    nodeHead(node) {
        if (node >= this.#nodes) {
            return undefined;
        }
        const pool = this.#pool;
        const at = this.#offsets[node];
        const length = this.#offsets[node + 1] - at;
        const kind = length === 0 ? -1 : pool[at];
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
                head.case = this.module.name(pool[at + 3]);
                break;
            default:
                return undefined;
        }
        head.kind = kind;
        head.slot = pool[at + 1];
        head.name = this.module.name(pool[at + 2]);
        return head;
    }
    sees(slot) {
        return this.#moduleFrom(this.module, slot) !== undefined;
    }
    declaration(slot, name) {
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
                const emits = [];
                for (let emit = 0; emit < count; emit += 1) {
                    emits.push(module.name(cells[at + 1 + emit * 3]));
                }
                return { kind: "component", props: this.#fields(module, props.fields, local), emits };
            }
            case declarationKinds.union: {
                const count = Math.min(cells[2] ?? 0, cells.length);
                const cases = [];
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
