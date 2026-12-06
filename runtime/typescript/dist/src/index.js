/**
 * The NX IR runtime: prepares schema 5 images, links them by name, and evaluates them.
 *
 * An image carries one module as flat tables of 32-bit cells over one string blob, and the runtime
 * reads it in place. `prepareNxIrModule` validates every section, offset and index of the image and
 * indexes the module's declarations by name; `linkNxIrProgram` resolves the modules the entry names
 * through a host resolver and checks versions and referenced declarations eagerly; every
 * evaluation API then takes the linked program. A prepared module is never copied by linking, so
 * one prepared catalog serves any number of programs.
 */
import { NX_PRELUDE_IMAGE_BASE64, NX_PRELUDE_VERSION } from "./prelude-image.js";
/**
 * The channels of an `@nx/color` `Color` as an sRGB screen shows it, for a host that draws in sRGB.
 *
 * Takes a `Color` value as the runtime hands it to a host (a `Color.srgb`, `Color.displayP3`,
 * `Color.oklab` or `Color.oklch` record) and returns `[red, green, blue, alpha]`, each in `[0, 1]`.
 * A color outside sRGB is mapped into it with the CSS Color 4 gamut-mapping algorithm, and every
 * channel is rounded to float32, exactly as NX graphics and the Rust runtime's
 * `nx_value::color::srgb_channels` do. Throws an `Error` whose `code` is `color-invalid-channel`
 * for anything that is not a valid `Color`.
 */
export function colorToSrgb(value) {
    const srgb = nxStandardColor(colorToGamutOperation, [value, "srgb"]);
    return [srgb.r, srgb.g, srgb.b, srgb.alpha];
}
const colorToGamutOperation = nxStandardColorNames.indexOf("toGamut");
export const NX_IR_SCHEMA_VERSION = 6;
export const NX_IR_RUNTIME_ABI = "nx-ir-runtime-v2";
import { nxStandardColor, nxStandardColorNames, nxStandardColorArities } from "./color.js";
import { nxStandardMath, nxStandardMathNames, nxStandardMathArities } from "./math.js";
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
/** The cell of a `for` or `forRange` entry that holds its key, when it has one. */
const FOR_KEY_CELL = 7;
/** The bit a flagged list's count cell sets when each element is followed by a flag cell. */
const NX_IR_FLAGGED = 0x8000_0000;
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
]);
/** The reserved identity of the NX prelude, the module every NX module sees without an import. */
export const NX_PRELUDE_MODULE_IDENTITY = "@nx/prelude.nx";
/**
 * The prelude contract this release carries, which is what a module table that lists the prelude
 * records for it.
 *
 * <para>It names the prelude's declarations rather than its text, so it is unchanged by an edit
 * that changes no declaration. Linking compares it like any other module's version, which is how a
 * package whose built-in prelude is a different contract from the one an image was compiled against
 * is caught at the link rather than at evaluation.</para>
 */
export { NX_PRELUDE_VERSION };
/** The `$type` of the prelude's range record. Its field names are `integerRange`'s. */
const rangeTypeName = "Range";
/** The `$type` of a rendered handler, and of the batch entry that invokes one by token. */
const actionHandlerTypeName = "ActionHandler";
const handlerInvocationTypeName = "ActionHandlerInvocation";
/** The `$type` of a rendered function value: a reference to a declaration by module and name. */
const functionTypeName = "Function";
// ------------------------------------------------------------------------------------------------
// The image as the compiler writes it
// ------------------------------------------------------------------------------------------------
/** The cell value that spells an absent optional operand. */
export const NX_IR_NONE = 0xffffffff;
/** `NXIR`, read as a little-endian 32-bit integer. */
const magic = 0x5249584e;
const headerLength = 16;
const directoryEntryLength = 12;
const sectionKinds = { strings: 0, module: 1, types: 2, constants: 3, nodes: 4, declarations: 5, debug: 6 };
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
    #declarationSpans;
    #nodeSpans;
    #sourceBytes;
    #source;
    constructor(schemaVersion, strings, module, tables, debug) {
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
            if (kind > sectionKinds.debug) {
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
        }, tables, debug);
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
    /** The number of entries in `table`. */
    entryCount(table) {
        return this.#tables[table].count;
    }
    /** Entry `index` of `table`, kind cell first, as a view over the pool. The index must be inside the table. */
    entry(table, index) {
        const { offsets, pool } = this.#tables[table];
        return pool.subarray(offsets[index], offsets[index + 1]);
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
/**
 * The start and the number of integers of a `Range` record, or `undefined` when the value is not one.
 *
 * <para>The count is computed once, so a closed range ending at the largest exact integer terminates,
 * and it is checked against the host's limit before the loop body runs at all. Bounds must be safe
 * integers: a `Range` of another type is constructible in NX but does not iterate, and the checker
 * has already refused one, so a non-integer range here came from a host.</para>
 *
 * <para>A range is recognized by shape, and that is the whole of what the value offers. A canonical
 * value carries `$type` as a bare declaration name with no module — which is why
 * `nominalShapesFor` can answer with more than one shape — and the prelude's `T` is erased to
 * `object` in the image, so neither the declaring module nor the element type is recoverable here.
 * Provenance is decided where it can be: the checker emits a `forRange` node only for a range whose
 * declaration is the prelude's, and `normalizeNominalValue` resolves a host value's site through
 * that module-qualified slot. What is left is a host handing a look-alike to a range-typed site,
 * which is the same exposure every record of a shared name has. `the range the runtime iterates is
 * the prelude's declaration` holds the names below to `prelude.nx`.</para>
 *
 * <para>One consequence is visible only in JavaScript: `4.0` and `4` are one value, so a
 * `<Range T=float64/>` with integral bounds iterates here where the interpreter, which has a
 * separate float, refuses it. Checked NX cannot reach that one — `range-not-iterable` refuses a
 * non-integer range iterable outright — so it takes a host value or a hand-built image. The item's
 * carrier is a separate matter and checked NX does reach it: items bind as plain numbers, so
 * `int32` arithmetic over them widens here and wraps under the interpreter. That divergence belongs
 * to `int32` rather than to ranges — it is the same for any `int32` in this backend — and
 * `docs/nx-ir-format.md` records it.</para>
 */
function integerRange(value) {
    if (!isObject(value)) {
        return undefined;
    }
    const record = value;
    if (record["$type"] !== rangeTypeName) {
        return undefined;
    }
    const start = record["start"];
    const end = record["end"];
    const endInclusive = record["endInclusive"];
    if (typeof start !== "number" ||
        typeof end !== "number" ||
        typeof endInclusive !== "boolean" ||
        !Number.isSafeInteger(start) ||
        !Number.isSafeInteger(end)) {
        return undefined;
    }
    const count = end > start ? end - start + (endInclusive ? 1 : 0) : end === start && endInclusive ? 1 : 0;
    return { start, count };
}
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
const binaryOperators = [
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
const unaryOperators = ["neg", "not"];
const intrinsicNames = ["apply", "merge", "diff", "changed"];
const fieldFlags = { content: 1, required: 2 };
const componentFlags = { abstract: 1, external: 2 };
export class NxIrRuntimeError extends Error {
    diagnostics;
    constructor(diagnostics) {
        super(diagnostics.map((diagnostic) => diagnostic.message).join("; "));
        this.name = "NxIrRuntimeError";
        this.diagnostics = diagnostics;
    }
}
/** Whether `value` lies in the interval. `NaN` lies in none. */
function intervalAdmits(interval, value) {
    if (Number.isNaN(value)) {
        return false;
    }
    const { low, high } = interval;
    const above = low === undefined || (interval.lowExclusive ? value > low : value >= low);
    const below = high === undefined || (interval.highExclusive ? value < high : value <= high);
    return above && below;
}
/** A number at the interval's base: a `float32` in its shortest digits, `0.1`, not `0.10000000149011612`. */
function intervalNumberText(interval, value) {
    return interval.float32 ? float32Text(value) : String(value);
}
/** The interval as a constraint spells it: `1..=10`, `0.0..1.0`, `>= 0`, `> 0.0 && <= 1.0`. */
function intervalText(interval) {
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
function constrainedInterval(image, typeIndex) {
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
function admitsEmpty(ty) {
    return ty.kind === "seq" && ty.mayBeEmpty;
}
/** Whether a site of this type holds an array: a `+` or `*` occurrence. */
function admitsMany(ty) {
    return ty.kind === "seq" && ty.mayBeMany;
}
/** The top type, which holds any value — a sequence included, opaquely. */
function isObjectType(ty) {
    return ty.kind === "primitive" && ty.name === "object";
}
/**
 * Resolves a record's construction site to its declaration in the linked program. Returns undefined
 * for untyped elements, missing debug metadata, or expressions that do not directly construct a type.
 * Call-site ancestry is deliberately ignored: callers do not determine nominal type identity.
 */
export function declarationAtOrigin(program, origin) {
    const linked = program.modulesByIdentity.get(origin.module);
    if (linked === undefined) {
        return undefined;
    }
    const image = linked.module.artifact;
    for (let index = 0; index < image.entryCount("nodes"); index += 1) {
        const span = image.nodeSpan(index);
        if (span?.[0] !== origin.start || span[1] !== origin.end) {
            continue;
        }
        const entry = image.entry("nodes", index);
        if (entry[0] === nodeKinds.record || entry[0] === nodeKinds.component || entry[0] === nodeKinds.unionCase) {
            return linked.slots[entry[1]].module.declarationsByName.get(image.string(entry[2]));
        }
    }
    return undefined;
}
/** The default of {@link NxRuntimeOptions.maxCallDepth}. */
export const NX_DEFAULT_MAX_CALL_DEPTH = 100;
/** The default of {@link NxRuntimeOptions.maxRangeLength}. */
export const NX_DEFAULT_MAX_RANGE_LENGTH = 1_000_000;
/**
 * How deeply expressions may nest across every call of one evaluation: the bound the Rust runtime
 * holds. The call depth is the host's to raise, so it cannot be what keeps evaluation inside the
 * engine's stack; this bound is fixed.
 */
const MAX_EXPRESSION_NESTING = 1000;
/**
 * The UTF-16 code units of a string per operation it costs, where its length is charged: when a
 * concatenation produces it and when it is written for the host.
 */
const TEXT_UNITS = 64;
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
const layouts = {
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
class Cursor {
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
                // The key fields were validated with the entry, and this runtime keys nothing by them.
                prepared = { tag: "record", fields, bases, isAbstract, updateTarget };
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
// ------------------------------------------------------------------------------------------------
// Linking
// ------------------------------------------------------------------------------------------------
/**
 * The prelude this release was built with, prepared at most once and reused across linked programs.
 *
 * <para>Prepared lazily rather than at module load, so a host that links no image that reaches the
 * prelude never decodes it. A failure is a result rather than a throw, because every caller reaches
 * it from a `try*` entry point, whose contract is to answer with diagnostics.</para>
 */
let preparedPrelude;
function builtInPrelude() {
    if (preparedPrelude !== undefined) {
        return { ok: true, value: preparedPrelude };
    }
    const decoded = tryDecodeBase64(NX_PRELUDE_IMAGE_BASE64);
    if (!decoded.ok) {
        return decoded;
    }
    const prepared = tryPrepareNxIrModule(decoded.value);
    if (prepared.ok) {
        preparedPrelude = prepared.value;
    }
    return prepared;
}
/** Decodes standard base64 without assuming `atob` or `Buffer`. */
function tryDecodeBase64(encoded) {
    const alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    const body = encoded.replace(/=+$/u, "");
    const bytes = new Uint8Array((body.length * 3) >> 2);
    let written = 0;
    let group = 0;
    let held = 0;
    for (const character of body) {
        const value = alphabet.indexOf(character);
        if (value < 0) {
            return {
                ok: false,
                diagnostics: [
                    diagnostic("nx-ir-prelude-image", `The built-in prelude image is not valid base64: '${character}'.`),
                ],
            };
        }
        group = (group << 6) | value;
        held += 6;
        if (held >= 8) {
            held -= 8;
            bytes[written] = (group >> held) & 0xff;
            written += 1;
        }
    }
    return { ok: true, value: bytes.subarray(0, written) };
}
export function linkNxIrProgram(entry, options) {
    const result = tryLinkNxIrProgram(entry, options);
    if (!result.ok) {
        throw new NxIrRuntimeError(result.diagnostics);
    }
    return result.value;
}
export function tryLinkNxIrProgram(entry, options) {
    const diagnostics = [];
    const modulesByIdentity = new Map();
    // The prelude is the one module no host has to supply: the host's resolver is asked first, and
    // the built-in image answers for the prelude's identity when the host does not. This wraps the
    // resolver rather than seeding a slot, so it answers at any depth of the link, including for a
    // module the host did supply.
    const resolve = (identity) => {
        const supplied = options.resolve(identity);
        if (supplied !== undefined || identity !== NX_PRELUDE_MODULE_IDENTITY) {
            return supplied;
        }
        const prelude = builtInPrelude();
        if (prelude.ok) {
            return prelude.value;
        }
        diagnostics.push(diagnostic("nx-ir-prelude-image", `The built-in prelude could not be prepared: ${prelude.diagnostics
            .map((reported) => reported.message)
            .join(" ")}`));
        return undefined;
    };
    const link = (module) => {
        const existing = modulesByIdentity.get(module.identity);
        if (existing !== undefined) {
            return existing;
        }
        const slots = [];
        const linked = { module, slots };
        // Registered before its slots resolve, so a module that names itself through another
        // module's table links to one object rather than recursing.
        modulesByIdentity.set(module.identity, linked);
        slots.push(linked);
        module.artifact.modules.slice(1).forEach((entryTable, offset) => {
            const slot = offset + 1;
            const resolved = resolve(entryTable.identity);
            if (resolved === undefined) {
                diagnostics.push(diagnostic("nx-ir-link-missing-module", `Module '${module.identity}' links against '${entryTable.identity}', which the resolver did not supply.`));
                slots.push(linked);
                return;
            }
            if (resolved.identity !== entryTable.identity) {
                diagnostics.push(diagnostic("nx-ir-link-identity", `The resolver answered '${entryTable.identity}' with a module whose identity is '${resolved.identity}'.`));
            }
            if (resolved.version !== entryTable.version && options.allowVersionMismatch !== true) {
                diagnostics.push(diagnostic("nx-ir-link-version", `Module '${module.identity}' was compiled against '${entryTable.identity}' version '${entryTable.version}', but the resolved module is version '${resolved.version}'.`));
            }
            for (const name of module.externalReferences.get(slot) ?? []) {
                if (!resolved.declarationsByName.has(name)) {
                    diagnostics.push(diagnostic("nx-ir-link-missing-declaration", `Module '${module.identity}' references '${name}' in '${entryTable.identity}', which does not declare it.`));
                }
            }
            slots.push(link(resolved));
        });
        return linked;
    };
    const linkedEntry = link(entry);
    if (diagnostics.length > 0) {
        return { ok: false, diagnostics };
    }
    return {
        ok: true,
        value: {
            entry: linkedEntry,
            modulesByIdentity,
            functionEntrypoints: entry.functionEntrypoints,
            componentEntrypoints: entry.componentEntrypoints,
            nominalShapesFor: (discriminator) => nominalShapesFor(modulesByIdentity, discriminator),
        },
    };
}
/**
 * The shapes a `$type` names across the linked modules.
 *
 * Each module already holds its own shapes indexed by discriminator, so this is one map lookup per
 * linked module — the modules of a program are few, however many declarations they hold. A base is
 * resolved through the module that wrote it, since its slot is that module's.
 */
function nominalShapesFor(modulesByIdentity, discriminator) {
    const shapes = [];
    for (const linked of modulesByIdentity.values()) {
        for (const skeleton of linked.module.nominalShapeSkeletons.get(discriminator) ?? []) {
            shapes.push({
                discriminator: skeleton.discriminator,
                declaration: `${linked.module.identity}::${skeleton.declarationName}`,
                fields: skeleton.fields,
                bases: skeleton.bases.map((base) => declarationKey(linked, base)),
                isAbstract: skeleton.isAbstract,
                linked,
            });
        }
    }
    return shapes;
}
/**
 * Prepares and links a self-contained artifact: one whose module table holds only itself.
 */
export function prepareNxIrProgram(input) {
    const result = tryPrepareNxIrProgram(input);
    if (!result.ok) {
        throw new NxIrRuntimeError(result.diagnostics);
    }
    return result.value;
}
export function tryPrepareNxIrProgram(input) {
    const prepared = tryPrepareNxIrModule(input);
    if (!prepared.ok) {
        return prepared;
    }
    return tryLinkNxIrProgram(prepared.value, { resolve: () => undefined });
}
/** The key that identifies one declaration across a program: its module's identity and its name. */
export function declarationKey(linked, reference) {
    const target = linked.slots[reference.slot] ?? linked;
    return `${target.module.identity}::${reference.name}`;
}
// ------------------------------------------------------------------------------------------------
// Public evaluation APIs
// ------------------------------------------------------------------------------------------------
/**
 * The program an evaluation API runs: a linked program, or a prepared module whose table names
 * only itself, which is a program on its own. A module that names other modules must be linked.
 */
function programOf(program) {
    if ("entry" in program) {
        return program;
    }
    if (program.artifact.modules.length > 1) {
        fail("nx-ir-unlinked", `Module '${program.identity}' names ${program.artifact.modules.length - 1} other module(s) in its table and must be linked with linkNxIrProgram before it is evaluated.`);
    }
    return linkNxIrProgram(program, { resolve: () => undefined });
}
export function evaluateFunction(program, name, args = [], options = {}) {
    return evaluate(options, (input) => measureValues(input, args), (evaluation) => {
        requireHostList(args, `the arguments of '${name}'`);
        const linkedProgram = programOf(program);
        beginEnvironment(linkedProgram, evaluation);
        const declaration = linkedProgram.functionEntrypoints.get(name);
        if (declaration === undefined || declaration.kind.tag !== "function") {
            fail("nx-ir-missing-entrypoint", `Function entrypoint '${name}' was not found.`);
        }
        // Counted before any is read, so a list far longer than the function takes is refused for
        // its length and is not copied.
        requireArgumentCount(declaration.name, declaration.kind.params, args.length);
        const read = readHostArguments(args, declaration.kind.params, evaluation);
        const result = invokeFunction(linkedProgram, linkedProgram.entry, declaration, read, evaluation, 0, true);
        return entryResult(declarationContext(linkedProgram, linkedProgram.entry, declaration, evaluation), result);
    });
}
export function constructComponentDescriptor(program, name, props = {}, content = [], options = {}) {
    const measured = (input) => {
        measureRecord(input, props);
        measureValues(input, content);
    };
    return evaluate(options, measured, (evaluation) => {
        const readProps = readHostRecord(props, `${name} props`);
        const readContent = readHostValues(content, `${name} content`, (index) => `${name} content[${index}]`);
        const linkedProgram = programOf(program);
        beginEnvironment(linkedProgram, evaluation);
        const { declaration, component } = componentDeclaration(linkedProgram, name);
        const { fields: input, handlers } = splitHandlerProperties(linkedProgram.entry, declaration, readProps, `${name} props`);
        const contentField = component.props.find((field) => field.isContent);
        // A host supplies content as an argument, with no body to have been written or not written,
        // and the argument defaults to the empty array. So no content passed means no content: there is
        // no way for a caller to say "a body that produced nothing", and the declared default stands.
        applyContentBinding(input, contentField?.name, component.props, readContent, name, false);
        const normalized = normalizeFields(linkedProgram, linkedProgram.entry, declaration, component.props, input, [], `${name} props`, false, evaluation);
        return canonicalizeRendered({ $type: declaration.name, ...normalized, ...handlerObject(handlers) }, undefined, declarationContext(linkedProgram, linkedProgram.entry, declaration, evaluation)).value;
    });
}
export function initializeComponent(program, name, props = {}, options = {}) {
    // The props, and the state when the host passes one. The parent instance is not input.
    const measured = (input) => {
        measureRecord(input, props);
        if (options.state !== undefined) {
            measureRecord(input, options.state);
        }
    };
    return evaluate(options, measured, (evaluation) => {
        const path = `${name} props`;
        const readProps = withoutEnvironment(readHostRecord(props, path));
        const readState = options.state === undefined ? undefined : readHostRecord(options.state, `${name} state`);
        const linkedProgram = programOf(program);
        beginEnvironment(linkedProgram, evaluation);
        const { declaration, component } = componentDeclaration(linkedProgram, name);
        if (component.isAbstract || component.body < 0) {
            fail("nx-ir-component", `Component '${name}' cannot be initialized because it has no body.`);
        }
        const resolved = resolveParentHandlersInProps(readProps, options.parent, path);
        const { fields, handlers: handlerProps } = splitHandlerProperties(linkedProgram.entry, declaration, resolved, path);
        const frame = [];
        const normalizedProps = normalizeFields(linkedProgram, linkedProgram.entry, declaration, component.props, fields, frame, path, false, evaluation);
        const output = declarationContext(linkedProgram, linkedProgram.entry, declaration, evaluation);
        const state = settleState(output, component, readState === undefined
            ? normalizeFields(linkedProgram, linkedProgram.entry, declaration, component.state, {}, frame, `${name} state`, false, evaluation)
            : normalizeFields(linkedProgram, linkedProgram.entry, declaration, component.state, { ...readState }, frame, `${name} state`, true, evaluation), frame);
        const { value: rendered, handlers } = reportedOutput(placeOutput(output, evalNode(component.body, {
            program: linkedProgram,
            linked: linkedProgram.entry,
            declaration,
            frame,
            evaluation,
            depth: 0,
        })), 1, output);
        chargeWrittenFields(state, output);
        const instance = freezeInstance({
            component: name,
            declaration,
            props: normalizedProps,
            handlerProps,
            state,
            handlers,
            generation: 1,
        });
        if (evaluation.origins !== undefined) {
            instanceOrigins.set(instance, evaluation.origins);
        }
        return { rendered, state: { ...state }, instance };
    });
}
export function evaluateComponent(program, name, props, state, options = {}) {
    const measured = (input) => {
        measureRecord(input, props);
        measureRecord(input, state);
    };
    return evaluate(options, measured, (evaluation) => {
        const path = `${name} props`;
        const readProps = withoutEnvironment(readHostRecord(props, path));
        const readState = readHostRecord(state, `${name} state`);
        const linkedProgram = programOf(program);
        beginEnvironment(linkedProgram, evaluation);
        const { declaration, component } = componentDeclaration(linkedProgram, name);
        if (component.isAbstract || component.body < 0) {
            fail("nx-ir-component", `Component '${name}' cannot be evaluated because it has no body.`);
        }
        const { fields } = splitHandlerProperties(linkedProgram.entry, declaration, readProps, path);
        const frame = [];
        normalizeFields(linkedProgram, linkedProgram.entry, declaration, component.props, fields, frame, path, false, evaluation);
        const output = declarationContext(linkedProgram, linkedProgram.entry, declaration, evaluation);
        settleState(output, component, normalizeFields(linkedProgram, linkedProgram.entry, declaration, component.state, readState, frame, `${name} state`, true, evaluation), frame);
        return {
            rendered: reportedOutput(placeOutput(output, evalNode(component.body, {
                program: linkedProgram,
                linked: linkedProgram.entry,
                declaration,
                frame,
                evaluation,
                depth: 0,
            })), undefined, output).value,
        };
    });
}
/**
 * Dispatches a batch against an instance and returns the next one, without touching the instance
 * given. Each entry is either an action the component emits, which runs the handler the parent
 * bound on the instance's props, or an `ActionHandlerInvocation` naming a handler of the
 * instance's most recent rendered output by token, with the action to feed it. Entries run in
 * order. A handler the component's own body bound reads the state live and patches it with the
 * component's `State.Update` records; any other handler sees only what it captured, and
 * everything it returns is an effect. The body is rendered once against the state the batch
 * produced. A failure throws before anything is returned, so the instance given stays the state of
 * record. One operation budget covers the whole batch and the render after it.
 */
export function dispatchComponentActions(program, instance, batch, options = {}) {
    // The entries of the batch, all of them before any runs. The instance is not input.
    return evaluate(options, (input) => measureValues(input, batch), (evaluation) => {
        // The batch is host input, which has no origin. A host may pass back a record the runtime
        // handed it, in a state or an instance, which is a key of the lineage, so when the dispatch
        // keeps origins the batch is read as new objects that no map holds.
        const fresh = evaluation.origins !== undefined || instanceOrigins.has(instance);
        const entries = readHostValues(batch, "the dispatched batch", (index) => `dispatch entry ${index}`, fresh);
        const linkedProgram = programOf(program);
        beginEnvironment(linkedProgram, evaluation);
        return dispatchBatch(linkedProgram, instance, entries, evaluation);
    });
}
function dispatchBatch(linkedProgram, instance, batch, evaluation) {
    const { declaration, component } = componentDeclaration(linkedProgram, instance.component);
    if (declaration !== instance.declaration) {
        fail("nx-ir-component", `The instance of '${instance.component}' was initialized by another program.`);
    }
    const linked = linkedProgram.entry;
    const ownerKey = `${linked.module.identity}::${declaration.name}`;
    // A component's state record is declared beside it, in the entry module.
    const stateKey = component.stateRecord === undefined ? undefined : declarationKey(linked, component.stateRecord);
    // The records the instance holds keep the origins its lineage recorded for them, whether or not
    // this call records any of its own.
    const lineage = instanceOrigins.get(instance);
    if (lineage !== undefined) {
        evaluation.origins = lineage;
    }
    let working = { ...instance.state };
    const effects = [];
    batch.forEach((entry, index) => {
        const path = `dispatch entry ${index}`;
        const object = requireObject(entry, path);
        if (object.$type === handlerInvocationTypeName) {
            const token = object.token;
            if (typeof token !== "string") {
                fail("nx-ir-boundary-type", `Expected ${path} to carry a string 'token' read from rendered output.`);
            }
            const handler = instance.handlers.get(token);
            if (handler === undefined) {
                fail("nx-ir-handler-token", `Unknown handler token '${token}' for the '${instance.component}' instance.`);
            }
            const owned = handler.owner === ownerKey;
            const results = invokeHandler(linkedProgram, handler, requireObject(object.action, `${path}.action`), owned ? { component, state: working } : undefined, evaluation);
            for (const result of results) {
                if (owned && stateKey !== undefined && isUpdateRecordFor(result, linkedProgram, stateKey)) {
                    working = patchComponentState(linkedProgram, linked, declaration, component, working, result, evaluation);
                }
                else {
                    effects.push(result);
                }
            }
            return;
        }
        const typeName = object.$type;
        if (typeof typeName !== "string") {
            fail("nx-ir-boundary-type", `Expected ${path} to be an action record with a '$type' discriminator.`);
        }
        const emit = component.emits.find((candidate) => resolveReference(linked, candidate.action.slot, candidate.action.name).declaration.name === typeName);
        if (emit === undefined) {
            fail("nx-ir-component-action", `Component '${instance.component}' does not emit '${typeName}'.`);
        }
        // The entry is host input, so it is constructed against the emitted action before the handler
        // is looked up: a malformed payload fails whether or not the parent bound one.
        const action = normalizeActionInput(linkedProgram, resolveReference(linked, emit.action.slot, emit.action.name), object, `${typeName} action`, evaluation);
        const handler = instance.handlerProps.get(handlerPropertyName(emit.name));
        if (handler !== undefined) {
            // The parent bound this handler, so everything it returns belongs to the parent, via the
            // host. A loop rather than a spread, which the engine limits to so many arguments.
            for (const effect of invokeHandler(linkedProgram, handler, action, undefined, evaluation)) {
                effects.push(effect);
            }
        }
    });
    // The body sees the declared props and the state, as it did at initialization; the handler
    // props the parent bound are carried by the instance but were never in scope.
    // A prop or state field the instance carries no key for is an empty optional, which the body
    // reads as the empty value.
    const frame = [];
    component.props.forEach((field, index) => {
        frame[index] = instance.props[field.name] ?? [];
    });
    component.state.forEach((field, index) => {
        frame[component.props.length + index] = working[field.name] ?? [];
    });
    const generation = instance.generation + 1;
    const output = declarationContext(linkedProgram, linked, declaration, evaluation);
    const { value: rendered, handlers } = reportedOutput(placeOutput(output, evalNode(component.body, { program: linkedProgram, linked, declaration, frame, evaluation, depth: 0 })), generation, output);
    const writtenEffects = effects.map((effect) => canonicalizeRendered(effect, undefined, output).value);
    chargeWrittenFields(working, output);
    const next = freezeInstance({
        component: instance.component,
        declaration,
        props: instance.props,
        handlerProps: instance.handlerProps,
        state: working,
        handlers,
        generation,
    });
    if (evaluation.origins !== undefined) {
        instanceOrigins.set(next, evaluation.origins);
    }
    return {
        rendered,
        effects: writtenEffects,
        state: { ...working },
        instance: next,
    };
}
export function normalizeComponentState(program, name, state, options = {}) {
    return evaluate(options, (input) => measureRecord(input, state), (evaluation) => {
        const readState = readHostRecord(state, `${name} state`);
        const linkedProgram = programOf(program);
        beginEnvironment(linkedProgram, evaluation);
        const { declaration, component } = componentDeclaration(linkedProgram, name);
        const normalized = normalizeFields(linkedProgram, linkedProgram.entry, declaration, component.state, readState, propsFrame(component), `${name} state`, true, evaluation);
        chargeWrittenFields(normalized, declarationContext(linkedProgram, linkedProgram.entry, declaration, evaluation));
        return normalized;
    });
}
/**
 * A frame with the prop slots left unbound, for validating state on its own: no default is
 * evaluated there, so nothing reads a prop, and a slot that is read anyway fails as unbound
 * rather than yielding a value the props never held.
 */
function propsFrame(component) {
    return new Array(component.props.length);
}
/**
 * Applies a patch to host-owned component state and returns the validated next state.
 *
 * The patch is either a plain partial state object or the update record of the component's state,
 * `{ $type: "<Component>.State.Update", ... }`. Either way a present field replaces the current value, an
 * absent one keeps it, and a present empty value — `null` or `[]` — clears an optional state field,
 * so the next state carries no key for it; for a field that is not optional it is rejected.
 */
export function applyComponentStatePatch(program, name, currentState, patch, options = {}) {
    const measured = (input) => {
        measureRecord(input, currentState);
        measureRecord(input, patch);
    };
    return evaluate(options, measured, (evaluation) => {
        const readState = readHostRecord(currentState, `${name} state`);
        const readPatch = readHostRecord(patch, `${name} state patch`);
        const linkedProgram = programOf(program);
        beginEnvironment(linkedProgram, evaluation);
        const { declaration, component } = componentDeclaration(linkedProgram, name);
        const patched = patchComponentState(linkedProgram, linkedProgram.entry, declaration, component, readState, readPatch, evaluation);
        chargeWrittenFields(patched, declarationContext(linkedProgram, linkedProgram.entry, declaration, evaluation));
        return patched;
    });
}
/** Applies a patch to a component's state with full validation: what `applyComponentStatePatch` and dispatch share. */
function patchComponentState(program, linked, declaration, component, currentState, patch, evaluation) {
    const name = declaration.name;
    const { $type: discriminator, ...fields } = patch;
    const expectedUpdate = `${name}.State.Update`;
    if (discriminator !== undefined && discriminator !== expectedUpdate) {
        fail("nx-ir-state-patch", `Cannot apply '${String(discriminator)}' to ${name} state; only '${expectedUpdate}' patches it.`);
    }
    const known = new Set(component.state.map((field) => field.name));
    for (const key of Object.keys(fields)) {
        if (!known.has(key)) {
            fail("nx-ir-state-field", `Unknown ${name} state field '${key}'.`);
        }
    }
    return normalizeFields(program, linked, declaration, component.state, { ...currentState, ...fields }, propsFrame(component), `${name} state`, true, evaluation);
}
function componentDeclaration(program, name) {
    const declaration = program.componentEntrypoints.get(name);
    if (declaration === undefined || declaration.kind.tag !== "component") {
        fail("nx-ir-component", `Component '${name}' was not found.`);
    }
    return { declaration, component: declaration.kind };
}
/**
 * The origins kept for each instance's lineage, so a dispatch finds the origins of the records its
 * state holds. A value a host passes is never in one: a dispatch reads its batch as new objects
 * (see {@link readHostValue}), and every other call starts a map of its own, so a record the host
 * passes in has no origin, as it has none in every runtime.
 */
const instanceOrigins = new WeakMap();
/** Records that node `nodeIndex` of `context` constructed `record`, in a call given an origins report. */
function originated(record, context, nodeIndex) {
    const evaluation = context.evaluation;
    if (evaluation.recording) {
        evaluation.origins.set(record, {
            linked: context.linked, node: nodeIndex,
            ...(evaluation.callSites === undefined ? {} : { callSites: evaluation.callSites.slice().reverse() }),
        });
    }
    return record;
}
/** Gives `record`, rebuilt from `from`, the origin `from` has, in a call that keeps track of origins. */
function carryOrigin(record, from, evaluation) {
    const origins = evaluation.origins;
    if (origins !== undefined) {
        const origin = origins.get(from);
        if (origin !== undefined) {
            origins.set(record, origin);
        }
    }
    return record;
}
/**
 * Runs one call of an exported evaluation function under the limits `options` sets, with the whole
 * budget. An option that is not what it must be is refused before anything runs. Then the host's
 * input is measured, when it set a limit on it: `input` adds each value the call was passed to the
 * measure it is given, and a call whose input is over the limit is refused before `run` looks at
 * the program. `run` starts by reading the same values as host values, limit or no limit: see
 * {@link readHostValue}. A `RangeError` the engine raises along the way — a call stack, a string or an array
 * past what the engine holds — is reported as `nx-ir-resource-limit` naming the `engine` limit.
 * Every other exception propagates: it is a fault of the runtime, not of the program. However the
 * call ends, what it used is written to the `usage` object the host gave, if it gave one.
 */
function evaluate(options, input, run) {
    // The reports are cleared before anything else can refuse the call, so that an object the host
    // gave to an earlier call never shows that call's numbers or entries for this one. Each is
    // cleared before either is refused, so one the runtime cannot write to leaves the other cleared.
    let refusal;
    const cleared = (clear) => {
        try {
            return clear();
        }
        catch (error) {
            refusal ??= error;
            return undefined;
        }
    };
    const usage = cleared(() => clearedUsage(options.usage));
    const origins = cleared(() => clearedOrigins(options.origins));
    if (refusal !== undefined) {
        throw refusal;
    }
    const maxOperations = options.maxOperations;
    if (maxOperations !== undefined && !(Number.isSafeInteger(maxOperations) && maxOperations >= 0)) {
        fail("nx-ir-options", `The maxOperations option must be a non-negative safe integer, got ${String(maxOperations)}.`);
    }
    const maxInputSize = options.maxInputSize;
    if (maxInputSize !== undefined && !(Number.isSafeInteger(maxInputSize) && maxInputSize >= 0)) {
        fail("nx-ir-options", `The maxInputSize option must be a non-negative safe integer, got ${String(maxInputSize)}.`);
    }
    const evaluation = {
        maxCallDepth: options.maxCallDepth ?? NX_DEFAULT_MAX_CALL_DEPTH,
        maxRangeLength: options.maxRangeLength ?? NX_DEFAULT_MAX_RANGE_LENGTH,
        maxOperations,
        remaining: maxOperations ?? Infinity,
        nesting: 0,
        defaultFailed: false,
        origins: origins === undefined ? undefined : new WeakMap(),
        recording: origins !== undefined,
        entries: [],
        callSites: origins?.includeCallSites === true ? [] : undefined,
        environment: options.environment ?? rootEnvironment,
        env: newEnvironmentState(),
    };
    if (!(evaluation.environment instanceof NxEnvironment)) {
        fail("nx-ir-options", "The environment option must be an environment made with environment(values).");
    }
    let inputSize;
    try {
        if (maxInputSize !== undefined) {
            const measure = { size: 0, limit: maxInputSize };
            input(measure);
            if (measure.size > maxInputSize) {
                failLimit({ name: "maxInputSize", value: maxInputSize }, `The call's input is larger than its limit of ${maxInputSize}.`);
            }
            inputSize = measure.size;
        }
        const result = run(evaluation);
        if (origins !== undefined) {
            // As for `usage` below: a write to the host's object that fails is dropped.
            try {
                origins.entries = evaluation.entries;
            }
            catch {
                // Dropped.
            }
        }
        return result;
    }
    catch (error) {
        if (error instanceof RangeError) {
            throw new NxIrRuntimeError([
                {
                    severity: "error",
                    code: "nx-ir-resource-limit",
                    message: `The evaluation reached a limit of the JavaScript engine: ${error.message}`,
                    limit: { name: "engine" },
                },
            ]);
        }
        throw error;
    }
    finally {
        if (usage !== undefined) {
            // The object is the host's, and a write to it can run the host's code. Whatever that does,
            // the call's own outcome stands.
            try {
                if (maxOperations !== undefined) {
                    usage.operations = maxOperations - evaluation.remaining;
                }
                if (inputSize !== undefined) {
                    usage.inputSize = inputSize;
                }
            }
            catch {
                // Dropped: see above.
            }
        }
    }
}
/**
 * The `usage` object of a call's options with both of its members removed, ready for the call's
 * report, or `undefined` when the host gave none. The object must be one the runtime can write to,
 * and writing is the test: both members are set and then removed, and a value that is no object,
 * or on which either step throws, is refused. Removing a member a frozen object does not have
 * succeeds, so removing alone would not find one.
 */
function clearedUsage(usage) {
    if (usage === undefined) {
        return undefined;
    }
    if (typeof usage !== "object" || usage === null) {
        fail("nx-ir-options", `The usage option must be an object the runtime can write to, got ${usage === null ? "null" : typeof usage}.`);
    }
    const sink = usage;
    try {
        sink.operations = 0;
        sink.inputSize = 0;
        delete sink.operations;
        delete sink.inputSize;
    }
    catch {
        fail("nx-ir-options", "The usage option must be an object the runtime can write to: its members could not be set and removed.");
    }
    return sink;
}
/**
 * The `origins` object of a call's options with its `entries` set to an empty list, ready for the
 * call's report, or `undefined` when the host gave none. Setting the member is the test that the
 * object is one the runtime can write to: a value that is no object, or on which it throws, is
 * refused.
 */
function clearedOrigins(origins) {
    if (origins === undefined) {
        return undefined;
    }
    if (typeof origins !== "object" || origins === null) {
        fail("nx-ir-options", `The origins option must be an object the runtime can write to, got ${origins === null ? "null" : typeof origins}.`);
    }
    const sink = origins;
    try {
        sink.entries = [];
    }
    catch {
        fail("nx-ir-options", "The origins option must be an object the runtime can write to: its entries could not be set.");
    }
    if (sink.includeCallSites !== undefined && typeof sink.includeCallSites !== "boolean") {
        fail("nx-ir-options", "The origins includeCallSites option must be a boolean.");
    }
    return sink;
}
/**
 * Whether `value` is an object the measure enters: one whose prototype is `Object.prototype`, of
 * this realm or another, or nothing. A `Date`, a `Map`, an instance of a class and a function
 * value are not, and neither is a handler the runtime made, which holds the linked program.
 */
function isPlainInput(value) {
    if (typeof value !== "object" || value === null || madeHandlers.has(value)) {
        return false;
    }
    const prototype = Object.getPrototypeOf(value);
    return prototype === null || Object.getPrototypeOf(prototype) === null;
}
/**
 * Adds the size of one host value to `measure`, as `docs/nx-ir-format.md` defines the input size
 * of a call: one for the value, a list, an empty one and a `null` included, one more for every 64
 * UTF-16 code units of a string, of a type name and of each field name, and then what it holds.
 * A `$type` member that holds a string is the type name and counts its length alone. A member that
 * is `undefined` is a member left out, and neither its name nor a value is counted. A value that
 * is no canonical value is one value and is not entered: a call refuses it when it reads its
 * input, after the measure.
 *
 * <para>The walk keeps its own stack, so no nesting reaches the engine's, and it takes every
 * reference it meets as a new value, so an object that holds itself is counted until the limit is
 * passed. It stops as soon as the size passes the limit. A list is read by index, one item at a
 * time. An object's names have to be listed when it is entered, all at once, so the walk counts
 * them then, the ones whose value is not `undefined`: every member costs at least one, except a
 * `$type` that holds a string, so an object
 * with more members than the limit has room for is refused when its names are listed, and the
 * members of an object that is entered are reserved against the limit until they are read. Each
 * object entered is one of the size and its members but one are reserved, so the names listed in
 * one call that hold a value are no more than twice the limit, and those of the one object the
 * limit is passed in: that one listing is the only cost the limit does not bound, however an
 * object is nested in itself or in others, beside the names of members that are `undefined`,
 * which a value read from JSON never has.</para>
 */
function measureValue(measure, value) {
    if (measure.size > measure.limit) {
        return;
    }
    const pending = [];
    // The members of the objects on the stack that are not read yet, less one for each object,
    // whose `$type` may cost nothing: what the size will grow by at the least.
    let reserved = 0;
    let next = value;
    for (;;) {
        measure.size += 1;
        if (typeof next === "string") {
            measure.size += lengthCost(next);
        }
        else if (Array.isArray(next)) {
            pending.push({ items: next, object: undefined, keys: undefined, index: 0, reserved: 0 });
        }
        else if (isPlainInput(next)) {
            const keys = Object.keys(next);
            let members = 0;
            for (const key of keys) {
                if (next[key] !== undefined) {
                    members += 1;
                }
            }
            const least = Math.max(members - 1, 0);
            if (least > measure.limit - measure.size - reserved) {
                // The input is larger than the limit whatever the members hold, so none is read.
                measure.size += reserved + least;
                return;
            }
            reserved += least;
            pending.push({ items: undefined, object: next, keys, index: 0, reserved: least });
        }
        if (measure.size > measure.limit) {
            return;
        }
        // The next value to count: the next item or field of the innermost list or object that has one.
        for (;;) {
            const top = pending[pending.length - 1];
            if (top === undefined) {
                return;
            }
            if (top.items !== undefined) {
                if (top.index < top.items.length) {
                    next = top.items[top.index++];
                    break;
                }
                pending.pop();
                continue;
            }
            const keys = top.keys;
            if (top.index >= keys.length) {
                pending.pop();
                continue;
            }
            const key = keys[top.index++];
            const held = top.object[key];
            if (held === undefined) {
                continue;
            }
            if (key === "$type" && typeof held === "string") {
                // The type name is the one member nothing was reserved for.
                measure.size += lengthCost(held);
                if (measure.size > measure.limit) {
                    return;
                }
                continue;
            }
            if (top.reserved > 0) {
                top.reserved -= 1;
                reserved -= 1;
            }
            measure.size += lengthCost(key);
            if (measure.size > measure.limit) {
                return;
            }
            next = held;
            break;
        }
    }
}
/**
 * Adds each of `values` to `measure`: the positional arguments of a call, its content, or the
 * entries of a batch. The list itself is not a value the host supplied and is not counted. An
 * element that is `undefined`, or a hole, is the empty value and counts one.
 */
function measureValues(measure, values) {
    if (!Array.isArray(values)) {
        measureValue(measure, values);
        return;
    }
    for (let index = 0; index < values.length && measure.size <= measure.limit; index += 1) {
        measureValue(measure, values[index]);
    }
}
/**
 * Adds a map of named values to `measure` as the one record it is passed as: props, a state, a
 * patch or arguments by name. One the host left out is an empty record, which is one.
 */
function measureRecord(measure, fields) {
    measureValue(measure, fields === undefined ? {} : fields);
}
/**
 * The size of one value as `docs/nx-ir-format.md` defines the input size of a call and as
 * {@link NxRuntimeOptions.maxInputSize} measures it. It evaluates nothing and needs no program.
 *
 * <para>With a `limit`, measuring stops as soon as the size passes it and the result is some
 * number greater than the limit: the value is too large, and how large is not found out. A host
 * uses this to hold one part of what it passes to a number of its own before it calls.</para>
 *
 * <para>Pass a limit for any value that did not come from JSON. The walk takes every reference
 * as a new value, so a value that holds itself has no finite size, and measuring one with no
 * limit does not return: it ends when the engine runs out of memory.</para>
 *
 * <para>An object is measured as one record, which is how the props, the state, the patch and the
 * arguments by name of a call are measured. An array is measured as the list it is, which is one
 * more than its items add to a call that takes them as its positional arguments, its content or
 * its batch, since a call counts the entries and not the list.</para>
 */
export function measureInputSize(value, limit) {
    if (limit !== undefined && !(Number.isSafeInteger(limit) && limit >= 0)) {
        fail("nx-ir-options", `The limit of measureInputSize must be a non-negative safe integer, got ${String(limit)}.`);
    }
    const measure = { size: 0, limit: limit ?? Infinity };
    measureValue(measure, value);
    return measure.size;
}
/**
 * Reads a value a host passed as a canonical value in its JavaScript form, which
 * `docs/nx-ir-format.md` defines: `null`, a boolean, a number, a string, an array or a plain
 * object, which is what {@link isPlainInput} takes, and a handler or a function value this runtime
 * made. Anything else is refused with `nx-ir-boundary-type` and the path to it from `path`, and is
 * not read: nothing is converted. A member of a plain object that is `undefined` is a member left
 * out, and the value returned does not have it. An item of an array cannot be left out, so one
 * that is `undefined`, or a hole, is refused, and so is `undefined` itself.
 *
 * <para>The value returned is the host's own when nothing was left out, which is the usual case.
 * Otherwise the objects and arrays on the way down to a member that was left out are copied
 * without it and the rest is shared, so the host's value is never changed. With `fresh`, every
 * array and plain object is copied, so that none returned is an object the host holds: a dispatch
 * reads its batch so when it keeps origins by object, since a host may pass back a record the
 * runtime handed it, and a record a host passes has no origin. A handler or a function value is
 * still returned as it is: it is not a record and has no origin.</para>
 *
 * <para>The walk keeps its own stack, as the measure does, so no nesting reaches the engine's. It
 * keeps the objects it is inside, and refuses one found inside itself, which has no finite size;
 * the same object held twice side by side is two values. It charges no operation: it runs once in
 * a call, over input whose size is the host's to limit, and before anything is evaluated.</para>
 */
function readHostValue(value, path, fresh = false) {
    if (!fresh && isReadAsPassed(value, 0)) {
        return value;
    }
    const frames = [];
    const entered = new Set();
    const copyOf = (frame) => (frame.copy ??= frame.keys === undefined ? frame.source.slice() : { ...frame.source });
    // Where the value being read is: the item or member each entered list and object is at.
    const here = () => path + frames.map((frame) => (frame.keys === undefined ? `[${frame.index - 1}]` : `.${frame.keys[frame.index - 1]}`)).join("");
    let next = value;
    for (;;) {
        if (Array.isArray(next) || isPlainInput(next)) {
            if (entered.has(next)) {
                fail("nx-ir-boundary-type", `Expected ${here()} to be a value of finite size, got an object that holds itself.`);
            }
            entered.add(next);
            frames.push({ source: next, keys: Array.isArray(next) ? undefined : Object.keys(next), index: 0, copy: undefined });
        }
        else {
            if (!isHostScalar(next)) {
                const got = describeHostValue(next);
                fail("nx-ir-boundary-type", `Expected ${here()} to be ${hostValueKinds}, got ${got}${typeof next === "object" ? ", which is not a plain object" : ""}.`);
            }
            if (frames.length === 0) {
                return next;
            }
        }
        // The next value to read: the next item or member of the innermost list or object that has
        // one. A list or an object with none left is read, and goes into the one it is in if anything
        // was left out of it.
        for (;;) {
            const top = frames[frames.length - 1];
            if (top.keys === undefined) {
                const items = top.source;
                if (top.index < items.length) {
                    next = items[top.index++];
                    break;
                }
            }
            else {
                const object = top.source;
                let held;
                while (held === undefined && top.index < top.keys.length) {
                    const key = top.keys[top.index++];
                    held = object[key];
                    if (held === undefined) {
                        delete copyOf(top)[key];
                    }
                }
                if (held !== undefined) {
                    next = held;
                    break;
                }
            }
            frames.pop();
            entered.delete(top.source);
            const read = fresh ? copyOf(top) : (top.copy ?? top.source);
            const parent = frames[frames.length - 1];
            if (parent === undefined) {
                return read;
            }
            if (read !== top.source) {
                const copy = copyOf(parent);
                if (parent.keys === undefined) {
                    copy[parent.index - 1] = read;
                }
                else {
                    copy[parent.keys[parent.index - 1]] = read;
                }
            }
        }
    }
}
/** How deeply {@link isReadAsPassed} looks into a value before it leaves the value to the full reading. */
const READ_AS_PASSED_DEPTH = 32;
/**
 * Whether {@link readHostValue} would return `value` as it is: every value in it is one a host
 * passes, and no member of an object in it is `undefined`. This is the usual case, answered
 * without the stack, the paths and the copies the full reading keeps. It answers `false` for
 * whatever it does not settle, and the full reading then decides: a value to refuse, a member to
 * leave out, an object whose prototype is another realm's, and a value nested more deeply than
 * `READ_AS_PASSED_DEPTH`, which is every value that holds itself. So its recursion is bounded by
 * that depth and not by the input.
 */
function isReadAsPassed(value, depth) {
    if (typeof value !== "object") {
        return typeof value === "string" || typeof value === "number" || typeof value === "boolean";
    }
    if (value === null) {
        return true;
    }
    if (depth >= READ_AS_PASSED_DEPTH) {
        return false;
    }
    if (Array.isArray(value)) {
        for (let index = 0; index < value.length; index += 1) {
            const item = value[index];
            if (typeof item !== "string" && typeof item !== "number" && typeof item !== "boolean" && !isReadAsPassed(item, depth + 1)) {
                return false;
            }
        }
        return true;
    }
    const prototype = Object.getPrototypeOf(value);
    if (prototype !== Object.prototype && prototype !== null) {
        return isFunctionReference(value);
    }
    const object = value;
    if (object.$nxKind !== undefined && madeHandlers.has(object)) {
        return true;
    }
    // Every name `Object.keys` lists is one this loop reads, so nothing the full reading would read
    // is missed; a name it reads beside them can only send the value to the full reading.
    for (const key in object) {
        const held = object[key];
        if (typeof held !== "string" && typeof held !== "number" && typeof held !== "boolean" && !isReadAsPassed(held, depth + 1)) {
            return false;
        }
    }
    return true;
}
const hostValueKinds = "null, a boolean, a number, a string, an array or a plain object";
/** Whether `value` is a host value with nothing inside it to read: a scalar, or a handler or a function value this runtime made. */
function isHostScalar(value) {
    switch (typeof value) {
        case "string":
        case "number":
        case "boolean":
            return true;
        case "object":
            return value === null || madeHandlers.has(value) || isFunctionReference(value);
        default:
            return false;
    }
}
/** What a value that is no host value is, for the diagnostic that refuses it. */
function describeHostValue(value) {
    if (typeof value !== "object" || value === null) {
        return value === undefined ? "undefined" : typeof value === "function" ? "a function" : `a ${typeof value}`;
    }
    // The object is the host's, and so is whatever answers for its class.
    let name;
    try {
        name = Object.getPrototypeOf(value)?.constructor?.name;
    }
    catch {
        name = undefined;
    }
    return typeof name === "string" && name !== "" ? `an instance of ${name}` : "an object of a class with no name";
}
/**
 * Requires `fields` to be the plain object a host passes named values in: props, a state, a patch
 * or arguments by name.
 */
function requirePlainRecord(fields, path) {
    if (!isPlainInput(fields)) {
        const got = Array.isArray(fields) ? "an array" : fields === null ? "null" : describeHostValue(fields);
        fail("nx-ir-boundary-type", `Expected ${path} to be a plain object, got ${got}.`);
    }
}
/**
 * Requires `values` to be the array a host passes a list of values in: positional arguments,
 * content or a batch. Anything else that holds values, a `Set` or an object with a length, would
 * be measured as one value and read as none.
 */
function requireHostList(values, path) {
    if (!Array.isArray(values)) {
        const got = values === null ? "null" : isPlainInput(values) ? "a plain object" : describeHostValue(values);
        fail("nx-ir-boundary-type", `Expected ${path} to be an array, got ${got}.`);
    }
}
/** Reads a map of named values a host passed, as {@link readHostValue} reads any value. */
function readHostRecord(fields, path) {
    requirePlainRecord(fields, path);
    return readHostValue(fields, path);
}
/**
 * Reads each of `values`, a call's content or the entries of its batch, as {@link readHostValue}
 * reads any value, by the path `pathOf` gives its index; `path` names the list itself. The list
 * is returned as it is when nothing was left out of any, unless `fresh` asks for copies.
 */
function readHostValues(values, path, pathOf, fresh = false) {
    requireHostList(values, path);
    let read;
    for (let index = 0; index < values.length; index += 1) {
        const value = readHostValue(values[index], pathOf(index), fresh);
        if (value !== values[index]) {
            (read ??= values.slice())[index] = value;
        }
    }
    return read ?? values;
}
/**
 * Charges `amount` operations, failing before the operation is performed when the budget does not
 * cover it. The failure names the declaration of `context` and, when the charge is for a node,
 * that node's span; a charge for work no node did, such as writing a result for the host, has none.
 */
function charge(context, nodeIndex, amount) {
    if ((context.evaluation.remaining -= amount) < 0) {
        budgetExhausted(context, nodeIndex, amount);
    }
}
/** The context a charge is made in when it is for a declaration as a whole and not for a node of it. */
function declarationContext(program, linked, declaration, evaluation) {
    return { program, linked, declaration, frame: [], evaluation, depth: 0 };
}
/**
 * Fails an evaluation whose budget did not cover a charge of `amount`. The charge was subtracted
 * before it was tested and was not made, so it is put back: what is left is what the call had
 * before the charge it was refused, which is what the usage report counts from.
 */
function budgetExhausted(context, nodeIndex, amount) {
    context.evaluation.remaining += amount;
    const budget = context.evaluation.maxOperations;
    failLimit({ name: "maxOperations", value: budget }, `The evaluation exceeded its budget of ${budget} operations.`, context, nodeIndex);
}
/**
 * A function as a value: a reference to a declaration of a linked module. It captures nothing,
 * so two references are equal exactly when they name one declaration, which is what its JSON
 * form — the canonical `Function` record — compares by.
 */
class FunctionReferenceValue {
    $nxKind = "functionReference";
    linked;
    declaration;
    constructor(linked, declaration) {
        this.linked = linked;
        this.declaration = declaration;
    }
    toJSON() {
        return functionRecord(this);
    }
}
/** The canonical record of a function value: `{ $type: "Function", module, name }`. */
function functionRecord(reference) {
    return { $type: functionTypeName, module: reference.linked.module.identity, name: reference.declaration.name };
}
/** The `Function` record a host supplies where a function value is expected, if `value` is one. */
function asFunctionRecord(value) {
    if (!isObject(value) || value.$type !== functionTypeName) {
        return undefined;
    }
    const { module, name } = value;
    if (typeof module !== "string" || typeof name !== "string") {
        return undefined;
    }
    return { module, name };
}
/**
 * Resolves a host-supplied `Function` record to the declaration it names, failing by name when
 * the linked program has no such module or function.
 */
function resolveFunctionRecord(program, record, path) {
    const linked = program.modulesByIdentity.get(record.module);
    if (linked === undefined) {
        fail("nx-ir-function-value", `${path} names function '${record.name}' of module '${record.module}', which the program does not link.`);
    }
    const declaration = linked.module.declarationsByName.get(record.name);
    if (declaration === undefined || declaration.kind.tag !== "function") {
        fail("nx-ir-function-value", `${path} names function '${record.name}', which module '${record.module}' does not declare.`);
    }
    return new FunctionReferenceValue(linked, declaration);
}
/** An internal value smuggled through `NxCanonicalValue` positions until the boundary. */
function internal(value) {
    return value;
}
function resolveReference(linked, slot, name) {
    const target = linked.slots[slot];
    if (target === undefined) {
        fail("nx-ir-reference", `Module '${linked.module.identity}' has no module at slot ${slot}.`);
    }
    const declaration = target.module.declarationsByName.get(name);
    if (declaration === undefined) {
        fail("nx-ir-reference", `Module '${target.module.identity}' does not declare '${name}'.`);
    }
    return { linked: target, declaration };
}
/**
 * Calls a function with its arguments by position. An argument that is `undefined`, or past the
 * end of `args`, was left out: the function fills its parameter with the default it declares,
 * evaluated here after the parameters before it, or with empty when the parameter is optional.
 *
 * `fromHost` says the call is the one a host made through `evaluateFunction` or `callFunction`,
 * and not one a body or a default makes: a failure in an argument of that call names the argument.
 */
function invokeFunction(program, linked, declaration, args, evaluation, depth, fromHost) {
    const maxCallDepth = evaluation.maxCallDepth;
    if (depth > maxCallDepth) {
        failLimit({ name: "maxCallDepth", value: maxCallDepth }, `Maximum NX IR call depth ${maxCallDepth} was exceeded.`);
    }
    const kind = declaration.kind;
    if (kind.tag !== "function") {
        fail("nx-ir-call", `'${declaration.name}' is not a function.`);
    }
    requireArgumentCount(declaration.name, kind.params, args.length);
    const frame = [];
    const context = { program, linked, declaration, frame, evaluation, depth };
    const bind = (param, arg) => {
        let value;
        if (arg !== undefined) {
            // Body content reaches the content parameter as the list of children the emitter
            // gathered, and a child that is itself a list is spliced, as it is for a component's
            // content.
            value = param.isContent && Array.isArray(arg) ? bindContent(arg, context) : arg;
        }
        else if (param.default >= 0) {
            value = evalNode(param.default, context);
        }
        else if (param.isOptional) {
            value = [];
        }
        else {
            fail("nx-ir-arguments", `Function '${declaration.name}' requires argument '${param.name}'.`);
        }
        return normalizeValue(context, param.ty, value, param.name);
    };
    kind.params.forEach((param, index) => {
        const arg = args[index];
        // A parameter the host gave nothing for and that has a default is the function's own to
        // fill: what its default raises is not in anything the host passed.
        if (!fromHost || (arg === undefined && param.default >= 0)) {
            frame[index] = bind(param, arg);
            return;
        }
        try {
            frame[index] = bind(param, arg);
        }
        catch (error) {
            throw error instanceof NxIrRuntimeError ? namingArgument(error, param.name, evaluation) : error;
        }
    });
    const result = evalNode(kind.body, context);
    return kind.result === undefined
        ? result
        : normalizeValue(context, kind.result, result, `return value for '${declaration.name}'`);
}
/**
 * The failure of the host's call in the binding of `argument`, with the argument named on each
 * diagnostic that is about the value the host passed: a boundary failure, a missing required
 * argument or a `Function` record that names no function. A default that failed while the value
 * was checked is not about that value whatever its code, and neither is a limit or a failure of
 * the image, which have other codes.
 */
function namingArgument(error, argument, evaluation) {
    if (evaluation.defaultFailed || !error.diagnostics.some((diagnostic) => isAboutArgument(diagnostic.code))) {
        return error;
    }
    return new NxIrRuntimeError(error.diagnostics.map((diagnostic) => (isAboutArgument(diagnostic.code) ? { ...diagnostic, argument } : diagnostic)));
}
function isAboutArgument(code) {
    return code === "nx-ir-arguments" || code === "nx-ir-function-value" || code.startsWith("nx-ir-boundary-");
}
/** What the host passed for the parameter `name` of the function it called, read as a host value. */
function readHostArgument(value, name, evaluation) {
    try {
        return readHostValue(value, name);
    }
    catch (error) {
        throw error instanceof NxIrRuntimeError ? namingArgument(error, name, evaluation) : error;
    }
}
/** Refuses a call of `name` with more positional arguments than the function has parameters. */
function requireArgumentCount(name, params, count) {
    if (count > params.length) {
        fail("nx-ir-arguments", `Function '${name}' expected at most ${params.length} arguments, got ${count}.`);
    }
}
/**
 * The positional arguments a host passed, which are no more than `params`, each read as a host
 * value by its parameter's name, all of them before the first is bound. One that is `undefined`,
 * or a hole, or past the end of `args`, was left out and stays so.
 */
function readHostArguments(args, params, evaluation) {
    return params.map((param, index) => {
        const arg = args[index];
        return arg === undefined ? undefined : readHostArgument(arg, param.name, evaluation);
    });
}
/**
 * The arguments a host passed by name, as the positional arguments of `params`, each read as a
 * host value by its parameter's name. The record of them is the host's too, and so is what it
 * holds under a name the function does not declare, which is dropped, as the subset rule allows,
 * but is read, and is in no argument.
 */
function readNamedHostArguments(args, params, evaluation) {
    requirePlainRecord(args, "the arguments callFunction is given");
    const declared = new Set(params.map((param) => param.name));
    for (const key of Object.keys(args)) {
        const value = args[key];
        if (!declared.has(key) && value !== undefined) {
            readHostValue(value, key);
        }
    }
    return params.map((param) => {
        const value = Object.prototype.hasOwnProperty.call(args, param.name) ? args[param.name] : undefined;
        return value === undefined ? undefined : readHostArgument(value, param.name, evaluation);
    });
}
function entryAt(context, index) {
    return context.linked.module.artifact.entry("nodes", index);
}
/** Evaluates the `count, node × count` list at `at` and returns the values and the position after it. */
function nodesAt(context, entry, at) {
    const count = entry[at];
    const values = [];
    for (let position = at + 1; position < at + 1 + count; position += 1) {
        values.push(evalNode(entry[position], context));
    }
    return { values, next: at + 1 + count };
}
/**
 * Evaluates the content children at `at`, splicing a child that evaluates to a list into the
 * content: a `for`, a braced sequence or a list-valued call among an element's children
 * contributes its items, not itself. This is the interpreter's rule for body content, and it is
 * what makes two `for` loops side by side, or a list-returning function among the children, read
 * as one list of children.
 */
function contentAt(context, nodeIndex, entry, at) {
    return itemsAt(context, nodeIndex, entry, at);
}
/**
 * Whether a body was written at `at`, which is the count of children the element was given.
 *
 * A body of one child that contributes nothing still counts, which is the whole reason this is
 * asked separately from how many values the body produced.
 */
function hasBodyAt(entry, at) {
    return entry[at] !== 0;
}
/** Evaluates the `count, node × count` list at `at` as the items of the sequence node `nodeIndex` builds. */
function itemsAt(context, nodeIndex, entry, at) {
    const count = entry[at];
    const items = [];
    for (let position = at + 1; position < at + 1 + count; position += 1) {
        evalItemInto(entry[position], context, nodeIndex, items);
    }
    return items;
}
/**
 * Appends what one item contributes to the sequence it sits in.
 *
 * A list value contributes its elements and every other value contributes itself. That is the
 * whole rule. A conditional that takes no branch needs no case here: it evaluates to the empty
 * value, which is the empty sequence, so it splices away like any other list-valued item, and a
 * conditional nested in one is no different.
 *
 * `builder` is the node building the sequence, which pays one operation for every item placed. The
 * items of a list are appended in a loop, which the engine does not limit as it does the arguments
 * of a spread.
 */
function evalItemInto(index, context, builder, items) {
    const value = evalNode(index, context);
    if (Array.isArray(value)) {
        charge(context, builder, value.length);
        for (const item of value) {
            items.push(item);
        }
    }
    else {
        charge(context, builder, 1);
        items.push(value);
    }
}
/** The branch an `if` or `if … is` takes, `undefined` when it takes none. */
function takenBranch(context, entry, index) {
    if (entry[0] === nodeKinds.if) {
        if (requireBoolean(context, index, evalNode(entry[1], context), "if condition")) {
            return entry[2];
        }
        return entry[3] === NX_IR_NONE ? undefined : entry[3];
    }
    // A pattern that tests fields tests the markup a formula's run gives, so the formula runs when
    // the first such pattern is reached. Any other pattern, a literal, a constant case, an interval
    // or `{}`, is answered by the formula as it is: a markup value it never equals, and one item.
    let scrutinee = evalNode(entry[1], context);
    let ran = false;
    const arms = entry[2];
    let position = 3;
    for (let arm = 0; arm < arms; arm += 1) {
        const patterns = entry[position];
        let matched = false;
        for (let pattern = position + 1; pattern < position + 1 + patterns; pattern += 1) {
            if (matched) {
                continue;
            }
            const node = entry[pattern];
            const kind = entryAt(context, node)[0];
            if (!ran && (kind === nodeKinds.record || kind === nodeKinds.unionCase || kind === nodeKinds.element || kind === nodeKinds.component)) {
                ran = true;
                scrutinee = runIfContent(context, index, scrutinee);
            }
            matched =
                kind === nodeKinds.interval
                    ? intervalPatternMatches(context, scrutinee, node)
                    : patternMatches(scrutinee, evalPattern(context, node), context, node);
        }
        const body = entry[position + 1 + patterns];
        if (matched) {
            return body;
        }
        position += patterns + 2;
    }
    const otherwise = entry[position];
    return otherwise === NX_IR_NONE ? undefined : otherwise;
}
/**
 * Whether `scrutinee` lies in the interval pattern `index`. It costs what a literal pattern
 * does: the pattern, then the one comparison. It never matches the empty value or `NaN`.
 */
function intervalPatternMatches(context, scrutinee, index) {
    const entry = entryAt(context, index);
    charge(context, index, 2);
    const item = Array.isArray(scrutinee) && scrutinee.length === 1 ? scrutinee[0] : scrutinee;
    return typeof item === "number" && intervalAdmits(constrainedInterval(context.linked.module.artifact, entry[1]), item);
}
/**
 * `[28, operand, type, site]`: the operand's value, once every item of it lies in the type's
 * interval. The empty value passes; each value checked costs one operation.
 */
function evalCheck(context, index, entry) {
    const value = evalNode(entry[1], context);
    const image = context.linked.module.artifact;
    const interval = constrainedInterval(image, entry[2]);
    const items = Array.isArray(value) ? value : [value];
    for (const item of items) {
        charge(context, index, 1);
        if (typeof item !== "number" || !intervalAdmits(interval, item)) {
            fail("nx-ir-constraint", `The value ${typeof item === "number" ? intervalNumberText(interval, item) : "that is not a number"} for '${image.string(entry[3])}' is outside its constraint ${intervalText(interval)}.`, context, index);
        }
    }
    return value;
}
/**
 * A match arm's pattern as a value. A pattern naming a union case with fields stands for every
 * record of that case, so it is the case's `$type` alone: building the record would ask for fields
 * a pattern never supplies. Every other pattern is evaluated as the expression it is. The shortcut
 * costs what evaluating the node would have: one operation.
 */
function evalPattern(context, index) {
    const entry = entryAt(context, index);
    if (entry[0] === nodeKinds.unionCase) {
        const image = context.linked.module.artifact;
        const unionName = image.string(entry[2]);
        const caseName = image.string(entry[3]);
        const { declaration } = resolveReference(context.linked, entry[1], unionName);
        if (declaration.kind.tag === "union" &&
            declaration.kind.cases.some((candidate) => candidate.name === caseName && !candidate.isConstant)) {
            charge(context, index, 1);
            return { $type: `${unionName}.${caseName}` };
        }
    }
    return evalNode(index, context);
}
/**
 * The list a call binds to a content parameter: the children gathered, with a child that is itself
 * a list spliced. The list is built anew for the call, so each item of the argument is paid for by
 * the function it is bound in: one, or one for each item it contributes when it is itself a
 * sequence of several. A `null`, which only a list the host passed at `object` can hold, is one
 * item like any other here and is kept as the host wrote it.
 */
function bindContent(values, context) {
    const items = [];
    for (const value of values) {
        if (Array.isArray(value)) {
            // A sequence among the items contributes its own, and costs one for each, or one when it
            // contributes none: the list is as long to go through whatever it holds.
            charge(context, undefined, Math.max(value.length, 1));
            for (const item of value) {
                items.push(item);
            }
        }
        else {
            charge(context, undefined, 1);
            items.push(value);
        }
    }
    return items;
}
/** Evaluates the `count, (name, node) × count` list at `at` into an object, in property order. */
function propertiesAt(context, entry, at) {
    const image = context.linked.module.artifact;
    const count = entry[at];
    const properties = {};
    let position = at + 1;
    for (let index = 0; index < count; index += 1) {
        const key = entry[position];
        const value = evalNode(entry[position + 1], context);
        if (image.string(key) === "$spread") {
            if (typeof value !== "object" || value === null || Array.isArray(value)) {
                fail("nx-ir-type", "Expected a property binding bag.");
            }
            for (const [name, binding] of Object.entries(value)) {
                if (name !== "$type")
                    properties[name] = binding;
            }
        }
        else {
            properties[image.string(key)] = value;
        }
        position += 2;
    }
    return { properties, next: position };
}
/**
 * Evaluates node `index`, after charging it one operation and checking that it nests no deeper
 * than evaluation may.
 */
function evalNode(index, context) {
    const evaluation = context.evaluation;
    if ((evaluation.remaining -= 1) < 0) {
        budgetExhausted(context, index, 1);
    }
    if (evaluation.nesting >= MAX_EXPRESSION_NESTING) {
        nestingExceeded(context, index);
    }
    evaluation.nesting += 1;
    const value = evalNodeKind(index, context);
    evaluation.nesting -= 1;
    return value;
}
function nestingExceeded(context, index) {
    failLimit({ name: "maxExpressionNesting", value: MAX_EXPRESSION_NESTING }, `Maximum NX IR expression nesting was exceeded: expressions nest more than ${MAX_EXPRESSION_NESTING} deep.`, context, index);
}
function evalNodeKind(index, context) {
    const entry = entryAt(context, index);
    const image = context.linked.module.artifact;
    switch (entry[0]) {
        case nodeKinds.bool:
            return entry[1] !== 0;
        case nodeKinds.string:
            return image.string(entry[1]);
        case nodeKinds.number:
            return evalConstant(context, entry[1], index);
        case nodeKinds.slot: {
            const slot = entry[1];
            if (slot >= context.frame.length || context.frame[slot] === undefined) {
                fail("nx-ir-slot", `Local slot '${image.string(entry[2])}' was not bound.`, context, index);
            }
            return context.frame[slot];
        }
        case nodeKinds.reference:
            return evalReference(context, entry[1], image.string(entry[2]), index);
        case nodeKinds.namedCall:
            return evalNamedCall(context, index, entry);
        case nodeKinds.binary: {
            const operator = binaryOperators[entry[1]];
            // `and` and `or` are the only non-strict operators: the left operand decides whether the
            // right one runs at all, so a guard such as `d != 0 && n / d > 1` never divides by zero.
            if (operator === "and" || operator === "or") {
                const left = requireBoolean(context, index, evalNode(entry[2], context), operator);
                if (left === (operator === "or")) {
                    return left;
                }
                return requireBoolean(context, index, evalNode(entry[3], context), operator);
            }
            return evalBinary(context, index, operator, evalNode(entry[2], context), evalNode(entry[3], context));
        }
        case nodeKinds.text:
            return primitiveText(context, index, runIfContent(context, index, evalNode(entry[1], context)), image.string(entry[2]));
        case nodeKinds.unary: {
            const operand = evalNode(entry[2], context);
            switch (unaryOperators[entry[1]]) {
                case "neg":
                    return -checkedNumber(context, index, operand, "neg");
                case "not":
                    return !requireBoolean(context, index, operand, "not");
                default:
                    fail("nx-ir-operator", `Unknown unary operator '${String(entry[1])}'.`, context, index);
            }
        }
        // eslint-disable-next-line no-fallthrough
        case nodeKinds.call:
            return evalCall(context, index, entry);
        case nodeKinds.standardColor: {
            const { values } = nodesAt(context, entry, 2);
            try {
                return nxStandardColor(entry[1], values);
            }
            catch (error) {
                const details = error;
                fail(details.code, details.message, context, index);
            }
        }
        case nodeKinds.standardMath: {
            const { values } = nodesAt(context, entry, 2);
            const args = values.map(value => checkedNumber(context, index, value, "standardMath"));
            try {
                return nxStandardMath(entry[1], args);
            }
            catch (error) {
                const details = error;
                fail(details.code, details.message, context, index);
            }
        }
        case nodeKinds.intrinsic:
            return evalIntrinsic(context, index, entry);
        case nodeKinds.if:
        case nodeKinds.ifIs: {
            // A missing `else` is an `else { }`, so a conditional that takes no branch is the empty
            // value. Where the value is an item being collected that splices away to nothing, by the
            // same rule any other sequence-valued item follows; where one value is expected, the
            // expression's type admits zero and the empty value is what it promises.
            const body = takenBranch(context, entry, index);
            return body === undefined ? [] : evalNode(body, context);
        }
        case nodeKinds.array:
            return itemsAt(context, index, entry, 1);
        case nodeKinds.for: {
            // The iterable is read as its items: a `+` or `*` value is an array of them, and a `?` value
            // is the empty array or the one item it holds, so a `for` over an optional runs at most once.
            const iterable = evalNode(entry[5], context);
            const itemSlot = entry[1];
            const indexSlot = entry[3];
            // An optional that holds an item runs the body once, and the product of `?` with the body's
            // occurrence is the body's own, so the body's value is the loop's value unchanged: an item
            // stays an item rather than becoming a one-element array, as in the interpreter.
            if (!Array.isArray(iterable) && !isEmptyValue(iterable)) {
                context.frame[itemSlot] = iterable;
                if (indexSlot !== NX_IR_NONE) {
                    context.frame[indexSlot] = 0;
                }
                return evalNode(entry[6], context);
            }
            const items = Array.isArray(iterable) ? iterable : [];
            // A `for` concatenates what its body yields, so each iteration contributes on the same terms
            // as an item of a braced value list.
            const results = [];
            items.forEach((item, position) => {
                context.frame[itemSlot] = item;
                if (indexSlot !== NX_IR_NONE) {
                    context.frame[indexSlot] = position;
                }
                evalItemInto(entry[6], context, index, results);
            });
            return results;
        }
        case nodeKinds.forRange: {
            const iterable = evalNode(entry[5], context);
            const range = integerRange(iterable);
            if (range === undefined) {
                fail("nx-ir-for", "For expression iterable must evaluate to a Range record with integer bounds.", context, index);
            }
            const limit = context.evaluation.maxRangeLength;
            if (range.count > limit) {
                failLimit({ name: "maxRangeLength", value: limit }, `Iterating this range would run the loop body ${range.count} times, above the maxRangeLength limit of ${limit}.`, context, index);
            }
            const itemSlot = entry[1];
            const indexSlot = entry[3];
            const results = [];
            for (let position = 0; position < range.count; position += 1) {
                context.frame[itemSlot] = range.start + position;
                if (indexSlot !== NX_IR_NONE) {
                    context.frame[indexSlot] = position;
                }
                evalItemInto(entry[6], context, index, results);
            }
            return results;
        }
        case nodeKinds.member:
            // A member read of a markup formula reads the element its run gives.
            return readMember(context, index, runIfContent(context, index, evalNode(entry[1], context)), image.string(entry[2]));
        case nodeKinds.optionalMember: {
            // `x?.m`: the receiver is evaluated once; when it is empty so is the result.
            const receiver = optionalItem(evalNode(entry[1], context));
            return receiver === undefined ? [] : readMember(context, index, runIfContent(context, index, receiver), image.string(entry[2]));
        }
        case nodeKinds.exists:
            return !isEmptyValue(evalNode(entry[1], context));
        case nodeKinds.check:
            return evalCheck(context, index, entry);
        // The reader refuses an image whose interval node is outside a pattern list, and a pattern
        // list tests one without evaluating it.
        case nodeKinds.interval:
            fail("nx-ir-malformed", "NX IR image is malformed: an 'interval' node was evaluated outside a pattern list.", context, index);
        case nodeKinds.coalesce: {
            // `x ?? y`: the right operand runs only when the left is empty.
            const left = evalNode(entry[1], context);
            return isEmptyValue(left) ? evalNode(entry[2], context) : left;
        }
        case nodeKinds.record:
            return evalRecord(context, index, entry);
        case nodeKinds.unionCase:
            return evalUnionCase(context, index, entry);
        case nodeKinds.element: {
            const { properties, next } = propertiesAt(context, entry, 3);
            const content = contentAt(context, index, entry, next);
            // The interpreter's rule for an element with no declared content field: one child is
            // bound as itself, several as a list.
            if (content.length === 1) {
                properties.content = content[0];
            }
            else if (content.length > 1) {
                properties.content = content;
            }
            return originated({ $type: image.string(entry[2]), ...properties }, context, index);
        }
        case nodeKinds.component:
            return evalComponentDescriptor(context, index, entry);
        case nodeKinds.actionHandler:
            return evalActionHandler(context, index, entry);
        case nodeKinds.envRead:
            return evalEnvironmentRead(context, index, entry);
        case nodeKinds.envProvide:
            return evalEnvironmentProvide(context, index, entry);
        case nodeKinds.envUpdate:
            return evalEnvironmentBundle(context, index, entry);
        case nodeKinds.envContent:
            return captureContent(context, index, entry[1]);
        default:
            fail("nx-ir-expression", `Unknown NX IR node kind '${String(entry[0])}'.`, context, index);
    }
}
/**
 * Reads a member of a record value. A record stores no entry for an optional field that is empty,
 * so a declared field that is not stored reads as the empty value; an update record's fields are
 * all of that kind, since an absent one is unchanged. The declaration is found by the value's
 * `$type`, as `isUpdateRecordFor` finds it; a name two modules share reads as empty when either
 * declares the field so, which is what a value stamped with that name can be.
 */
function readMember(context, nodeIndex, base, member) {
    const object = requireObject(base, "member access");
    if (Object.prototype.hasOwnProperty.call(object, member)) {
        return object[member];
    }
    if (typeof object.$type === "string" && fieldReadsAsEmpty(context.program, object.$type, member)) {
        return [];
    }
    fail("nx-ir-member", `Object does not contain member '${member}'.`, context, nodeIndex);
}
/** Whether `member` is a field of the shape `discriminator` names that reads as empty when it is not stored. */
function fieldReadsAsEmpty(program, discriminator, member) {
    return program.nominalShapesFor(discriminator).some((shape) => {
        const declaration = shape.linked.module.declarationsByName.get(shape.discriminator);
        const isUpdate = declaration !== undefined && declaration.kind.tag === "record" && declaration.kind.updateTarget !== undefined;
        return shape.fields.some((field) => field.name === member && (isUpdate || admitsEmpty(field.ty)));
    });
}
/** The slots each handler node reads, in ascending order, by module: found from the image once, at no charge. */
const handlerSlotsCache = new WeakMap();
/** The slots handler node `nodeIndex` of `linked` and the nodes beneath it read, in ascending order, each once. */
function handlerSlots(linked, nodeIndex) {
    let byNode = handlerSlotsCache.get(linked);
    if (byNode === undefined) {
        byNode = new Map();
        handlerSlotsCache.set(linked, byNode);
    }
    let slots = byNode.get(nodeIndex);
    if (slots === undefined) {
        slots = [...new Set(slotsRead(linked, nodeIndex).map(([slot]) => slot))].sort((left, right) => left - right);
        byNode.set(nodeIndex, slots);
    }
    return slots;
}
/**
 * What a handler made by node `nodeIndex` captures: the slots the node reads, as the frame holds
 * them now, and no other. The capture is as long as the node's highest slot, bound or not, so two
 * handlers made by one node capture as many slots, held in ascending slot index as Rust holds them.
 */
function capturedSlots(context, nodeIndex) {
    const slots = handlerSlots(context.linked, nodeIndex);
    const captured = new Array(slots.length === 0 ? 0 : slots[slots.length - 1] + 1);
    for (const slot of slots) {
        if (slot < context.frame.length) {
            captured[slot] = context.frame[slot];
        }
    }
    return captured;
}
/**
 * `[19, ref, str, ref, slot, ref?, node, 1?]`: the component and emit the handler answers, the
 * action record it accepts, the slot of its `action` binding, its owner, its body and the
 * environment flag. Nothing is evaluated here beyond copying the frame, which is the by-value
 * capture the interpreter takes, and, for a flagged handler, taking the list of the overrides of
 * the provides around it.
 */
function evalActionHandler(context, nodeIndex, entry) {
    const image = context.linked.module.artifact;
    const component = resolveReference(context.linked, entry[1], image.string(entry[2]));
    const action = resolveReference(context.linked, entry[4], image.string(entry[5]));
    const ownerSlot = entry[7];
    const owner = ownerSlot === NX_IR_NONE ? undefined : resolveReference(context.linked, ownerSlot, image.string(entry[8]));
    const handler = {
        $nxKind: "actionHandler",
        linked: context.linked,
        declaration: context.declaration,
        component: `${component.linked.module.identity}::${component.declaration.name}`,
        componentName: component.declaration.name,
        emit: image.string(entry[3]),
        action,
        actionSlot: entry[6],
        owner: owner === undefined ? undefined : `${owner.linked.module.identity}::${owner.declaration.name}`,
        body: entry[9],
        captured: capturedSlots(context, nodeIndex),
        environment: entry.length > 10 ? capturedOverrides(context.evaluation.env) : undefined,
    };
    madeHandlers.add(handler);
    return internal(handler);
}
const float64Cells = new Uint32Array(2);
const float64View = new Float64Array(float64Cells.buffer);
const littleEndian = new Uint8Array(float64Cells.buffer)[0] === 0 && (() => {
    float64Cells[0] = 1;
    const little = new Uint8Array(float64Cells.buffer)[0] === 1;
    float64Cells[0] = 0;
    return little;
})();
function evalConstant(context, constantIndex, nodeIndex) {
    const image = context.linked.module.artifact;
    const constant = image.entry("constants", constantIndex);
    switch (constant[0]) {
        case constantKinds.int:
            // Two cells, low word first; the high word is signed. Every value the emitter writes with
            // this kind is inside the safe range, so the product is exact.
            return (constant[2] | 0) * 4294967296 + constant[1];
        case constantKinds.float:
            float64Cells[littleEndian ? 0 : 1] = constant[1];
            float64Cells[littleEndian ? 1 : 0] = constant[2];
            return float64View[0];
        case constantKinds.bigint:
            // A JavaScript number cannot hold it exactly, and nothing here computes with anything else,
            // so the integer is refused where it is read and never becomes a value this runtime holds.
            fail("nx-ir-number", `The integer ${image.string(constant[1])} is outside JavaScript's safe range, which this runtime cannot hold.`, context, nodeIndex);
        default:
            fail("nx-ir-literal", `Unknown constant kind '${String(constant[0])}'.`, context, nodeIndex);
    }
}
function evalReference(context, slot, name, nodeIndex) {
    const { linked, declaration } = resolveReference(context.linked, slot, name);
    if (declaration.kind.tag === "function") {
        return internal(new FunctionReferenceValue(linked, declaration));
    }
    if (declaration.kind.tag === "value") {
        const kind = declaration.kind;
        // The value reads no local, so it is reused while what it read is unchanged.
        return derivedResult(context.evaluation, declaration, () => {
            const valueContext = { ...context, linked, declaration, frame: [] };
            const value = evalNode(kind.value, valueContext);
            return kind.ty === undefined ? value : normalizeValue(valueContext, kind.ty, value, `value '${declaration.name}'`);
        });
    }
    fail("nx-ir-reference", `Declaration '${name}' cannot be used as a value.`, context, nodeIndex);
}
/** Keep caller attribution separate from the node used to resolve a constructed declaration. */
function withOriginCall(context, nodeIndex, run) {
    const sites = context.evaluation.callSites;
    if (sites === undefined)
        return run();
    sites.push({ linked: context.linked, node: nodeIndex });
    try {
        return run();
    }
    finally {
        sites.pop();
    }
}
function evalCall(context, nodeIndex, entry) {
    const callee = evalNode(entry[1], context);
    if (!isFunctionReference(callee)) {
        fail("nx-ir-call", "NX IR call callee did not evaluate to a function reference.", context, nodeIndex);
    }
    // An argument the call left out is `NX_IR_NONE`, passed on as `undefined` for the function to fill.
    const count = entry[2];
    const args = [];
    for (let position = 3; position < 3 + count; position += 1) {
        const node = entry[position];
        args.push(node === NX_IR_NONE ? undefined : evalNode(node, context));
    }
    try {
        return withOriginCall(context, nodeIndex, () => invokeFunction(context.program, callee.linked, callee.declaration, args, context.evaluation, context.depth + 1, false));
    }
    catch (error) {
        throw mathCallOrigin(error, context, nodeIndex);
    }
}
/**
 * A call of a function-typed value by name: the callee is a slot or reference holding a function
 * value, and the arguments are bound to that function's parameters under the subset rule.
 */
function evalNamedCall(context, nodeIndex, entry) {
    const callee = evalNode(entry[1], context);
    if (!isFunctionReference(callee)) {
        fail("nx-ir-call", "NX IR named call callee did not evaluate to a function value.", context, nodeIndex);
    }
    const { properties } = propertiesAt(context, entry, 2);
    try {
        return withOriginCall(context, nodeIndex, () => invokeFunctionByName(context.program, callee, properties, context.evaluation, context.depth + 1));
    }
    catch (error) {
        throw mathCallOrigin(error, context, nodeIndex);
    }
}
/**
 * Invokes a function value with arguments by name. The caller supplied every parameter of the
 * function *type* it holds, so an argument the declaration does not name is dropped, and a
 * parameter the declaration names must be present unless it has a default or is optional, in
 * which case the function fills it.
 */
function invokeFunctionByName(program, callee, args, evaluation, depth) {
    const kind = callee.declaration.kind;
    if (kind.tag !== "function") {
        fail("nx-ir-call", `'${callee.declaration.name}' is not a function.`);
    }
    const positional = kind.params.map((param) => Object.prototype.hasOwnProperty.call(args, param.name) ? args[param.name] : undefined);
    return invokeFunction(program, callee.linked, callee.declaration, positional, evaluation, depth, false);
}
/**
 * Calls the function a canonical `Function` record names with arguments keyed by parameter name,
 * and returns the canonical result. An argument the function does not declare is dropped, as the
 * subset rule allows; a parameter it declares and the arguments lack is a diagnostic naming it.
 */
export function callFunction(program, value, args = {}, options = {}) {
    // The function record, and the arguments by name as one record.
    const measured = (input) => {
        measureValue(input, value);
        measureRecord(input, args);
    };
    return evaluate(options, measured, (evaluation) => {
        // What is no record at all is not a function record, which is said first; a record is then
        // read as any host value is.
        const record = isPlainInput(value) ? asFunctionRecord(readHostValue(value, "the function callFunction is given")) : undefined;
        if (record === undefined) {
            fail("nx-ir-function-value", "callFunction expects a Function record: { $type: \"Function\", module, name }.");
        }
        const linkedProgram = programOf(program);
        beginEnvironment(linkedProgram, evaluation);
        const callee = resolveFunctionRecord(linkedProgram, record, "callFunction");
        // `resolveFunctionRecord` answers a function, so its declaration has parameters.
        const params = callee.declaration.kind.tag === "function" ? callee.declaration.kind.params : [];
        const read = readNamedHostArguments(args, params, evaluation);
        const result = invokeFunction(linkedProgram, callee.linked, callee.declaration, read, evaluation, 0, true);
        return entryResult(declarationContext(linkedProgram, callee.linked, callee.declaration, evaluation), result);
    });
}
/**
 * An entry call's result as the host reads it: canonical, and `null` where the function's result
 * type is a standalone `T?` and holds nothing — the host's spelling of an absent single value.
 * Every other result keeps its encoding, so an empty `T*` stays `[]`.
 */
function entryResult(context, placed) {
    const value = placeOutput(context, placed);
    const declaration = context.declaration;
    const isOptionalResult = declaration.kind.tag === "function" && declaration.kind.isOptionalResult;
    return isOptionalResult && isEmptyValue(value) ? null : reportedOutput(value, undefined, context).value;
}
function evalRecord(context, nodeIndex, entry) {
    const image = context.linked.module.artifact;
    const name = image.string(entry[2]);
    const { linked, declaration } = resolveReference(context.linked, entry[1], name);
    if (declaration.kind.tag !== "record") {
        fail("nx-ir-record", `'${name}' is not a record.`, context, nodeIndex);
    }
    const record = declaration.kind;
    const { properties, next } = propertiesAt(context, entry, 3);
    const content = contentAt(context, nodeIndex, entry, next);
    const contentField = record.fields.find((field) => field.isContent)?.name;
    applyContentBinding(properties, contentField, record.fields, content, name, hasBodyAt(entry, next));
    const normalized = record.updateTarget !== undefined
        ? normalizePatchFields({ ...context, linked, declaration, frame: [] }, record.fields, properties, name)
        : normalizeFields(context.program, linked, declaration, record.fields, properties, [], name, false, context.evaluation);
    return originated({ $type: name, ...normalized }, context, nodeIndex);
}
function evalUnionCase(context, nodeIndex, entry) {
    const image = context.linked.module.artifact;
    const unionName = image.string(entry[2]);
    const caseName = image.string(entry[3]);
    const { linked, declaration } = resolveReference(context.linked, entry[1], unionName);
    if (declaration.kind.tag !== "union") {
        fail("nx-ir-union", `'${unionName}' is not a union.`, context, nodeIndex);
    }
    const unionCase = declaration.kind.cases.find((candidate) => candidate.name === caseName);
    if (unionCase === undefined) {
        fail("nx-ir-union", `'${unionName}' has no case '${caseName}'.`, context, nodeIndex);
    }
    // A constant case carries nothing beyond its own name.
    if (unionCase.isConstant) {
        return caseName;
    }
    const { properties, next } = propertiesAt(context, entry, 4);
    const content = contentAt(context, nodeIndex, entry, next);
    const path = `${unionName}.${caseName}`;
    const contentField = unionCase.fields.find((field) => field.isContent)?.name;
    applyContentBinding(properties, contentField, unionCase.fields, content, path, hasBodyAt(entry, next));
    const normalized = normalizeFields(context.program, linked, declaration, unionCase.fields, properties, [], path, false, context.evaluation);
    return originated({ $type: path, ...normalized }, context, nodeIndex);
}
function evalComponentDescriptor(context, nodeIndex, entry) {
    const image = context.linked.module.artifact;
    const name = image.string(entry[2]);
    const { linked, declaration } = resolveReference(context.linked, entry[1], name);
    if (declaration.kind.tag !== "component") {
        fail("nx-ir-component", `'${name}' is not a component.`, context, nodeIndex);
    }
    const component = declaration.kind;
    const { properties, next } = propertiesAt(context, entry, 3);
    const content = contentAt(context, nodeIndex, entry, next);
    const { fields: props, handlers } = splitHandlerProperties(linked, declaration, properties, `${name} props`);
    const contentField = component.props.find((field) => field.isContent)?.name;
    applyContentBinding(props, contentField, component.props, content, name, hasBodyAt(entry, next));
    const normalized = normalizeFields(context.program, linked, declaration, component.props, props, [], `${name} props`, false, context.evaluation);
    return originated({ $type: name, ...normalized, ...handlerObject(handlers) }, context, nodeIndex);
}
// ------------------------------------------------------------------------------------------------
// Environment values
// ------------------------------------------------------------------------------------------------
/** The prefix of an environment declaration's name in an image: `env.colorMode`. */
const environmentPrefix = "env.";
/** The `$type` of a bundle, the value an `envUpdate` node makes. */
const bundleTypeName = "env.Update";
/** The field of a bundle that holds its entries. */
const bundleEntriesField = "$entries";
/** The reserved field of a component descriptor that carries the overrides around it. */
const environmentField = "$env";
/**
 * The environment a call runs in: the root values a host gives, then the overrides of each
 * component descriptor down to an instance. Immutable: {@link NxEnvironment.enter} answers a new
 * one. Make one with {@link environment}.
 */
export class NxEnvironment {
    /** The root values, by the names the host gave them. */
    roots;
    /** The overrides entered, outermost first. */
    entries;
    /** @internal Use {@link environment}. */
    constructor(roots, entries) {
        this.roots = Object.freeze(roots.slice());
        this.entries = Object.freeze(entries.slice());
        Object.freeze(this);
    }
    /**
     * This environment extended with the overrides a component descriptor's `$env` carries, inside
     * the ones it holds: the environment to initialize, render or dispatch the descriptor's
     * component in. A descriptor without `$env` answers this environment. A malformed `$env` is
     * refused with `nx-ir-boundary-type`. The values are checked when a call is given the result.
     */
    enter(descriptor) {
        if (!isPlainInput(descriptor)) {
            return this;
        }
        const entries = parseEnvironmentEntries(descriptor[environmentField]);
        return entries.length === 0 ? this : new NxEnvironment(this.roots, [...this.entries, ...entries]);
    }
}
/** The environment with no root values, which a call given none runs in. */
const rootEnvironment = new NxEnvironment([], []);
/**
 * An environment of root values, named as the program's environment values are: `colorMode`
 * when exactly one module of the program declares one of that name, and `identity::colorMode`
 * always. Each value is checked against its declared type when a call is given the environment;
 * an unknown name fails it with `nx-ir-environment-name`.
 */
export function environment(values = {}) {
    requirePlainRecord(values, "the root environment values");
    return new NxEnvironment(Object.entries(values).filter((entry) => entry[1] !== undefined), []);
}
function malformedEnvironment(message) {
    fail("nx-ir-boundary-type", `A component descriptor's '$env' is malformed: ${message}.`);
}
/** The entries of a `$env` value in host form. */
function parseEnvironmentEntries(carried) {
    if (carried === undefined || carried === null) {
        return [];
    }
    if (!Array.isArray(carried)) {
        malformedEnvironment("it is not a list");
    }
    return carried.map(parseEnvironmentEntry);
}
function parseEnvironmentEntry(item) {
    if (!isPlainInput(item)) {
        malformedEnvironment("an entry is not a record");
    }
    const entry = item;
    if ("bundle" in entry && entry.bundle !== undefined) {
        if (!Array.isArray(entry.bundle)) {
            malformedEnvironment("a 'bundle' entry is not a list");
        }
        return { bundle: entry.bundle.map(parseEnvironmentEntry) };
    }
    const value = entry.value;
    if (typeof value !== "string") {
        malformedEnvironment("an entry has no 'value' string");
    }
    const path = entry.path;
    let fields;
    if (path === undefined || path === null) {
        fields = [];
    }
    else if (typeof path === "string") {
        fields = [path];
    }
    else if (Array.isArray(path)) {
        fields = path.map((field) => {
            if (typeof field !== "string") {
                malformedEnvironment("a 'path' entry is not a string");
            }
            return field;
        });
    }
    else {
        malformedEnvironment("an entry's 'path' is not a list");
    }
    if ("formula" in entry && entry.formula !== undefined) {
        checkFormulaShape(entry.formula);
        return { value, path: fields, formula: entry.formula };
    }
    if (!("to" in entry) || entry.to === undefined) {
        malformedEnvironment("an entry has no 'to' and no 'formula'");
    }
    return { value, path: fields, to: entry.to };
}
/** Checks that a `formula` is `{module, declaration, node, fingerprint, locals}`. */
function checkFormulaShape(formula) {
    if (!isPlainInput(formula)) {
        malformedEnvironment("a 'formula' is not a record");
    }
    const record = formula;
    for (const name of ["module", "declaration", "fingerprint"]) {
        if (typeof record[name] !== "string") {
            malformedEnvironment(`a 'formula' has no '${name}' string`);
        }
    }
    if (typeof record.node !== "number" || !Number.isInteger(record.node) || record.node < 0) {
        malformedEnvironment("a 'formula' has no 'node' index");
    }
    if (record.locals !== undefined && record.locals !== null && !isPlainInput(record.locals)) {
        malformedEnvironment("a 'formula's 'locals' is not a record");
    }
}
/** Props without the reserved `$env` field, which is not a prop: a host may pass a descriptor's fields as they are. */
function withoutEnvironment(props) {
    if (!Object.hasOwn(props, environmentField)) {
        return props;
    }
    const { [environmentField]: _env, ...rest } = props;
    return rest;
}
const environmentIndexes = new WeakMap();
function environmentKey(linked, declaration) {
    return `${linked.module.identity}::${declaration.name.slice(environmentPrefix.length)}`;
}
/** The program's environment index, built on first use. */
function environmentIndex(program) {
    const known = environmentIndexes.get(program);
    if (known !== undefined) {
        return known;
    }
    const qualified = new Map();
    const simple = new Map();
    const componentNames = new Set();
    const formulas = new Map();
    const modules = new Set([program.entry, ...program.modulesByIdentity.values()]);
    for (const linked of modules) {
        formulas.set(linked, formulaNodes(linked.module.artifact));
        for (const declaration of linked.module.declarations) {
            // An external component's descriptor is the host's to interpret, like an intrinsic element.
            if (declaration.kind.tag === "component" && declaration.kind.body >= 0) {
                componentNames.add(declaration.name);
            }
            if (declaration.kind.tag !== "environment" || !declaration.name.startsWith(environmentPrefix)) {
                continue;
            }
            const key = environmentKey(linked, declaration);
            const found = { key, linked, declaration, default: declaration.kind.default, ty: declaration.kind.ty };
            qualified.set(key, found);
            const name = declaration.name.slice(environmentPrefix.length);
            simple.set(name, [...(simple.get(name) ?? []), found]);
        }
    }
    const providesDeclaration = program.entry.module.declarationsByName.get("$provides");
    const provides = providesDeclaration?.kind.tag === "provides"
        ? { linked: program.entry, declaration: providesDeclaration, list: providesDeclaration.kind.provides }
        : undefined;
    const hasContent = [...modules].some((linked) => linked.module.artifact.requiredFeatures.includes(NX_IR_REQUIRED_FEATURE_ENVIRONMENT_V4));
    const index = { qualified, simple, componentNames, provides, formulas, hasContent };
    environmentIndexes.set(program, index);
    return index;
}
/** The value nodes of an image's formula overrides. */
function formulaNodes(image) {
    const found = new Set();
    for (let index = 0; index < image.entryCount("nodes"); index += 1) {
        const entry = image.entry("nodes", index);
        if (entry[0] !== nodeKinds.envProvide && entry[0] !== nodeKinds.envUpdate) {
            continue;
        }
        for (const override of readOverrideCells(entry, 1).overrides) {
            if (override.formula) {
                found.add(override.value);
            }
        }
    }
    return found;
}
/** The declaration a host names a root value by: a qualified name, or a simple name exactly one environment value has. */
function environmentByHostName(index, name) {
    const qualified = index.qualified.get(name);
    if (qualified !== undefined) {
        return qualified;
    }
    const candidates = index.simple.get(name) ?? [];
    if (candidates.length === 1) {
        return candidates[0];
    }
    if (candidates.length > 1) {
        const modules = candidates.map((candidate) => candidate.key).sort();
        fail("nx-ir-environment-name", `Environment value '${name}' is declared more than once in the program (${modules.join(", ")}); name it as 'identity::${name}'.`);
    }
    fail("nx-ir-environment-name", `The program declares no environment value named '${name}'.`);
}
/** A new environment state, with no layers, roots or kept results. */
function newEnvironmentState() {
    return { layers: [], base: 0, roots: new Map(), nextId: 0, derived: new Map(), evaluating: [], provided: [] };
}
/** The overrides a handler made now captures: the list on top of `provided`. Capturing costs nothing. */
function capturedOverrides(state) {
    const levels = state.provided;
    const top = levels[levels.length - 1];
    if (top === undefined) {
        return [];
    }
    if (top.around === undefined) {
        // The levels from the nearest one that holds its list, or the whole list, up to the top, each
        // one's entries after those of the levels below it.
        let start = levels.length - 1;
        while (start > 0 && !levels[start].whole && levels[start].around === undefined) {
            start -= 1;
        }
        const first = levels[start];
        const below = first.around ?? first.own;
        top.around = start === levels.length - 1 ? below : [...below, ...levels.slice(start + 1).flatMap((level) => level.own)];
    }
    return top.around;
}
/**
 * Runs `work` with a handler's captured overrides inside the environment of the call, as the
 * overrides of `envProvide` nodes around it would be: the call's own layers, each with an identity
 * of its own, a bundle's entries one layer each. Applying them costs nothing, and a value is not
 * checked against its type again.
 */
function withCapturedOverrides(context, nodeIndex, captured, work) {
    if (captured === undefined || captured.length === 0) {
        return work();
    }
    const state = context.evaluation.env;
    const index = environmentIndex(context.program);
    const layers = [];
    for (const item of captured) {
        const bundle = isObject(item) && item.bundle !== undefined;
        const entries = [];
        bundleEntriesOf(context, nodeIndex, [item], index, entries);
        for (const { target, path, source } of entries) {
            layers.push({ set: true, key: target.key, path, source, bundle });
        }
    }
    const depth = state.layers.length;
    state.provided.push({ own: captured, whole: true });
    for (const layer of layers) {
        pushEnvironmentLayer(state, layer);
    }
    try {
        return work();
    }
    finally {
        state.layers.length = depth;
        state.provided.pop();
    }
}
/** Pushes `layer`, giving it the next identity of the call. */
function pushEnvironmentLayer(state, layer) {
    state.layers.push({ ...layer, id: state.nextId });
    state.nextId += 1;
}
/**
 * The token of `key` over the layers below `start`: the identity of the topmost of them that sets
 * or caps `key`, or `undefined` when none does.
 */
function environmentToken(state, key, start) {
    for (let position = Math.min(start, state.layers.length) - 1; position >= 0; position -= 1) {
        const layer = state.layers[position];
        if (layer.key === key) {
            return layer.id;
        }
    }
    return undefined;
}
/** Notes a read of `key` in every derived evaluation under way, with its token over the layers below where each began. */
function noteEnvironmentRead(state, key) {
    for (const recording of state.evaluating) {
        if (!recording.reads.has(key)) {
            recording.reads.set(key, environmentToken(state, key, recording.start));
        }
    }
}
/**
 * `key`'s kept result when every value it read has the same token here, or else `work` evaluated,
 * kept and returned. A reused result's reads are added to every derived evaluation under way, with
 * their tokens computed again over the layers below where each began. A failure ends the call, so
 * it is never kept. This is the rule the Rust runtime follows, so both make the same decisions.
 */
function derivedResult(evaluation, key, work) {
    const state = evaluation.env;
    const start = state.layers.length;
    const kept = state.derived.get(key);
    if (kept !== undefined) {
        let holds = true;
        for (const [read, token] of kept.reads) {
            if (environmentToken(state, read, start) !== token) {
                holds = false;
                break;
            }
        }
        if (holds) {
            for (const read of kept.reads.keys()) {
                noteEnvironmentRead(state, read);
            }
            return kept.value;
        }
    }
    const recording = { start, reads: new Map() };
    state.evaluating.push(recording);
    let value;
    try {
        value = work();
    }
    finally {
        state.evaluating.pop();
    }
    state.derived.set(key, { value, reads: recording.reads });
    return value;
}
/**
 * Resolves and checks the environment a call was given, before anything is evaluated. A root
 * value of an unknown name, or of the wrong type, fails the call. A formula is checked only for
 * its shape here, and refused at the read that evaluates it if it is not one of the program's.
 */
function beginEnvironment(program, evaluation) {
    const given = evaluation.environment;
    if (given.roots.length === 0 && given.entries.length === 0) {
        return;
    }
    const index = environmentIndex(program);
    const state = evaluation.env;
    for (const [name, value] of given.roots) {
        const target = environmentByHostName(index, name);
        state.roots.set(target.key, hostEnvironmentValue(program, evaluation, target, [], value, name));
    }
    const layers = [];
    for (const entry of given.entries) {
        hostEnvironmentLayers(program, evaluation, index, entry, false, layers);
    }
    for (const layer of layers) {
        pushEnvironmentLayer(state, layer);
    }
    state.base = state.layers.length;
}
/** The layers one host `$env` entry gives: one, or one for each entry of a bundle. */
function hostEnvironmentLayers(program, evaluation, index, entry, bundle, layers) {
    if ("bundle" in entry) {
        for (const inner of entry.bundle) {
            hostEnvironmentLayers(program, evaluation, index, inner, true, layers);
        }
        return;
    }
    const target = index.qualified.get(entry.value);
    if (target === undefined) {
        fail("nx-ir-environment-name", `A '$env' entry names '${entry.value}', which the program does not declare.`);
    }
    let source;
    if ("formula" in entry) {
        source = { formula: formulaFromData(program, readHostValue(entry.formula, "an environment formula")) };
    }
    else if (bundle) {
        // A bundle entry may hold an update record that patches the value, which the value's own
        // type does not describe.
        source = { value: readHostValue(entry.to, `environment value '${entry.value}'`) };
    }
    else {
        source = { value: hostEnvironmentValue(program, evaluation, target, entry.path, entry.to, entry.value) };
    }
    layers.push({ set: true, key: target.key, path: entry.path, source, bundle });
}
/** A value the host gave for `target` at `path`, read and checked against the type there. */
function hostEnvironmentValue(program, evaluation, target, path, value, name) {
    const { context, ty } = environmentTypeAt(program, evaluation, target, path);
    const what = `environment value '${name}'`;
    return normalizeValue(context, ty, readHostValue(value, what), what);
}
/** The type of `target`'s value at `path`, with the context its references resolve in. */
function environmentTypeAt(program, evaluation, target, path) {
    let context = declarationContext(program, target.linked, target.declaration, evaluation);
    let ty = target.ty;
    for (const field of path) {
        let item = ty;
        while (item.kind === "seq") {
            item = item.item;
        }
        if (item.kind !== "nominal") {
            fail("nx-ir-environment", `Environment path field '${field}' names no record field.`);
        }
        const { linked, declaration } = resolveReference(context.linked, item.slot, item.name);
        if (declaration.kind.tag !== "record") {
            fail("nx-ir-environment", `Environment path field '${field}' names no record field.`);
        }
        const found = declaration.kind.fields.find((candidate) => candidate.name === field);
        if (found === undefined) {
            fail("nx-ir-environment", `Record '${declaration.name}' has no field '${field}' for an environment override.`);
        }
        context = declarationContext(program, linked, declaration, evaluation);
        ty = found.ty;
    }
    return { context, ty };
}
/** The environment declaration an `envRead` or override reference names. */
function environmentTarget(context, nodeIndex, slot, name) {
    const { linked, declaration } = resolveReference(context.linked, slot, name);
    const target = declaration.kind.tag === "environment" ? environmentIndex(context.program).qualified.get(environmentKey(linked, declaration)) : undefined;
    if (target === undefined) {
        fail("nx-ir-reference", `'${name}' is not an environment value.`, context, nodeIndex);
    }
    return target;
}
function evalEnvironmentRead(context, nodeIndex, entry) {
    const image = context.linked.module.artifact;
    return environmentValue(context, nodeIndex, environmentTarget(context, nodeIndex, entry[1], image.string(entry[2])));
}
/**
 * The environment value `target` at a read.
 *
 * <para>The sources of a value, nearest first, are the layers of the stack from the top, then the
 * host's root value, the entry module's provides, last first, and the default. The first source
 * that sets the whole value is its base, and the field overrides on the way to it are applied to
 * the base, outermost first. A formula, a provide and the default are evaluated at the read, each
 * with a cap that makes a read of the value inside it see only the sources after it; a read of the
 * value while its default is evaluated is a cycle.</para>
 */
function environmentValue(context, nodeIndex, target) {
    const state = context.evaluation.env;
    noteEnvironmentRead(state, target.key);
    const own = [];
    const beneath = [];
    let found;
    let providesBelow;
    let position = state.layers.length;
    while (position > 0) {
        position -= 1;
        const layer = state.layers[position];
        if (layer.key !== target.key) {
            continue;
        }
        if (!layer.set) {
            const below = layer.below;
            if ("layer" in below) {
                position = below.layer;
                continue;
            }
            if ("provide" in below) {
                providesBelow = below.provide;
                break;
            }
            environmentCycle(context, nodeIndex, target);
        }
        const isOwn = position >= state.base;
        const value = environmentSourceValue(context, nodeIndex, target, { layer: position }, layer.source, layer);
        const patch = layer.bundle && isUpdateRecordValue(value);
        if (layer.path.length === 0 && !patch) {
            if (isOwn) {
                // Set by the call itself: nothing beneath it is read.
                return applyPendingOverrides(context, nodeIndex, value, own);
            }
            found = value;
            break;
        }
        (isOwn ? own : beneath).push({ path: layer.path, value, patch });
    }
    if (found === undefined && providesBelow === undefined) {
        found = state.roots.get(target.key);
    }
    const base = found !== undefined ? found : providedOrDefault(context, nodeIndex, target, providesBelow ?? Infinity);
    return applyPendingOverrides(context, nodeIndex, applyPendingOverrides(context, nodeIndex, base, beneath), own);
}
/** Whether a value is an update record, which a bundle entry applies as a patch. */
function isUpdateRecordValue(value) {
    return isObject(value) && typeof value.$type === "string" && value.$type.endsWith(".Update");
}
/** A qualified name, `identity::name`, without its module. */
function shortEnvironmentName(key) {
    const at = key.lastIndexOf("::");
    return at < 0 ? key : key.slice(at + 2);
}
/** Fails a read of `target` while its default is evaluated, naming the values on the way. */
function environmentCycle(context, nodeIndex, target) {
    const layers = context.evaluation.env.layers;
    let start = 0;
    for (let position = layers.length - 1; position >= 0; position -= 1) {
        const layer = layers[position];
        if (!layer.set && layer.key === target.key && "exhausted" in layer.below) {
            start = position;
            break;
        }
    }
    const path = [target.key];
    for (const layer of layers.slice(start)) {
        if (!layer.set && path[path.length - 1] !== layer.key) {
            path.push(layer.key);
        }
    }
    path.push(target.key);
    const named = path.map((key) => `'${shortEnvironmentName(key)}'`).join(" → ");
    fail("nx-ir-environment-cycle", `Environment value '${shortEnvironmentName(target.key)}' is read while its own default is being evaluated: ${named}.`, context, nodeIndex);
}
/**
 * What a source gives: its value, or a formula evaluated with reads of `target` capped at `below`.
 * A formula a layer holds is a derived result identified by that `layer`, reused while what it read
 * is unchanged; one of an entry-module bundle is evaluated at each read.
 */
function environmentSourceValue(context, nodeIndex, target, below, source, layer) {
    if ("value" in source) {
        return source.value;
    }
    const evaluate = () => cappedEnvironment(context.evaluation, target.key, below, () => evalEnvironmentFormula(context, nodeIndex, source.formula));
    return layer === undefined ? evaluate() : derivedResult(context.evaluation, layer, evaluate);
}
/** Evaluates a formula in the environment of the read, with its captured locals bound. */
function evalEnvironmentFormula(context, nodeIndex, formula) {
    if (formula.refused !== undefined || formula.linked === undefined || formula.declaration === undefined) {
        fail("nx-ir-boundary-type", `A formula an environment override carries is not one of this program's: ${formula.refused ?? "it is malformed"}.`, context, nodeIndex);
    }
    const frame = [];
    if (formula.locals.length > 0) {
        for (const [slot, name] of slotsRead(formula.linked, formula.node)) {
            const local = formula.locals.find(([known]) => known === name);
            if (local !== undefined) {
                frame[slot] = local[1];
            }
        }
    }
    const formulaContext = {
        program: context.program,
        linked: formula.linked,
        declaration: formula.declaration,
        frame,
        evaluation: context.evaluation,
        depth: context.depth,
    };
    return evalNode(formula.node, formulaContext);
}
/** The nodes an image node names, by walking its layout. */
function nodeChildren(image, index) {
    const entry = image.entry("nodes", index);
    const layout = layouts.nodes[entry[0]];
    const children = [];
    if (layout === undefined) {
        return children;
    }
    const cursor = new Cursor(entry);
    cursor.position = 1;
    const walk = (ops) => {
        for (const op of ops) {
            if (typeof op === "object") {
                if ("trailing" in op) {
                    if (!cursor.finished) {
                        walk(op.trailing);
                    }
                    continue;
                }
                const cell = cursor.next();
                if ("flaggedList" in op) {
                    const flagged = (cell & NX_IR_FLAGGED) !== 0;
                    for (let element = 0; element < (cell & ~NX_IR_FLAGGED); element += 1) {
                        walk(op.flaggedList);
                        if (flagged) {
                            cursor.next();
                        }
                    }
                }
                else {
                    for (let element = 0; element < cell; element += 1) {
                        walk(op.list);
                    }
                }
                continue;
            }
            const cell = cursor.next();
            if (op === "node" || (op === "optNode" && cell !== NX_IR_NONE)) {
                children.push(cell);
            }
            else if (op === "ref" || op === "optRef" || op === "i64" || op === "f64") {
                cursor.next();
            }
        }
    };
    walk(layout);
    return children;
}
/** The slots node `root` of `linked` and the nodes beneath it read, with their names. */
function slotsRead(linked, root) {
    const image = linked.module.artifact;
    const read = [];
    const stack = [root];
    const seen = new Set();
    while (stack.length > 0) {
        const index = stack.pop();
        if (seen.has(index)) {
            continue;
        }
        seen.add(index);
        const entry = image.entry("nodes", index);
        if (entry[0] === nodeKinds.slot) {
            read.push([entry[1], image.string(entry[2])]);
        }
        stack.push(...nodeChildren(image, index));
    }
    return read;
}
/** Captures the formula an override's value is, in the frame as it stands. Capturing costs one operation. */
function captureEnvironmentFormula(context, nodeIndex, value) {
    charge(context, nodeIndex, 1);
    const locals = [];
    for (const [slot, name] of slotsRead(context.linked, value)) {
        const bound = slot < context.frame.length ? context.frame[slot] : undefined;
        if (bound !== undefined && locals.every(([known]) => known !== name)) {
            locals.push([name, bound]);
        }
    }
    locals.sort((left, right) => (left[0] < right[0] ? -1 : left[0] > right[0] ? 1 : 0));
    const data = {
        module: context.linked.module.identity,
        declaration: context.declaration.name,
        node: value,
        fingerprint: context.linked.module.fingerprint,
        locals: Object.fromEntries(locals),
    };
    return { linked: context.linked, declaration: context.declaration, node: value, locals, refused: undefined, data };
}
/** A formula from its canonical form, with the reason it is refused when it is not one of this program's. */
function formulaFromData(program, data) {
    const record = isObject(data) ? data : undefined;
    const identity = record?.module;
    const declarationName = record?.declaration;
    const node = record?.node;
    const fingerprint = record?.fingerprint;
    const localsValue = record?.locals;
    if (typeof identity !== "string" ||
        typeof declarationName !== "string" ||
        typeof node !== "number" ||
        typeof fingerprint !== "string" ||
        !(localsValue === undefined || isObject(localsValue) || (Array.isArray(localsValue) && localsValue.length === 0))) {
        fail("nx-ir-boundary-type", "An environment formula is malformed: it is not {module, declaration, node, fingerprint, locals}.");
    }
    const locals = isObject(localsValue) ? Object.entries(localsValue) : [];
    const refused = (reason) => ({
        linked: undefined,
        declaration: undefined,
        node,
        locals,
        refused: reason,
        data,
    });
    const linked = program.modulesByIdentity.get(identity);
    if (linked === undefined) {
        return refused(`module '${identity}' is not in the program`);
    }
    if (linked.module.fingerprint !== fingerprint) {
        return refused(`it was made by another build of '${identity}', whose fingerprint was ${fingerprint}`);
    }
    const declaration = linked.module.declarationsByName.get(declarationName);
    if (declaration === undefined) {
        return refused(`'${identity}' declares nothing named '${declarationName}'`);
    }
    if (!environmentIndex(program).formulas.get(linked)?.has(node)) {
        return refused(`node ${node} of '${identity}' is not the value of a formula override`);
    }
    return { linked, declaration, node, locals, refused: undefined, data };
}
/** `base` with `pending`, collected innermost first, applied outermost first. */
function applyPendingOverrides(context, nodeIndex, base, pending) {
    let value = base;
    for (let index = pending.length - 1; index >= 0; index -= 1) {
        const entry = pending[index];
        value = setEnvironmentPath(context, nodeIndex, value, entry.path, 0, entry.value, entry.patch);
    }
    return value;
}
/** `value` with `to` set at `path` from `at`, or with `to` applied there as an update record when `patch`. */
function setEnvironmentPath(context, nodeIndex, value, path, at, to, patch) {
    if (at === path.length) {
        if (!patch) {
            return to;
        }
        if (isObject(value) && isObject(to) && typeof value.$type === "string") {
            return carryOrigin(applyRecordUpdate(value, to), value, context.evaluation);
        }
        fail("nx-ir-environment", "An environment update record applies only to a record value.", context, nodeIndex);
    }
    const field = path[at];
    if (!isObject(value)) {
        fail("nx-ir-environment", `Environment override of field '${field}' needs a record value.`, context, nodeIndex);
    }
    const current = Object.hasOwn(value, field) ? value[field] : undefined;
    let next;
    if (current !== undefined) {
        next = setEnvironmentPath(context, nodeIndex, current, path, at + 1, to, patch);
    }
    else if (at + 1 === path.length && !patch) {
        next = to;
    }
    else {
        fail("nx-ir-environment", `Environment override of field '${field}' found the field empty.`, context, nodeIndex);
    }
    return carryOrigin({ ...value, [field]: next }, value, context.evaluation);
}
/**
 * The value `target` gets from the entry module's provides before `below`, or else from its
 * default, each evaluated in the environment of the read.
 */
function providedOrDefault(context, nodeIndex, target, below) {
    const evaluation = context.evaluation;
    const index = environmentIndex(context.program);
    const pending = [];
    const provides = index.provides;
    if (provides !== undefined) {
        const providesContext = {
            ...declarationContext(context.program, provides.linked, provides.declaration, evaluation),
            depth: context.depth,
        };
        for (let position = Math.min(below, provides.list.length) - 1; position >= 0; position -= 1) {
            const provide = provides.list[position];
            if (provide.target !== undefined) {
                const { linked, declaration } = resolveReference(provides.linked, provide.target.slot, provide.target.name);
                if (declaration.kind.tag !== "environment" || environmentKey(linked, declaration) !== target.key) {
                    continue;
                }
                const value = derivedResult(evaluation, `p${position}`, () => cappedEnvironment(evaluation, target.key, { provide: position }, () => evalNode(provide.value, providesContext)));
                if (provide.path.length === 0) {
                    return applyPendingOverrides(context, nodeIndex, value, pending);
                }
                pending.push({ path: provide.path, value, patch: false });
            }
            else {
                const bundle = derivedResult(evaluation, `b${position}:${target.key}`, () => cappedEnvironment(evaluation, target.key, { provide: position }, () => evalNode(provide.value, providesContext)));
                const entries = bundleEntries(providesContext, provide.value, bundle, index);
                for (let entry = entries.length - 1; entry >= 0; entry -= 1) {
                    const { target: set, path, source } = entries[entry];
                    if (set.key !== target.key) {
                        continue;
                    }
                    const value = environmentSourceValue(context, nodeIndex, target, { provide: position }, source);
                    const patch = isUpdateRecordValue(value);
                    if (path.length === 0 && !patch) {
                        return applyPendingOverrides(context, nodeIndex, value, pending);
                    }
                    pending.push({ path, value, patch });
                }
            }
        }
    }
    const declared = {
        ...declarationContext(context.program, target.linked, target.declaration, evaluation),
        depth: context.depth,
    };
    const value = derivedResult(evaluation, target, () => {
        const evaluated = cappedEnvironment(evaluation, target.key, { exhausted: true }, () => evalNode(target.default, declared));
        return normalizeValue(declared, target.ty, evaluated, `environment value '${target.key}'`);
    });
    return applyPendingOverrides(context, nodeIndex, value, pending);
}
/** Runs `work` with a read of `key` seeing only the sources `below` gives. */
function cappedEnvironment(evaluation, key, below, work) {
    const layers = evaluation.env.layers;
    const depth = layers.length;
    pushEnvironmentLayer(evaluation.env, { set: false, key, below });
    try {
        return work();
    }
    finally {
        layers.length = depth;
    }
}
/** The `$entries` of a bundle value. */
function bundleItems(context, nodeIndex, bundle) {
    const entries = isObject(bundle) && bundle.$type === bundleTypeName ? bundle[bundleEntriesField] : undefined;
    if (!Array.isArray(entries)) {
        fail("nx-ir-environment", `A bundle needs an '${bundleTypeName}' value, got ${describeValue(bundle)}.`, context, nodeIndex);
    }
    return entries;
}
/** The entries of a bundle value, in order, a bundle entry's own entries in its place. */
function bundleEntries(context, nodeIndex, bundle, index) {
    const out = [];
    bundleEntriesOf(context, nodeIndex, bundleItems(context, nodeIndex, bundle), index, out);
    return out;
}
function bundleEntriesOf(context, nodeIndex, items, index, out) {
    for (const entry of items) {
        if (isObject(entry) && entry.bundle !== undefined) {
            if (!Array.isArray(entry.bundle)) {
                fail("nx-ir-environment", `An '${bundleTypeName}' entry is malformed.`, context, nodeIndex);
            }
            bundleEntriesOf(context, nodeIndex, entry.bundle, index, out);
            continue;
        }
        const name = isObject(entry) ? entry.value : undefined;
        const path = isObject(entry) ? entry.path : undefined;
        const to = isObject(entry) ? entry.to : undefined;
        const formula = isObject(entry) ? entry.formula : undefined;
        if (typeof name !== "string" || path === undefined || (to === undefined) === (formula === undefined)) {
            fail("nx-ir-environment", `An '${bundleTypeName}' entry is malformed.`, context, nodeIndex);
        }
        const target = index.qualified.get(name);
        if (target === undefined) {
            fail("nx-ir-environment-name", `An '${bundleTypeName}' entry names '${name}', which the program does not declare.`, context, nodeIndex);
        }
        const fields = Array.isArray(path) ? path.filter((field) => typeof field === "string") : [];
        const source = formula !== undefined ? { formula: formulaFromData(context.program, formula) } : { value: to };
        out.push({ target, path: fields, source });
    }
}
function readOverrideCells(entry, at) {
    const count = entry[at];
    const flagged = (count & NX_IR_FLAGGED) !== 0;
    let position = at + 1;
    const overrides = [];
    for (let index = 0; index < (count & ~NX_IR_FLAGGED); index += 1) {
        const slot = entry[position];
        const target = slot === NX_IR_NONE ? undefined : [slot, entry[position + 1]];
        const length = entry[position + 2];
        const path = Array.from(entry.subarray(position + 3, position + 3 + length));
        const value = entry[position + 3 + length];
        position += 4 + length;
        let formula = false;
        if (flagged) {
            formula = entry[position] !== 0;
            position += 1;
        }
        overrides.push({ target, path, value, formula });
    }
    return { overrides, next: position };
}
/**
 * The overrides of an `envProvide` or `envUpdate` node, from cell `at`, evaluated in order
 * outside it: a formula captured, a bundle evaluated to its entries.
 */
function evalEnvironmentOverrides(context, nodeIndex, entry, at) {
    const image = context.linked.module.artifact;
    const { overrides, next } = readOverrideCells(entry, at);
    const evaluated = [];
    for (const override of overrides) {
        if (override.target === undefined) {
            const items = bundleItems(context, nodeIndex, evalNode(override.value, context));
            const entries = [];
            bundleEntriesOf(context, nodeIndex, items, environmentIndex(context.program), entries);
            evaluated.push({ bundle: entries, items });
            continue;
        }
        const target = environmentTarget(context, nodeIndex, override.target[0], image.string(override.target[1]));
        const path = override.path.map((field) => image.string(field));
        const source = override.formula
            ? { formula: captureEnvironmentFormula(context, nodeIndex, override.value) }
            : { value: evalNode(override.value, context) };
        evaluated.push({ set: { target, path, source } });
    }
    return { evaluated, next };
}
/**
 * An `envProvide` node: the overrides evaluated outside, the body inside them, and the overrides
 * added to every component descriptor the result reaches.
 */
function evalEnvironmentProvide(context, nodeIndex, entry) {
    const { evaluated, next } = evalEnvironmentOverrides(context, nodeIndex, entry, 1);
    const entries = environmentEntryValues(evaluated, true);
    const state = context.evaluation.env;
    const layers = state.layers;
    const depth = layers.length;
    state.provided.push({ own: entries, whole: false });
    for (const item of evaluated) {
        if ("set" in item) {
            pushEnvironmentLayer(state, { set: true, key: item.set.target.key, path: item.set.path, source: item.set.source, bundle: false });
        }
        else {
            for (const { target, path, source } of item.bundle) {
                pushEnvironmentLayer(state, { set: true, key: target.key, path, source, bundle: true });
            }
        }
    }
    let result;
    try {
        result = evalNode(entry[next], context);
    }
    finally {
        layers.length = depth;
        state.provided.pop();
    }
    return stampEnvironment(context, nodeIndex, result, entries, environmentIndex(context.program));
}
/** An `envUpdate` node: the base's entries, then the overrides, evaluated, as one bundle value. */
function evalEnvironmentBundle(context, nodeIndex, entry) {
    const { next } = readOverrideCells(entry, 1);
    const entries = [];
    if (next < entry.length) {
        entries.push(...bundleItems(context, nodeIndex, evalNode(entry[next], context)));
    }
    const { evaluated } = evalEnvironmentOverrides(context, nodeIndex, entry, 1);
    entries.push(...environmentEntryValues(evaluated, false));
    return originated({ $type: bundleTypeName, [bundleEntriesField]: entries }, context, nodeIndex);
}
/**
 * The `$env` or `$entries` entries for evaluated overrides. In `$env` a bundle is one `{bundle}`
 * entry; in a bundle's `$entries` its entries take its place.
 */
function environmentEntryValues(evaluated, nest) {
    const out = [];
    for (const item of evaluated) {
        if ("set" in item) {
            const { target, path, source } = item.set;
            out.push("value" in source
                ? { value: target.key, path: [...path], to: source.value }
                : { value: target.key, path: [...path], formula: source.formula.data });
        }
        else if (nest) {
            out.push({ bundle: [...item.items] });
        }
        else {
            out.push(...item.items);
        }
    }
    return out;
}
/**
 * `value` with `entries` in front of the `$env` of every component descriptor it reaches, walking
 * sequences and the fields of every other record. Each descriptor costs one operation.
 */
function stampEnvironment(context, nodeIndex, value, entries, index) {
    if (entries.length === 0) {
        return value;
    }
    if (Array.isArray(value)) {
        return value.map((item) => stampEnvironment(context, nodeIndex, item, entries, index));
    }
    if (!isObject(value) || Object.getPrototypeOf(value) !== Object.prototype || isActionHandler(value)) {
        return value;
    }
    const type = value.$type;
    // A markup formula is stamped as a descriptor is: its run applies the entries.
    if (typeof type === "string" && (type === contentTypeName || index.componentNames.has(type))) {
        charge(context, nodeIndex, 1);
        const existing = value[environmentField];
        const carried = Array.isArray(existing) ? [...entries, ...existing] : [...entries];
        return carryOrigin({ ...value, [environmentField]: carried }, value, context.evaluation);
    }
    const output = {};
    for (const [key, field] of Object.entries(value)) {
        output[key] = stampEnvironment(context, nodeIndex, field, entries, index);
    }
    return carryOrigin(output, value, context.evaluation);
}
// ------------------------------------------------------------------------------------------------
// Markup formulas
// ------------------------------------------------------------------------------------------------
/** The reserved `$type` of a markup formula, in the runtime and in host form. */
const contentTypeName = "$content";
/** Whether `value` is a markup formula. */
function isContent(value) {
    return isObject(value) && !isActionHandler(value) && value.$type === contentTypeName;
}
/** The slots a formula's body reads, in ascending order, each once, by module and body node. */
const contentSlotsCache = new WeakMap();
function contentSlots(linked, body) {
    let byNode = contentSlotsCache.get(linked);
    if (byNode === undefined) {
        byNode = new Map();
        contentSlotsCache.set(linked, byNode);
    }
    let slots = byNode.get(body);
    if (slots === undefined) {
        const seen = new Map();
        for (const [slot, name] of slotsRead(linked, body)) {
            if (!seen.has(slot)) {
                seen.set(slot, name);
            }
        }
        slots = [...seen.entries()].sort((left, right) => left[0] - right[0]);
        byNode.set(body, slots);
    }
    return slots;
}
/** The slots only handler bodies beneath a formula's body read, by module and body node. */
const handlerOnlySlotsCache = new WeakMap();
function handlerOnlySlots(linked, body) {
    let byNode = handlerOnlySlotsCache.get(linked);
    if (byNode === undefined) {
        byNode = new Map();
        handlerOnlySlotsCache.set(linked, byNode);
    }
    let slots = byNode.get(body);
    if (slots === undefined) {
        const image = linked.module.artifact;
        const outside = new Set();
        const inside = new Set();
        const stack = [[body, false]];
        const seen = new Set();
        while (stack.length > 0) {
            const [index, inHandler] = stack.pop();
            const key = `${index}:${inHandler}`;
            if (seen.has(key)) {
                continue;
            }
            seen.add(key);
            const entry = image.entry("nodes", index);
            if (entry[0] === nodeKinds.slot) {
                (inHandler ? inside : outside).add(entry[1]);
            }
            const below = inHandler || entry[0] === nodeKinds.actionHandler;
            for (const child of nodeChildren(image, index)) {
                stack.push([child, below]);
            }
        }
        slots = new Set([...inside].filter((slot) => !outside.has(slot)));
        byNode.set(body, slots);
    }
    return slots;
}
/**
 * The locals two formulas of one markup node are compared by, in ascending slot order: every
 * local the markup captures except a state field only handler bodies beneath it read. `undefined`
 * when the markup is not one of this program's.
 */
function comparedLocals(context, formula) {
    const { module: identity, declaration: declarationName, node } = formula;
    if (typeof identity !== "string" || typeof declarationName !== "string" || typeof node !== "number") {
        return undefined;
    }
    const linked = context.program.modulesByIdentity.get(identity) ?? (context.program.entry.module.identity === identity ? context.program.entry : undefined);
    const declaration = linked?.module.declarationsByName.get(declarationName);
    if (linked === undefined || declaration === undefined) {
        return undefined;
    }
    const image = linked.module.artifact;
    if (!Number.isInteger(node) || node < 0 || node >= image.entryCount("nodes") || image.entry("nodes", node)[0] !== nodeKinds.envContent) {
        return undefined;
    }
    const body = image.entry("nodes", node)[1];
    const kind = declaration.kind;
    const first = kind.tag === "component" ? kind.props.length : 0;
    const end = kind.tag === "component" ? first + kind.state.length : 0;
    const handlerOnly = handlerOnlySlots(linked, body);
    const names = [];
    for (const [slot, name] of contentSlots(linked, body)) {
        if (handlerOnly.has(slot) && slot >= first && slot < end) {
            continue;
        }
        if (!names.includes(name)) {
            names.push(name);
        }
    }
    return names;
}
/**
 * Whether two markup formulas are equal by computation: one markup node of one build, then their
 * compared locals in ascending slot order, then their stamps and their `around` as two lists,
 * stopping at the first difference. The pair is the caller's charge. `undefined` when the markup
 * is not this program's, for the caller to compare the records.
 */
function formulasEqual(left, right, context, nodeIndex) {
    const names = comparedLocals(context, left);
    if (names === undefined) {
        return undefined;
    }
    if (["module", "declaration", "node", "fingerprint"].some((name) => left[name] !== right[name])) {
        return false;
    }
    const locals = (formula) => isObject(formula.locals) ? formula.locals : {};
    const [leftLocals, rightLocals] = [locals(left), locals(right)];
    for (const name of names) {
        const has = (locals) => Object.prototype.hasOwnProperty.call(locals, name);
        if (!has(leftLocals) && !has(rightLocals)) {
            continue;
        }
        if (has(leftLocals) !== has(rightLocals) || !valuesEqual(leftLocals[name], rightLocals[name], context, nodeIndex)) {
            return false;
        }
    }
    for (const field of ["$env", "around"]) {
        const list = (formula) => (Array.isArray(formula[field]) ? formula[field] : []);
        if (!valuesEqual(list(left), list(right), context, nodeIndex)) {
            return false;
        }
    }
    return true;
}
/**
 * An `envContent` node: the markup formula of `body`, capturing the locals it reads in ascending
 * slot order and the overrides of the provides around it. Capturing costs one operation.
 */
function captureContent(context, nodeIndex, body) {
    charge(context, nodeIndex, 1);
    const locals = {};
    for (const [slot, name] of contentSlots(context.linked, body)) {
        const bound = slot < context.frame.length ? context.frame[slot] : undefined;
        if (bound !== undefined && !Object.prototype.hasOwnProperty.call(locals, name)) {
            locals[name] = bound;
        }
    }
    const formula = {
        $type: contentTypeName,
        module: context.linked.module.identity,
        declaration: context.declaration.name,
        node: nodeIndex,
        fingerprint: context.linked.module.fingerprint,
        locals,
    };
    const around = capturedOverrides(context.evaluation.env);
    if (around.length > 0) {
        formula.around = [...around];
    }
    return originated(formula, context, nodeIndex);
}
/**
 * The refusal a host-supplied formula carries once entering found it builds another type than the
 * position it was entered in, reported by its first run. A symbol, so it is the runtime's own note:
 * it takes no part in equality, the host form or the value stream, and a spread copy keeps it.
 */
const refusalKey = Symbol("nx.refusal");
/** The refusal entering noted on `formula`, if any. */
function refusalOf(formula) {
    return formula[refusalKey];
}
/** The type a formula's markup builds: its component's name or its element's tag; `undefined` when it is not one of this program's. */
function contentBuilds(program, formula) {
    const { module: identity, node } = formula;
    if (typeof identity !== "string" || typeof node !== "number") {
        return undefined;
    }
    const linked = program.modulesByIdentity.get(identity) ?? (program.entry.module.identity === identity ? program.entry : undefined);
    const image = linked?.module.artifact;
    if (linked === undefined || image === undefined || !Number.isInteger(node) || node < 0 || node >= image.entryCount("nodes")) {
        return undefined;
    }
    const entry = image.entry("nodes", node);
    if (entry[0] !== nodeKinds.envContent) {
        return undefined;
    }
    const body = image.entry("nodes", entry[1]);
    if (body[0] === nodeKinds.element) {
        return image.string(body[2]);
    }
    if (body[0] === nodeKinds.component) {
        return resolveReference(linked, body[1], image.string(body[2])).declaration.name;
    }
    return undefined;
}
/**
 * Runs a markup formula in the environment of the evaluation: its body with its captured locals
 * bound, its stamps as layers and its `around` as what handlers capture, and then its stamps in
 * front of every descriptor and formula the result holds. A formula that is not one of this
 * program's is refused with `nx-ir-boundary-type`.
 */
function runContent(context, nodeIndex, formula) {
    const refuse = (reason) => fail("nx-ir-boundary-type", `A markup formula is not one of this program's: ${reason}.`, context, nodeIndex);
    const refusal = refusalOf(formula);
    if (refusal !== undefined) {
        fail("nx-ir-boundary-type", refusal, context, nodeIndex);
    }
    const { module: identity, declaration: declarationName, node, fingerprint } = formula;
    if (typeof identity !== "string" || typeof declarationName !== "string" || typeof node !== "number" || typeof fingerprint !== "string") {
        return refuse("it is not {module, declaration, node, fingerprint, locals}");
    }
    const linked = context.program.modulesByIdentity.get(identity) ?? (context.program.entry.module.identity === identity ? context.program.entry : undefined);
    if (linked === undefined) {
        return refuse(`module '${identity}' is not in the program`);
    }
    if (linked.module.fingerprint !== fingerprint) {
        return refuse(`it was made by another build of '${identity}', whose fingerprint was ${fingerprint}`);
    }
    const declaration = linked.module.declarationsByName.get(declarationName);
    if (declaration === undefined) {
        return refuse(`'${identity}' declares nothing named '${declarationName}'`);
    }
    const image = linked.module.artifact;
    if (!Number.isInteger(node) || node < 0 || node >= image.entryCount("nodes") || image.entry("nodes", node)[0] !== nodeKinds.envContent) {
        return refuse(`node ${node} of '${identity}' is not an envContent node`);
    }
    const body = image.entry("nodes", node)[1];
    const frame = [];
    const locals = formula.locals;
    if (isObject(locals)) {
        for (const [slot, name] of contentSlots(linked, body)) {
            if (Object.prototype.hasOwnProperty.call(locals, name)) {
                frame[slot] = locals[name];
            }
        }
    }
    const runContext = {
        program: context.program,
        linked,
        declaration,
        frame,
        evaluation: context.evaluation,
        depth: context.depth,
    };
    const stamps = Array.isArray(formula[environmentField]) ? formula[environmentField] : [];
    const around = Array.isArray(formula.around) ? formula.around : [];
    const state = context.evaluation.env;
    const index = environmentIndex(context.program);
    const layers = [];
    for (const item of stamps) {
        const bundle = isObject(item) && item.bundle !== undefined;
        const entries = [];
        bundleEntriesOf(runContext, node, [item], index, entries);
        for (const { target, path, source } of entries) {
            layers.push({ set: true, key: target.key, path, source, bundle });
        }
    }
    const depth = state.layers.length;
    state.provided.push({ own: around, whole: true });
    for (const layer of layers) {
        pushEnvironmentLayer(state, layer);
    }
    // The records a run builds are attributed to the calls the formula was captured under, not to
    // the place: markup a library function returns maps back to the caller's source.
    const sites = context.evaluation.callSites;
    const placeSites = sites?.splice(0, sites.length);
    const captured = context.evaluation.origins?.get(formula)?.callSites;
    if (sites !== undefined && captured !== undefined) {
        sites.push(...captured.slice().reverse());
    }
    let result;
    try {
        result = evalNode(body, runContext);
    }
    finally {
        state.layers.length = depth;
        state.provided.pop();
        if (sites !== undefined) {
            sites.splice(0, sites.length, ...placeSites);
        }
    }
    return stampEnvironment(runContext, node, result, stamps, index);
}
/** `value`, run when it is a markup formula: what a member read, a field pattern and text see. */
function runIfContent(context, nodeIndex, value) {
    return isContent(value) ? runContent(context, nodeIndex, value) : value;
}
/**
 * Places an output: every markup formula it holds outside authored component descriptors, whose
 * props are the child's to place, is run in the environment of the evaluation and replaced by its
 * result, which is placed in turn. The walk itself costs nothing.
 */
function placeOutput(context, value) {
    const index = environmentIndex(context.program);
    return index.hasContent ? placeWalk(context, value, false, index.componentNames) : value;
}
/**
 * Settles a value written to state, emitted or returned as an effect: every markup formula it
 * holds, at any depth, authored descriptors' props included, is run in the environment of the write
 * and replaced by its result.
 */
function settleValue(context, value) {
    const index = environmentIndex(context.program);
    return index.hasContent ? placeWalk(context, value, true, index.componentNames) : value;
}
/**
 * Settles a component's state as it starts, a default's value or the host's alike: state holds no
 * formula, so each one is run in the component's environment and its slot in `frame` rebound.
 */
function settleState(context, component, state, frame) {
    if (!environmentIndex(context.program).hasContent) {
        return state;
    }
    let settled;
    component.state.forEach((field, index) => {
        if (!Object.prototype.hasOwnProperty.call(state, field.name)) {
            return;
        }
        const value = state[field.name];
        const placed = settleValue(context, value);
        if (placed !== value) {
            settled ??= { ...state };
            settled[field.name] = placed;
            frame[component.props.length + index] = placed;
        }
    });
    return (settled ?? state);
}
function placeWalk(context, value, settle, componentNames) {
    if (Array.isArray(value)) {
        let changed;
        value.forEach((item, index) => {
            const placed = placeWalk(context, item, settle, componentNames);
            if (placed !== item && changed === undefined) {
                changed = value.slice(0, index);
            }
            changed?.push(placed);
        });
        return changed ?? value;
    }
    if (!isObject(value) || Object.getPrototypeOf(value) !== Object.prototype || isActionHandler(value)) {
        return value;
    }
    const type = value.$type;
    if (type === contentTypeName) {
        return placeWalk(context, runContent(context, undefined, value), settle, componentNames);
    }
    if (!settle && typeof type === "string" && componentNames.has(type)) {
        return value;
    }
    let changed;
    for (const [key, field] of Object.entries(value)) {
        const placed = key === environmentField ? field : placeWalk(context, field, settle, componentNames);
        if (placed !== field && changed === undefined) {
            changed = {};
            for (const [before, kept] of Object.entries(value)) {
                if (before === key) {
                    break;
                }
                changed[before] = kept;
            }
        }
        if (changed !== undefined) {
            changed[key] = placed;
        }
    }
    return changed === undefined ? value : carryOrigin(changed, value, context.evaluation);
}
// ------------------------------------------------------------------------------------------------
// Action handlers: properties, canonical output, instances and dispatch
// ------------------------------------------------------------------------------------------------
/** The property a parent binds a handler for `emit` under: `onTapped` for `Tapped`. */
function handlerPropertyName(emit) {
    return `on${emit}`;
}
function handlerObject(handlers) {
    const output = {};
    for (const [name, handler] of handlers) {
        output[name] = internal(handler);
    }
    return output;
}
/**
 * Splits a component's handler properties from its declared props. A property named `on<Emit>` for
 * an emit the component declares is a handler property: it is not a prop, a body cannot read it,
 * and it goes around normalization to ride on the descriptor or the instance. Its value must be a
 * handler for that very emit of that very component. A handler under any other name matches no
 * emit, and an `ActionHandler` record names a handler only through a parent instance.
 */
function splitHandlerProperties(linked, declaration, input, path) {
    const component = declaration.kind;
    if (component.tag !== "component") {
        fail("nx-ir-component", `'${declaration.name}' is not a component.`);
    }
    const componentKey = `${linked.module.identity}::${declaration.name}`;
    const emitsByProperty = new Map(component.emits.map((emit) => [handlerPropertyName(emit.name), emit]));
    const fields = {};
    const handlers = new Map();
    for (const [key, value] of Object.entries(input)) {
        const emit = emitsByProperty.get(key);
        if (emit === undefined) {
            if (isActionHandler(value)) {
                fail("nx-ir-boundary-field", `Unknown ${path} field '${key}': '${declaration.name}' emits nothing a handler named '${key}' would answer.`);
            }
            fields[key] = value;
            continue;
        }
        if (isCanonicalActionHandler(value)) {
            fail("nx-ir-boundary-field", `Unknown ${path} field '${key}': an ActionHandler record names a handler only through a parent instance.`);
        }
        if (!isActionHandler(value)) {
            fail("nx-ir-type", `Expected ${path}.${key} to be an action handler for ${declaration.name}.${emit.name}.`);
        }
        if (value.component !== componentKey || value.emit !== emit.name) {
            // Two components of one name in different modules are told apart by their keys.
            const [expected, got] = value.componentName === declaration.name ? [componentKey, value.component] : [declaration.name, value.componentName];
            fail("nx-ir-type", `Expected ${path}.${key} to be an action handler for ${expected}.${emit.name}, got one for ${got}.${value.emit}.`);
        }
        handlers.set(key, value);
    }
    return { fields, handlers };
}
/**
 * Replaces every `ActionHandler` record in host-supplied props, at any depth, by the handler the
 * parent instance holds under its token. Without a parent such a record names nothing.
 */
function resolveParentHandlers(value, parent, path) {
    if (Array.isArray(value)) {
        return value.map((item, index) => resolveParentHandlers(item, parent, `${path}[${index}]`));
    }
    if (!isObject(value)) {
        return value;
    }
    if (isCanonicalActionHandler(value)) {
        if (parent === undefined) {
            fail("nx-ir-boundary-field", `Unknown field ${path}: an ActionHandler record names a handler only through a parent instance.`);
        }
        const token = value.token;
        const handler = typeof token === "string" ? parent.handlers.get(token) : undefined;
        if (handler === undefined) {
            fail("nx-ir-handler-token", `Unknown handler token '${String(token)}' at ${path} for the '${parent.component}' instance.`);
        }
        return internal(handler);
    }
    const output = {};
    for (const [key, item] of Object.entries(value)) {
        output[key] = resolveParentHandlers(item, parent, `${path}.${key}`);
    }
    return output;
}
function resolveParentHandlersInProps(props, parent, path) {
    return resolveParentHandlers(props, parent, path);
}
/**
 * Turns a rendered tree into canonical output, replacing every handler by its `ActionHandler`
 * record: the public name of the action it accepts and, when a generation is given, a token
 * `h<generation>-<n>` numbered by a walk that visits lists in order and object keys in sorted
 * order, which is the interpreter's walk, so the two runtimes agree on every token. The handlers
 * met are returned by token, for the instance that owns the output.
 *
 * <para>Writing a value for the host costs the evaluation of `payer` one operation for each value
 * written, a sequence and the empty value included, and one more for every 64 UTF-16 code units
 * of text, charged before the value is written. This is where a value held once and
 * reached by many paths becomes as many copies, so it is where its size as a tree is paid for.
 * Without a payer, for a helper a host calls on values it holds, and for an evaluation with no
 * budget, nothing is charged.</para>
 */
function canonicalizeRendered(value, generation, payer, report) {
    const handlers = new Map();
    const paid = budgeted(payer);
    // The item indices and field names from the value to the item walked, while a report is
    // collected. They are joined into a JSON pointer only for a record with an origin, so a walk
    // over records without one, a host's own data say, builds no strings.
    const path = report === undefined ? undefined : [];
    const walk = (item) => {
        if (paid !== undefined) {
            charge(paid, undefined, writtenCost(item));
        }
        if (Array.isArray(item)) {
            const output = [];
            for (let index = 0; index < item.length; index += 1) {
                path?.push(index);
                output.push(walk(item[index]));
                path?.pop();
            }
            return output;
        }
        if (!isObject(item)) {
            return item;
        }
        if (isActionHandler(item)) {
            const record = { $type: actionHandlerTypeName, action: item.action.declaration.name };
            if (generation !== undefined) {
                const token = `h${generation}-${handlers.size + 1}`;
                handlers.set(token, item);
                record.token = token;
            }
            return record;
        }
        if (isFunctionReference(item)) {
            return functionRecord(item);
        }
        if (report !== undefined) {
            const origin = report.origins.get(item);
            const span = origin?.linked.module.artifact.nodeSpan(origin.node);
            if (origin !== undefined && span !== undefined) {
                const pointer = path.map((segment) => `/${typeof segment === "number" ? segment : pointerToken(segment)}`).join("");
                const callSites = origin.callSites?.flatMap(site => {
                    const span = site.linked.module.artifact.nodeSpan(site.node);
                    return span === undefined ? [] : [{ module: site.linked.module.identity, start: span[0], end: span[1] }];
                });
                report.entries.push({ path: pointer, module: origin.linked.module.identity, start: span[0], end: span[1],
                    ...(callSites === undefined ? {} : { callSites }) });
            }
        }
        // Keys are visited in sorted order so the numbering matches, and written back in their own
        // order so the output reads as the declaration does.
        const canonical = new Map();
        for (const key of Object.keys(item).sort()) {
            // The discriminator is the record's type, not a value it holds.
            if (key === "$type") {
                canonical.set(key, item[key]);
                continue;
            }
            path?.push(key);
            canonical.set(key, walk(item[key]));
            path?.pop();
        }
        // An update record is the one place the canonical encoding writes `null`: a present empty
        // field is a cleared one, and key presence is what carries that, so the value is `null`
        // rather than the empty array an empty `*` field would be.
        const isUpdate = typeof item.$type === "string" && item.$type.endsWith(".Update");
        const output = {};
        for (const key of Object.keys(item)) {
            const value = canonical.get(key);
            output[key] = isUpdate && key !== "$type" && isEmptyValue(value) ? null : value;
        }
        return output;
    };
    return { value: walk(value), handlers };
}
/** A field name as one token of a JSON pointer: `~` is written `~0` and `/` is written `~1`. */
function pointerToken(name) {
    return name.replaceAll("~", "~0").replaceAll("/", "~1");
}
/**
 * Writes the value a call returns for the host, as {@link canonicalizeRendered} does, and, when
 * the host gave an origins report, collects the origin of each record written into the call's
 * entries: the function's value, or the rendered output.
 */
function reportedOutput(value, generation, payer) {
    const evaluation = payer.evaluation;
    const origins = evaluation.origins;
    return canonicalizeRendered(value, generation, payer, evaluation.recording && origins !== undefined ? { origins, entries: evaluation.entries } : undefined);
}
/**
 * What writing `item` for the host costs, apart from the values inside it: one for a value, a
 * sequence and the empty value included, and one more for every 64 UTF-16 code units of a string,
 * of a record's type name and of each of its field names, which are text written with it. A
 * declared name is short and costs nothing; one a host supplied may not be. Every value costs one
 * because every value takes a place in what is written: a list of empty values is as long to copy
 * as a list of numbers. A `null`, which only a value the host passed at `object` can hold, is the
 * empty value and one value.
 */
function writtenCost(item) {
    if (typeof item === "string") {
        return 1 + lengthCost(item);
    }
    if (!isObject(item) || isActionHandler(item) || isFunctionReference(item)) {
        return 1;
    }
    let cost = 1;
    for (const key of Object.keys(item)) {
        const text = key === "$type" ? item.$type : key;
        if (typeof text === "string") {
            cost += lengthCost(text);
        }
    }
    return cost;
}
/** What reading `text` costs beyond the value it belongs to: one operation for every 64 UTF-16 code units. */
function lengthCost(text) {
    return Math.floor(text.length / TEXT_UNITS);
}
/**
 * The context to charge a walk over a value to, or `undefined` when the evaluation has no budget:
 * nothing reads its count, so the walk skips the charges and whatever only a count needs.
 */
function budgeted(context) {
    return context === undefined || context.evaluation.maxOperations === undefined ? undefined : context;
}
/**
 * Charges `payer` for values returned to the host as they are, as `canonicalizeRendered` charges
 * for the ones it rewrites, so that what a call returns costs the same in every runtime whether or
 * not this one has to copy it. Nothing reads the count of an evaluation with no budget, so the
 * walk is made only under one.
 */
function chargeWrittenFields(fields, payer) {
    if (payer.evaluation.maxOperations === undefined) {
        return;
    }
    const walk = (item) => {
        charge(payer, undefined, writtenCost(item));
        if (Array.isArray(item)) {
            item.forEach(walk);
            return;
        }
        if (!isObject(item) || isActionHandler(item) || isFunctionReference(item)) {
            return;
        }
        for (const key of Object.keys(item)) {
            if (key !== "$type") {
                walk(item[key]);
            }
        }
    };
    for (const key of Object.keys(fields)) {
        walk(fields[key]);
    }
}
function freezeInstance(instance) {
    Object.freeze(instance.props);
    Object.freeze(instance.state);
    return Object.freeze(instance);
}
/** Constructs a host-supplied action against the record the emit declares, defaults and all. */
function normalizeActionInput(program, action, input, path, evaluation) {
    const expected = action.declaration.name;
    const kind = action.declaration.kind;
    if (kind.tag !== "record") {
        fail("nx-ir-type", `'${expected}' is not an action record.`);
    }
    const { $type: discriminator, ...rest } = input;
    if (discriminator !== undefined && discriminator !== expected) {
        fail("nx-ir-type", `Expected ${path} to be a '${expected}' action, got '${String(discriminator)}'.`);
    }
    return carryOrigin({ $type: expected, ...normalizeFields(program, action.linked, action.declaration, kind.fields, rest, [], path, false, evaluation) }, input, evaluation);
}
/**
 * Runs a handler: the action is constructed against the record the handler accepts, the body runs
 * over the captured frame with `action` in its slot, and, for a handler its own component
 * dispatches, `live` names that component and its working state, whose slots the body reads
 * instead of what was captured. The result is one record or a non-empty list of them.
 */
function invokeHandler(program, handler, action, live, evaluation) {
    const label = `${handler.componentName}.${handler.emit}`;
    const expected = handler.action.declaration.name;
    if (action.$type !== expected) {
        fail("nx-ir-type", `Expected an action of type '${expected}' for handler ${label}, got '${String(action.$type)}'.`);
    }
    const normalizedAction = normalizeActionInput(program, handler.action, action, `${label} action`, evaluation);
    const frame = handler.captured.slice();
    if (live !== undefined) {
        live.component.state.forEach((field, index) => {
            frame[live.component.props.length + index] = live.state[field.name] ?? [];
        });
    }
    frame[handler.actionSlot] = normalizedAction;
    const context = {
        program,
        linked: handler.linked,
        declaration: handler.declaration,
        frame,
        evaluation,
        depth: 0,
    };
    // What a handler returns is written to state, emitted or an effect: settled.
    const result = withCapturedOverrides(context, handler.body, handler.environment, () => settleValue(context, evalNode(handler.body, context)));
    const results = Array.isArray(result) ? result.slice() : [result];
    if (results.length === 0) {
        fail("nx-ir-handler-result", `Handler ${label} returned an empty list; a handler returns an action, an update record, or a list of them.`);
    }
    for (const item of results) {
        if (!isObject(item) || typeof item.$type !== "string") {
            fail("nx-ir-handler-result", `Handler ${label} returned ${JSON.stringify(item)}; a handler returns an action, an update record, or a list of them.`);
        }
    }
    return results;
}
/** Whether `value` is the update record of the state record with `stateKey`. */
function isUpdateRecordFor(value, program, stateKey) {
    if (!isObject(value) || typeof value.$type !== "string") {
        return false;
    }
    return program.nominalShapesFor(value.$type).some((shape) => {
        // A record's discriminator is its declaration name; a union case's never names an update record.
        const declaration = shape.linked.module.declarationsByName.get(shape.discriminator);
        return (declaration !== undefined &&
            declaration.kind.tag === "record" &&
            declaration.kind.updateTarget !== undefined &&
            declarationKey(shape.linked, declaration.kind.updateTarget) === stateKey);
    });
}
/**
 * The handlers this runtime made. A value the host passes can carry the tag a handler has, so the
 * tag does not make one: such a value is a record, entered and paid for like any other.
 */
const madeHandlers = new WeakSet();
function isActionHandler(value) {
    return typeof value === "object" && value !== null && madeHandlers.has(value);
}
/** A rendered handler as a host sees it: the record canonical output carries in a handler's place. */
function isCanonicalActionHandler(value) {
    return isObject(value) && value.$type === actionHandlerTypeName;
}
function evalIntrinsic(context, nodeIndex, entry) {
    const intrinsic = intrinsicNames[entry[1]] ?? String(entry[1]);
    const { values: args, next } = nodesAt(context, entry, 2);
    const expectArity = (arity) => {
        if (args.length !== arity) {
            fail("nx-ir-intrinsic", `Intrinsic '${intrinsic}' expects ${arity} arguments, got ${args.length}.`, context, nodeIndex);
        }
    };
    // A record `apply`, `merge` or `diff` builds takes the origin of the expression that applied the
    // intrinsic, which is the code that produced the new value.
    switch (intrinsic) {
        case "apply":
            expectArity(2);
            return originated(applyRecordUpdate(intrinsicRecord(args[0], intrinsic), intrinsicRecord(args[1], intrinsic)), context, nodeIndex);
        case "merge":
            expectArity(2);
            return originated(mergeUpdateRecords(intrinsicRecord(args[0], intrinsic), intrinsicRecord(args[1], intrinsic)), context, nodeIndex);
        case "diff":
            expectArity(2);
            return originated(diffRecordValues(intrinsicRecord(args[0], intrinsic), intrinsicRecord(args[1], intrinsic), context, nodeIndex), context, nodeIndex);
        case "changed": {
            expectArity(1);
            const update = intrinsicRecord(args[0], intrinsic);
            const image = context.linked.module.artifact;
            const order = Array.from(entry.subarray(next + 1, next + 1 + entry[next]), (name) => image.string(name));
            return changedFieldsInOrder(update, order.length > 0 ? order : declaredFieldOrder(update, context.program));
        }
        default:
            fail("nx-ir-intrinsic", `Unknown intrinsic '${intrinsic}'.`, context, nodeIndex);
    }
}
function intrinsicRecord(value, intrinsic) {
    if (!isObject(value) || typeof value.$type !== "string") {
        fail("nx-ir-intrinsic", `Intrinsic '${intrinsic}' expects a record value, got ${JSON.stringify(value)}.`);
    }
    return value;
}
/**
 * A host-held value as the runtime holds it: every `null` — the canonical spelling of a cleared
 * update field, and what a JSON host writes for an absent optional — is the empty value. Nothing
 * else in a canonical value is `null`, so the decoding is safe at any depth.
 */
function decodeHostValue(value) {
    if (value === null) {
        return [];
    }
    if (Array.isArray(value)) {
        return value.map(decodeHostValue);
    }
    if (!isObject(value)) {
        return value;
    }
    const output = {};
    for (const [key, item] of Object.entries(value)) {
        output[key] = decodeHostValue(item);
    }
    return output;
}
function decodeHostRecord(value) {
    return decodeHostValue(value);
}
/**
 * `apply(record, update)`: the record with each field present in the update replaced, and each
 * field the update clears — present as `null` or the empty value — left out of the result, which
 * is how the canonical encoding writes an empty optional field; every absent field keeps its
 * value. The update must be the record's own `<Type>.Update`.
 */
export function applyUpdate(record, update) {
    return canonicalizeRendered(applyRecordUpdate(decodeHostRecord(record), decodeHostRecord(update))).value;
}
/**
 * `merge(first, second)`: every field present in either update, the second winning, a cleared
 * field included. A cleared field is `null` in the result, as the canonical encoding spells it.
 */
export function mergeUpdates(first, second) {
    return canonicalizeRendered(mergeUpdateRecords(decodeHostRecord(first), decodeHostRecord(second))).value;
}
/**
 * `diff(before, after)`: the `<Type>.Update` carrying exactly the fields whose values differ, each
 * with its value from `after`, comparing records and lists structurally. A field either record
 * leaves out is empty there, so a field `after` clears is present and `null` in the result.
 */
export function diffRecords(before, after) {
    return canonicalizeRendered(diffRecordValues(decodeHostRecord(before), decodeHostRecord(after))).value;
}
/**
 * `changed(update)`: the names of the fields present in the update, cleared ones included, in the
 * order the update record's declaration in `program` lists them. Fails when the program does not
 * declare the update record, since the order is then unknowable from the value.
 */
export function changedFields(update, program) {
    return changedFieldsInOrder(update, declaredFieldOrder(update, program));
}
function declaredFieldOrder(update, program) {
    const shapes = program.nominalShapesFor(update.$type);
    if (shapes.length !== 1) {
        fail("nx-ir-intrinsic", `Cannot order the fields of '${update.$type}': the program does not declare it.`);
    }
    return shapes[0].fields.map((field) => field.name);
}
function changedFieldsInOrder(update, order) {
    const keys = Object.keys(update).filter((key) => key !== "$type");
    const position = (key) => {
        const index = order.indexOf(key);
        return index < 0 ? order.length : index;
    };
    return keys.sort((left, right) => position(left) - position(right));
}
/**
 * Every present field of the update replaces the record's. A present empty value clears the
 * field, and a record stores no entry for an empty optional field, so the key is removed rather
 * than set to the empty value.
 */
function applyRecordUpdate(record, update) {
    const expected = `${record.$type}.Update`;
    if (update.$type !== expected) {
        fail("nx-ir-intrinsic", `Cannot apply '${update.$type}' to a '${record.$type}': only '${expected}' patches it.`);
    }
    const output = { ...record };
    for (const [key, value] of Object.entries(update)) {
        if (key === "$type") {
            continue;
        }
        if (isEmptyValue(value)) {
            delete output[key];
        }
        else {
            output[key] = value;
        }
    }
    return output;
}
function mergeUpdateRecords(first, second) {
    if (first.$type !== second.$type) {
        fail("nx-ir-intrinsic", `Cannot merge '${first.$type}' with '${second.$type}': the updates target different records.`);
    }
    const { $type: _second, ...later } = second;
    return { ...first, ...later };
}
/** Each comparison is paid for by the node at `nodeIndex` of `context`, as any equality is; a host's own call has neither. */
function diffRecordValues(before, after, context, nodeIndex) {
    if (before.$type !== after.$type) {
        fail("nx-ir-intrinsic", `Cannot diff '${before.$type}' against '${after.$type}': the records have different types.`);
    }
    const output = { $type: `${before.$type}.Update` };
    // A field either record leaves out is an empty optional there, so a field only one of them
    // carries still compares, and one `after` leaves out is present and empty in the result.
    for (const key of new Set([...Object.keys(before), ...Object.keys(after)])) {
        if (key === "$type") {
            continue;
        }
        const next = fieldOrEmpty(after, key);
        if (!valuesEqual(fieldOrEmpty(before, key), next, budgeted(context), nodeIndex)) {
            output[key] = next;
        }
    }
    return output;
}
/** A record's field, or the empty value for a key the record does not store. */
function fieldOrEmpty(record, key) {
    return Object.prototype.hasOwnProperty.call(record, key) ? record[key] : [];
}
/**
 * The one equality `==`, match patterns and `diff` share: numbers, strings and booleans by value,
 * lists by their items in order, records by their fields, and a function value by the
 * declaration it names. Every value compares as a sequence, so an item equals a one-element list
 * holding an equal item. The empty value equals only the empty value, being the empty sequence,
 * and every empty is the one empty value, so an omitted optional field compares equal to one
 * written empty.
 *
 * <para>Comparing two values costs the node at `nodeIndex` of `context` one operation for the
 * pair. Two sequences of one length then compare their items in order and stop at the first pair
 * that differs: the order of a sequence is the same in every runtime, so what was compared, and
 * its cost, is too. Two records of one type are lined up by name and compare every pair of field
 * values, whether or not an earlier pair already differed: the order fields are held in is not the
 * same in every runtime, so stopping at the first difference would make the count depend on it. A
 * name only one of them holds costs one. Text costs its length wherever it is read: two
 * strings one more for every 64 UTF-16 code units of the shorter, two records likewise for their
 * type names, and every field name for each record that holds it. So the cost of a comparison is a
 * property of the two values.</para>
 *
 * <para>`context` is `undefined` when nobody pays: for a helper a host calls, and for an
 * evaluation with no budget (see `budgeted`). The walk then stops at the first difference between
 * two records as well, which cannot change the result.</para>
 */
function valuesEqual(left, right, context, nodeIndex) {
    if (context !== undefined) {
        charge(context, nodeIndex, 1);
    }
    if (Array.isArray(left) && Array.isArray(right)) {
        let equal = left.length === right.length;
        if (equal) {
            for (let index = 0; index < left.length; index += 1) {
                if (!valuesEqual(left[index], right[index], context, nodeIndex)) {
                    equal = false;
                    break;
                }
            }
        }
        return equal;
    }
    if (Array.isArray(left)) {
        return left.length === 1 && valuesEqual(left[0], right, context, nodeIndex);
    }
    if (Array.isArray(right)) {
        return right.length === 1 && valuesEqual(left, right[0], context, nodeIndex);
    }
    if (isFunctionReference(left) || isFunctionReference(right)) {
        return isFunctionReference(left) && isFunctionReference(right) && left.declaration === right.declaration;
    }
    if (isActionHandler(left) || isActionHandler(right)) {
        return isActionHandler(left) && isActionHandler(right) && handlersEqual(left, right, context, nodeIndex);
    }
    if (isObject(left) || isObject(right)) {
        if (!isObject(left) || !isObject(right)) {
            return false;
        }
        if (context !== undefined && isContent(left) && isContent(right)) {
            const equal = formulasEqual(left, right, context, nodeIndex);
            if (equal !== undefined) {
                return equal;
            }
        }
        return recordsEqual(left, right, context, nodeIndex);
    }
    if (context !== undefined && typeof left === "string" && typeof right === "string") {
        charge(context, nodeIndex, lengthCost(left.length < right.length ? left : right));
    }
    return left === right;
}
/**
 * Whether two records are equal: one type, the same field names, and equal values under each.
 *
 * Two records of different types cost the pair and the shorter type name, and nothing about their
 * fields is read. Two of one type are lined up by field name, and every name either holds is paid
 * for: its length, for each record that holds it; then the pair of values where both hold it, and
 * one operation where only one does. So a comparison that fails on the names costs as much as the
 * names it had to read, however wide the records are and whichever is the wider. A walk nobody
 * pays for answers from the field counts when they differ, and stops at the first difference.
 */
function recordsEqual(left, right, context, nodeIndex) {
    const [leftType, rightType] = [left.$type, right.$type];
    if (context !== undefined && typeof leftType === "string" && typeof rightType === "string") {
        charge(context, nodeIndex, lengthCost(leftType.length < rightType.length ? leftType : rightType));
    }
    // The discriminator is the record's type, compared here before any field is looked at, and not a
    // value the record holds.
    if (leftType !== rightType) {
        return false;
    }
    const isField = (key) => key !== "$type";
    const leftKeys = Object.keys(left).filter(isField);
    const rightKeys = Object.keys(right).filter(isField);
    let equal = leftKeys.length === rightKeys.length;
    if (context === undefined) {
        return equal && leftKeys.every((key) => Object.prototype.hasOwnProperty.call(right, key) && valuesEqual(left[key], right[key]));
    }
    for (const key of leftKeys) {
        charge(context, nodeIndex, lengthCost(key));
    }
    for (const key of rightKeys) {
        charge(context, nodeIndex, lengthCost(key));
    }
    let held = 0;
    for (const key of leftKeys) {
        if (Object.prototype.hasOwnProperty.call(right, key)) {
            held += 1;
            if (!valuesEqual(left[key], right[key], context, nodeIndex)) {
                equal = false;
            }
        }
        else {
            charge(context, nodeIndex, 1);
            equal = false;
        }
    }
    // The names only `right` holds: one operation each.
    charge(context, nodeIndex, rightKeys.length - held);
    return equal && held === rightKeys.length;
}
/**
 * Whether two handlers are one handler: the same node with the same capture. The captured values
 * are compared slot by slot, each pair paid for as `valuesEqual` compares any pair, up to the first
 * slot that differs: the slots of a frame are in one order in every runtime.
 */
function handlersEqual(left, right, context, nodeIndex) {
    let equal = left.linked === right.linked &&
        left.declaration === right.declaration &&
        left.body === right.body &&
        left.captured.length === right.captured.length;
    if (equal) {
        for (let slot = 0; slot < left.captured.length; slot += 1) {
            const [mine, theirs] = [left.captured[slot], right.captured[slot]];
            const same = mine === undefined || theirs === undefined ? mine === theirs : valuesEqual(mine, theirs, context, nodeIndex);
            if (!same) {
                equal = false;
                break;
            }
        }
    }
    // Handlers of one node are flagged alike, so both hold overrides or neither does.
    if (equal) {
        const [mine, theirs] = [left.environment, right.environment];
        equal = mine === undefined || theirs === undefined ? mine === theirs : valuesEqual(mine, theirs, context, nodeIndex);
    }
    return equal;
}
// ------------------------------------------------------------------------------------------------
// Boundary normalization
// ------------------------------------------------------------------------------------------------
/**
 * Binds an element's body to its content property.
 *
 * `hasBody` is whether a body was written, which is not the same as whether it produced anything.
 * An element with no body leaves the content property to its declared default; a body that was
 * written and produced nothing binds the empty value, so `<Box>{}</Box>` means what `<Box items={}
 * />` means, and so do a `for` that iterates zero times and a conditional child that is not taken.
 * Falling back to the default for either would disagree with the interpreter and with generated
 * code, which both bind the empty value.
 *
 * <para>The lone-child rule every engine shares: a content property declared `+` or `*` binds an
 * array however many children were supplied, one included; one declared exactly-one or `?` binds
 * a single child as the child itself. That is the child's value lifted once to the declared type,
 * which is what `normalizeValue` does at any sequence site.</para>
 */
function applyContentBinding(input, contentField, fields, content, path, hasBody) {
    if (content.length === 0 && !hasBody) {
        return;
    }
    if (contentField === undefined) {
        fail("nx-ir-boundary-field", `${path} does not accept content.`);
    }
    if (Object.prototype.hasOwnProperty.call(input, contentField)) {
        fail("nx-ir-boundary-field", `${path} field '${contentField}' was supplied both as a property and as content.`);
    }
    const declared = fields.find((field) => field.name === contentField)?.ty;
    const bindsList = declared !== undefined && admitsMany(declared);
    input[contentField] = bindsList || content.length !== 1 ? [...content] : content[0];
}
/**
 * Normalizes host or program input against a declaration's fields, binding each field's slot in
 * `frame` as it goes so a later field's default can read an earlier field.
 *
 * <para>A field that is not written binds its default, or the empty value when its type admits
 * zero — an optional field, `p?:T`, is typed by its read type `T?` — and is otherwise missing. An
 * optional field whose value is empty, written or not, is stored as no key at all: the canonical
 * encoding omits it, and a read of the declared field yields the empty value. Its slot in `frame`
 * still holds the empty value, so a default or a body reads it as such.</para>
 *
 * `linked` and `declaration` are where the fields were declared: defaults are node indices of that
 * module, and a nominal type resolves through that module's table. `evaluation` is the caller's
 * own, so a default is evaluated under the host's limits and charged to the call's budget.
 */
function normalizeFields(program, linked, declaration, fields, input, frame, path, requireExplicit, evaluation) {
    const known = new Set(fields.map((field) => field.name));
    for (const key of Object.keys(input)) {
        if (!known.has(key)) {
            fail("nx-ir-boundary-field", `Unknown ${path} field '${key}'.`);
        }
    }
    // The host's limits hold while a default is evaluated too: a `forRange` in a field default is as
    // much of a loop as one in a body, and a host that lowered the limit to bound untrusted IR means
    // it everywhere.
    const context = { program, linked, declaration, frame, evaluation, depth: 0 };
    const firstSlot = frame.length;
    const output = {};
    fields.forEach((field, offset) => {
        let value;
        if (Object.prototype.hasOwnProperty.call(input, field.name)) {
            value = normalizeValue(context, field.ty, input[field.name], `${path}.${field.name}`);
        }
        else if (!requireExplicit && field.default >= 0) {
            try {
                value = normalizeValue(context, field.ty, evalNode(field.default, context), `${path}.${field.name}`);
            }
            catch (error) {
                evaluation.defaultFailed = true;
                throw error;
            }
        }
        else if (!field.isRequired && admitsEmpty(field.ty)) {
            value = [];
        }
        else {
            fail("nx-ir-boundary-field", `Missing required ${path} field '${field.name}'.`, context);
        }
        if (!(admitsEmpty(field.ty) && isEmptyValue(value))) {
            output[field.name] = value;
        }
        frame[firstSlot + offset] = value;
    });
    return output;
}
/**
 * Normalizes the fields of an update record: only the fields supplied, each checked against its
 * declared type. An absent field means "unchanged", so it stays absent; a present empty value —
 * `null` or `[]` from a host, the empty value from the program — clears the field, and is accepted
 * only where the target declares the field optional, which its type says by admitting zero. A
 * cleared field is stored as present and empty, so key presence carries "cleared"; the canonical
 * encoder writes it as `null`.
 */
function normalizePatchFields(context, fields, input, path) {
    const byName = new Map(fields.map((field) => [field.name, field]));
    for (const key of Object.keys(input)) {
        if (!byName.has(key)) {
            fail("nx-ir-boundary-field", `Unknown ${path} field '${key}'.`);
        }
    }
    const output = {};
    for (const field of fields) {
        if (!Object.prototype.hasOwnProperty.call(input, field.name)) {
            continue;
        }
        const value = input[field.name];
        if ((value === null || isEmptyValue(value)) && !admitsEmpty(field.ty)) {
            fail("nx-ir-boundary-type", `Expected ${path}.${field.name} to hold a value; an update record clears a field only where the target declares it optional.`);
        }
        output[field.name] = normalizeValue(context, field.ty, value, `${path}.${field.name}`);
    }
    return output;
}
/**
 * Normalizes a value to a declared type, which is where a value takes its site's occurrence.
 *
 * <para>At a `seq` site the value is read as its items: a single value is one item, the language's
 * one-level lift — `xs={3.0}` at `float64+` is a one-element sequence, and the IR records the
 * value at its own type rather than wrapping it — and a host's `null`, like a missing key, is no
 * items. No items is the empty value where the occurrence admits zero and an error where it does
 * not; more than one is an error where it admits one at most. A `+` or `*` value is always an
 * array and a `?` value that holds an item is the item itself, so `[x]` at a `?` site is `x`. The
 * lift applies once, since an item type is never a `seq`.</para>
 *
 * <para>An exactly-one site takes exactly one value: a one-element sequence reaching it — a `for`
 * over an optional, say — is read as its element, and `null`, the empty value and a longer
 * sequence are what it cannot take. `object` is the one exception: it may hold a sequence,
 * opaquely.</para>
 */
function normalizeValue(context, ty, value, path) {
    if (ty.kind === "seq") {
        const items = value === null ? [] : Array.isArray(value) ? value : [value];
        if (items.length === 0) {
            if (ty.mayBeEmpty) {
                return [];
            }
            fail("nx-ir-boundary-type", `Expected ${path} to hold at least one value, got the empty value.`);
        }
        if (!ty.mayBeMany && items.length > 1) {
            fail("nx-ir-boundary-type", `Expected ${path} to hold at most one value, got a sequence of ${items.length}.`);
        }
        const normalized = items.map((item, index) => normalizeValue(context, ty.item, item, `${path}[${index}]`));
        return ty.mayBeMany ? normalized : normalized[0];
    }
    if (Array.isArray(value) && !isObjectType(ty)) {
        if (value.length === 1) {
            return normalizeValue(context, ty, value[0], path);
        }
        fail("nx-ir-boundary-type", value.length === 0
            ? `Expected ${path} to hold a value, got the empty value.`
            : `Expected ${path} to hold one value, got a sequence of ${value.length}.`);
    }
    // Checking one value against the type it is to have costs one operation, charged before the
    // check: a record's fields are values of their own, and so are a sequence's items, which is why
    // a sequence type costs nothing above.
    charge(context, undefined, 1);
    if (value === null) {
        fail("nx-ir-boundary-type", `Expected ${path} to hold a value, got null.`);
    }
    switch (ty.kind) {
        case "primitive":
            return normalizePrimitiveValue(ty.name, value, path);
        // The value is read at the base first, so a `float32` is compared once rounded.
        case "constrained": {
            const normalized = normalizePrimitiveValue(ty.base, value, path);
            if (typeof normalized !== "number" || !intervalAdmits(ty.interval, normalized)) {
                fail("nx-ir-boundary-constraint", `Expected ${path} to be in ${intervalText(ty.interval)}, got ${typeof normalized === "number" ? intervalNumberText(ty.interval, normalized) : String(normalized)}.`);
            }
            return normalized;
        }
        case "nominal":
            return normalizeNominalValue(context, ty, value, path);
        case "function":
        case "anyFunction": {
            // A function value from the program is already a reference; one from a host is the
            // canonical record, resolved to the declaration it names. The checker related the value's
            // declaration to the type by name, so no parameter is re-checked here, and at a function
            // reference type, `<function ... />: R`, neither is the result: any function of the linked
            // program is accepted.
            if (isFunctionReference(value)) {
                return value;
            }
            const record = asFunctionRecord(value);
            if (record === undefined) {
                fail("nx-ir-boundary-type", `Expected ${path} to be a function value.`);
            }
            return internal(resolveFunctionRecord(context.program, record, path));
        }
        default:
            fail("nx-ir-schema", `Unknown type kind '${String(ty.kind)}'.`);
    }
}
function normalizePrimitiveValue(name, value, path) {
    switch (name) {
        case "int":
        case "int64":
        case "float64":
            if (typeof value !== "number") {
                fail("nx-ir-boundary-type", `Expected ${path} to be a number.`);
            }
            return value;
        // A host format such as JSON cannot spell the narrow types, so a number takes the width of its
        // site on the terms a literal written there does.
        case "int32":
            if (typeof value !== "number") {
                fail("nx-ir-boundary-type", `Expected ${path} to be a number.`);
            }
            if (!Number.isInteger(value)) {
                fail("nx-ir-boundary-type", `Expected ${path} to be an int32, got ${value}.`);
            }
            if (value < -2147483648 || value > 2147483647) {
                fail("nx-ir-boundary-type", `Expected ${path} to be an int32, got ${value} (out of range for int32).`);
            }
            return value;
        case "float32": {
            if (typeof value !== "number") {
                fail("nx-ir-boundary-type", `Expected ${path} to be a number.`);
            }
            const rounded = Math.fround(value);
            if (Number.isInteger(value) && rounded !== value) {
                fail("nx-ir-boundary-type", `Expected ${path} to be a float32, got ${value} (not exact as a float32).`);
            }
            return rounded;
        }
        case "string":
            if (typeof value !== "string") {
                fail("nx-ir-boundary-type", `Expected ${path} to be a string.`);
            }
            return value;
        case "boolean":
            if (typeof value !== "boolean") {
                fail("nx-ir-boundary-type", `Expected ${path} to be a boolean.`);
            }
            return value;
        case "object":
            return value;
        default:
            fail("nx-ir-schema", `Unknown primitive type '${name}'.`);
    }
}
function normalizeNominalValue(context, ty, value, path) {
    const { linked, declaration } = resolveReference(context.linked, ty.slot, ty.name);
    const display = declaration.name;
    const kind = declaration.kind;
    const key = `${linked.module.identity}::${declaration.name}`;
    if (kind.tag === "record" && kind.updateTarget !== undefined) {
        // An update record has no subtypes, so a discriminator must name it exactly.
        const object = requireObject(value, path);
        const { $type: discriminator, ...rest } = object;
        if (discriminator !== undefined && discriminator !== display) {
            fail("nx-ir-boundary-type", `Expected ${path} to be a ${display}, got '${String(discriminator)}'.`);
        }
        const declaringContext = { ...context, linked, declaration, frame: [] };
        return carryOrigin({ $type: display, ...normalizePatchFields(declaringContext, kind.fields, rest, path) }, object, context.evaluation);
    }
    if (kind.tag === "record") {
        const object = requireObject(value, path);
        // The declared type supplies the field list, so a discriminator carried by the value selects
        // nothing and is dropped rather than used. It is still checked before it is dropped, because
        // this path also takes host input: a discriminator naming some other type is a value of the
        // wrong type. A derived value is not the wrong type: `User extends Base` is acceptable
        // wherever `Base` is, and it is normalized against its own schema.
        const discriminator = object.$type;
        if (discriminator !== undefined && discriminator !== display) {
            const subtype = resolveSubtype(context.program, String(discriminator), key, display, path);
            const { $type: _derived, ...derived } = object;
            return carryOrigin({
                $type: subtype.discriminator,
                ...normalizeFields(context.program, subtype.linked, subtype.linked.module.declarationsByName.get(subtype.discriminator) ?? declaration, subtype.fields, derived, [], path, false, context.evaluation),
            }, object, context.evaluation);
        }
        // Nothing is an instance of an abstract record.
        if (kind.isAbstract) {
            fail("nx-ir-boundary-type", discriminator === undefined
                ? `Expected ${path} to be a concrete type extending ${display}, got an object with no '$type' discriminator naming one.`
                : `Expected ${path} to be a concrete type extending ${display}, got abstract '${display}'.`);
        }
        const { $type: _discard, ...rest } = object;
        return carryOrigin({
            $type: display,
            ...normalizeFields(context.program, linked, declaration, kind.fields, rest, [], path, false, context.evaluation),
        }, object, context.evaluation);
    }
    if (kind.tag === "component") {
        const object = requireObject(value, path);
        // A markup formula is checked by the type its node builds. Entering checks only its shape; a
        // formula built for another type is refused when it first runs.
        if (object.$type === contentTypeName) {
            const built = contentBuilds(context.program, object);
            return built !== undefined && !kind.isAbstract && built !== display
                ? { ...object, [refusalKey]: `Expected ${path} to be a ${display}, got markup that builds a '${built}'.` }
                : value;
        }
        if (object.$type !== undefined && object.$type !== display) {
            return value;
        }
        const { $type: _discard, ...properties } = object;
        const { fields, handlers } = splitHandlerProperties(linked, declaration, properties, path);
        const normalized = normalizeFields(context.program, linked, declaration, kind.props, fields, [], path, false, context.evaluation);
        return carryOrigin({ $type: display, ...normalized, ...handlerObject(handlers) }, object, context.evaluation);
    }
    if (kind.tag === "union") {
        // A constant case arrives as its bare name rather than as a `$type` object.
        if (typeof value === "string") {
            const constantCase = kind.cases.find((item) => item.name === value && item.isConstant);
            if (constantCase === undefined) {
                fail("nx-ir-boundary-type", `Invalid constant union case for ${path}: '${value}' is not a case of ${display}.`);
            }
            return value;
        }
        const object = requireObject(value, path);
        const typeName = object.$type;
        if (typeof typeName !== "string") {
            fail("nx-ir-boundary-type", `Expected ${path} to include a '$type' discriminator.`);
        }
        const prefix = `${display}.`;
        if (!typeName.startsWith(prefix)) {
            fail("nx-ir-boundary-type", `Expected ${path} to be a ${display} union case.`);
        }
        const caseName = typeName.slice(prefix.length);
        const unionCase = kind.cases.find((item) => item.name === caseName);
        if (unionCase === undefined) {
            fail("nx-ir-boundary-type", `Invalid union case '${typeName}' for ${path}.`);
        }
        const { $type: _discard, ...rest } = object;
        return carryOrigin({
            $type: typeName,
            ...normalizeFields(context.program, linked, declaration, unionCase.fields, rest, [], path, false, context.evaluation),
        }, object, context.evaluation);
    }
    return value;
}
/**
 * Finds the shape a value's `$type` names, given that a value of `expected` was asked for.
 *
 * The discriminator is a name, not an identity, so this can find more than one shape: two modules
 * may each declare a `Card` extending the same base. That is reported rather than guessed at.
 */
function resolveSubtype(program, discriminator, expected, display, path) {
    const candidates = program.nominalShapesFor(discriminator).filter((shape) => shape.bases.includes(expected));
    if (candidates.length > 1) {
        fail("nx-ir-boundary-type", `Ambiguous subtype at ${path}: ${candidates.length} declarations named '${discriminator}' extend ${display}, and a '$type' discriminator cannot tell them apart.`);
    }
    const only = candidates[0];
    if (only === undefined) {
        fail("nx-ir-boundary-type", `Expected ${path} to be a ${display}, got '${discriminator}'.`);
    }
    if (only.isAbstract) {
        fail("nx-ir-boundary-type", `Expected ${path} to be a concrete type extending ${display}, got abstract '${discriminator}'.`);
    }
    return only;
}
// ------------------------------------------------------------------------------------------------
// Operators
// ------------------------------------------------------------------------------------------------
/** Every operator but `and` and `or`, which `evalNode` applies without evaluating both operands. */
function evalBinary(context, nodeIndex, operator, lhs, rhs) {
    const number = (value) => checkedNumber(context, nodeIndex, value, operator);
    switch (operator) {
        case "add":
            return number(lhs) + number(rhs);
        case "sub":
            return number(lhs) - number(rhs);
        case "mul":
            return number(lhs) * number(rhs);
        case "div": {
            const divisor = number(rhs);
            if (divisor === 0) {
                fail("nx-ir-division-by-zero", "Division by zero.", context, nodeIndex);
            }
            return number(lhs) / divisor;
        }
        // A `float32` operation computed on `float64` operands and rounded to the nearest `float32` is
        // the `float32` operation itself, so its result is the value the interpreter computes.
        case "fadd32":
            return Math.fround(number(lhs) + number(rhs));
        case "fsub32":
            return Math.fround(number(lhs) - number(rhs));
        case "fmul32":
            return Math.fround(number(lhs) * number(rhs));
        case "fdiv32": {
            const divisor = number(rhs);
            if (divisor === 0) {
                fail("nx-ir-division-by-zero", "Division by zero.", context, nodeIndex);
            }
            return Math.fround(number(lhs) / divisor);
        }
        case "idiv": {
            const dividend = checkedInteger(context, nodeIndex, number(lhs), operator);
            const divisor = checkedInteger(context, nodeIndex, number(rhs), operator);
            if (divisor === 0) {
                fail("nx-ir-division-by-zero", "Division by zero.", context, nodeIndex);
            }
            return normalizeSignedZero(Math.trunc(dividend / divisor));
        }
        case "mod": {
            const divisor = number(rhs);
            if (divisor === 0) {
                fail("nx-ir-division-by-zero", "Division by zero.", context, nodeIndex);
            }
            return normalizeSignedZero(number(lhs) % divisor);
        }
        case "imod": {
            const dividend = checkedInteger(context, nodeIndex, number(lhs), operator);
            const divisor = checkedInteger(context, nodeIndex, number(rhs), operator);
            if (divisor === 0) {
                fail("nx-ir-division-by-zero", "Division by zero.", context, nodeIndex);
            }
            return normalizeSignedZero(dividend % divisor);
        }
        case "concat":
            // Strings only: the emitter wraps an operand that is not one in a `text` node, which is
            // where a primitive's text form is decided. Coercing here would print a `float32` as the
            // `float64` it is carried in.
            if (typeof lhs !== "string" || typeof rhs !== "string") {
                fail("nx-ir-operator", "Operator 'concat' requires string operands.", context, nodeIndex);
            }
            // One operation per 64 UTF-16 code units of the result, charged before it is built.
            charge(context, nodeIndex, Math.floor((lhs.length + rhs.length) / TEXT_UNITS));
            return lhs + rhs;
        // Equality compares what placing would give: the formulas placing would run are run.
        case "eq":
            return valuesEqual(placeOutput(context, lhs), placeOutput(context, rhs), budgeted(context), nodeIndex);
        case "ne":
            return !valuesEqual(placeOutput(context, lhs), placeOutput(context, rhs), budgeted(context), nodeIndex);
        case "lt":
            return number(lhs) < number(rhs);
        case "le":
            return number(lhs) <= number(rhs);
        case "gt":
            return number(lhs) > number(rhs);
        case "ge":
            return number(lhs) >= number(rhs);
        default:
            fail("nx-ir-operator", `Unknown binary operator '${String(operator)}'.`, context, nodeIndex);
    }
}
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
 * A `text` node: the canonical text form of a primitive value, by the static type the node names.
 *
 * For every type but `float32` that form is what `String()` prints for the carried value, which
 * is the ECMAScript number-to-string conversion the form is defined as. An integer outside the
 * safe range never reaches it: the runtime refuses one where it reads it.
 */
function primitiveText(context, nodeIndex, value, type) {
    const refuse = () => fail("nx-ir-operator", `A text conversion from '${type}' cannot render ${describeValue(value)}.`, context, nodeIndex);
    switch (type) {
        case "boolean":
            return typeof value === "boolean" ? String(value) : refuse();
        case "float32":
            return typeof value === "number" ? float32Text(value) : refuse();
        case "float64":
            return typeof value === "number" ? String(value) : refuse();
        case "int":
        case "int32":
        case "int64":
            return typeof value === "number" ? String(value) : refuse();
        default:
            return fail("nx-ir-operator", `A text conversion names '${type}', which has no text form.`, context, nodeIndex);
    }
}
function describeValue(value) {
    return Array.isArray(value) ? "a list" : `a ${typeof value}`;
}
function checkedNumber(context, nodeIndex, value, operation) {
    if (typeof value !== "number") {
        fail("nx-ir-number", `Operator '${operation}' requires JavaScript-safe numeric values.`, context, nodeIndex);
    }
    return value;
}
function checkedInteger(context, nodeIndex, value, operation) {
    if (!Number.isInteger(value)) {
        fail("nx-ir-number", `Operator '${operation}' requires integer operands for integer results.`, context, nodeIndex);
    }
    return value;
}
function normalizeSignedZero(value) {
    return Object.is(value, -0) ? 0 : value;
}
/** A condition or a logical operand, which the checker typed as a boolean. */
function requireBoolean(context, nodeIndex, value, what) {
    if (typeof value !== "boolean") {
        fail("nx-ir-type", `Expected a boolean for '${what}', got ${describeValue(value)}.`, context, nodeIndex);
    }
    return value;
}
/** The empty value: the empty sequence, which is also the absent value. */
function isEmptyValue(value) {
    return Array.isArray(value) && value.length === 0;
}
/**
 * The item an optional value holds, or `undefined` when it is empty. A `?` value that holds an
 * item is the item itself; a one-element sequence reaching an optional receiver — a `for` over an
 * optional, before any typed site normalized it — is read as that element.
 */
function optionalItem(value) {
    if (Array.isArray(value) && value.length <= 1) {
        return value[0];
    }
    return value;
}
/**
 * Whether a match arm's pattern matches the scrutinee. The `{}` pattern — the empty value —
 * matches exactly the empty value; a record pattern matches by `$type`; anything else by the
 * language's equality, which is the one of the three that walks the values and so the one the
 * pattern's node pays for.
 */
function patternMatches(value, pattern, context, nodeIndex) {
    if (isEmptyValue(pattern) || isEmptyValue(value)) {
        return isEmptyValue(pattern) && isEmptyValue(value);
    }
    if (isObject(value) && isObject(pattern) && typeof pattern.$type === "string") {
        return value.$type === pattern.$type;
    }
    return valuesEqual(value, pattern, budgeted(context), nodeIndex);
}
function isFunctionReference(value) {
    return value instanceof FunctionReferenceValue;
}
function requireObject(value, path) {
    if (!isObject(value)) {
        fail("nx-ir-boundary-type", `Expected ${path} to be an object.`);
    }
    return value;
}
function isObject(value) {
    return typeof value === "object" && value !== null && !Array.isArray(value);
}
/**
 * Raises a runtime diagnostic. With a context, the diagnostic names the declaration the node
 * belongs to, and its span when the artifact carries a debug section.
 */
function fail(code, message, context, nodeIndex) {
    throw new NxIrRuntimeError([diagnostic(code, message, context, nodeIndex)]);
}
/** Raises an `nx-ir-resource-limit` diagnostic that carries the limit reached. */
function failLimit(limit, message, context, nodeIndex) {
    throw new NxIrRuntimeError([{ ...diagnostic("nx-ir-resource-limit", message, context, nodeIndex), limit }]);
}
function diagnostic(code, message, context, nodeIndex) {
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
/** Synthetic math bodies name their operation but use the first available authored call span. */
function mathCallOrigin(error, context, nodeIndex) {
    if (!(error instanceof NxIrRuntimeError) || !error.diagnostics.some(item => item.code.startsWith("nx-math-") && item.source === undefined))
        return error;
    const source = diagnostic("", "", context, nodeIndex).source;
    if (source === undefined)
        return error;
    return new NxIrRuntimeError(error.diagnostics.map(item => item.code.startsWith("nx-math-") && item.source === undefined ? { ...item, source } : item));
}
