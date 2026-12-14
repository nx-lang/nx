/**
 * Linking: resolves the modules a prepared entry names, checks versions and referenced
 * declarations, and indexes the program's nominal shapes.
 */
import { ImageModule, Names } from "./construct.js";
import { checkLinkedTemplates } from "./templates.js";
import { NX_PRELUDE_IMAGE_BASE64 } from "./prelude-image.js";
import { NxIrRuntimeError, diagnostic, fail, nodeKinds, tryPrepareNxIrModule, } from "./image.js";
/** The reserved identity of the NX prelude, the module every NX module sees without an import. */
export const NX_PRELUDE_MODULE_IDENTITY = "@nx/prelude.nx";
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
    checkTemplates(modulesByIdentity.values(), diagnostics);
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
 * Checks what each module's templates assume about the declarations of the modules it links.
 *
 * <para>A template holds field references into a linked declaration, the constness of its union
 * cases, literals as its fields' values, its content field, its defaults and its emits, as they
 * were when the module was compiled. Under `allowVersionMismatch` the module linked can be another
 * revision, so the assumptions are checked against the declarations linked here. A module none of
 * whose templates holds a node of a linked declaration is not read at all, and neither is one that
 * passed these checks before against the same modules. Every alias mark is confirmed from the
 * declared types the images hold, so a module with one is read even when it links nothing.</para>
 */
/**
 * For each module whose templates passed the link checks: the modules the checks read, in slot
 * order, each module it links followed by the modules that one links. They are held weakly, so a
 * module does not keep a library it was once linked with.
 */
const checkedTemplates = new WeakMap();
function checkTemplates(modules, diagnostics) {
    let names;
    let read;
    const images = new Map();
    const linkedOf = new Map();
    const imageOf = (linked) => {
        let image = images.get(linked);
        if (image === undefined) {
            names ??= new Names();
            image = new ImageModule(linked.module.artifact, names);
            images.set(linked, image);
            linkedOf.set(image, linked);
        }
        return image;
    };
    for (const linked of modules) {
        const section = linked.module.artifact.templatesSection;
        if (section === undefined || (section.linked.length === 0 && section.aliased.length === 0)) {
            continue;
        }
        // The checks read the modules this one links and the modules those link, and nothing else, so
        // a module that passed against the same ones passes again.
        read = [];
        for (let slot = 1; slot < linked.slots.length; slot += 1) {
            const library = linked.slots[slot];
            read.push(library);
            for (let inner = 1; inner < library.slots.length; inner += 1) {
                read.push(library.slots[inner]);
            }
        }
        const passed = checkedTemplates.get(linked.module);
        if (passed !== undefined &&
            passed.length === read.length &&
            passed.every((module, index) => module.deref() === read[index].module)) {
            continue;
        }
        const error = checkLinkedTemplates(imageOf(linked), (from, slot) => {
            const target = linkedOf.get(from)?.slots[slot];
            return target === undefined ? undefined : imageOf(target);
        });
        if (error !== undefined) {
            const declaration = error.declaration === undefined ? "" : ` about '${error.declaration}'`;
            diagnostics.push(diagnostic("nx-ir-templates-link", `Module '${linked.module.identity}' was compiled against other declarations than the ones it is linked with. What a template assumes${declaration} does not hold: ${error.message}.`));
        }
        else {
            checkedTemplates.set(linked.module, read.map((library) => new WeakRef(library.module)));
        }
    }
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
export function programOf(program) {
    if ("entry" in program) {
        return program;
    }
    if (program.artifact.modules.length > 1) {
        fail("nx-ir-unlinked", `Module '${program.identity}' names ${program.artifact.modules.length - 1} other module(s) in its table and must be linked with linkNxIrProgram before it is evaluated.`);
    }
    return linkNxIrProgram(program, { resolve: () => undefined });
}
