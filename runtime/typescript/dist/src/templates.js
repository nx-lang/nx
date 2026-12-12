/**
 * The templates section (`ir-templates`): its reader, and the rules the reader checks before the
 * runtime answers any question about an image.
 *
 * <para>The section describes the node table and replaces none of it. A template is a tree of
 * construction nodes; each property entry and content item of a template node is a child template
 * node, a static entry or a hole, and each field the construction leaves out that has a default is
 * a static entry or a default hole. `docs/nx-ir-format.md` documents the layout. This file is the
 * TypeScript form of the reader in `crates/nx-ir/src/templates.rs`, check for check and message for
 * message, so the two refuse the same images with the same words.</para>
 *
 * <para>The checks read the image's cells in place: a node's kind, reference, property and content
 * lists, a declaration's field list and the template's own cells. Nothing is decoded into a model,
 * a name is compared as its bytes, and each declaration a construction targets is read once. Every
 * check is linear in the cells it reads, or `n log n` where entries are matched by node, so an
 * image a stranger supplies cannot make opening it quadratic.</para>
 */
import { FieldDefault, HANDLER_FIELD, ImageModule, ImageSource, ItemKind, Names, NodeClass, RESERVED_FIELD_BIT, Resolver, Unresolved, fieldCells, isFloat32Value, literalIsValue, } from "./construct.js";
import { nodeChildren } from "./environment.js";
import { NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1, componentFlags, constantKinds, declarationKinds, nodeKinds, typeKinds, } from "./image.js";
/** `none`, as a cell holds it. */
const NONE = 0xffffffff;
/** The cells of one template node, one static entry and one hole. */
const TNODE_CELLS = 9;
const STATIC_CELLS = 3;
const HOLE_CELLS = 6;
/** The kinds of a hole. */
export const holeKinds = {
    /** A hole that fills one field. */
    value: 0,
    /** A hole that puts zero or more items into a content list. */
    items: 1,
    /** A hole that computes the default of a field the construction leaves out. */
    default: 2,
    /** A hole that applies a `$spread` binding bag. */
    spread: 3,
};
/** Bit 0 of a default hole's `extra` cell: the default applies only when no spread on the node set the field. */
const CONDITIONAL = 1;
/** Bit 0 of a value or items hole's `extra` cell, the *scalar* mark (`template-marks-v1`). */
export const SCALAR = 1;
/** Bit 1 of a value hole's `extra` cell, the *alias* mark (`template-marks-v1`). */
export const ALIAS = 2;
/** Every mark a value or items hole may carry. */
const MARKS = SCALAR | ALIAS;
/** A refusal of the section, thrown by a check and caught where the checks are called. */
class Refusal {
    message;
    constructor(message) {
        this.message = message;
    }
}
function refuse(message) {
    throw new Refusal(message);
}
/** Runs `check`, and gives a refusal it raises the frame `frame` returns for its message. */
function framed(check, frame) {
    try {
        return check();
    }
    catch (error) {
        if (error instanceof Refusal) {
            throw new Refusal(frame(error.message));
        }
        throw error;
    }
}
function hex(value) {
    return `0x${value.toString(16)}`;
}
// ------------------------------------------------------------------------------------------------
// Reader
// ------------------------------------------------------------------------------------------------
/**
 * Reads an offset array over a pool that starts at cell `start` of `cells` and does not run to the
 * end of a section, and returns it with the cell after its pool.
 */
function readCellTable(cells, start, what) {
    const count = cells[start];
    if (count === undefined) {
        refuse(`the ${what} table is missing`);
    }
    const offsetsEnd = start + count + 2;
    if (offsetsEnd > cells.length) {
        refuse(`the ${what} offsets do not fit their section`);
    }
    const offsets = cells.subarray(start + 1, offsetsEnd);
    let previous = 0;
    for (let index = 0; index < offsets.length; index += 1) {
        const offset = offsets[index];
        if (offset < previous) {
            refuse(`the ${what} offsets decrease`);
        }
        previous = offset;
    }
    if (offsets[0] !== 0) {
        refuse(`the ${what} offsets do not start at zero`);
    }
    const poolEnd = offsetsEnd + previous;
    if (poolEnd > cells.length) {
        refuse(`the ${what} pool does not fit its section`);
    }
    return { table: { count, offsets, pool: cells.subarray(offsetsEnd, poolEnd) }, end: poolEnd };
}
/**
 * Reads the two offset arrays of the section, or returns what is wrong with them as a message.
 * Entries are checked by {@link validateTemplates}.
 */
export function readTemplatesSection(cells) {
    try {
        const shapes = readCellTable(cells, 0, "shape");
        const templates = readCellTable(cells, shapes.end, "template");
        if (templates.end !== cells.length) {
            refuse("the section has cells after the template table");
        }
        return { shapes: shapes.table, templates: templates.table, linked: [], aliased: [] };
    }
    catch (error) {
        if (error instanceof Refusal) {
            return error.message;
        }
        throw error;
    }
}
const NO_CELLS = new Uint32Array(0);
function entryOf(table, index) {
    return table.pool.subarray(table.offsets[index], table.offsets[index + 1]);
}
/** A cursor over one entry's cells. `what` and `index` name the entry, as `template 3`, for messages. */
class Cursor {
    cells;
    what;
    index;
    at = 0;
    constructor(cells, what, index) {
        this.cells = cells;
        this.what = what;
        this.index = index;
    }
    next() {
        const value = this.cells[this.at];
        if (value === undefined) {
            refuse(`${this.what} ${this.index} ends before its layout does`);
        }
        this.at += 1;
        return value;
    }
    /** A count cell and that many elements of `width` cells. */
    list(width) {
        const end = this.at + 1 + this.next() * width;
        if (end > this.cells.length) {
            refuse(`${this.what} ${this.index} ends before its layout does`);
        }
        const cells = this.cells.subarray(this.at, end);
        this.at = end;
        return cells;
    }
    finish() {
        if (this.at !== this.cells.length) {
            refuse(`${this.what} ${this.index} has ${this.cells.length - this.at} cell(s) more than its layout`);
        }
    }
}
/**
 * One template, as views over its cells: `declaration, case, handler, root`, then the counted
 * lists of template nodes (nine cells each: `node, shape, parent, field, position, staticStart,
 * staticCount, holeStart, holeCount`), static entries (three: `field, position, node`), holes (six:
 * `kind, tnode, field, position, node, extra`) and spread field lists.
 */
class TemplateView {
    declaration = 0;
    case = 0;
    handler = 0;
    root = 0;
    tnodes = NO_CELLS;
    statics = NO_CELLS;
    holes = NO_CELLS;
    lists = [];
    tnodeCount = 0;
    staticCount = 0;
    holeCount = 0;
    load(cells, index) {
        const cursor = new Cursor(cells, "template", index);
        this.declaration = cursor.next();
        this.case = cursor.next();
        this.handler = cursor.next();
        this.root = cursor.next();
        this.tnodes = cursor.list(TNODE_CELLS);
        this.statics = cursor.list(STATIC_CELLS);
        this.holes = cursor.list(HOLE_CELLS);
        const count = cursor.next();
        // Each list takes at least its count cell, so a count past the cells left is malformed.
        if (count > cells.length - cursor.at) {
            refuse(`template ${index} ends before its layout does`);
        }
        this.lists.length = 0;
        for (let list = 0; list < count; list += 1) {
            this.lists.push(cursor.list(1));
        }
        cursor.finish();
        this.tnodeCount = this.tnodes.length / TNODE_CELLS;
        this.staticCount = this.statics.length / STATIC_CELLS;
        this.holeCount = this.holes.length / HOLE_CELLS;
    }
}
// ------------------------------------------------------------------------------------------------
// Validation
// ------------------------------------------------------------------------------------------------
/**
 * A node's class in {@link Context.classes}: the low bits say whether it is a construction,
 * {@link ITEM} whether it is a property value or content item of one, and {@link KNOWN} that the
 * class has been worked out.
 */
const NOT_CONSTRUCTION = 0;
const CONSTRUCTION = 1;
/** A `unionCase` node of a linked union, whose constness only the linked declaration knows. */
const MAYBE_CONSTRUCTION = 2;
const CLASS = 3;
const ITEM = 4;
const KNOWN = 8;
const numberCells = new DataView(new ArrayBuffer(8));
/** The image's tables as the checks read them, with what they learn cached. */
class Context {
    image;
    module;
    nodes;
    /** The node table: node `index` is the cells of `pool` from `offsets[index]` to `offsets[index + 1]`. */
    pool;
    offsets;
    names;
    /** What each construction builds, read through the one resolver. */
    resolver;
    classes;
    declarations;
    /** The nodes a spread's bag walk has visited; a node is visited once in the whole section. */
    #walked;
    /**
     * The parts of the construction node {@link parts} read last, as places in `pool`: its kind, the
     * string of the declaration's name or of an element's tag, where its `(name, node)` pairs begin
     * and how many there are, and where its content items begin and how many there are.
     */
    partsKind = 0;
    partsName = 0;
    propertiesAt = 0;
    propertyCount = 0;
    contentAt = 0;
    contentCount = 0;
    constructor(image, module, source) {
        this.image = image;
        this.module = module;
        const nodes = image.cells("nodes");
        this.nodes = nodes.count;
        this.pool = nodes.pool;
        this.offsets = nodes.offsets;
        this.names = module.names;
        this.resolver = new Resolver(source);
        this.classes = takeBytes(this.nodes);
        this.declarations = image.cells("declarations");
    }
    /** The name string `index` spells: the checks compare names, so they need not decode them. */
    string(index) {
        return this.module.name(index);
    }
    /** Cell `at` of node `index`, or `none` past the node's end or the table's. */
    cell(index, at) {
        if (index >= this.nodes) {
            return NONE;
        }
        const cell = this.offsets[index] + at;
        return cell < this.offsets[index + 1] ? this.pool[cell] : NONE;
    }
    /** The kind of node `index`, or `-1` for no node. */
    kind(index) {
        if (index >= this.nodes) {
            return -1;
        }
        const cell = this.offsets[index];
        return cell < this.offsets[index + 1] ? this.pool[cell] : -1;
    }
    /** Whether node `index` is a construction, worked out the first time it is asked. */
    class(index) {
        if (index >= this.nodes) {
            return NOT_CONSTRUCTION;
        }
        let found = this.classes[index];
        if ((found & KNOWN) === 0) {
            found |= KNOWN | this.classify(index);
            this.classes[index] = found;
        }
        return found & CLASS;
    }
    /**
     * Works out every node's class, and which nodes are property values or content items of a
     * construction.
     */
    classifyAll() {
        const classes = this.classes;
        const pool = this.pool;
        const nodes = this.nodes;
        for (let index = 0; index < nodes; index += 1) {
            const found = this.classify(index);
            classes[index] = classes[index] | KNOWN | found;
            if (found === NOT_CONSTRUCTION || !this.parts(index)) {
                continue;
            }
            const propertiesEnd = this.propertiesAt + this.propertyCount * 2;
            for (let at = this.propertiesAt + 1; at < propertiesEnd; at += 2) {
                const value = pool[at];
                if (value < nodes) {
                    classes[value] = classes[value] | ITEM;
                }
            }
            const contentEnd = this.contentAt + this.contentCount;
            for (let at = this.contentAt; at < contentEnd; at += 1) {
                const value = pool[at];
                if (value < nodes) {
                    classes[value] = classes[value] | ITEM;
                }
            }
        }
    }
    /** The constant a `number` node names: its kind, with its two cells in `numberCells`. */
    #constant(index) {
        const constant = this.cell(index, 1);
        if (constant >= this.image.entryCount("constants")) {
            return undefined;
        }
        const entry = this.image.entry("constants", constant);
        numberCells.setUint32(0, entry[1] ?? 0, true);
        numberCells.setUint32(4, entry[2] ?? 0, true);
        return entry[0];
    }
    /**
     * Whether `number` node `index` holds a value normalization at a `float32` field accepts: an
     * `int` or `float` constant that is not an integral value inexact as a `float32`.
     */
    isFloat32Value(index) {
        switch (this.#constant(index)) {
            case constantKinds.int:
                return isFloat32Value(Number(numberCells.getBigInt64(0, true)));
            case constantKinds.float:
                return isFloat32Value(numberCells.getFloat64(0, true));
            default:
                return false;
        }
    }
    /** Node `index` as a literal, when it is one a static entry may hold. */
    literal(index) {
        switch (this.kind(index)) {
            case nodeKinds.bool:
                return { kind: "bool" };
            case nodeKinds.string:
                return { kind: "string" };
            case nodeKinds.number:
                switch (this.#constant(index)) {
                    case undefined:
                        return undefined;
                    case constantKinds.int: {
                        const value = numberCells.getBigInt64(0, true);
                        return { kind: "int", value, wide: Number(value) };
                    }
                    case constantKinds.float:
                        return { kind: "float", value: numberCells.getFloat64(0, true) };
                    default:
                        return { kind: "bigint" };
                }
            case nodeKinds.array:
                return this.cell(index, 1) === 0 ? { kind: "emptyArray" } : undefined;
            case nodeKinds.unionCase:
                return this.resolver.isConstantCase(index) ? { kind: "case" } : undefined;
            default:
                return undefined;
        }
    }
    /**
     * Reads the parts of node `index` into this context when it is of a construction kind and its
     * lists lie inside it, and returns whether it did.
     */
    parts(index) {
        if (index >= this.nodes) {
            return false;
        }
        const pool = this.pool;
        const start = this.offsets[index];
        const end = this.offsets[index + 1];
        const kind = start < end ? pool[start] : -1;
        let at;
        switch (kind) {
            case nodeKinds.record:
            case nodeKinds.component:
            case nodeKinds.element:
                at = start + 3;
                break;
            case nodeKinds.unionCase:
                at = start + 4;
                break;
            default:
                return false;
        }
        if (at >= end) {
            return false;
        }
        const propertyCount = pool[at];
        const contentCountAt = at + 1 + propertyCount * 2;
        if (contentCountAt >= end) {
            return false;
        }
        const contentCount = pool[contentCountAt];
        if (contentCountAt + 1 + contentCount > end) {
            return false;
        }
        this.partsKind = kind;
        this.partsName = pool[start + 2];
        this.propertiesAt = at + 1;
        this.propertyCount = propertyCount;
        this.contentAt = contentCountAt + 1;
        this.contentCount = contentCount;
        return true;
    }
    /**
     * Whether a template holds a node of a linked declaration: a template node, or a static entry
     * that is a `unionCase` node.
     */
    namesLinked(template) {
        const tnodes = template.tnodes;
        for (let at = 0; at < tnodes.length; at += TNODE_CELLS) {
            if (this.#linked(tnodes[at])) {
                return true;
            }
        }
        const statics = template.statics;
        for (let at = 2; at < statics.length; at += STATIC_CELLS) {
            if (this.#linked(statics[at])) {
                return true;
            }
        }
        return false;
    }
    #linked(node) {
        const kind = this.kind(node);
        if (kind !== nodeKinds.record && kind !== nodeKinds.component && kind !== nodeKinds.unionCase) {
            return false;
        }
        const slot = this.cell(node, 1);
        return slot !== NONE && slot !== 0;
    }
    /** Whether the module's own declaration named by string `name` is an external component. */
    isExternalComponent(name) {
        const index = this.module.declarationIndex(this.string(name));
        if (index === undefined) {
            return false;
        }
        const component = componentCells(this.image.entry("declarations", index));
        return component !== undefined && (component.flags & componentFlags.external) !== 0;
    }
    classify(index) {
        switch (this.resolver.classify(index)) {
            case NodeClass.NotConstruction:
                return NOT_CONSTRUCTION;
            case NodeClass.Construction:
                return CONSTRUCTION;
            case NodeClass.Unseen:
                return MAYBE_CONSTRUCTION;
        }
    }
    target(index) {
        const target = this.resolver.target(index);
        if (typeof target !== "number") {
            return target;
        }
        if (target === Unresolved.NotConstruction) {
            refuse("the node is not a construction");
        }
        refuse(`node ${index} constructs a declaration the module does not declare`);
    }
    /**
     * The property names the bags a `$spread` value can apply set, nested spreads included, in
     * branch order, as the compiler lists them. Each node is walked once in the whole section.
     */
    bagNames(root, names) {
        this.#walked ??= new Uint8Array(this.nodes);
        const walked = this.#walked;
        const stack = [root];
        for (let index = stack.pop(); index !== undefined; index = stack.pop()) {
            if (index >= this.nodes) {
                continue;
            }
            if (walked[index] !== 0) {
                refuse(`node ${index} is walked twice as a binding bag`);
            }
            walked[index] = 1;
            switch (this.kind(index)) {
                case nodeKinds.if:
                    stack.push(this.cell(index, 3), this.cell(index, 2));
                    break;
                case nodeKinds.ifIs: {
                    const length = this.offsets[index + 1] - this.offsets[index];
                    const arms = Math.min(this.cell(index, 2), length);
                    const bodies = [];
                    let at = 3;
                    for (let arm = 0; arm < arms; arm += 1) {
                        const body = at + 1 + this.cell(index, at);
                        bodies.push(this.cell(index, body));
                        at = body + 1;
                    }
                    stack.push(this.cell(index, at));
                    for (let body = bodies.length - 1; body >= 0; body -= 1) {
                        stack.push(bodies[body]);
                    }
                    break;
                }
                case nodeKinds.element: {
                    if (this.string(this.cell(index, 2)) !== this.names.bindings || !this.parts(index)) {
                        break;
                    }
                    const pool = this.pool;
                    const end = this.propertiesAt + this.propertyCount * 2;
                    const spreads = [];
                    for (let at = this.propertiesAt; at < end; at += 2) {
                        const name = this.string(pool[at]);
                        if (name === this.names.spread) {
                            spreads.push(pool[at + 1]);
                        }
                        else {
                            names.push(name);
                        }
                    }
                    for (let spread = spreads.length - 1; spread >= 0; spread -= 1) {
                        stack.push(spreads[spread]);
                    }
                    break;
                }
                default:
                    break;
            }
        }
    }
}
/** A failed check: the template and the node of the template node it failed in, when it failed in one. */
class Failure {
    message;
    template;
    node;
    constructor(message, template, node) {
        this.message = message;
        this.template = template;
        this.node = node;
    }
}
/**
 * Checks the section of `image` against the image, as `ir-templates` requires, and returns what is
 * wrong with it as a message, or `undefined` for a section that is well formed. The image's tables
 * must have been checked against their layouts first.
 */
export function validateTemplates(image) {
    const section = image.templatesSection;
    if (section === undefined) {
        return undefined;
    }
    const module = new ImageModule(image, new Names());
    const failure = check(image, section, module, new ImageSource(module), false);
    return failure?.message;
}
/**
 * Checks what the templates of `module` assume about the declarations of the modules it links,
 * which `linked` finds by slot: the field references into them, the constness of their union
 * cases, whether a literal is a field's value at its type, their content fields, their defaults
 * and their emits. These are the reader's own checks, made again for the templates that hold a
 * node of a linked declaration, with the resolver's answers for the linked modules.
 */
export function checkLinkedTemplates(module, linked) {
    const image = module.image;
    const section = image.templatesSection;
    if (section === undefined || (section.linked.length === 0 && section.aliased.length === 0)) {
        return undefined;
    }
    const failure = check(image, section, module, new ImageSource(module, linked), true);
    if (failure === undefined) {
        return undefined;
    }
    let declaration;
    if (failure.node !== undefined && failure.node < image.entryCount("nodes")) {
        const name = image.entry("nodes", failure.node)[2];
        if (name !== undefined && name < image.stringCount) {
            declaration = image.string(name);
        }
    }
    return { template: failure.template, declaration, message: failure.message };
}
/**
 * The reader's checks over every template; or, when `linking`, over the templates that hold a node
 * of a linked declaration, which the reader listed when it checked the section.
 */
function check(image, section, module, source, linking) {
    let template;
    const failed = { node: undefined };
    let context;
    let scratch;
    let covered;
    try {
        const strings = image.stringCount;
        const made = new Context(image, module, source);
        context = made;
        const nodes = made.nodes;
        const shapes = [];
        const tags = new Set();
        for (let index = 0; index < section.shapes.count; index += 1) {
            const cursor = new Cursor(entryOf(section.shapes, index), "shape", index);
            const tag = cursor.next();
            const names = cursor.list(1);
            cursor.finish();
            let inside = tag < strings;
            for (let name = 0; inside && name < names.length; name += 1) {
                inside = names[name] < strings;
            }
            if (!inside) {
                refuse(`shape ${index} names a string outside the string table`);
            }
            const tagName = made.string(tag);
            if (tags.has(tagName)) {
                refuse(`shape ${index} repeats the tag of an earlier shape`);
            }
            tags.add(tagName);
            const byName = new Map();
            for (let position = 0; position < names.length; position += 1) {
                const name = made.string(names[position]);
                if (!byName.has(name)) {
                    byName.set(name, position);
                }
            }
            shapes.push({ tag: tagName, names: names.length, byName });
        }
        const view = new TemplateView();
        const buffers = spareScratch ?? new Scratch();
        spareScratch = undefined;
        scratch = buffers;
        if (linking) {
            // The reader checked every template, in order of root, when it opened the image. A node's
            // class is worked out as a check asks for it; no root can be an item of a construction now
            // that was not one then, since a linked declaration only makes fewer nodes constructions.
            // Each template's alias marks are confirmed before its other assumptions are checked again.
            const aliases = new Aliases(made);
            const linked = section.linked;
            const aliased = section.aliased;
            let nextLinked = 0;
            let nextAliased = 0;
            while (nextLinked < linked.length || nextAliased < aliased.length) {
                const index = Math.min(linked[nextLinked] ?? Infinity, aliased[nextAliased] ?? Infinity);
                template = undefined;
                view.load(entryOf(section.templates, index), index);
                template = index;
                failed.node = undefined;
                if (aliased[nextAliased] === index) {
                    nextAliased += 1;
                    framed(() => aliases.check(view, failed), (message) => `template ${index}: ${message}`);
                }
                if (linked[nextLinked] === index) {
                    nextLinked += 1;
                    failed.node = undefined;
                    framed(() => validateTemplate(made, shapes, view, undefined, buffers, failed), (message) => `template ${index}: ${message}`);
                }
            }
            return undefined;
        }
        // Which nodes are constructions, and which are property values or content items of one.
        made.classifyAll();
        const described = takeBytes(nodes);
        covered = described;
        const linked = [];
        const aliased = [];
        buffers.marked = false;
        let previousRoot = -1;
        for (let index = 0; index < section.templates.count; index += 1) {
            template = undefined;
            failed.node = undefined;
            view.load(entryOf(section.templates, index), index);
            template = index;
            framed(() => validateTemplate(made, shapes, view, described, buffers, failed), (message) => `template ${index}: ${message}`);
            template = undefined;
            failed.node = undefined;
            if (previousRoot >= view.root) {
                refuse(`template ${index} is not after the template before it by root`);
            }
            previousRoot = view.root;
            if (made.namesLinked(view)) {
                linked.push(index);
            }
            if (hasAlias(view)) {
                aliased.push(index);
            }
        }
        const listed = image.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1);
        if (buffers.marked !== listed) {
            refuse(listed
                ? `the module lists '${NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1}', but no hole carries a mark`
                : `a hole carries a mark, which requires the feature '${NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1}' the module does not list`);
        }
        const classes = made.classes;
        for (let node = 0; node < nodes; node += 1) {
            const kind = classes[node] & CLASS;
            const count = described[node];
            if (kind === CONSTRUCTION && count === 0) {
                refuse(`node ${node} is a construction that no template node describes`);
            }
            if (kind === NOT_CONSTRUCTION && count >= 1) {
                refuse(`node ${node} is described by a template node but is not a construction`);
            }
            if (count >= 2) {
                refuse(`node ${node} is described by more than one template node`);
            }
        }
        section.linked = linked;
        section.aliased = aliased;
        return undefined;
    }
    catch (error) {
        if (error instanceof Refusal) {
            return new Failure(error.message, template, template === undefined ? undefined : failed.node);
        }
        throw error;
    }
    finally {
        if (context !== undefined) {
            giveBytes(context.classes);
        }
        if (covered !== undefined) {
            giveBytes(covered);
        }
        if (scratch !== undefined && scratch.kept()) {
            spareScratch = scratch;
        }
    }
}
// ------------------------------------------------------------------------------------------------
// The alias mark, checked when linking
// ------------------------------------------------------------------------------------------------
//
// An alias mark claims that a prop's argument is a bare read whose source's declared type is the
// prop's declared type, so the value needs no normalization. Linking confirms the claim from the
// declared types the images hold: the source is a parameter, prop or state field of the template's
// frame, or the item or index of a `for` whose iterable is a read of one or a member path from
// one; its declared type is the parameter's, prop's or state field's, for a loop item the item
// type of the iterable's declared type or of the declared field the member path ends at, and
// `int` for an index.
/** How deeply two types are compared before the comparison gives up and counts them different. */
const MAX_TYPE_DEPTH = 64;
/** A component declaration's props and state fields, four cells each, and its flags. */
function componentCells(cells) {
    if (cells[0] !== declarationKinds.component) {
        return undefined;
    }
    const props = fieldCells(cells, 2);
    const state = props === undefined ? undefined : fieldCells(cells, props.end);
    if (props === undefined || state === undefined) {
        return undefined;
    }
    const flags = cells[state.end + 1];
    return flags === undefined ? undefined : { props: props.fields, state: state.fields, flags };
}
/** Whether a template has a value hole marked alias. */
function hasAlias(view) {
    const holes = view.holes;
    for (let at = 0; at < holes.length; at += HOLE_CELLS) {
        if (holes[at] === holeKinds.value && (holes[at + 5] & ALIAS) !== 0) {
            return true;
        }
    }
    return false;
}
/** What the alias checks learn, kept across the templates of one module. */
class Aliases {
    context;
    /** For each declaration walked: what binds each slot that a node binds. */
    #frames = new Map();
    constructor(context) {
        this.context = context;
    }
    /** Confirms every alias mark of `view`, or refuses naming the component node it failed on. */
    check(view, failed) {
        const holes = view.holes;
        for (let index = 0; index < view.holeCount; index += 1) {
            const at = index * HOLE_CELLS;
            if (holes[at] !== holeKinds.value || (holes[at + 5] & ALIAS) === 0) {
                continue;
            }
            const tnode = holes[at + 1];
            if (tnode >= view.tnodeCount) {
                continue;
            }
            const component = view.tnodes[tnode * TNODE_CELLS];
            failed.node = component;
            framed(() => this.#confirm(view.declaration, component, holes[at + 2], holes[at + 4]), (message) => `hole ${index}: ${message}`);
        }
        failed.node = undefined;
    }
    #confirm(declaration, component, field, read) {
        const context = this.context;
        const source = context.resolver.source;
        const module = source.module;
        const image = module.image;
        const names = module.names;
        const declaring = source.moduleFrom(module, context.cell(component, 1));
        if (declaring === undefined) {
            refuse("the component's module is not linked");
        }
        const name = module.name(context.cell(component, 2));
        const componentName = names.text(name);
        const declarationIndex = declaring.declarationIndex(name);
        const cells = declarationIndex === undefined ? undefined : componentCells(declaring.image.entry("declarations", declarationIndex));
        if (cells === undefined) {
            refuse(`'${componentName}' is not a component`);
        }
        if ((cells.flags & componentFlags.external) !== 0) {
            refuse(`an alias mark on '${componentName}', which is an external component`);
        }
        if ((field & HANDLER_FIELD) !== 0 || field >= cells.props.length / 4) {
            refuse(`an alias mark on no prop of '${componentName}'`);
        }
        const prop = names.text(declaring.name(cells.props[field * 4]));
        const propType = { module: declaring, index: cells.props[field * 4 + 1] };
        const unconfirmed = (why) => refuse(`the alias mark on prop '${prop}' of '${componentName}' does not hold: ${why}`);
        if (context.kind(read) !== nodeKinds.slot) {
            unconfirmed("its node is not a bare read");
        }
        if (declaration >= image.entryCount("declarations")) {
            unconfirmed("its frame is no declaration");
        }
        const frame = image.entry("declarations", declaration);
        const readSlot = context.cell(read, 1);
        let found = leadingType(module, frame, readSlot);
        let bindings = this.#frames.get(declaration);
        if (bindings === undefined) {
            bindings = frameBindings(image, frame);
            this.#frames.set(declaration, bindings);
        }
        const binders = bindings.get(readSlot);
        // The engine resolves a slot nearest first, so the claim holds only for a slot with one binder:
        // a leading slot that no node binds again, or the slot of one node.
        if (binders !== undefined && (found !== undefined || binders.count > 1)) {
            unconfirmed("its slot has more than one binder in the declaration");
        }
        if (found === undefined) {
            const binding = binders?.loop;
            if (binding?.index === true) {
                if (!isInt(propType)) {
                    unconfirmed("a loop index is an int, and the prop is not");
                }
                return;
            }
            if (binding !== undefined) {
                const iterable = context.cell(binding.node, 5);
                const path = pathType(source, module, frame, iterable);
                found = path === undefined ? undefined : itemType(path);
            }
        }
        if (found === undefined) {
            return unconfirmed("its node reads no parameter, prop, state field, or loop item over a read of one");
        }
        if (!typesEqual(source, found, propType, 0)) {
            unconfirmed("the read's declared type is not the prop's declared type");
        }
    }
}
/** The declared type of leading slot `slot` of a function or component frame: a parameter, or a prop or state field. */
function leadingType(module, frame, slot) {
    const at = (fields, index) => {
        const type = fields[index * 4 + 1];
        return type === undefined ? undefined : { module, index: type };
    };
    switch (frame[0]) {
        case declarationKinds.function: {
            const params = fieldCells(frame, 2);
            return params !== undefined && slot < params.fields.length / 4 ? at(params.fields, slot) : undefined;
        }
        case declarationKinds.component: {
            const component = componentCells(frame);
            if (component === undefined) {
                return undefined;
            }
            const props = component.props.length / 4;
            if (slot < props) {
                return at(component.props, slot);
            }
            return slot - props < component.state.length / 4 ? at(component.state, slot - props) : undefined;
        }
        default:
            return undefined;
    }
}
/**
 * The binders of a function or component frame, by the slots they bind: each slot to its first
 * loop, whether it is that loop's index, and how many nodes bind it. Every node the frame's
 * defaults and body reach is walked once.
 */
function frameBindings(image, frame) {
    const roots = [];
    const defaults = (fields) => {
        for (let field = 0; field < fields.length / 4; field += 1) {
            roots.push(fields[field * 4 + 2]);
        }
    };
    if (frame[0] === declarationKinds.function) {
        const params = fieldCells(frame, 2);
        if (params !== undefined) {
            defaults(params.fields);
            roots.push(frame[params.end] ?? NONE);
        }
    }
    else if (frame[0] === declarationKinds.component) {
        const props = fieldCells(frame, 2);
        const state = props === undefined ? undefined : fieldCells(frame, props.end);
        if (props !== undefined && state !== undefined) {
            defaults(props.fields);
            defaults(state.fields);
            roots.push(frame[state.end] ?? NONE);
        }
    }
    const bindings = new Map();
    const bind = (slot, loop) => {
        if (slot === undefined || slot === NONE) {
            return;
        }
        const binders = bindings.get(slot);
        if (binders === undefined) {
            bindings.set(slot, { loop, count: 1 });
        }
        else {
            binders.count += 1;
            binders.loop ??= loop;
        }
    };
    const seen = new Set();
    const count = image.entryCount("nodes");
    const stack = roots.filter((root) => root !== NONE);
    for (let node = stack.pop(); node !== undefined; node = stack.pop()) {
        if (seen.has(node) || node >= count) {
            continue;
        }
        seen.add(node);
        const cells = image.entry("nodes", node);
        if (cells[0] === nodeKinds.for) {
            bind(cells[1], { node, index: false });
            bind(cells[3], { node, index: true });
        }
        else if (cells[0] === nodeKinds.forRange) {
            // A range loop's item and index are no source an alias may read, but they bind.
            bind(cells[1], undefined);
            bind(cells[3], undefined);
        }
        else if (cells[0] === nodeKinds.actionHandler) {
            bind(cells[6], undefined);
        }
        stack.push(...nodeChildren(image, node));
    }
    return bindings;
}
/**
 * The declared type of a read of a parameter, prop or state field of `frame`, or of a member path
 * from one through records, each step's base exactly one record.
 */
function pathType(source, module, frame, node) {
    const image = module.image;
    const count = image.entryCount("nodes");
    const members = [];
    let at = node;
    let type;
    for (;;) {
        if (at >= count) {
            return undefined;
        }
        const cells = image.entry("nodes", at);
        if (cells[0] === nodeKinds.slot) {
            type = leadingType(module, frame, cells[1] ?? NONE);
            break;
        }
        if (cells[0] !== nodeKinds.member) {
            return undefined;
        }
        members.push(module.name(cells[2] ?? NONE));
        at = cells[1] ?? NONE;
    }
    for (let member = members.length - 1; member >= 0 && type !== undefined; member -= 1) {
        const holder = type.module;
        if (type.index >= holder.image.entryCount("types")) {
            return undefined;
        }
        const entry = holder.image.entry("types", type.index);
        if (entry[0] !== typeKinds.nominal) {
            return undefined;
        }
        const declaring = source.moduleFrom(holder, entry[1] ?? NONE);
        const index = declaring?.declarationIndex(holder.name(entry[2] ?? NONE));
        if (declaring === undefined || index === undefined) {
            return undefined;
        }
        const record = declaring.image.entry("declarations", index);
        const fields = record[0] === declarationKinds.record ? fieldCells(record, 2) : undefined;
        if (fields === undefined) {
            return undefined;
        }
        type = undefined;
        for (let field = 0; field < fields.fields.length / 4; field += 1) {
            if (declaring.name(fields.fields[field * 4]) === members[member]) {
                type = { module: declaring, index: fields.fields[field * 4 + 1] };
                break;
            }
        }
    }
    return type;
}
/** The item type of a type: a `seq`'s item, or the type itself. */
function itemType(type) {
    const image = type.module.image;
    if (type.index < image.entryCount("types")) {
        const entry = image.entry("types", type.index);
        if (entry[0] === typeKinds.seq) {
            return { module: type.module, index: entry[1] ?? NONE };
        }
    }
    return type;
}
/** Whether a type is the primitive `int`. */
function isInt(type) {
    const image = type.module.image;
    if (type.index >= image.entryCount("types")) {
        return false;
    }
    const entry = image.entry("types", type.index);
    return entry[0] === typeKinds.primitive && type.module.name(entry[1] ?? NONE) === type.module.names.int;
}
/**
 * Whether two types, each in its module's type table, are the same type: the same kinds and
 * operands, with primitives compared by name and nominals by declaring module and name.
 */
function typesEqual(source, a, b, depth) {
    if (a.module === b.module && a.index === b.index) {
        return true;
    }
    if (depth > MAX_TYPE_DEPTH) {
        return false;
    }
    const aImage = a.module.image;
    const bImage = b.module.image;
    if (a.index >= aImage.entryCount("types") || b.index >= bImage.entryCount("types")) {
        return false;
    }
    const x = aImage.entry("types", a.index);
    const y = bImage.entry("types", b.index);
    const cell = (cells, at) => cells[at] ?? NONE;
    const same = (p, q) => typesEqual(source, { module: a.module, index: p }, { module: b.module, index: q }, depth + 1);
    if (cell(x, 0) !== cell(y, 0)) {
        return false;
    }
    switch (cell(x, 0)) {
        case typeKinds.primitive:
            return a.module.name(cell(x, 1)) === b.module.name(cell(y, 1));
        case typeKinds.nominal: {
            const p = source.moduleFrom(a.module, cell(x, 1));
            const q = source.moduleFrom(b.module, cell(y, 1));
            return p !== undefined && p === q && a.module.name(cell(x, 2)) === b.module.name(cell(y, 2));
        }
        case typeKinds.seq:
            return cell(x, 2) === cell(y, 2) && same(cell(x, 1), cell(y, 1));
        case typeKinds.anyFunction:
            return same(cell(x, 1), cell(y, 1));
        case typeKinds.function: {
            const count = cell(x, 2);
            if (count !== cell(y, 2) || x.length !== y.length || !same(cell(x, 1), cell(y, 1))) {
                return false;
            }
            for (let param = 0; param < count; param += 1) {
                const at = 3 + param * 3;
                if (a.module.name(cell(x, at)) !== b.module.name(cell(y, at)) ||
                    cell(x, at + 2) !== cell(y, at + 2) ||
                    !same(cell(x, at + 1), cell(y, at + 1))) {
                    return false;
                }
            }
            return true;
        }
        case typeKinds.constrained: {
            const bound = (p, q) => {
                if (p === NONE || q === NONE) {
                    return p === q;
                }
                if (p >= aImage.entryCount("constants") || q >= bImage.entryCount("constants")) {
                    return false;
                }
                const pc = aImage.entry("constants", p);
                const qc = bImage.entry("constants", q);
                return pc.length === qc.length && pc.every((value, at) => value === qc[at]);
            };
            return (cell(x, 4) === cell(y, 4) && bound(cell(x, 2), cell(y, 2)) && bound(cell(x, 3), cell(y, 3)) && same(cell(x, 1), cell(y, 1)));
        }
        default:
            return false;
    }
}
/**
 * What one check allocated, kept for the next. A check takes more than a dozen typed arrays, and
 * one allocated outside the engine's heap costs about what checking a small template does, so a
 * check takes the buffers of the one before it. A check that is still running holds its own: what
 * is taken is not there for another to take.
 */
let spareScratch;
const spareBytes = [];
/** The longest buffer kept for another check, in entries. */
const SPARE_MAX = 1 << 20;
/** `length` zero bytes. */
function takeBytes(length) {
    for (let at = 0; at < spareBytes.length; at += 1) {
        const spare = spareBytes[at];
        if (spare.buffer.byteLength >= length) {
            spareBytes.splice(at, 1);
            return new Uint8Array(spare.buffer, 0, length).fill(0);
        }
    }
    return new Uint8Array(Math.max(length, 1024)).subarray(0, length);
}
function giveBytes(bytes) {
    if (spareBytes.length < 2 && bytes.buffer.byteLength <= SPARE_MAX) {
        spareBytes.push(bytes);
    }
}
/** One entry of a template node, for matching against the node's properties and content. */
const STATIC_ENTRY = 0;
const HOLE_ENTRY = 1;
const CHILD_ENTRY = 2;
/** Buffers one template's checks reuse. Each list is an array of the scratch and a count. */
class Scratch {
    stack = [];
    childStart = NO_CELLS;
    next = NO_CELLS;
    children = NO_CELLS;
    /** The entries of one template node: each one's node, kind, index and whether it is used. */
    entryNode = NO_CELLS;
    entryKind = new Uint8Array(0);
    entryIndex = NO_CELLS;
    entryUsed = new Uint8Array(0);
    entryCount = 0;
    /** The entries, sorted by node. */
    order = NO_CELLS;
    /** Each hole's place among the node's property and content entries, `NONE` for a default. */
    ordinals = NO_CELLS;
    /** The fields the node sets. */
    plain = NO_CELLS;
    /** Every `(field, position)` an entry takes, and the places of the list in sorted order. */
    seenField = NO_CELLS;
    seenPosition = NO_CELLS;
    seenOrder = NO_CELLS;
    /** The fields the node's spreads can set. */
    spread = NO_CELLS;
    spreadCount = 0;
    /** A template node's default entries: field, node and flags, flags `-1` for a static. */
    defaultField = NO_CELLS;
    defaultNode = NO_CELLS;
    defaultFlags = new Float64Array(0);
    defaultCount = 0;
    /** Whether some hole checked so far carries a mark. */
    marked = false;
    /** Whether the buffers are small enough to keep for another check. */
    kept() {
        return (this.entryNode.length <= SPARE_MAX && this.seenField.length <= SPARE_MAX && this.childStart.length <= SPARE_MAX &&
            this.spread.length <= SPARE_MAX && this.stack.length <= SPARE_MAX);
    }
    /**
     * Makes room for a template node of `entries` entries whose node has `items` properties and
     * content items, and empties the entry list.
     */
    reserve(entries, items) {
        if (this.entryNode.length < entries) {
            const room = Math.max(entries, this.entryNode.length * 2, 16);
            this.entryNode = new Uint32Array(room);
            this.entryKind = new Uint8Array(room);
            this.entryIndex = new Uint32Array(room);
            this.entryUsed = new Uint8Array(room);
            this.order = new Uint32Array(room);
            this.ordinals = new Uint32Array(room);
            this.defaultField = new Uint32Array(room);
            this.defaultNode = new Uint32Array(room);
            this.defaultFlags = new Float64Array(room);
        }
        // Each property and content item is seen once, and each default entry once more.
        const seen = entries + items + 1;
        if (this.seenField.length < seen) {
            const room = Math.max(seen, this.seenField.length * 2, 16);
            this.plain = new Uint32Array(room);
            this.seenField = new Uint32Array(room);
            this.seenPosition = new Uint32Array(room);
            this.seenOrder = new Uint32Array(room);
        }
        this.entryCount = 0;
    }
    addEntry(held, kind, index) {
        const entry = this.entryCount;
        this.order[entry] = entry;
        this.entryNode[entry] = held;
        this.entryKind[entry] = kind;
        this.entryIndex[entry] = index;
        this.entryUsed[entry] = 0;
        this.entryCount = entry + 1;
    }
    /** Adds the fields of a spread hole's list to the fields the node's spreads can set. */
    addSpread(list) {
        const count = this.spreadCount + list.length;
        if (this.spread.length < count) {
            const grown = new Uint32Array(Math.max(count, this.spread.length * 2, 16));
            grown.set(this.spread.subarray(0, this.spreadCount));
            this.spread = grown;
        }
        this.spread.set(list, this.spreadCount);
        this.spreadCount = count;
    }
    /** The entry that holds node `held`, when it is not used yet, or `-1`. */
    lookup(held) {
        const order = this.order;
        const entryNode = this.entryNode;
        let low = 0;
        let high = this.entryCount;
        while (low < high) {
            const middle = (low + high) >>> 1;
            const entry = order[middle];
            const found = entryNode[entry];
            if (found === held) {
                return this.entryUsed[entry] !== 0 ? -1 : entry;
            }
            if (found < held) {
                low = middle + 1;
            }
            else {
                high = middle;
            }
        }
        return -1;
    }
}
/** The length up to which a list is sorted by insertion: most lists of a template node are a few entries. */
const SMALL_SORT = 32;
/** Sorts the first `count` values of `values`. */
function sortValues(values, count) {
    if (count > SMALL_SORT) {
        values.subarray(0, count).sort();
        return;
    }
    for (let index = 1; index < count; index += 1) {
        const value = values[index];
        let at = index;
        while (at > 0 && values[at - 1] > value) {
            values[at] = values[at - 1];
            at -= 1;
        }
        values[at] = value;
    }
}
/**
 * Sorts the first `count` places of `order` by the key each place has in `keys`, and then, when
 * `more` is given, by the key it has there.
 */
function sortBy(order, count, keys, more) {
    if (count > SMALL_SORT) {
        order
            .subarray(0, count)
            .sort((left, right) => keys[left] - keys[right] || (more === undefined ? 0 : more[left] - more[right]));
        return;
    }
    for (let index = 1; index < count; index += 1) {
        const place = order[index];
        const key = keys[place];
        let at = index;
        while (at > 0) {
            const before = order[at - 1];
            const beforeKey = keys[before];
            if (beforeKey < key || (beforeKey === key && (more === undefined || more[before] <= more[place]))) {
                break;
            }
            order[at] = before;
            at -= 1;
        }
        order[at] = place;
    }
}
/** The cell of an entry's own cells that holds its field (`0`) or its position (`1`). */
function entryCell(template, scratch, entry, which) {
    const index = scratch.entryIndex[entry];
    switch (scratch.entryKind[entry]) {
        case STATIC_ENTRY:
            return template.statics[index * STATIC_CELLS + which];
        case HOLE_ENTRY:
            return template.holes[index * HOLE_CELLS + 2 + which];
        default:
            return template.tnodes[index * TNODE_CELLS + 3 + which];
    }
}
/**
 * Checks a field reference of a node: bit 31 is never set, bit 30 only on a component, and the
 * index is inside the element's shape or the declaration's lists.
 */
function checkField(field, shape, declared, isComponent) {
    if ((field & RESERVED_FIELD_BIT) !== 0) {
        refuse(`field reference ${hex(field)} sets bit 31`);
    }
    if ((field & HANDLER_FIELD) !== 0 && !isComponent) {
        refuse(`field reference ${hex(field)} sets the handler bit on a node that is not a component`);
    }
    const within = shape !== undefined
        ? (field & ~HANDLER_FIELD) >>> 0 < shape.names
        : declared !== undefined
            ? declared.holds(field)
            : true;
    if (!within) {
        refuse(`field reference ${hex(field)} is outside the field list`);
    }
}
/** Whether the first `count` values of the sorted list `sorted` hold `value`. */
function holds(sorted, count, value) {
    let low = 0;
    let high = count;
    while (low < high) {
        const middle = (low + high) >>> 1;
        const found = sorted[middle];
        if (found === value) {
            return true;
        }
        if (found < value) {
            low = middle + 1;
        }
        else {
            high = middle;
        }
    }
    return false;
}
function validateTemplate(context, shapes, template, covered, scratch, failed) {
    const nodes = context.nodes;
    if (template.declaration >= context.declarations.count) {
        refuse(`declaration ${template.declaration} is out of range`);
    }
    if (template.case !== NONE) {
        const declaration = context.image.entry("declarations", template.declaration);
        const isUnion = declaration[0] === declarationKinds.union;
        if (!isUnion || template.case >= (declaration[2] ?? 0)) {
            refuse(`case ${template.case} is not a case of declaration ${template.declaration}`);
        }
    }
    if (template.handler !== NONE &&
        (template.handler >= nodes || context.kind(template.handler) !== nodeKinds.actionHandler)) {
        refuse(`handler ${template.handler} is not an actionHandler node`);
    }
    const count = template.tnodeCount;
    if (count === 0) {
        refuse("the template has no template nodes");
    }
    const tnodes = template.tnodes;
    if (tnodes[0] !== template.root) {
        refuse("the root is not template node 0's node");
    }
    if (tnodes[2] !== NONE || tnodes[3] !== NONE || tnodes[4] !== NONE) {
        refuse("template node 0 has a parent");
    }
    // Pre-order, and each template node's runs follow the ones before it with no gap.
    const stack = scratch.stack;
    stack.length = 0;
    let statics = 0;
    let holes = 0;
    for (let k = 0; k < count; k += 1) {
        const at = k * TNODE_CELLS;
        if (tnodes[at] >= nodes) {
            refuse(`template node ${k} names node ${tnodes[at]} out of range`);
        }
        if (k > 0) {
            const parent = tnodes[at + 2];
            if (parent === NONE || parent >= k || tnodes[at + 3] === NONE) {
                refuse(`template node ${k} does not follow a parent before it`);
            }
            while (stack[stack.length - 1] !== parent) {
                if (stack.pop() === undefined) {
                    refuse(`template node ${k} is not in pre-order`);
                }
            }
        }
        stack.push(k);
        if (tnodes[at + 5] !== statics || tnodes[at + 7] !== holes) {
            refuse(`template node ${k}'s runs do not follow the runs before them`);
        }
        statics += tnodes[at + 6];
        holes += tnodes[at + 8];
        if (statics > NONE || holes > NONE) {
            refuse("a run overflows");
        }
    }
    if (statics !== template.staticCount || holes !== template.holeCount) {
        refuse("the template nodes' runs do not cover the static and hole lists");
    }
    // Each template node's children, by a counting sort on the parent.
    if (scratch.childStart.length < count + 1) {
        scratch.childStart = new Uint32Array(count + 1);
        scratch.next = new Uint32Array(count + 1);
        scratch.children = new Uint32Array(count);
    }
    const childStart = scratch.childStart;
    childStart.fill(0, 0, count + 1);
    for (let k = 1; k < count; k += 1) {
        const parent = tnodes[k * TNODE_CELLS + 2];
        childStart[parent + 1] = childStart[parent + 1] + 1;
    }
    for (let k = 0; k < count; k += 1) {
        childStart[k + 1] = childStart[k + 1] + childStart[k];
    }
    const next = scratch.next;
    next.set(childStart.subarray(0, count + 1));
    const children = scratch.children;
    for (let k = 1; k < count; k += 1) {
        const parent = tnodes[k * TNODE_CELLS + 2];
        children[next[parent]] = k;
        next[parent] = next[parent] + 1;
    }
    for (let k = 0; k < count; k += 1) {
        const node = tnodes[k * TNODE_CELLS];
        if (covered !== undefined && covered[node] < 255) {
            covered[node] = covered[node] + 1;
        }
        failed.node = node;
        try {
            validateTnode(context, shapes, template, k, scratch);
        }
        catch (error) {
            if (error instanceof Refusal) {
                throw new Refusal(`template node ${k} (node ${node}): ${error.message}`);
            }
            throw error;
        }
    }
}
function validateTnode(context, shapes, template, k, scratch) {
    const nodes = context.nodes;
    const names = context.names;
    const pool = context.pool;
    const tnodes = template.tnodes;
    const staticCells = template.statics;
    const holeCells = template.holes;
    const at = k * TNODE_CELLS;
    const node = tnodes[at];
    const shapeIndex = tnodes[at + 1];
    const staticStart = tnodes[at + 5];
    const staticEnd = staticStart + tnodes[at + 6];
    const holeStart = tnodes[at + 7];
    const holeEnd = holeStart + tnodes[at + 8];
    if (context.class(node) === NOT_CONSTRUCTION || !context.parts(node)) {
        refuse("the node is not a construction");
    }
    // The node's parts, read now: the checks below read other nodes' parts into the context.
    const partsKind = context.partsKind;
    const partsName = context.partsName;
    const propertiesAt = context.propertiesAt;
    const propertyCount = context.propertyCount;
    const contentAt = context.contentAt;
    const contentCount = context.contentCount;
    if (k === 0 && (context.classes[node] & ITEM) !== 0) {
        refuse(`the root, node ${node}, is a property value or content item of another construction`);
    }
    const target = context.target(node);
    const isComponent = partsKind === nodeKinds.component;
    const declared = target.kind === "declared" ? target.declared : undefined;
    const unseen = target.kind === "unseen";
    let shape;
    if (partsKind === nodeKinds.element) {
        shape = shapes[shapeIndex];
        if (shape === undefined) {
            refuse("an element has no shape");
        }
        if (shape.tag !== context.string(partsName)) {
            refuse("the shape is not the shape of the element's tag");
        }
    }
    else if (shapeIndex !== NONE) {
        refuse("a node that is not an element names a shape");
    }
    // Field references and entry kinds.
    let previousField = -1;
    let previousPosition = -1;
    for (let index = staticStart; index < staticEnd; index += 1) {
        const field = staticCells[index * STATIC_CELLS];
        const position = staticCells[index * STATIC_CELLS + 1];
        const entryNode = staticCells[index * STATIC_CELLS + 2];
        checkField(field, shape, declared, isComponent);
        if (entryNode >= nodes) {
            refuse(`static entry ${index} names a node out of range`);
        }
        validateStaticNode(context, index, entryNode, position !== NONE);
        // A consumer reads a number at a `float32` field rounded to the nearest `float32`; one that
        // normalization refuses instead is no field's value.
        if (declared !== undefined) {
            const facts = declared.field(field);
            if (facts !== undefined &&
                facts.item === ItemKind.Primitive &&
                facts.primitive === names.float32 &&
                context.kind(entryNode) === nodeKinds.number &&
                !context.isFloat32Value(entryNode)) {
                refuse(`static entry ${index}: node ${entryNode} is not a value a float32 field takes`);
            }
            // What a module's own image says of its declarations the compiler decided with it. A linked
            // declaration may be another revision, so the literal is checked against it.
            if (declared.linked && facts !== undefined) {
                const literal = context.literal(entryNode);
                if (literal === undefined || !literalIsValue(names, literal, facts)) {
                    refuse(`static entry ${index}: node ${entryNode} is not the value of field ${field} at its type`);
                }
            }
        }
        if (previousField > field || (previousField === field && previousPosition >= position)) {
            refuse(`static entry ${index} is not after the one before it by field and position`);
        }
        previousField = field;
        previousPosition = position;
    }
    for (let index = holeStart; index < holeEnd; index += 1) {
        const cell = index * HOLE_CELLS;
        const kind = holeCells[cell];
        const field = holeCells[cell + 2];
        const position = holeCells[cell + 3];
        const holeNode = holeCells[cell + 4];
        const extra = holeCells[cell + 5];
        if (holeCells[cell + 1] !== k) {
            refuse(`hole ${index} names another template node`);
        }
        if (holeNode !== NONE && holeNode >= nodes) {
            refuse(`hole ${index} names a node out of range`);
        }
        switch (kind) {
            case holeKinds.value:
            case holeKinds.items:
                checkField(field, shape, declared, isComponent);
                if (holeNode === NONE || (extra & ~MARKS) !== 0) {
                    refuse(`hole ${index} has no node or carries a bit that is no mark`);
                }
                if (context.class(holeNode) === CONSTRUCTION) {
                    refuse(`hole ${index} names node ${holeNode}, a construction, which belongs in a template node`);
                }
                break;
            case holeKinds.default:
                checkField(field, shape, declared, isComponent);
                if ((extra & ~CONDITIONAL) !== 0 || position !== NONE) {
                    refuse(`default hole ${index} has a position or unknown flags`);
                }
                break;
            case holeKinds.spread: {
                if (field !== NONE || holeNode === NONE) {
                    refuse(`spread hole ${index} names a field or no node`);
                }
                const fields = template.lists[extra];
                if (fields === undefined) {
                    refuse(`spread hole ${index}'s field list is out of range`);
                }
                for (let listed = 0; listed < fields.length; listed += 1) {
                    checkField(fields[listed], shape, declared, isComponent);
                }
                break;
            }
            default:
                refuse(`hole ${index} is of kind ${kind}, which is not one`);
        }
    }
    // Every entry by node; a node is in one entry at most.
    const childrenStart = scratch.childStart[k];
    const childrenEnd = scratch.childStart[k + 1];
    scratch.reserve(staticEnd - staticStart + (holeEnd - holeStart) + (childrenEnd - childrenStart), propertyCount + contentCount);
    const entryNode = scratch.entryNode;
    const entryKind = scratch.entryKind;
    const entryIndex = scratch.entryIndex;
    const entryUsed = scratch.entryUsed;
    const order = scratch.order;
    for (let index = staticStart; index < staticEnd; index += 1) {
        scratch.addEntry(staticCells[index * STATIC_CELLS + 2], STATIC_ENTRY, index);
    }
    for (let index = holeStart; index < holeEnd; index += 1) {
        const held = holeCells[index * HOLE_CELLS + 4];
        if (held !== NONE) {
            scratch.addEntry(held, HOLE_ENTRY, index);
        }
    }
    const children = scratch.children;
    for (let child = childrenStart; child < childrenEnd; child += 1) {
        scratch.addEntry(tnodes[children[child] * TNODE_CELLS], CHILD_ENTRY, children[child]);
    }
    const entryCount = scratch.entryCount;
    sortBy(order, entryCount, entryNode, undefined);
    for (let index = 1; index < entryCount; index += 1) {
        if (entryNode[order[index - 1]] === entryNode[order[index]]) {
            refuse(`node ${entryNode[order[index]]} is held by two entries`);
        }
    }
    const ordinals = scratch.ordinals;
    ordinals.fill(NONE, 0, holeEnd - holeStart);
    // Each property entry and content item is exactly one entry.
    // The fields the node sets, every `(field, position)` an entry takes, and the fields a spread
    // can set: collected, then sorted, so a check costs no hashing.
    const plain = scratch.plain;
    const seenField = scratch.seenField;
    const seenPosition = scratch.seenPosition;
    let plainCount = 0;
    let seenCount = 0;
    scratch.spreadCount = 0;
    for (let position = 0; position < propertyCount; position += 1) {
        const name = context.string(pool[propertiesAt + position * 2]);
        const value = pool[propertiesAt + position * 2 + 1];
        if (name === names.spread) {
            const entry = scratch.lookup(value);
            if (entry === -1 ||
                entryKind[entry] !== HOLE_ENTRY ||
                holeCells[entryIndex[entry] * HOLE_CELLS] !== holeKinds.spread ||
                holeCells[entryIndex[entry] * HOLE_CELLS + 3] !== position) {
                refuse(`property ${position} is not one spread hole`);
            }
            entryUsed[entry] = 1;
            const index = entryIndex[entry];
            ordinals[index - holeStart] = position;
            const list = template.lists[holeCells[index * HOLE_CELLS + 5]];
            scratch.addSpread(list);
            if (!unseen) {
                const bagNames = [];
                context.bagNames(value, bagNames);
                const expected = [];
                const listed = new Set();
                for (const bagName of bagNames) {
                    const field = shape !== undefined ? shape.byName.get(bagName) : declared?.reference(bagName);
                    if (field === undefined) {
                        refuse(`a bag of property ${position} sets '${names.text(bagName)}', which names no field`);
                    }
                    if (!listed.has(field)) {
                        listed.add(field);
                        expected.push(field);
                    }
                }
                let same = list.length === expected.length;
                for (let item = 0; same && item < expected.length; item += 1) {
                    same = list[item] === expected[item];
                }
                if (!same) {
                    refuse(`spread hole ${index}'s field list is not the fields its bags set`);
                }
            }
            continue;
        }
        const entry = scratch.lookup(value);
        if (entry === -1 ||
            (entryKind[entry] === HOLE_ENTRY && holeCells[entryIndex[entry] * HOLE_CELLS] !== holeKinds.value)) {
            refuse(`property ${position} ('${names.text(name)}') is not held by one value entry`);
        }
        const field = entryCell(template, scratch, entry, 0);
        if (entryCell(template, scratch, entry, 1) !== NONE) {
            refuse(`property ${position} has a content position`);
        }
        const expected = shape !== undefined ? shape.byName.get(name) : declared?.reference(name);
        if (expected !== undefined && expected !== field) {
            refuse(`property ${position} ('${names.text(name)}') is field ${hex(expected)}, not ${hex(field)}`);
        }
        if (expected === undefined && !unseen) {
            refuse(`property ${position} ('${names.text(name)}') names no field`);
        }
        plain[plainCount] = field;
        plainCount += 1;
        seenField[seenCount] = field;
        seenPosition[seenCount] = NONE;
        seenCount += 1;
        entryUsed[entry] = 1;
        if (entryKind[entry] === HOLE_ENTRY) {
            ordinals[entryIndex[entry] - holeStart] = position;
        }
    }
    if (contentCount > 0) {
        // The content field, when the target says which it is, and whether it admits many items.
        let contentField;
        let contentMany = false;
        if (shape !== undefined) {
            contentField = shape.byName.get(names.content);
            if (contentField === undefined) {
                refuse("the element's shape has no content");
            }
            contentMany = true;
        }
        else if (declared !== undefined) {
            if (declared.contentField === -1) {
                refuse("the node has content but its declaration no content field");
            }
            contentField = declared.contentField;
            contentMany = declared.contentMany;
        }
        const single = contentCount === 1;
        let contentReference = contentField;
        for (let position = 0; position < contentCount; position += 1) {
            const entry = scratch.lookup(pool[contentAt + position]);
            const holeKind = entry !== -1 && entryKind[entry] === HOLE_ENTRY ? holeCells[entryIndex[entry] * HOLE_CELLS] : -1;
            if (entry === -1 || (holeKind !== -1 && holeKind !== holeKinds.value && holeKind !== holeKinds.items)) {
                refuse(`content item ${position} is not held by one content entry`);
            }
            const field = entryCell(template, scratch, entry, 0);
            const entryPosition = entryCell(template, scratch, entry, 1);
            const positioned = contentField !== undefined ? contentMany || !single : entryPosition !== NONE || !single;
            if (entryPosition !== (positioned ? position : NONE)) {
                refuse(`content item ${position} is at the wrong position`);
            }
            if (holeKind !== -1) {
                const items = holeKind === holeKinds.items;
                if (items !== positioned) {
                    refuse(`content item ${position} is a ${items ? "items" : "value"} hole where the other kind belongs`);
                }
                ordinals[entryIndex[entry] - holeStart] = propertyCount + position;
            }
            contentReference ??= field;
            if (contentReference !== field) {
                refuse(`content item ${position} is not in the content field`);
            }
            seenField[seenCount] = field;
            seenPosition[seenCount] = entryPosition;
            seenCount += 1;
            entryUsed[entry] = 1;
        }
        if (contentReference !== undefined) {
            plain[plainCount] = contentReference;
            plainCount += 1;
        }
    }
    sortValues(plain, plainCount);
    for (let index = 1; index < plainCount; index += 1) {
        if (plain[index - 1] === plain[index]) {
            refuse(`field ${hex(plain[index])} is set twice`);
        }
    }
    const spreadSet = scratch.spread;
    const spreadCount = scratch.spreadCount;
    sortValues(spreadSet, spreadCount);
    // The marks, where `ir-templates` allows them. A field is set by one property or content entry
    // at most, and never by a default entry beside one (checked above and below), so the only other
    // hole that can set a marked field is a spread.
    for (let index = holeStart; index < holeEnd; index += 1) {
        const cell = index * HOLE_CELLS;
        const kind = holeCells[cell];
        const extra = holeCells[cell + 5];
        if ((kind !== holeKinds.value && kind !== holeKinds.items) || (extra & MARKS) === 0) {
            continue;
        }
        scratch.marked = true;
        const field = holeCells[cell + 2];
        const holeNode = holeCells[cell + 4];
        const spread = holds(spreadSet, spreadCount, field);
        if ((extra & SCALAR) !== 0) {
            if (kind === holeKinds.value && declared !== undefined && declared.field(field)?.many === true) {
                refuse(`hole ${index} is marked scalar on a field that admits many values`);
            }
            if (partsKind !== nodeKinds.element) {
                refuse(`hole ${index} is marked scalar on a node that is not an element`);
            }
            if (spread) {
                refuse(`hole ${index} is marked scalar on a field a spread can set`);
            }
            if (kind === holeKinds.items) {
                switch (context.kind(holeNode)) {
                    case nodeKinds.if:
                    case nodeKinds.ifIs:
                    case nodeKinds.for:
                    case nodeKinds.forRange:
                    case nodeKinds.array:
                    case nodeKinds.envProvide:
                        refuse(`items hole ${index} is marked scalar, but its node ${holeNode} forms a block`);
                }
            }
        }
        if ((extra & ALIAS) !== 0) {
            if (kind !== holeKinds.value || !isComponent || (field & HANDLER_FIELD) !== 0) {
                refuse(`hole ${index} is marked alias, but it is not a value hole of a component's prop`);
            }
            if (spread) {
                refuse(`hole ${index} is marked alias on a prop a spread can set`);
            }
            if (context.kind(holeNode) !== nodeKinds.slot) {
                refuse(`hole ${index} is marked alias, but its node ${holeNode} is not a bare read`);
            }
            if (partsName !== NONE && context.cell(node, 1) === 0 && context.isExternalComponent(partsName)) {
                refuse(`hole ${index} is marked alias on an external component`);
            }
        }
    }
    // Every child, value, items and spread hole matched an entry.
    for (let index = 0; index < entryCount; index += 1) {
        const entry = order[index];
        if (entryUsed[entry] !== 0) {
            continue;
        }
        if (entryKind[entry] === CHILD_ENTRY) {
            refuse(`child template node ${entryIndex[entry]} holds no property or content item`);
        }
        if (entryKind[entry] === HOLE_ENTRY && holeCells[entryIndex[entry] * HOLE_CELLS] !== holeKinds.default) {
            refuse(`hole ${entryIndex[entry]} holds no property or content item`);
        }
    }
    // Value, items and spread holes follow their entries' order, then default holes by field.
    let lastOrdinal = -1;
    let lastDefault = -1;
    for (let index = holeStart; index < holeEnd; index += 1) {
        if (holeCells[index * HOLE_CELLS] === holeKinds.default) {
            const field = holeCells[index * HOLE_CELLS + 2];
            if (lastDefault >= field) {
                refuse(`default hole ${index} is not after the default hole before it by field`);
            }
            lastDefault = field;
        }
        else {
            const ordinal = ordinals[index - holeStart];
            if (lastDefault !== -1 || lastOrdinal >= ordinal) {
                refuse(`hole ${index} is out of the order of the entries the holes hold`);
            }
            lastOrdinal = ordinal;
        }
    }
    // The remaining statics and the default holes are the defaults of the fields left out.
    const defaultField = scratch.defaultField;
    const defaultNode = scratch.defaultNode;
    const defaultFlags = scratch.defaultFlags;
    let defaultCount = 0;
    for (let index = 0; index < entryCount; index += 1) {
        const entry = order[index];
        if (entryKind[entry] === STATIC_ENTRY && entryUsed[entry] === 0) {
            const cell = entryIndex[entry] * STATIC_CELLS;
            defaultField[defaultCount] = staticCells[cell];
            defaultNode[defaultCount] = staticCells[cell + 2];
            defaultFlags[defaultCount] = -1;
            defaultCount += 1;
        }
    }
    for (let index = holeStart; index < holeEnd; index += 1) {
        if (holeCells[index * HOLE_CELLS] === holeKinds.default) {
            defaultField[defaultCount] = holeCells[index * HOLE_CELLS + 2];
            defaultNode[defaultCount] = holeCells[index * HOLE_CELLS + 4];
            defaultFlags[defaultCount] = holeCells[index * HOLE_CELLS + 5];
            defaultCount += 1;
        }
    }
    scratch.defaultCount = defaultCount;
    for (let index = 0; index < defaultCount; index += 1) {
        const field = defaultField[index];
        if (holds(plain, plainCount, field)) {
            refuse(`field ${hex(field)} has a default entry and another entry`);
        }
        seenField[seenCount] = field;
        seenPosition[seenCount] = NONE;
        seenCount += 1;
        const flags = defaultFlags[index];
        const conditional = flags !== -1 && (flags & CONDITIONAL) !== 0;
        if (holds(spreadSet, spreadCount, field) !== conditional) {
            refuse(`the default of field ${hex(field)} is ${conditional ? "" : "not "}conditional where a spread ${conditional ? "cannot" : "can"} set it`);
        }
    }
    const seenOrder = scratch.seenOrder;
    for (let index = 0; index < seenCount; index += 1) {
        seenOrder[index] = index;
    }
    sortBy(seenOrder, seenCount, seenField, seenPosition);
    for (let index = 1; index < seenCount; index += 1) {
        const before = seenOrder[index - 1];
        const after = seenOrder[index];
        if (seenField[before] === seenField[after] && seenPosition[before] === seenPosition[after]) {
            refuse(`field ${hex(seenField[after])} at ${hex(seenPosition[after])} has two entries`);
        }
    }
    if (shape !== undefined) {
        if (defaultCount > 0) {
            refuse("an element has a default entry");
        }
    }
    else if (declared === undefined) {
        linkedDefaults(scratch);
    }
    else if (declared.update) {
        if (defaultCount > 0) {
            refuse("an update record has a default entry");
        }
    }
    else {
        if (declared.linked) {
            linkedDefaults(scratch);
        }
        // Each field has at most one default entry, so the entries can be found by field.
        const byField = scratch.seenOrder;
        for (let index = 0; index < defaultCount; index += 1) {
            byField[index] = index;
        }
        sortBy(byField, defaultCount, defaultField, undefined);
        let expected = 0;
        const defaulted = declared.defaulted;
        for (let index = 0; index < defaulted.length; index += 1) {
            const field = defaulted[index];
            if (holds(plain, plainCount, field)) {
                continue;
            }
            expected += 1;
            let low = 0;
            let high = defaultCount;
            while (low < high) {
                const middle = (low + high) >>> 1;
                if (defaultField[byField[middle]] < field) {
                    low = middle + 1;
                }
                else {
                    high = middle;
                }
            }
            const found = low < defaultCount ? byField[low] : -1;
            if (found === -1 || defaultField[found] !== field) {
                refuse(`defaulted field ${field} is left out with 0 default entries`);
            }
            const facts = declared.fields[field];
            if (!declared.linked && !(facts.default === FieldDefault.Local && facts.defaultNode === defaultNode[found])) {
                refuse(`the default entry of field ${field} is not its declared default`);
            }
        }
        if (defaultCount !== expected) {
            refuse("a default entry names a field that is set or has no default");
        }
    }
}
/** A linked declaration's defaults are default holes with node `none`: its own module resolves them. */
function linkedDefaults(scratch) {
    for (let index = 0; index < scratch.defaultCount; index += 1) {
        if (scratch.defaultFlags[index] === -1 || scratch.defaultNode[index] !== NONE) {
            refuse("a linked declaration's default is not a default hole with node none");
        }
    }
}
/**
 * A static entry's node is a `bool`, `string` or `number` literal, an empty `array`, or a
 * `unionCase` of a constant case. An empty `array` yields no item, so it is never positioned.
 * `entry` is the static entry, for the message.
 */
function validateStaticNode(context, entry, index, positioned) {
    switch (context.kind(index)) {
        case nodeKinds.bool:
        case nodeKinds.string:
        case nodeKinds.number:
            return;
        case nodeKinds.array:
            if (context.cell(index, 1) !== 0) {
                break;
            }
            if (positioned) {
                refuse(`static entry ${entry}: node ${index} is an empty array, which yields no item, at a content position`);
            }
            return;
        case nodeKinds.unionCase:
            if (context.class(index) === CONSTRUCTION) {
                refuse(`static entry ${entry}: node ${index} is a union case that is not constant`);
            }
            return;
        default:
            break;
    }
    refuse(`static entry ${entry}: node ${index} is not a literal`);
}
