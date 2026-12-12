/**
 * The image reader: validates an NX IR image's sections, offsets and indices, reads its tables in
 * place and prepares a module from it.
 */
import { nxStandardColorArities, nxStandardColorNames } from "./color.js";
import { nxStandardMathArities, nxStandardMathNames } from "./math.js";
import { readTemplatesSection, validateTemplates } from "./templates.js";
export const NX_IR_SCHEMA_VERSION = 6;
export const NX_IR_RUNTIME_ABI = "nx-ir-runtime-v2";
export const NX_IR_REQUIRED_FEATURE_CONDITIONAL_PROPERTIES_V1 = "conditional-properties-v1";
export const NX_IR_REQUIRED_FEATURE_STANDARD_MATH_V1 = "standard-math-v1";
export const NX_IR_REQUIRED_FEATURE_UPDATE_RECORDS_V1 = "update-records-v1";
export const NX_IR_REQUIRED_FEATURE_PROPERTY_UNIONS_V1 = "property-unions-v1";
export const NX_IR_REQUIRED_FEATURE_UPDATE_INTRINSICS_V1 = "update-intrinsics-v1";
export const NX_IR_REQUIRED_FEATURE_ACTION_HANDLERS_V1 = "action-handlers-v1";
/** Function types, function references as values, and calls of function-typed values by name. */
export const NX_IR_REQUIRED_FEATURE_FUNCTION_VALUES_V1 = "function-values-v1";
/** The function reference type, `<function ... />: R`: the `anyFunction` type kind. */
export const NX_IR_REQUIRED_FEATURE_FUNCTION_REFERENCE_TYPE_V1 = "function-reference-type-v1";
/** Iteration over a range: the `forRange` node. Building a range needs no feature. */
export const NX_IR_REQUIRED_FEATURE_RANGES_V1 = "ranges-v1";
/**
 * A loop's key: the trailing node of a `for` or `forRange`. This runtime validates the key and walks
 * it as a child, and evaluates a loop only for its value, which the key does not change.
 */
export const NX_IR_REQUIRED_FEATURE_KEYS_V1 = "keys-v1";
/**
 * The presence operators — `exists`, `optionalMember` and `coalesce` nodes — and the `{}` match
 * pattern. A `seq` type alone needs no feature: it is a type kind, not a node.
 */
export const NX_IR_REQUIRED_FEATURE_OCCURRENCE_V1 = "occurrence-v1";
/**
 * Value constraints: the `constrained` type kind, the `check` node and the `interval` pattern.
 */
export const NX_IR_REQUIRED_FEATURE_CONSTRAINTS_V1 = "constraints-v1";
/**
 * Environment values: the `environment` and `provides` declaration kinds and the `envRead`,
 * `envProvide` and `envUpdate` nodes.
 */
export const NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V1 = "environment-v1";
/**
 * Environment formulas: an override flagged as a formula, a bundle override in an `envProvide`,
 * and an `envUpdate` with a base.
 */
export const NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V2 = "environment-v2";
/**
 * Action handlers that read the environment: a handler node with the environment flag, which
 * captures the overrides of the provides around it.
 */
export const NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V3 = "environment-v3";
/**
 * Markup formulas: the `envContent` node, markup captured where it is written and run where its
 * value is placed.
 */
export const NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V4 = "environment-v4";
/**
 * A record declaration's key fields: a trailing list of field indexes, the type's key clause. This
 * runtime validates the list and keys nothing by it.
 */
export const NX_IR_REQUIRED_FEATURE_RECORD_KEYS_V1 = "record-keys-v1";
/**
 * Template marks: a value or items hole's `extra` cell may set the *scalar* and *alias* marks of
 * `ir-templates`. This runtime checks them and gives them no effect.
 */
export const NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1 = "template-marks-v1";
/** The cell of a `for` or `forRange` entry that holds its key, when it has one. */
const FOR_KEY_CELL = 7;
/** The bit a flagged list's count cell sets when each element is followed by a flag cell. */
export const NX_IR_FLAGGED = 0x8000_0000;
const knownFeatures = new Set([
    "standard-color-v2",
    NX_IR_REQUIRED_FEATURE_CONDITIONAL_PROPERTIES_V1,
    NX_IR_REQUIRED_FEATURE_STANDARD_MATH_V1,
    NX_IR_REQUIRED_FEATURE_UPDATE_RECORDS_V1,
    NX_IR_REQUIRED_FEATURE_PROPERTY_UNIONS_V1,
    NX_IR_REQUIRED_FEATURE_UPDATE_INTRINSICS_V1,
    NX_IR_REQUIRED_FEATURE_ACTION_HANDLERS_V1,
    NX_IR_REQUIRED_FEATURE_FUNCTION_VALUES_V1,
    NX_IR_REQUIRED_FEATURE_FUNCTION_REFERENCE_TYPE_V1,
    NX_IR_REQUIRED_FEATURE_RANGES_V1,
    NX_IR_REQUIRED_FEATURE_KEYS_V1,
    NX_IR_REQUIRED_FEATURE_OCCURRENCE_V1,
    NX_IR_REQUIRED_FEATURE_CONSTRAINTS_V1,
    NX_IR_REQUIRED_FEATURE_RECORD_KEYS_V1,
    NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V1,
    NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V2,
    NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V3,
    NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V4,
    NX_IR_REQUIRED_FEATURE_TEMPLATE_MARKS_V1,
]);
// ------------------------------------------------------------------------------------------------
// The image as the compiler writes it
// ------------------------------------------------------------------------------------------------
/** The cell value that spells an absent optional operand. */
export const NX_IR_NONE = 0xffffffff;
/** `NXIR`, read as a little-endian 32-bit integer. */
const magic = 0x5249584e;
const headerLength = 16;
const directoryEntryLength = 12;
const sectionKinds = {
    strings: 0,
    module: 1,
    types: 2,
    constants: 3,
    nodes: 4,
    declarations: 5,
    debug: 6,
    /** The templates section (`ir-templates`), which describes the node table's constructions. */
    templates: 7,
};
const tableSections = {
    types: sectionKinds.types,
    constants: sectionKinds.constants,
    nodes: sectionKinds.nodes,
    declarations: sectionKinds.declarations,
};
const decoder = new TextDecoder();
/**
 * An opened image. The tables are typed-array views over the bytes the host handed in; a string is
 * decoded the first time it is named and remembered.
 *
 * <para>`open` establishes that every section, offset array and string range lies inside the image
 * and that the string blob is UTF-8. The table entries are checked against their layouts by the
 * reader that prepares the module; after that, every index an entry holds is in range.</para>
 */
export class NxIrImage {
    schemaVersion;
    runtimeAbi;
    requiredFeatures;
    /** Slot `0` is the image's own module. */
    modules;
    functionEntrypoints;
    componentEntrypoints;
    #stringOffsets;
    #stringBytes;
    #strings;
    #tables;
    /** The views {@link entry} made, by table and index. */
    #views = {};
    #declarationSpans;
    #nodeSpans;
    #sourceBytes;
    #templates;
    #source;
    constructor(schemaVersion, strings, module, tables, debug, templates) {
        this.schemaVersion = schemaVersion;
        this.#stringOffsets = strings.offsets;
        this.#stringBytes = strings.bytes;
        this.#strings = new Array(strings.offsets.length - 1);
        this.runtimeAbi = module.runtimeAbi;
        this.requiredFeatures = module.requiredFeatures;
        this.modules = module.modules;
        this.functionEntrypoints = module.functionEntrypoints;
        this.componentEntrypoints = module.componentEntrypoints;
        this.#tables = tables;
        this.#declarationSpans = debug?.declarationSpans;
        this.#nodeSpans = debug?.nodeSpans;
        this.#sourceBytes = debug?.sourceBytes;
        this.#templates = templates;
    }
    /**
     * Opens an image, reporting what is wrong with it as diagnostics. A view whose byte offset is
     * not a multiple of four is copied first, since the tables are read as 32-bit cells.
     */
    static open(input, diagnostics) {
        const bytes = alignedBytes(input);
        const fail = (message) => {
            diagnostics.push(diagnostic("nx-ir-malformed", `NX IR image is malformed: ${message}.`));
            return undefined;
        };
        if (bytes.byteLength < headerLength) {
            if (bytes.byteLength < 4 || cellAt(bytes, 0) !== magic) {
                diagnostics.push(diagnostic("nx-ir-format", "The input is not an NX IR image."));
                return undefined;
            }
            return fail("the header is cut short");
        }
        if (cellAt(bytes, 0) !== magic) {
            diagnostics.push(diagnostic("nx-ir-format", "The input is not an NX IR image."));
            return undefined;
        }
        const schemaVersion = cellAt(bytes, 4);
        if (schemaVersion !== NX_IR_SCHEMA_VERSION) {
            diagnostics.push(diagnostic("nx-ir-schema-version", `NX IR schema version ${schemaVersion} is not supported; this runtime reads schema version ${NX_IR_SCHEMA_VERSION}.`));
            return undefined;
        }
        const total = cellAt(bytes, 8);
        if (total !== bytes.byteLength) {
            return fail(`the header says the image is ${total} bytes but ${bytes.byteLength} were given`);
        }
        const directoryCount = cellAt(bytes, 12);
        const directoryEnd = headerLength + directoryCount * directoryEntryLength;
        if (directoryEnd > bytes.byteLength) {
            return fail(`the directory of ${directoryCount} entries does not fit the image`);
        }
        const sections = new Map();
        for (let entry = 0; entry < directoryCount; entry += 1) {
            const at = headerLength + entry * directoryEntryLength;
            const kind = cellAt(bytes, at);
            const offset = cellAt(bytes, at + 4);
            const length = cellAt(bytes, at + 8);
            if (offset % 4 !== 0 || length % 4 !== 0) {
                return fail(`section ${kind} is not four-byte aligned`);
            }
            if (offset < directoryEnd || offset + length > bytes.byteLength) {
                return fail(`section ${kind} lies outside the image`);
            }
            if (kind > sectionKinds.templates) {
                // A kind this reader does not know: skipped, so a section can be added without a schema
                // change.
                continue;
            }
            if (sections.has(kind)) {
                return fail(`section ${kind} is listed twice`);
            }
            sections.set(kind, bytes.subarray(offset, offset + length));
        }
        for (const kind of [sectionKinds.strings, sectionKinds.module, ...Object.values(tableSections)]) {
            if (!sections.has(kind)) {
                return fail(`section ${kind} is missing`);
            }
        }
        const strings = readStrings(sections.get(sectionKinds.strings), fail);
        if (strings === undefined) {
            return undefined;
        }
        const stringCount = strings.offsets.length - 1;
        const tables = {};
        for (const table of Object.keys(tableSections)) {
            const cells = readTable(sections.get(tableSections[table]), table, fail);
            if (cells === undefined) {
                return undefined;
            }
            tables[table] = cells;
        }
        const module = readModule(sections.get(sectionKinds.module), stringCount, tables.declarations.count, fail);
        if (module === undefined) {
            return undefined;
        }
        const stringAt = (index) => {
            const start = strings.offsets[index];
            return decoder.decode(strings.bytes.subarray(start, strings.offsets[index + 1]));
        };
        const debugSection = sections.get(sectionKinds.debug);
        const debug = debugSection === undefined
            ? undefined
            : readDebug(debugSection, tables.declarations.count, tables.nodes.count, fail);
        if (debugSection !== undefined && debug === undefined) {
            return undefined;
        }
        const templatesSection = sections.get(sectionKinds.templates);
        const templates = templatesSection === undefined ? undefined : readTemplatesSection(cellsOf(templatesSection));
        if (typeof templates === "string") {
            diagnostics.push(templatesDiagnostic(templates));
            return undefined;
        }
        return new NxIrImage(schemaVersion, strings, {
            runtimeAbi: stringAt(module.runtimeAbi),
            requiredFeatures: Array.from(module.features, stringAt),
            modules: Array.from({ length: module.modules.length / 4 }, (_, slot) => ({
                identity: stringAt(module.modules[slot * 4]),
                version: stringAt(module.modules[slot * 4 + 1]),
                fingerprint: (BigInt(module.modules[slot * 4 + 2]) |
                    (BigInt(module.modules[slot * 4 + 3]) << 32n)).toString(),
            })),
            functionEntrypoints: module.functionEntrypoints,
            componentEntrypoints: module.componentEntrypoints,
        }, tables, debug, templates);
    }
    /** The number of strings in the string table. */
    get stringCount() {
        return this.#strings.length;
    }
    /** String `index`, decoded on first use. The index must be inside the table. */
    string(index) {
        let value = this.#strings[index];
        if (value === undefined) {
            const start = this.#stringOffsets[index];
            value = decoder.decode(this.#stringBytes.subarray(start, this.#stringOffsets[index + 1]));
            this.#strings[index] = value;
        }
        return value;
    }
    /**
     * The string table as the image holds it, for the runtime's own readers: string `index` is the
     * bytes of `bytes` from `offsets[index]` to `offsets[index + 1]`, in UTF-8.
     */
    get stringTable() {
        return { offsets: this.#stringOffsets, bytes: this.#stringBytes };
    }
    /** The number of entries in `table`. */
    entryCount(table) {
        return this.#tables[table].count;
    }
    /** Entry `index` of `table`, kind cell first, as a view over the pool. The index must be inside the table. */
    entry(table, index) {
        const { offsets, pool, count } = this.#tables[table];
        if (!(index >= 0 && index < count)) {
            return pool.subarray(offsets[index], offsets[index + 1]);
        }
        // A view is made once for an entry and kept: the evaluator reads an entry at every visit of
        // its node, and a typed-array view is an allocation each time it is made.
        const views = (this.#views[table] ??= new Array(count));
        return (views[index] ??= pool.subarray(offsets[index], offsets[index + 1]));
    }
    /**
     * The offsets and the pool of `table`, for the runtime's own readers of it: entry `index` is the
     * cells of the pool from `offsets[index]` to `offsets[index + 1]`.
     */
    cells(table) {
        return this.#tables[table];
    }
    /** Whether the image carries the templates section. */
    get hasTemplates() {
        return this.#templates !== undefined;
    }
    /**
     * The templates section's two tables, for the runtime's own reader of them; `undefined` without
     * the section. Preparing the module checks every entry.
     */
    get templatesSection() {
        return this.#templates;
    }
    /** The number of templates, or `0` without the section. */
    get templateCount() {
        return this.#templates?.templates.count ?? 0;
    }
    /**
     * Template `index`, its cells read in place: `declaration, case, handler, root`, then the
     * counted lists of template nodes (nine cells each), static entries (three), holes (six) and
     * spread field lists. `undefined` past the table's end or without the section.
     */
    template(index) {
        const table = this.#templates?.templates;
        if (table === undefined || index >= table.count) {
            return undefined;
        }
        return table.pool.subarray(table.offsets[index], table.offsets[index + 1]);
    }
    /**
     * The template whose root is node `root`, found by binary search over the templates, which are
     * sorted by root.
     */
    templateForRoot(root) {
        const table = this.#templates?.templates;
        if (table === undefined) {
            return undefined;
        }
        let low = 0;
        let high = table.count;
        while (low < high) {
            const middle = (low + high) >>> 1;
            const at = table.pool[table.offsets[middle] + 3];
            if (at === undefined) {
                return undefined;
            }
            if (at === root) {
                return middle;
            }
            if (at < root) {
                low = middle + 1;
            }
            else {
                high = middle;
            }
        }
        return undefined;
    }
    /** Whether the image carries its debug section. */
    get hasDebug() {
        return this.#sourceBytes !== undefined;
    }
    /** The module's source text, when the debug section is present. */
    get source() {
        if (this.#source === undefined && this.#sourceBytes !== undefined) {
            this.#source = decoder.decode(this.#sourceBytes);
        }
        return this.#source;
    }
    /** The byte span of declaration `index` in the source, when the debug section records one. */
    declarationSpan(index) {
        return spanAt(this.#declarationSpans, index);
    }
    /** The byte span of node `index` in the source, when the debug section records one. */
    nodeSpan(index) {
        return spanAt(this.#nodeSpans, index);
    }
}
/** The diagnostic of a templates section that does not describe the node table as the format requires. */
function templatesDiagnostic(message) {
    return diagnostic("nx-ir-templates", `NX IR image's templates section is malformed: ${message}.`);
}
function alignedBytes(input) {
    if (input instanceof ArrayBuffer) {
        return new Uint8Array(input);
    }
    if (input.byteOffset % 4 === 0) {
        return input;
    }
    return input.slice();
}
function cellAt(bytes, offset) {
    return (bytes[offset] | (bytes[offset + 1] << 8) | (bytes[offset + 2] << 16) | (bytes[offset + 3] << 24)) >>> 0;
}
function cellsOf(bytes, start = 0, end = bytes.byteLength) {
    return new Uint32Array(bytes.buffer, bytes.byteOffset + start, (end - start) / 4);
}
function spanAt(spans, index) {
    if (spans === undefined) {
        return undefined;
    }
    const start = spans[index * 2];
    const end = spans[index * 2 + 1];
    if (start === undefined || end === undefined || start === NX_IR_NONE || end === NX_IR_NONE) {
        return undefined;
    }
    return [start, end];
}
/** Reads `count` and the `count + 1` offsets heading an offset-array section, and returns the cells after them. */
function readOffsets(bytes, what, fail) {
    if (bytes.byteLength < 4) {
        return fail(`the ${what} section is empty`);
    }
    const count = cellAt(bytes, 0);
    const restStart = 4 + (count + 1) * 4;
    if (restStart > bytes.byteLength) {
        return fail(`the ${what} offsets do not fit their section`);
    }
    const offsets = cellsOf(bytes, 4, restStart);
    if (offsets[0] !== 0) {
        return fail(`the ${what} offsets do not start at zero`);
    }
    for (let index = 1; index < offsets.length; index += 1) {
        if (offsets[index] < offsets[index - 1]) {
            return fail(`the ${what} offsets decrease`);
        }
    }
    return { offsets, restStart };
}
function readStrings(bytes, fail) {
    const head = readOffsets(bytes, "string", fail);
    if (head === undefined) {
        return undefined;
    }
    const blobLength = head.offsets[head.offsets.length - 1];
    const padded = Math.ceil(blobLength / 4) * 4;
    if (head.restStart + padded !== bytes.byteLength) {
        return fail(`the string blob is ${blobLength} bytes but its section leaves ${bytes.byteLength - head.restStart} for it`);
    }
    const blob = bytes.subarray(head.restStart, head.restStart + blobLength);
    try {
        new TextDecoder("utf-8", { fatal: true }).decode(blob);
    }
    catch {
        return fail("the string blob is not UTF-8");
    }
    for (const offset of head.offsets) {
        // A continuation byte is 0b10xxxxxx; an offset on one is inside a character.
        if (offset < blobLength && (blob[offset] & 0xc0) === 0x80) {
            return fail(`string offset ${offset} is inside a character`);
        }
    }
    return { offsets: head.offsets, bytes: blob };
}
function readTable(bytes, table, fail) {
    const head = readOffsets(bytes, table, fail);
    if (head === undefined) {
        return undefined;
    }
    const pool = cellsOf(bytes, head.restStart);
    const end = head.offsets[head.offsets.length - 1];
    if (end !== pool.length) {
        return fail(`the ${table} pool is ${pool.length} cells but its offsets end at ${end}`);
    }
    return { count: head.offsets.length - 1, offsets: head.offsets, pool };
}
function readModule(bytes, stringCount, declarationCount, fail) {
    const cells = cellsOf(bytes);
    let position = 0;
    const next = () => cells[position++];
    const check = (what, index, count) => {
        if (index === undefined || index >= count) {
            fail(`${what} index ${String(index)} is out of range (the table has ${count})`);
            return false;
        }
        return true;
    };
    const list = (what, count) => {
        const length = next();
        if (length === undefined || position + length > cells.length) {
            return fail(`the ${what} list does not fit the module section`);
        }
        const items = cells.subarray(position, position + length);
        position += length;
        for (const item of items) {
            if (!check(what, item, count)) {
                return undefined;
            }
        }
        return items;
    };
    const runtimeAbi = next();
    if (!check("runtime ABI string", runtimeAbi, stringCount)) {
        return undefined;
    }
    const features = list("required feature string", stringCount);
    if (features === undefined) {
        return undefined;
    }
    const moduleCount = next();
    if (moduleCount === undefined || moduleCount === 0) {
        return fail("the module table is empty");
    }
    if (position + moduleCount * 4 > cells.length) {
        return fail("the module table does not fit the module section");
    }
    const modules = cells.subarray(position, position + moduleCount * 4);
    position += moduleCount * 4;
    for (let slot = 0; slot < moduleCount; slot += 1) {
        if (!check("module identity string", modules[slot * 4], stringCount) ||
            !check("module version string", modules[slot * 4 + 1], stringCount)) {
            return undefined;
        }
    }
    const functionEntrypoints = list("function entrypoint declaration", declarationCount);
    const componentEntrypoints = functionEntrypoints === undefined ? undefined : list("component entrypoint declaration", declarationCount);
    if (functionEntrypoints === undefined || componentEntrypoints === undefined) {
        return undefined;
    }
    if (position !== cells.length) {
        return fail("the module section has cells after the entrypoints");
    }
    return { runtimeAbi: runtimeAbi, features, modules, functionEntrypoints, componentEntrypoints };
}
function readDebug(bytes, declarationCount, nodeCount, fail) {
    const cells = cellsOf(bytes);
    let position = 0;
    const spans = (what, expected) => {
        const count = cells[position++];
        if (count !== expected) {
            return fail(`the debug section has ${String(count)} ${what} spans for ${expected} ${what}s`);
        }
        if (position + count * 2 > cells.length) {
            return fail(`the ${what} spans do not fit the debug section`);
        }
        const items = cells.subarray(position, position + count * 2);
        position += count * 2;
        return items;
    };
    const declarationSpans = spans("declaration", declarationCount);
    const nodeSpans = declarationSpans === undefined ? undefined : spans("node", nodeCount);
    if (declarationSpans === undefined || nodeSpans === undefined) {
        return undefined;
    }
    const sourceLength = cells[position++];
    const sourceStart = position * 4;
    if (sourceLength === undefined || sourceStart + Math.ceil(sourceLength / 4) * 4 !== bytes.byteLength) {
        return fail("the source does not fit the debug section");
    }
    const sourceBytes = bytes.subarray(sourceStart, sourceStart + sourceLength);
    try {
        new TextDecoder("utf-8", { fatal: true }).decode(sourceBytes);
    }
    catch {
        return fail("the source is not UTF-8");
    }
    return { declarationSpans, nodeSpans, sourceBytes };
}
/**
 * The kind numbers of schema 5, as `docs/nx-ir-format.md` assigns them. Kind `0`, the `null`
 * node, was retired with schema 5: the language has no null value, so a reader reports the kind
 * as malformed rather than evaluating it.
 */
export const nodeKinds = {
    bool: 1,
    string: 2,
    number: 3,
    slot: 4,
    reference: 5,
    binary: 6,
    unary: 7,
    call: 8,
    intrinsic: 9,
    standardMath: 26,
    standardColor: 27,
    if: 10,
    ifIs: 11,
    array: 12,
    for: 13,
    member: 14,
    record: 15,
    unionCase: 16,
    element: 17,
    component: 18,
    actionHandler: 19,
    text: 20,
    namedCall: 21,
    forRange: 22,
    /** `x?`: `[23, operand]`, true when the operand holds at least one item. */
    exists: 23,
    /** `x?.m`: `[24, receiver, str]`, the empty value when the receiver is empty and `x.m` otherwise. */
    optionalMember: 24,
    /** `x ?? y`: `[25, left, right]`, the left operand when it holds an item and the right one otherwise. */
    coalesce: 25,
    /** `[28, operand, type, site]`: the operand's value once every item of it lies in the type's interval. */
    check: 28,
    /** `[29, type]`: a pattern-list entry that matches a scrutinee in the type's interval. */
    interval: 29,
    /** `env.name`: `[30, ref]`, the environment value the reference names at the read. */
    envRead: 30,
    /** `provide overrides { body }`: `[31, overrides, body]`. */
    envProvide: 31,
    /** `<env.Update … />`: `[32, overrides, base?]`, the base's entries and the overrides as one bundle value. */
    envUpdate: 32,
    /** A markup formula: `[33, body]`, the `element` or `component` body run where its value is placed. */
    envContent: 33,
};
/** The primitive types a `text` node can name: the ones with a canonical text form. */
const textTypes = ["int", "int32", "int64", "float32", "float64", "boolean"];
/**
 * The type kinds. `2` (`array`) and `3` (`nullable`) were retired with schema 5, replaced by
 * `seq`, and stay assigned so no later kind reuses them; a reader reports either as malformed.
 */
export const typeKinds = { primitive: 0, nominal: 1, function: 4, seq: 5, anyFunction: 6, constrained: 7 };
/** The bits of a `constrained` type's flags cell: the low end is excluded; the high end is. */
const constrainedFlags = { lowExclusive: 1, highExclusive: 2 };
/** The primitive types a `constrained` type may narrow. */
const numericTypes = ["int", "int32", "int64", "float32", "float64"];
/**
 * The bits of a `seq` type's occurrence cell: whether the type admits no value and whether it
 * admits more than one. `?` is `1`, `+` is `2` and `*` is `3`; exactly one is never a `seq`.
 */
export const occurrenceFlags = { empty: 1, many: 2 };
/** The bits of a function type parameter's flags cell: takes body content; is optional (`p?:T`). */
const functionParamFlags = { content: 1, optional: 2 };
/**
 * The bits of a function declaration's result flags: the result type, declared or inferred, is a
 * standalone `T?`, so an entry call returns an empty result to the host as `null`.
 */
const functionResultFlags = { optional: 1 };
export const constantKinds = { int: 0, bigint: 1, float: 2 };
export const declarationKinds = {
    function: 0,
    value: 1,
    record: 2,
    component: 3,
    union: 4,
    typeAlias: 5,
    /** `env.name`: `[6, name, default, type]`. */
    environment: 6,
    /** The entry module's top-level provides: `[7, "$provides", provides]`. */
    provides: 7,
};
export const binaryOperators = [
    "add",
    "sub",
    "mul",
    "div",
    "idiv",
    "mod",
    "imod",
    "concat",
    "eq",
    "ne",
    "lt",
    "le",
    "gt",
    "ge",
    "and",
    "or",
    "fadd32",
    "fsub32",
    "fmul32",
    "fdiv32",
];
export const unaryOperators = ["neg", "not"];
export const intrinsicNames = ["apply", "merge", "diff", "changed"];
const fieldFlags = { content: 1, required: 2 };
export const componentFlags = { abstract: 1, external: 2 };
export class NxIrRuntimeError extends Error {
    diagnostics;
    constructor(diagnostics) {
        super(diagnostics.map((diagnostic) => diagnostic.message).join("; "));
        this.name = "NxIrRuntimeError";
        this.diagnostics = diagnostics;
    }
}
/** Whether `value` lies in the interval. `NaN` lies in none. */
export function intervalAdmits(interval, value) {
    if (Number.isNaN(value)) {
        return false;
    }
    const { low, high } = interval;
    const above = low === undefined || (interval.lowExclusive ? value > low : value >= low);
    const below = high === undefined || (interval.highExclusive ? value < high : value <= high);
    return above && below;
}
/** A number at the interval's base: a `float32` in its shortest digits, `0.1`, not `0.10000000149011612`. */
export function intervalNumberText(interval, value) {
    return interval.float32 ? float32Text(value) : String(value);
}
/** The interval as a constraint spells it: `1..=10`, `0.0..1.0`, `>= 0`, `> 0.0 && <= 1.0`. */
export function intervalText(interval) {
    const bound = (value) => {
        if (interval.integer) {
            return String(value);
        }
        const text = intervalNumberText(interval, value);
        return /[.eNI]/.test(text) ? text : `${text}.0`;
    };
    const { low, high } = interval;
    if (low !== undefined && high !== undefined) {
        if (!interval.lowExclusive) {
            return `${bound(low)}${interval.highExclusive ? ".." : "..="}${bound(high)}`;
        }
        return `> ${bound(low)} && ${interval.highExclusive ? "<" : "<="} ${bound(high)}`;
    }
    if (low !== undefined) {
        return `${interval.lowExclusive ? ">" : ">="} ${bound(low)}`;
    }
    if (high !== undefined) {
        return `${interval.highExclusive ? "<" : "<="} ${bound(high)}`;
    }
    return "any value";
}
/** A number constant of the image, or `undefined` for any other constant. */
function numberConstant(image, index) {
    const constant = image.entry("constants", index);
    switch (constant[0]) {
        case constantKinds.int:
            return (constant[2] | 0) * 4294967296 + constant[1];
        case constantKinds.float:
            float64Cells[littleEndian ? 0 : 1] = constant[1];
            float64Cells[littleEndian ? 1 : 0] = constant[2];
            return float64View[0];
        default:
            return undefined;
    }
}
/** The interval of a `constrained` type entry, read from a validated image. */
export function constrainedInterval(image, typeIndex) {
    const entry = image.entry("types", typeIndex);
    const base = image.string(image.entry("types", entry[1])[1]);
    const end = (cell) => (cell === NX_IR_NONE ? undefined : numberConstant(image, cell));
    const low = end(entry[2]);
    const high = end(entry[3]);
    return {
        ...(low === undefined ? {} : { low }),
        ...(high === undefined ? {} : { high }),
        lowExclusive: (entry[4] & constrainedFlags.lowExclusive) !== 0,
        highExclusive: (entry[4] & constrainedFlags.highExclusive) !== 0,
        integer: base === "int" || base === "int32" || base === "int64",
        float32: base === "float32",
    };
}
/** Whether a site of this type admits the empty value: a `?` or `*` occurrence. */
export function admitsEmpty(ty) {
    return ty.kind === "seq" && ty.mayBeEmpty;
}
/** Whether a site of this type holds an array: a `+` or `*` occurrence. */
export function admitsMany(ty) {
    return ty.kind === "seq" && ty.mayBeMany;
}
/** The top type, which holds any value — a sequence included, opaquely. */
export function isObjectType(ty) {
    return ty.kind === "primitive" && ty.name === "object";
}
// ------------------------------------------------------------------------------------------------
// Preparation
// ------------------------------------------------------------------------------------------------
export function prepareNxIrModule(input) {
    const result = tryPrepareNxIrModule(input);
    if (!result.ok) {
        throw new NxIrRuntimeError(result.diagnostics);
    }
    return result.value;
}
/**
 * Opens and validates an image and indexes its module. A view whose byte offset is not a multiple
 * of four is copied first; an `ArrayBuffer` or a fresh `Uint8Array` is read in place.
 */
export function tryPrepareNxIrModule(input) {
    const diagnostics = [];
    const image = NxIrImage.open(input, diagnostics);
    if (image === undefined) {
        return { ok: false, diagnostics };
    }
    if (image.runtimeAbi !== NX_IR_RUNTIME_ABI) {
        diagnostics.push(diagnostic("nx-ir-runtime-abi", `NX IR runtime ABI '${image.runtimeAbi}' is not supported; this runtime implements '${NX_IR_RUNTIME_ABI}'.`));
    }
    for (const feature of image.requiredFeatures) {
        if (!knownFeatures.has(feature)) {
            diagnostics.push(diagnostic("nx-ir-required-feature", `Unsupported NX IR required feature '${feature}'.`));
        }
    }
    if (diagnostics.length > 0) {
        return { ok: false, diagnostics };
    }
    const reader = new TableReader(image, diagnostics);
    reader.validate();
    if (diagnostics.length > 0) {
        return { ok: false, diagnostics };
    }
    // The templates section describes the tables, so it is checked once they are known to be sound.
    const malformedTemplates = validateTemplates(image);
    if (malformedTemplates !== undefined) {
        return { ok: false, diagnostics: [templatesDiagnostic(malformedTemplates)] };
    }
    const own = image.modules[0];
    const declarations = [];
    const declarationsByName = new Map();
    const module = {
        identity: own.identity,
        version: own.version,
        fingerprint: own.fingerprint,
        artifact: image,
        declarations,
        declarationsByName,
        functionEntrypoints: new Map(),
        componentEntrypoints: new Map(),
        externalReferences: reader.externalReferences,
        nominalShapeSkeletons: new Map(),
    };
    for (let index = 0; index < image.entryCount("declarations"); index += 1) {
        const declaration = reader.declaration(index, module);
        declarations.push(declaration);
        if (declarationsByName.has(declaration.name)) {
            diagnostics.push(diagnostic("nx-ir-duplicate-declaration", `Module '${own.identity}' declares '${declaration.name}' twice.`));
        }
        declarationsByName.set(declaration.name, declaration);
    }
    for (const [slot, names] of reader.localReferences) {
        if (slot !== 0) {
            continue;
        }
        for (const name of names) {
            if (!declarationsByName.has(name)) {
                diagnostics.push(diagnostic("nx-ir-reference", `Module '${own.identity}' references its own declaration '${name}', which it does not declare.`));
            }
        }
    }
    const entrypoints = (indices, tag, target) => {
        for (const index of indices) {
            const declaration = declarations[index];
            if (declaration === undefined || declaration.kind.tag !== tag) {
                diagnostics.push(diagnostic("nx-ir-entrypoint", `${tag} entrypoint ${index} is invalid.`));
                continue;
            }
            target.set(declaration.name, declaration);
        }
    };
    entrypoints(image.functionEntrypoints, "function", module.functionEntrypoints);
    entrypoints(image.componentEntrypoints, "component", module.componentEntrypoints);
    indexNominalShapes(declarations, module.nominalShapeSkeletons);
    if (diagnostics.length > 0) {
        return { ok: false, diagnostics };
    }
    return { ok: true, value: module };
}
/**
 * Indexes every nominal shape a module declares by the `$type` its values carry.
 *
 * An abstract record is indexed too, even though nothing may be an instance of one: a value that
 * names one is a value to reject, and rejecting it by name reads better than reporting it as a type
 * the program does not have. A union contributes one entry per non-constant case, under
 * `Union.case`; a constant case is a bare string with no schema to normalize.
 */
function indexNominalShapes(declarations, target) {
    const add = (skeleton) => {
        const existing = target.get(skeleton.discriminator);
        if (existing === undefined) {
            target.set(skeleton.discriminator, [skeleton]);
        }
        else {
            existing.push(skeleton);
        }
    };
    for (const declaration of declarations) {
        const kind = declaration.kind;
        if (kind.tag === "record") {
            add({
                discriminator: declaration.name,
                declarationName: declaration.name,
                fields: kind.fields,
                bases: kind.bases,
                isAbstract: kind.isAbstract,
            });
        }
        else if (kind.tag === "union") {
            for (const unionCase of kind.cases) {
                if (unionCase.isConstant) {
                    continue;
                }
                add({
                    discriminator: `${declaration.name}.${unionCase.name}`,
                    declarationName: declaration.name,
                    fields: unionCase.fields,
                    bases: kind.bases,
                    isAbstract: false,
                });
            }
        }
    }
}
const NODES = ["node"];
const OPT_NODES = ["optNode"];
const STRS = ["str"];
const REFS = ["ref"];
const PROPERTY = ["propertyName", "node"];
const FIELD = ["str", "type", "optNode", "int"];
const PARAM = ["str", "type", "int"];
const DECLARED_PARAM = ["str", "type", "optNode", "int"];
const ARM = [{ list: NODES }, "node"];
const UNION_CASE = ["str", { list: FIELD }, "int"];
const EMIT = ["str", "ref"];
/** An override: the environment value, absent for a bundle, the field path and the value. */
const OVERRIDE = ["optRef", { list: STRS }, "node"];
const PROVIDE = ["optRef", { list: STRS }, "node"];
/**
 * The operands after the kind cell, by table and kind number. A hole is a kind number that is
 * assigned but retired — the `array` and `nullable` types and the `null` node of schema 4 — so an
 * entry of that kind is reported as malformed rather than laid out.
 */
export const layouts = {
    types: [
        ["str"],
        ["ref"],
        undefined,
        undefined,
        ["type", { list: PARAM }],
        ["itemType", "occurrence"],
        ["type"],
        ["type", "optConst", "optConst", "int"],
    ],
    constants: [["i64"], ["str"], ["f64"]],
    nodes: [
        undefined,
        ["int"],
        ["str"],
        ["const"],
        ["int", "str"],
        ["ref"],
        ["binary", "node", "node"],
        ["unary", "node"],
        ["node", { list: OPT_NODES }],
        ["intrinsic", { list: NODES }, { list: STRS }],
        ["node", "node", "optNode"],
        ["node", { list: ARM }, "optNode"],
        [{ list: NODES }],
        // A loop's key, behind `keys-v1`, is left out when the loop has none.
        ["int", "str", "optSlot", "optStr", "node", "node", { trailing: NODES }],
        ["node", "str"],
        ["ref", { list: PROPERTY }, { list: NODES }],
        ["ref", "str", { list: PROPERTY }, { list: NODES }],
        ["int", "str", { list: PROPERTY }, { list: NODES }],
        ["ref", { list: PROPERTY }, { list: NODES }],
        // The environment flag is left out for a handler whose body reads no environment.
        ["ref", "str", "ref", "int", "optRef", "node", { trailing: ["int"] }],
        ["node", "textType"],
        ["node", { list: PROPERTY }],
        // A range loop has a `for`'s layout; only what its iterable evaluates to differs.
        ["int", "str", "optSlot", "optStr", "node", "node", { trailing: NODES }],
        ["node"],
        ["node", "str"],
        ["node", "node"],
        ["standardMath", { list: NODES }],
        ["standardColor", { list: NODES }],
        ["node", "type", "str"],
        ["type"],
        ["ref"],
        [{ flaggedList: OVERRIDE }, "node"],
        // An `envUpdate`'s base, the bundle whose entries come first, is left out when there is none.
        [{ flaggedList: OVERRIDE }, { trailing: NODES }],
        ["node"],
    ],
    declarations: [
        ["str", { list: DECLARED_PARAM }, "node", "optType", "int"],
        ["str", "node", "optType"],
        // A record's key fields, behind `record-keys-v1`, are left out when the type has no key clause.
        ["str", { list: FIELD }, { list: REFS }, "int", "optRef", { trailing: [{ list: ["int"] }] }],
        ["str", { list: FIELD }, { list: FIELD }, "optNode", "int", { list: EMIT }, "optRef"],
        ["str", { list: UNION_CASE }, { list: REFS }, "optRef"],
        ["str"],
        ["str", "node", "type"],
        ["str", { list: PROVIDE }],
    ],
};
/** A position in one entry's cells. */
export class Cursor {
    cells;
    position = 0;
    constructor(cells) {
        this.cells = cells;
    }
    /** The next cell. After validation every read is inside the entry. */
    next() {
        return this.cells[this.position++];
    }
    get finished() {
        return this.position === this.cells.length;
    }
}
/**
 * Checks every entry of every table against its layout, reporting each malformed entry as a
 * diagnostic, and then decodes declarations from cells the check has passed.
 */
class TableReader {
    externalReferences = new Map();
    localReferences = new Map();
    #image;
    #diagnostics;
    /** Whether an entry that uses environment values has been checked against the feature list. */
    #environmentFeature = false;
    #types = new Map();
    constructor(image, diagnostics) {
        this.#image = image;
        this.#diagnostics = diagnostics;
    }
    #fail(message) {
        this.#diagnostics.push(diagnostic("nx-ir-malformed", message));
        return false;
    }
    /**
     * Checks a record declaration's trailing key fields: listed behind `record-keys-v1`, not empty,
     * each index a field of the declaration, none twice. The entry's layout has been checked.
     */
    #validateRecordKeys(entry, what) {
        const fields = entry[2];
        const basesAt = 3 + fields * 4;
        // The bases, the abstract flag and the update target's two cells.
        const keysAt = basesAt + 4 + entry[basesAt] * 2;
        if (keysAt >= entry.length) {
            return;
        }
        if (!this.#image.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_RECORD_KEYS_V1)) {
            this.#fail(`${what} has key fields, which requires the feature '${NX_IR_REQUIRED_FEATURE_RECORD_KEYS_V1}' the module does not list.`);
        }
        const keys = entry.subarray(keysAt + 1, keysAt + 1 + entry[keysAt]);
        if (keys.length === 0) {
            this.#fail(`${what} has an empty key-field list.`);
        }
        keys.forEach((index, at) => {
            if (index >= fields) {
                this.#fail(`${what} names key field ${index}, which is not one of its ${fields} fields.`);
            }
            else if (keys.indexOf(index) !== at) {
                this.#fail(`${what} names key field ${index} twice.`);
            }
        });
    }
    /** Validates every table. Afterwards every index any entry holds is inside the table it names. */
    validate() {
        for (const table of Object.keys(layouts)) {
            for (let index = 0; index < this.#image.entryCount(table); index += 1) {
                this.#validateEntry(table, index);
            }
        }
        if (this.#diagnostics.length === 0) {
            this.#validateIntervalPlacement();
        }
    }
    /** A module whose entries use environment values lists `environment-v1`. */
    #validateEnvironmentFeature(table, kind) {
        const environmental = table === "nodes"
            ? kind === nodeKinds.envRead || kind === nodeKinds.envProvide || kind === nodeKinds.envUpdate
            : table === "declarations" && (kind === declarationKinds.environment || kind === declarationKinds.provides);
        if (environmental && !this.#environmentFeature) {
            this.#environmentFeature = true;
            if (!this.#image.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V1)) {
                this.#fail(`the module uses environment values, which requires the feature '${NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V1}' the module does not list.`);
            }
        }
    }
    /** A formula, a bundle in an `envProvide` or an `envUpdate` with a base needs `environment-v2`. */
    #validateEnvironmentFormulaFeature(entry, kind, what) {
        if (this.#image.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V2)) {
            return;
        }
        const count = entry[1];
        let uses = (count & NX_IR_FLAGGED) !== 0;
        let position = 2;
        for (let index = 0; index < count && !uses; index += 1) {
            uses = entry[position] === NX_IR_NONE;
            position += 3 + entry[position + 2] + 1;
        }
        uses ||= kind === nodeKinds.envUpdate && entry.length > position;
        if (uses) {
            this.#fail(`${what} holds a formula, a bundle in a provide or a bundle built on another, which requires the feature '${NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V2}' the module does not list.`);
        }
    }
    #validateEntry(table, index) {
        const what = `${table.replace(/s$/, "")} ${index}`;
        const entry = this.#image.entry(table, index);
        if (entry.length === 0) {
            this.#fail(`${what} is empty.`);
            return;
        }
        const cursor = new Cursor(entry);
        const kind = cursor.next();
        const layout = layouts[table][kind];
        if (layout === undefined) {
            const retired = (table === "types" && (kind === 2 || kind === 3)) || (table === "nodes" && kind === 0)
                ? ` (retired with schema 5)`
                : "";
            this.#fail(`Unknown ${table.replace(/s$/, "")} kind ${kind}${retired} at ${what}.`);
            return;
        }
        // A node's children precede it, and a type's inner type precedes it, so a reader that walks
        // by index never needs to look ahead and no entry can reach itself.
        const bounds = {
            nodes: table === "nodes" ? index : this.#image.entryCount("nodes"),
            types: table === "types" ? index : this.#image.entryCount("types"),
        };
        if (!this.#validateSeq(cursor, layout, bounds, what)) {
            return;
        }
        if (!cursor.finished) {
            this.#fail(`${what} has ${cursor.cells.length - cursor.position} cell(s) more than its layout.`);
            return;
        }
        this.#validateEnvironmentFeature(table, kind);
        if (table === "nodes" && (kind === nodeKinds.envProvide || kind === nodeKinds.envUpdate)) {
            this.#validateEnvironmentFormulaFeature(entry, kind, what);
        }
        // A handler's cells: the kind, the component (2), the emit, the action (2), the slot, the
        // owner (2) and the body; the environment flag is the cell after them.
        if (table === "nodes" && kind === nodeKinds.actionHandler && entry.length > 10) {
            if (entry[10] !== 1) {
                this.#fail(`${what} has an environment flag that is not 1.`);
            }
            else if (!this.#image.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V3)) {
                this.#fail(`${what} is an action handler that reads the environment, which requires the feature '${NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V3}' the module does not list.`);
            }
        }
        if (table === "nodes" && kind === nodeKinds.envContent) {
            const body = this.#image.entry("nodes", entry[1])[0];
            if (body !== nodeKinds.element && body !== nodeKinds.component) {
                this.#fail(`${what} is an envContent node whose body is not an element or component node.`);
            }
            else if (!this.#image.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V4)) {
                this.#fail(`${what} holds a markup formula, which requires the feature '${NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V4}' the module does not list.`);
            }
        }
        if (table === "types" && kind === typeKinds.constrained) {
            this.#validateConstrained(entry, what);
        }
        if (table === "nodes" && (kind === nodeKinds.check || kind === nodeKinds.interval)) {
            const ty = entry[kind === nodeKinds.check ? 2 : 1];
            if (this.#image.entry("types", ty)[0] !== typeKinds.constrained) {
                this.#fail(`${what} names a type that is not a constrained type.`);
            }
        }
        if (table === "declarations" && kind === declarationKinds.record) {
            this.#validateRecordKeys(entry, what);
        }
        if (table === "nodes") {
            this.#validateOccurrenceFeature(entry, kind, what);
            if (kind === nodeKinds.standardColor) {
                if (!this.#image.requiredFeatures.includes("standard-color-v2"))
                    this.#fail(`${what} requires standard-color-v2.`);
                if (entry[2] !== nxStandardColorArities[entry[1]])
                    this.#fail(`${what} has wrong color arity.`);
            }
            if ((kind === nodeKinds.for || kind === nodeKinds.forRange) && entry.length > FOR_KEY_CELL) {
                if (!this.#image.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_KEYS_V1)) {
                    this.#fail(`${what} has a key, which requires keys-v1.`);
                }
            }
            if (kind === nodeKinds.standardMath) {
                if (!this.#image.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_STANDARD_MATH_V1)) {
                    this.#fail(`${what} requires standard-math-v1.`);
                }
                if (entry[2] !== nxStandardMathArities[entry[1]])
                    this.#fail(`${what} has wrong standard math arity.`);
            }
        }
    }
    /** A `constrained` type narrows a numeric primitive, and its bounds are number constants. */
    #validateConstrained(entry, what) {
        const base = this.#image.entry("types", entry[1]);
        if (base[0] !== typeKinds.primitive || !numericTypes.includes(this.#image.string(base[1]))) {
            this.#fail(`${what} constrains a type that is not a numeric primitive.`);
            return;
        }
        for (const cell of [entry[2], entry[3]]) {
            if (cell !== NX_IR_NONE && numberConstant(this.#image, cell) === undefined) {
                this.#fail(`${what} has a bound that is not a number.`);
                return;
            }
        }
    }
    /** An `interval` node appears only in an `ifIs` arm's pattern list. */
    #validateIntervalPlacement() {
        const patterns = new Set();
        const intervals = [];
        for (let index = 0; index < this.#image.entryCount("nodes"); index += 1) {
            const entry = this.#image.entry("nodes", index);
            if (entry[0] === nodeKinds.interval) {
                intervals.push(index);
            }
            else if (entry[0] === nodeKinds.ifIs) {
                const arms = entry[2];
                let position = 3;
                for (let arm = 0; arm < arms; arm += 1) {
                    const count = entry[position];
                    for (let pattern = position + 1; pattern < position + 1 + count; pattern += 1) {
                        patterns.add(entry[pattern]);
                    }
                    position += count + 2;
                }
            }
        }
        for (const index of intervals) {
            if (!patterns.has(index)) {
                this.#fail(`node ${index} is an 'interval' node outside an 'ifIs' pattern list.`);
            }
        }
    }
    /**
     * The presence operators and the `{}` pattern are nodes a runtime that predates them has never
     * seen, so a module that carries one lists `occurrence-v1`; one that carries one without listing
     * it is malformed, and says which feature it should have named.
     */
    #validateOccurrenceFeature(entry, kind, what) {
        if (this.#image.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_OCCURRENCE_V1)) {
            return;
        }
        const operator = kind === nodeKinds.exists ? "exists" : kind === nodeKinds.optionalMember ? "optionalMember" : kind === nodeKinds.coalesce ? "coalesce" : undefined;
        if (operator !== undefined) {
            this.#fail(`${what} is an '${operator}' node, which requires the feature '${NX_IR_REQUIRED_FEATURE_OCCURRENCE_V1}' the module does not list.`);
            return;
        }
        if (kind !== nodeKinds.ifIs) {
            return;
        }
        // `[11, node, [[[node...], node]...], node?]`: each arm's patterns, looking for an empty
        // `array` node, which is the `{}` pattern.
        const arms = entry[2];
        let position = 3;
        for (let arm = 0; arm < arms; arm += 1) {
            const patterns = entry[position];
            for (let pattern = position + 1; pattern < position + 1 + patterns; pattern += 1) {
                const node = this.#image.entry("nodes", entry[pattern]);
                if (node.length === 2 && node[0] === nodeKinds.array && node[1] === 0) {
                    this.#fail(`${what} matches the '{}' pattern, which requires the feature '${NX_IR_REQUIRED_FEATURE_OCCURRENCE_V1}' the module does not list.`);
                    return;
                }
            }
            position += patterns + 2;
        }
    }
    #validateSeq(cursor, ops, bounds, what) {
        for (const op of ops) {
            if (!this.#validateOp(cursor, op, bounds, what)) {
                return false;
            }
        }
        return true;
    }
    #validateOp(cursor, op, bounds, what) {
        if (typeof op === "object" && "trailing" in op) {
            return cursor.finished || this.#validateSeq(cursor, op.trailing, bounds, what);
        }
        const cell = cursor.cells[cursor.position++];
        if (cell === undefined) {
            return this.#fail(`${what} ends before its layout does.`);
        }
        const inRange = (name, index, count) => index < count ? true : this.#fail(`${what} ${name} index ${index} is out of range.`);
        if (typeof op === "object" && "flaggedList" in op) {
            const flagged = (cell & NX_IR_FLAGGED) !== 0;
            const count = cell & ~NX_IR_FLAGGED;
            for (let element = 0; element < count; element += 1) {
                if (!this.#validateSeq(cursor, op.flaggedList, bounds, what)) {
                    return false;
                }
                if (flagged && cursor.cells[cursor.position++] === undefined) {
                    return this.#fail(`${what} ends before its layout does.`);
                }
            }
            return true;
        }
        if (typeof op === "object" && "list" in op) {
            for (let element = 0; element < cell; element += 1) {
                if (!this.#validateSeq(cursor, op.list, bounds, what)) {
                    return false;
                }
            }
            return true;
        }
        if (typeof op === "object") {
            return this.#fail(`${what} has a layout this reader does not know.`);
        }
        switch (op) {
            case "int":
            case "optSlot":
                return true;
            case "binary":
                return binaryOperators[cell] !== undefined || this.#fail(`${what} uses unknown binary operator ${cell}.`);
            case "unary":
                return unaryOperators[cell] !== undefined || this.#fail(`${what} uses unknown unary operator ${cell}.`);
            case "standardColor":
                return nxStandardColorNames[cell] !== undefined || this.#fail(`${what} uses unknown standard color operation ${cell}.`);
            case "standardMath":
                return nxStandardMathNames[cell] !== undefined || this.#fail(`${what} uses unknown standard math operation ${cell}.`);
            case "intrinsic":
                return intrinsicNames[cell] !== undefined || this.#fail(`${what} uses unknown intrinsic ${cell}.`);
            case "str":
                return inRange("string", cell, this.#image.stringCount);
            case "textType": {
                if (!inRange("string", cell, this.#image.stringCount)) {
                    return false;
                }
                const name = this.#image.string(cell);
                return (textTypes.includes(name) ||
                    this.#fail(`${what} names '${name}', which is not a primitive type with a text form.`));
            }
            case "propertyName":
                if (!inRange("string", cell, this.#image.stringCount))
                    return false;
                return this.#image.string(cell) !== "$spread"
                    || this.#image.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_CONDITIONAL_PROPERTIES_V1)
                    || this.#fail(`${what} property spread requires feature 'conditional-properties-v1'.`);
            case "optStr":
                return cell === NX_IR_NONE || inRange("string", cell, this.#image.stringCount);
            case "type":
                return inRange("type", cell, bounds.types);
            case "itemType": {
                // A `seq` type's item is an exactly-one type: no suffixed type is an item type.
                if (!inRange("type", cell, bounds.types)) {
                    return false;
                }
                return (this.#image.entry("types", cell)[0] !== typeKinds.seq ||
                    this.#fail(`${what} is a seq type whose item type ${cell} is itself a seq type.`));
            }
            case "occurrence":
                return ((cell >= 1 && cell <= (occurrenceFlags.empty | occurrenceFlags.many)) ||
                    this.#fail(`${what} carries the occurrence cell ${cell}, which spells no suffix.`));
            case "const":
                return inRange("constant", cell, this.#image.entryCount("constants"));
            case "optConst":
                return cell === NX_IR_NONE || inRange("constant", cell, this.#image.entryCount("constants"));
            case "node":
                return inRange("node", cell, bounds.nodes);
            case "optNode":
                return cell === NX_IR_NONE || inRange("node", cell, bounds.nodes);
            case "optType":
                return cell === NX_IR_NONE || inRange("type", cell, bounds.types);
            case "ref":
            case "optRef": {
                const name = cursor.cells[cursor.position++];
                if (name === undefined) {
                    return this.#fail(`${what} ends before its layout does.`);
                }
                if (op === "optRef" && cell === NX_IR_NONE) {
                    return true;
                }
                if (!inRange("module slot", cell, this.#image.modules.length) || !inRange("string", name, this.#image.stringCount)) {
                    return false;
                }
                this.#reference(cell, this.#image.string(name));
                return true;
            }
            case "i64":
            case "f64":
                if (cursor.cells[cursor.position++] === undefined) {
                    return this.#fail(`${what} ends before its layout does.`);
                }
                return true;
        }
    }
    #reference(slot, name) {
        const table = slot === 0 ? this.localReferences : this.externalReferences;
        let names = table.get(slot);
        if (names === undefined) {
            names = new Set();
            table.set(slot, names);
        }
        names.add(name);
        return { slot, name };
    }
    #ref(cursor) {
        const slot = cursor.next();
        return { slot, name: this.#image.string(cursor.next()) };
    }
    #optRef(cursor) {
        const slot = cursor.next();
        const name = cursor.next();
        return slot === NX_IR_NONE ? undefined : { slot, name: this.#image.string(name) };
    }
    #list(cursor, element) {
        const count = cursor.next();
        const output = [];
        for (let index = 0; index < count; index += 1) {
            output.push(element());
        }
        return output;
    }
    #optNode(cursor) {
        const cell = cursor.next();
        return cell === NX_IR_NONE ? -1 : cell;
    }
    #optType(cursor) {
        const cell = cursor.next();
        return cell === NX_IR_NONE ? undefined : this.type(cell);
    }
    type(index) {
        const cached = this.#types.get(index);
        if (cached !== undefined) {
            return cached;
        }
        const entry = this.#image.entry("types", index);
        let prepared;
        switch (entry[0]) {
            case typeKinds.primitive:
                prepared = { kind: "primitive", name: this.#image.string(entry[1]) };
                break;
            case typeKinds.nominal:
                prepared = { kind: "nominal", slot: entry[1], name: this.#image.string(entry[2]) };
                break;
            case typeKinds.seq: {
                const occurrence = entry[2];
                prepared = {
                    kind: "seq",
                    item: this.type(entry[1]),
                    mayBeEmpty: (occurrence & occurrenceFlags.empty) !== 0,
                    mayBeMany: (occurrence & occurrenceFlags.many) !== 0,
                };
                break;
            }
            case typeKinds.function: {
                const result = this.type(entry[1]);
                const params = [];
                const count = entry[2];
                for (let position = 3; position < 3 + count * 3; position += 3) {
                    params.push({
                        name: this.#image.string(entry[position]),
                        ty: this.type(entry[position + 1]),
                        isContent: (entry[position + 2] & functionParamFlags.content) !== 0,
                        isOptional: (entry[position + 2] & functionParamFlags.optional) !== 0,
                    });
                }
                prepared = { kind: "function", params, result };
                break;
            }
            case typeKinds.anyFunction:
                prepared = { kind: "anyFunction", result: this.type(entry[1]) };
                break;
            case typeKinds.constrained:
                prepared = {
                    kind: "constrained",
                    base: this.#image.string(this.#image.entry("types", entry[1])[1]),
                    interval: constrainedInterval(this.#image, index),
                };
                break;
            default:
                // Every kind the validator admits is handled above.
                fail("nx-ir-malformed", `Unknown type kind ${String(entry[0])} at type ${index}.`);
        }
        this.#types.set(index, prepared);
        return prepared;
    }
    #fields(cursor) {
        return this.#list(cursor, () => {
            const name = this.#image.string(cursor.next());
            const ty = this.type(cursor.next());
            const defaultNode = this.#optNode(cursor);
            const flags = cursor.next();
            return {
                name,
                ty,
                default: defaultNode,
                isContent: (flags & fieldFlags.content) !== 0,
                isRequired: (flags & fieldFlags.required) !== 0,
            };
        });
    }
    /** Decodes a validated declaration. */
    declaration(index, module) {
        const cursor = new Cursor(this.#image.entry("declarations", index));
        const kind = cursor.next();
        const name = this.#image.string(cursor.next());
        let prepared;
        switch (kind) {
            case declarationKinds.function: {
                const params = this.#list(cursor, () => {
                    const paramName = this.#image.string(cursor.next());
                    const ty = this.type(cursor.next());
                    const defaultNode = this.#optNode(cursor);
                    const flags = cursor.next();
                    return {
                        name: paramName,
                        ty,
                        isContent: (flags & functionParamFlags.content) !== 0,
                        isOptional: (flags & functionParamFlags.optional) !== 0,
                        default: defaultNode,
                    };
                });
                const body = cursor.next();
                const result = this.#optType(cursor);
                const isOptionalResult = (cursor.next() & functionResultFlags.optional) !== 0;
                prepared = { tag: "function", params, body, result, isOptionalResult };
                break;
            }
            case declarationKinds.value: {
                const value = cursor.next();
                prepared = { tag: "value", value, ty: this.#optType(cursor) };
                break;
            }
            case declarationKinds.record: {
                const fields = this.#fields(cursor);
                const bases = this.#list(cursor, () => this.#ref(cursor));
                const isAbstract = cursor.next() !== 0;
                const updateTarget = this.#optRef(cursor);
                // The key fields were validated with the entry: a session matches its realized items by them.
                const keyFields = cursor.finished ? [] : this.#list(cursor, () => cursor.next());
                prepared = { tag: "record", fields, bases, isAbstract, updateTarget, keyFields };
                break;
            }
            case declarationKinds.component: {
                const props = this.#fields(cursor);
                const state = this.#fields(cursor);
                const body = this.#optNode(cursor);
                const flags = cursor.next();
                const emits = this.#list(cursor, () => {
                    const emitName = this.#image.string(cursor.next());
                    return { name: emitName, action: this.#ref(cursor) };
                });
                const stateRecord = this.#optRef(cursor);
                prepared = {
                    tag: "component",
                    props,
                    state,
                    body,
                    isAbstract: (flags & componentFlags.abstract) !== 0,
                    isExternal: (flags & componentFlags.external) !== 0,
                    emits,
                    stateRecord,
                };
                break;
            }
            case declarationKinds.union: {
                const cases = this.#list(cursor, () => {
                    const caseName = this.#image.string(cursor.next());
                    const fields = this.#fields(cursor);
                    return { name: caseName, fields, isConstant: cursor.next() !== 0 };
                });
                const bases = this.#list(cursor, () => this.#ref(cursor));
                const propertyTarget = this.#optRef(cursor);
                prepared = { tag: "union", cases, bases, propertyTarget };
                break;
            }
            case declarationKinds.environment: {
                const defaultNode = cursor.next();
                prepared = { tag: "environment", default: defaultNode, ty: this.type(cursor.next()) };
                break;
            }
            case declarationKinds.provides: {
                const provides = this.#list(cursor, () => {
                    const target = this.#optRef(cursor);
                    const path = this.#list(cursor, () => this.#image.string(cursor.next()));
                    return { target, path, value: cursor.next() };
                });
                prepared = { tag: "provides", provides };
                break;
            }
            default:
                prepared = { tag: "typeAlias" };
                break;
        }
        return { index, name, module, kind: prepared };
    }
}
export const float64Cells = new Uint32Array(2);
export const float64View = new Float64Array(float64Cells.buffer);
export const littleEndian = new Uint8Array(float64Cells.buffer)[0] === 0 && (() => {
    float64Cells[0] = 1;
    const little = new Uint8Array(float64Cells.buffer)[0] === 1;
    float64Cells[0] = 0;
    return little;
})();
/**
 * The canonical text form of a `float32`, which the runtime carries as the `number` it widens to.
 *
 * `String(value)` prints that widening's digits, `0.10000000149011612` for the `float32` nearest
 * `0.1`. This prints the shortest digits that round-trip to the same `float32`, `0.1`, in the same
 * ECMAScript layout every other number prints in. A `float32` needs at most nine significant
 * digits, so the search ends there.
 */
export function float32Text(value) {
    const target = Math.fround(value);
    if (!Number.isFinite(target) || target === 0) {
        return String(target);
    }
    for (let precision = 1; precision <= 9; precision += 1) {
        const candidate = Number(target.toPrecision(precision));
        if (Math.fround(candidate) === target) {
            return String(candidate);
        }
    }
    return String(target);
}
/**
 * Raises a runtime diagnostic. With a context, the diagnostic names the declaration the node
 * belongs to, and its span when the artifact carries a debug section.
 */
export function fail(code, message, context, nodeIndex) {
    throw new NxIrRuntimeError([diagnostic(code, message, context, nodeIndex)]);
}
/** Raises an `nx-ir-resource-limit` diagnostic that carries the limit reached. */
export function failLimit(limit, message, context, nodeIndex) {
    throw new NxIrRuntimeError([{ ...diagnostic("nx-ir-resource-limit", message, context, nodeIndex), limit }]);
}
export function diagnostic(code, message, context, nodeIndex) {
    const output = { severity: "error", code, message };
    if (context !== undefined) {
        const identity = context.linked.module.identity;
        output.declaration = `${identity}::${context.declaration.name}`;
        const span = nodeIndex === undefined ? undefined : context.linked.module.artifact.nodeSpan(nodeIndex);
        if (span !== undefined) {
            output.source = { identity, start: span[0], end: span[1] };
        }
    }
    return output;
}
