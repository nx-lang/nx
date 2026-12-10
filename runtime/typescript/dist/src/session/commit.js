/**
 * The commit of a call: one walk of the op log that numbers what the ops use, makes the encoder's
 * checks and, on the byte path, writes the batch, as the Rust session's `encode.rs` does
 * (add-typescript-session D4).
 *
 * <para>The engine writes symbolic ops as it creates nodes, since an element type gains fields
 * while values are typed and a type entry must list every field the batch uses. The commit walks
 * the ops once, in order, and gives stream types, templates and handler tokens their ids at first
 * use, nested values included, through the journaled tables, so a call that fails later takes
 * them back. It refuses what the wire cannot carry with `nx-ir-templates`, for every sink, so
 * every sink fails the same calls. A session with no sink also numbers strings, lists the strings
 * no live value holds any more as freed, and writes the bytes with
 * `@nx-lang/value-stream`'s writer. The commit charges no fuel.</para>
 */
import { encodeBatch } from "@nx-lang/value-stream";
import { fail } from "../image.js";
import { DECLARED_ANY, writesAsInt } from "./schema.js";
export const SV_ABSENT = { tag: "absent" };
export const SV_EMPTY = { tag: "empty" };
/** The name of the entry of an open record that holds the record's type name. */
export const TYPE_ENTRY = "$type";
const unencodable = (message) => fail("nx-ir-templates", message);
/** Orders two names by their code points, which is the order of their UTF-8 bytes. */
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
/** A number as an op writes it at a position whose declared item type is `hint`. */
export function numberValue(value, hint) {
    return writesAsInt(value, hint) ? { tag: "int", value: BigInt(value) } : { tag: "float", value };
}
/** The stream templates a checking walk found encodable, by the schema it checked them against. */
const checked = new WeakMap();
/** A static entry's value typed against the schema, as an op's value is. */
export function typeStatic(schema, value, hint) {
    switch (value.tag) {
        case "bool":
            return value;
        case "int":
            return value;
        case "float":
            return numberValue(value.value, hint);
        case "string": {
            const found = schema.resolveCase(value.value, hint);
            return found === undefined ? value : { tag: "case", type: found[0], index: found[1] };
        }
        case "array":
            return value.items.length === 0 ? SV_EMPTY : { tag: "list", items: value.items.map((item) => typeStatic(schema, item, hint)) };
        case "record": {
            const key = schema.resolveType(value.typeName, hint);
            if (key === undefined) {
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
                if (index === undefined) {
                    return unencodable(`${type.name} has no field ${name}`);
                }
                return [index, typeStatic(schema, held, type.fields[index].declared)];
            });
            fields.sort((left, right) => left[0] - right[0]);
            return { tag: "record", type: key, fields };
        }
    }
}
/** Calls `visit` with every string a value holds, in the order a batch writes them. */
export function eachString(value, visit) {
    switch (value.tag) {
        case "string":
            visit(value.value);
            return;
        case "function":
            visit(value.module);
            visit(value.name);
            return;
        case "list":
            for (const item of value.items) {
                eachString(item, visit);
            }
            return;
        case "record":
            for (const [, held] of value.fields) {
                eachString(held, visit);
            }
            return;
        case "open":
            for (const [name, held] of value.entries) {
                visit(name);
                eachString(held, visit);
            }
            return;
        default:
            return;
    }
}
const NO_TOKENS = new Map();
const NO_DEFS = [];
class Walk {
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
    #inProgress = new Set();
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
        if (sent !== undefined) {
            return sent;
        }
        const type = this.schema.get(key);
        if (this.#inProgress.has(key)) {
            return unencodable(`type ${type.name} names itself through its union or an action type`);
        }
        this.#inProgress.add(key);
        if (type.union !== undefined) {
            this.type(type.union);
        }
        for (const field of type.fields) {
            if (field.action !== undefined) {
                this.type(field.action);
            }
        }
        const id = this.sent.addType(key);
        const named = (other) => this.sent.typeId(other) ?? unencodable(`type ${this.schema.get(other).name} is named before it was sent`);
        const union = type.union === undefined ? null : named(type.union);
        if (this.bytes) {
            const module = type.module === undefined ? null : this.string(type.module, true);
            const name = this.string(type.name, true);
            const fields = type.fields.map((field) => ({
                name: this.string(field.name, true),
                valueKind: field.valueKind,
                occurrence: field.occurrence,
                flags: field.content ? 1 : 0,
                actionType: field.action === undefined ? null : named(field.action),
            }));
            const cases = type.cases.map((entry) => this.string(entry, true));
            this.types.push({ id, kind: type.kind, flags: type.update ? 1 : 0, module, name, ns: type.ns, union, case: type.case ?? null, fields, cases });
        }
        else {
            // The entry's strings are sent, and pinned, as the byte path's are, in its order.
            if (type.module !== undefined) {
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
                    id, kind: type.kind, flags: type.update ? 1 : 0, module: type.module ?? null, name: type.name, ns: type.ns, union,
                    case: type.case ?? null,
                    fields: type.fields.map((field) => ({
                        name: field.name, valueKind: field.valueKind, occurrence: field.occurrence, flags: field.content ? 1 : 0,
                        actionType: field.action === undefined ? null : named(field.action),
                    })),
                    cases: type.cases,
                },
            });
        }
        this.#inProgress.delete(key);
        return id;
    }
    handler(handle) {
        const token = this.sent.sendHandler(handle);
        (this.tokens ??= new Map()).set(handle, token);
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
        if (sent !== undefined) {
            return sent;
        }
        const outer = this.#pinning;
        this.#pinning = true;
        let id;
        try {
            if (this.bytes) {
                const tnodes = template.tnodes.map((tnode) => {
                    const type = this.type(tnode.type);
                    const statics = tnode.statics.map(([field, position, value]) => ({
                        field,
                        position: position ?? null,
                        value: this.value(typeStatic(this.schema, value, this.schema.get(tnode.type).fields[field]?.declared ?? DECLARED_ANY)),
                    }));
                    return {
                        type, addressable: tnode.addressable, parent: tnode.parent ?? null, field: tnode.field ?? null,
                        position: tnode.position ?? null, statics,
                    };
                });
                const holes = template.holes.map((hole) => ({ tnode: hole.tnode, field: hole.field, position: hole.position ?? null, kind: hole.kind }));
                id = this.sent.addTemplate(key);
                this.templates.push({ id, tnodes, holes });
            }
            else if (!this.defining) {
                // Checked alone: each node's type, then its statics typed as an op's values are. What the
                // check finds depends on the template and the schema alone, and a schema's types are not
                // changed once they are there, so a template that passed is not checked again.
                let passed = checked.get(this.schema);
                if (passed === undefined) {
                    passed = new WeakSet();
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
            }
            else {
                const tnodes = template.tnodes.map((tnode) => {
                    const type = this.type(tnode.type);
                    const statics = tnode.statics.map(([field, position, value]) => {
                        const typed = typeStatic(this.schema, value, this.schema.get(tnode.type).fields[field]?.declared ?? DECLARED_ANY);
                        this.number(typed);
                        return { field, position: position ?? null, value: typed };
                    });
                    return {
                        type, addressable: tnode.addressable, parent: tnode.parent ?? null, field: tnode.field ?? null,
                        position: tnode.position ?? null, statics,
                    };
                });
                const holes = template.holes.map((hole) => ({ tnode: hole.tnode, field: hole.field, position: hole.position ?? null, kind: hole.kind }));
                id = this.sent.addTemplate(key);
                (this.defs ??= []).push({ at: this.at, template: { id, tnodes, holes } });
            }
        }
        finally {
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
                    op: "listSplice", node: op.node, field: op.field, position: op.position, remove: op.remove,
                    values: op.values.map((value) => this.value(value)),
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
}
/**
 * Commits the ops of a call. With `bytes` it writes them as one producer batch, with the strings,
 * types and templates the ops use, each numbered in order of first use, and the strings no live
 * value holds once the ops are applied listed as freed; the batch is `undefined` when it would say
 * nothing. Without, it numbers and checks alone, and lists what it defined for a sink; the strings
 * are numbered, counted and freed all the same, so `says` is what the byte path's would be.
 * Without `bytes`, `defining` says whether it lists what it defined, which a sink told of each
 * type and template needs. A render's commit takes neither: its value sink reads the schema
 * itself and nothing receives an id, so the walk only checks, numbering types and handler tokens
 * and no string, and fails where the other paths fail.
 *
 * <para>Every table write goes through `sent`'s journal, so the caller undoes a commit that
 * throws, or one whose batch it refuses, by undoing the journal.</para>
 */
export function commit(schema, sent, ops, header, bytes, defining = !bytes) {
    const walk = new Walk(schema, sent, bytes, defining);
    if (!bytes) {
        for (let at = 0; at < ops.length; at += 1) {
            walk.at = at;
            walk.numberOp(ops[at]);
        }
        // The strings are counted and freed as the byte path's are: a call whose batch would hold
        // only string frees takes a sequence number here too.
        const unheld = sent.freeStrings();
        // No op of a later call names a handle this one released.
        sent.freeReleased();
        const says = header.reset || ops.length > 0 || unheld.length > 0;
        return { batch: undefined, says, defs: walk.defs ?? NO_DEFS, tokens: walk.tokens ?? NO_TOKENS };
    }
    const firstId = sent.nextString;
    const encoded = new Array(ops.length);
    for (let at = 0; at < ops.length; at += 1) {
        walk.at = at;
        encoded[at] = walk.op(ops[at]);
    }
    // A string no value holds any more is forgotten, sent or not.
    const freed = sent.freeStrings();
    const frees = [];
    for (const id of freed) {
        const last = frees[frees.length - 1];
        if (last !== undefined && last[0] + last[1] === id) {
            last[1] += 1;
        }
        else {
            frees.push([id, 1]);
        }
    }
    sent.freeReleased();
    const tokens = walk.tokens ?? NO_TOKENS;
    if (!header.reset && encoded.length === 0 && walk.strings.length === 0 && walk.types.length === 0 && walk.templates.length === 0
        && frees.length === 0) {
        return { batch: undefined, says: false, defs: NO_DEFS, tokens };
    }
    const batch = {
        header: { reset: header.reset, direction: 0, epoch: header.epoch, sequence: header.sequence },
        strings: { firstId, strings: walk.strings },
        types: walk.types,
        templates: walk.templates,
        ops: encoded,
        frees,
    };
    return { batch: encodeBatch(batch), says: true, defs: NO_DEFS, tokens };
}
