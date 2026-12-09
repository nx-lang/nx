/**
 * Linking: resolves the modules a prepared entry names, checks versions and referenced
 * declarations, and indexes the program's nominal shapes.
 */

import { NX_PRELUDE_IMAGE_BASE64 } from "./prelude-image.js";
import { NxOriginSite } from "./limits.js";
import {
  NxIrDiagnostic, NxIrReference, NxIrRuntimeError, NxPreparedModule, NxResult, PreparedDeclaration, PreparedField,
  diagnostic, fail, nodeKinds, tryPrepareNxIrModule,
} from "./image.js";

/** The reserved identity of the NX prelude, the module every NX module sees without an import. */
export const NX_PRELUDE_MODULE_IDENTITY = "@nx/prelude.nx";

/** A prepared module inside one linked program, with its module table resolved. */
export interface LinkedModule {
  readonly module: NxPreparedModule;
  /** Slot `0` is the module itself. */
  readonly slots: readonly LinkedModule[];
}

/**
 * One record or union case of a single module, before any program links it.
 *
 * <para>This is what preparation indexes, so a module the size of a control catalog is walked once
 * however many programs link against it. Its `bases` are still the references the artifact carries,
 * `(slot, name)`; only a link knows which module a slot reaches, so only a link can turn them into
 * the declaration keys a `NominalShape` holds.</para>
 */
export interface NominalShapeSkeleton {
  /** The `$type` a value of this shape carries: a record's name, or `Union.case`. */
  readonly discriminator: string;
  /** The declaring declaration's own name, which is the record's or the union's. */
  readonly declarationName: string;
  readonly fields: readonly PreparedField[];
  readonly bases: readonly NxIrReference[];
  readonly isAbstract: boolean;
}

/**
 * One record or union case as it appears on the wire, in one linked program.
 *
 * `bases` holds declaration keys, `identity::name`, rather than names because that is the only
 * identity that survives separate modules: two records named `Card` are two types, and only the key
 * says which one a base-typed site meant.
 */
export interface NominalShape {
  /** The `$type` a value of this shape carries: a record's name, or `Union.case`. */
  readonly discriminator: string;
  readonly declaration: string;
  readonly fields: readonly PreparedField[];
  readonly bases: readonly string[];
  readonly isAbstract: boolean;
  /** Where the fields' types and defaults are read. */
  readonly linked: LinkedModule;
}

export interface NxPreparedProgram {
  readonly entry: LinkedModule;
  readonly modulesByIdentity: ReadonlyMap<string, LinkedModule>;
  readonly functionEntrypoints: ReadonlyMap<string, PreparedDeclaration>;
  readonly componentEntrypoints: ReadonlyMap<string, PreparedDeclaration>;
  /**
   * The constructible shapes of every linked module that a value's `$type` names. This answers
   * more than one shape when two modules each declare a record of one name; the caller decides
   * what to do about that rather than being handed a guess.
   *
   * <para>Resolved on the question rather than indexed at link time: a linked module already has
   * its own shapes indexed, so this reads one map per module instead of walking every declaration
   * of every module on every link.</para>
   */
  readonly nominalShapesFor: (discriminator: string) => readonly NominalShape[];
}

export interface NxLinkOptions {
  /** Supplies the prepared module of an identity the entry's module table names. */
  readonly resolve: (identity: string) => NxPreparedModule | undefined;
  /**
   * Whether to link a module whose version differs from the one the entry recorded, as long as
   * every declaration the entry references is present. Off by default.
   */
  readonly allowVersionMismatch?: boolean;
}

/**
 * Resolves a record's construction site to its declaration in the linked program. Returns undefined
 * for untyped elements, missing debug metadata, or expressions that do not directly construct a type.
 * Call-site ancestry is deliberately ignored: callers do not determine nominal type identity.
 */
export function declarationAtOrigin(program: NxPreparedProgram, origin: NxOriginSite): PreparedDeclaration | undefined {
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
      return linked.slots[entry[1]!]!.module.declarationsByName.get(image.string(entry[2]!));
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
let preparedPrelude: NxPreparedModule | undefined;

function builtInPrelude(): NxResult<NxPreparedModule> {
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
function tryDecodeBase64(encoded: string): NxResult<Uint8Array> {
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

export function linkNxIrProgram(entry: NxPreparedModule, options: NxLinkOptions): NxPreparedProgram {
  const result = tryLinkNxIrProgram(entry, options);
  if (!result.ok) {
    throw new NxIrRuntimeError(result.diagnostics);
  }
  return result.value;
}

export function tryLinkNxIrProgram(entry: NxPreparedModule, options: NxLinkOptions): NxResult<NxPreparedProgram> {
  const diagnostics: NxIrDiagnostic[] = [];
  const modulesByIdentity = new Map<string, LinkedModule>();
  // The prelude is the one module no host has to supply: the host's resolver is asked first, and
  // the built-in image answers for the prelude's identity when the host does not. This wraps the
  // resolver rather than seeding a slot, so it answers at any depth of the link, including for a
  // module the host did supply.
  const resolve = (identity: string): NxPreparedModule | undefined => {
    const supplied = options.resolve(identity);
    if (supplied !== undefined || identity !== NX_PRELUDE_MODULE_IDENTITY) {
      return supplied;
    }
    const prelude = builtInPrelude();
    if (prelude.ok) {
      return prelude.value;
    }
    diagnostics.push(
      diagnostic(
        "nx-ir-prelude-image",
        `The built-in prelude could not be prepared: ${prelude.diagnostics
          .map((reported) => reported.message)
          .join(" ")}`,
      ),
    );
    return undefined;
  };

  const link = (module: NxPreparedModule): LinkedModule => {
    const existing = modulesByIdentity.get(module.identity);
    if (existing !== undefined) {
      return existing;
    }
    const slots: LinkedModule[] = [];
    const linked: LinkedModule = { module, slots };
    // Registered before its slots resolve, so a module that names itself through another
    // module's table links to one object rather than recursing.
    modulesByIdentity.set(module.identity, linked);
    slots.push(linked);
    module.artifact.modules.slice(1).forEach((entryTable, offset) => {
      const slot = offset + 1;
      const resolved = resolve(entryTable.identity);
      if (resolved === undefined) {
        diagnostics.push(
          diagnostic(
            "nx-ir-link-missing-module",
            `Module '${module.identity}' links against '${entryTable.identity}', which the resolver did not supply.`,
          ),
        );
        slots.push(linked);
        return;
      }
      if (resolved.identity !== entryTable.identity) {
        diagnostics.push(
          diagnostic(
            "nx-ir-link-identity",
            `The resolver answered '${entryTable.identity}' with a module whose identity is '${resolved.identity}'.`,
          ),
        );
      }
      if (resolved.version !== entryTable.version && options.allowVersionMismatch !== true) {
        diagnostics.push(
          diagnostic(
            "nx-ir-link-version",
            `Module '${module.identity}' was compiled against '${entryTable.identity}' version '${entryTable.version}', but the resolved module is version '${resolved.version}'.`,
          ),
        );
      }
      for (const name of module.externalReferences.get(slot) ?? []) {
        if (!resolved.declarationsByName.has(name)) {
          diagnostics.push(
            diagnostic(
              "nx-ir-link-missing-declaration",
              `Module '${module.identity}' references '${name}' in '${entryTable.identity}', which does not declare it.`,
            ),
          );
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
function nominalShapesFor(
  modulesByIdentity: ReadonlyMap<string, LinkedModule>,
  discriminator: string,
): readonly NominalShape[] {
  const shapes: NominalShape[] = [];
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
export function prepareNxIrProgram(input: Uint8Array | ArrayBuffer): NxPreparedProgram {
  const result = tryPrepareNxIrProgram(input);
  if (!result.ok) {
    throw new NxIrRuntimeError(result.diagnostics);
  }
  return result.value;
}

export function tryPrepareNxIrProgram(input: Uint8Array | ArrayBuffer): NxResult<NxPreparedProgram> {
  const prepared = tryPrepareNxIrModule(input);
  if (!prepared.ok) {
    return prepared;
  }
  return tryLinkNxIrProgram(prepared.value, { resolve: () => undefined });
}

/** The key that identifies one declaration across a program: its module's identity and its name. */
export function declarationKey(linked: LinkedModule, reference: NxIrReference): string {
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
export function programOf(program: NxPreparedProgram | NxPreparedModule): NxPreparedProgram {
  if ("entry" in program) {
    return program;
  }
  if (program.artifact.modules.length > 1) {
    fail(
      "nx-ir-unlinked",
      `Module '${program.identity}' names ${program.artifact.modules.length - 1} other module(s) in its table and must be linked with linkNxIrProgram before it is evaluated.`,
    );
  }
  return linkNxIrProgram(program, { resolve: () => undefined });
}
