/**
 * Derived results a session keeps across calls, checked by revision: the store of Rust's `kept.rs`.
 *
 * <para>Within one call a derived result is reused while every value it read has the same token
 * (`environment.ts`). A session keeps the results its computations evaluated beyond the call: each
 * *variant* of a kept result records its direct inputs in the order it read them, the revision at
 * which its value last changed and the revision at which it was last found valid. A root read holds
 * while the root value has not changed since then and every kept result that supplied it holds; an
 * edge to another kept result is checked by validating that result first, evaluating it again when
 * it is not valid, and comparing the revision at which it last changed. A result evaluated again to
 * the same value as a host would see it written keeps its old revision, so nothing that used it is
 * evaluated or run again.</para>
 *
 * <para>This module is the store and its reverse indexes. Validating a variant, checking an edge
 * and keeping a result evaluate, so they are the engine's (`engine.ts`).</para>
 */

import type { DerivedSource, KeptInput } from "../environment.js";
import type { NxCanonicalValue } from "../host.js";
import type { CompRef } from "./journal.js";
import type { ScopeRef } from "./live.js";

declare const METERED: boolean | undefined;
const metered: boolean = typeof METERED === "undefined" ? true : METERED;

/** Which variant of a kept result: a number no other variant of the session has had. */
export type VariantId = number;

/**
 * What depends on a kept result or on a root value: a computation of the live tree, as its
 * reference, or a variant, as {@link variantUser} writes it.
 */
export type User = number;

/** The user that is variant `id`: a negative number, which no computation's reference is. */
export function variantUser(id: VariantId): User {
  return -1 - id;
}

/** The user that is the computation `at`. */
export function computationUser(at: CompRef): User {
  return at;
}

/** One variant of a kept result. A variant is replaced whole, never changed. */
export interface Variant {
  /** What identifies the result in a call's own reuse, and how to evaluate it again. */
  readonly key: unknown;
  readonly source: DerivedSource;
  readonly value: NxCanonicalValue;
  /** The revision at which the value last changed. */
  readonly changed: number;
  /** The revision at which the variant was last found valid. */
  readonly verified: number;
  readonly inputs: readonly KeptInput[];
  /**
   * The scope whose computation made the value, when the value holds a fragment or a handler made
   * on the way: either belongs to that scope, so the result is that scope's alone.
   */
  readonly scope: ScopeRef | undefined;
}

/** Whether a variant holds at a place. */
export type Validity =
  | "valid"
  /** Something it read changed: evaluating it again at the place gives its replacement. */
  | "stale"
  /** It was kept for another place: a read is supplied otherwise here, or an override gives another value. */
  | "other";

/** The variants an input holds an edge to. */
function edgesOf(input: KeptInput): readonly VariantId[] {
  switch (input.kind) {
    case "root":
      return input.edges;
    case "edge":
      return [input.id];
    default:
      return [];
  }
}

/** The environment values an input is indexed under. */
function keysOf(input: KeptInput): readonly string[] {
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

/**
 * What a module reads of the kept results: the store of a live tree as it stands, which the tree
 * may share with the last flushed one. Nothing here writes; the store to write is
 * `Live.keptMut()`'s, which copies a shared one first.
 */
export interface KeptView {
  /** The revision of the environment the store stands at. */
  readonly revision: number;
  /** The revision at which the root value `key` last changed. */
  rootRevision(key: string): number;
  variant(id: VariantId): Variant | undefined;
  /** The variants of the kept result `key`, in the order they were kept. */
  variantsOf(key: unknown): readonly VariantId[];
  /** Whether a sweep has anything to look at. */
  readonly swept: boolean;
  /** The root keys the variant `id` reads, itself or through the results it used. */
  leaves(id: VariantId): Set<string>;
}

/** The session's kept results, its revision counter and its reverse indexes. */
export class KeptStore implements KeptView {
  revision = 0;
  #next: VariantId = 0;
  /** The revision at which each root value last changed: set, changed or cleared. */
  readonly #roots: Map<string, number>;
  readonly #variants: Map<VariantId, Variant>;
  /** The variants of each kept result, in the order they were kept. */
  readonly #byDerived: Map<unknown, VariantId[]>;
  /** For each variant, the computations and variants whose records hold an edge to it. */
  readonly #users: Map<VariantId, Set<User>>;
  /**
   * For each environment value, the computations and variants with a root read of it, an
   * override-supplied read whose lookup read it, or a read beneath a call's own overrides.
   */
  readonly #readers: Map<string, Set<User>>;
  /** The variants that were kept or lost a user since the last sweep: the only ones a sweep can find unused. */
  readonly #orphans: Set<VariantId>;

  /** A new store, or a copy of `from` that shares nothing with it that either writes. */
  constructor(from?: KeptStore) {
    const sets = <K>(held: Map<K, Set<User>>): Map<K, Set<User>> => {
      const out = new Map<K, Set<User>>();
      for (const [key, users] of held) {
        out.set(key, new Set(users));
      }
      return out;
    };
    if (from === undefined) {
      this.#roots = new Map();
      this.#variants = new Map();
      this.#byDerived = new Map();
      this.#users = new Map();
      this.#readers = new Map();
      this.#orphans = new Set();
      return;
    }
    this.revision = from.revision;
    this.#next = from.#next;
    this.#roots = new Map(from.#roots);
    this.#variants = new Map(from.#variants);
    this.#byDerived = new Map();
    for (const [key, ids] of from.#byDerived) {
      this.#byDerived.set(key, ids.slice());
    }
    this.#users = sets(from.#users);
    this.#readers = sets(from.#readers);
    this.#orphans = new Set(from.#orphans);
  }

  /** The revision at which the root value of `key` last changed. */
  rootRevision(key: string): number {
    return this.#roots.get(key) ?? 0;
  }

  variant(id: VariantId): Variant | undefined {
    return this.#variants.get(id);
  }

  /** The variants of the kept result `key`, in the order they were kept. */
  variantsOf(key: unknown): readonly VariantId[] {
    return this.#byDerived.get(key) ?? [];
  }

  /** Whether a sweep has anything to look at. */
  get swept(): boolean {
    return this.#orphans.size === 0;
  }

  /**
   * Starts a new revision in which the root values of `keys` changed. The variants the indexes
   * reach from them, transitively, are possibly stale. Everything else that was valid at the
   * revision before is valid at the new one, since nothing it read changed.
   */
  changeRoots(keys: ReadonlySet<string>): void {
    const previous = this.revision;
    this.revision += 1;
    for (const key of keys) {
      this.#roots.set(key, this.revision);
    }
    const stale = new Set<VariantId>();
    const queue: User[] = [];
    for (const key of keys) {
      queue.push(...(this.#readers.get(key) ?? []));
    }
    for (let user = queue.pop(); user !== undefined; user = queue.pop()) {
      // A session marks the computations that read these values by their records.
      if (user >= 0) {
        continue;
      }
      const id = -1 - user;
      if (!stale.has(id)) {
        stale.add(id);
        queue.push(...(this.#users.get(id) ?? []));
      }
    }
    for (const [id, variant] of this.#variants) {
      if (variant.verified === previous && !stale.has(id)) {
        this.#variants.set(id, { ...variant, verified: this.revision });
      }
    }
  }

  /** Records that `user` holds `inputs`, in the reverse indexes. */
  link(user: User, inputs: readonly KeptInput[]): void {
    const add = <K>(index: Map<K, Set<User>>, key: K): void => {
      let users = index.get(key);
      if (users === undefined) {
        users = new Set();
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
  unlink(user: User, inputs: readonly KeptInput[]): void {
    for (const input of inputs) {
      for (const edge of edgesOf(input)) {
        const users = this.#users.get(edge);
        if (users !== undefined) {
          users.delete(user);
          if (users.size === 0) {
            this.#users.delete(edge);
            this.#orphans.add(edge);
          }
        }
      }
      for (const key of keysOf(input)) {
        const readers = this.#readers.get(key);
        if (readers !== undefined) {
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
  sweep(): void {
    while (this.#orphans.size > 0) {
      // In any order: what is left when no orphan remains is the same.
      const id = this.#orphans.values().next().value as VariantId;
      this.#orphans.delete(id);
      if (this.#users.has(id)) {
        continue;
      }
      const variant = this.#variants.get(id);
      if (variant === undefined) {
        continue;
      }
      this.#variants.delete(id);
      const ids = this.#byDerived.get(variant.key);
      if (ids !== undefined) {
        const kept = ids.filter((held) => held !== id);
        if (kept.length === 0) {
          this.#byDerived.delete(variant.key);
        } else {
          this.#byDerived.set(variant.key, kept);
        }
      }
      // What only this variant used becomes an orphan in turn.
      this.unlink(variantUser(id), variant.inputs);
    }
  }

  /** Marks variant `id` as found valid at revision `verified`. */
  verify(id: VariantId, verified: number): void {
    const variant = this.#variants.get(id);
    if (variant !== undefined && variant.verified !== verified) {
      this.#variants.set(id, { ...variant, verified });
    }
  }

  /**
   * Puts the result just evaluated in place of the stale variant `id`: its inputs and its scope,
   * found valid now, and its value unless `same`, in which case the revision at which it last
   * changed stays and nothing that used it is evaluated or run again.
   */
  replace(id: VariantId, value: NxCanonicalValue, same: boolean, inputs: readonly KeptInput[], scope: ScopeRef | undefined): void {
    const variant = this.#variants.get(id);
    const user = variantUser(id);
    if (variant !== undefined) {
      this.unlink(user, variant.inputs);
    }
    this.link(user, inputs);
    if (variant !== undefined) {
      this.#variants.set(id, {
        key: variant.key,
        source: variant.source,
        value: same ? variant.value : value,
        changed: same ? variant.changed : this.revision,
        verified: this.revision,
        inputs,
        scope,
      });
    }
  }

  /** Keeps a new variant of the result `key`, and returns it. Its use's record has not been linked yet. */
  add(key: unknown, source: DerivedSource, value: NxCanonicalValue, inputs: readonly KeptInput[], scope: ScopeRef | undefined): VariantId {
    const id = this.#next;
    this.#next += 1;
    this.link(variantUser(id), inputs);
    this.#variants.set(id, { key, source, value, changed: this.revision, verified: this.revision, inputs, scope });
    const ids = this.#byDerived.get(key);
    if (ids === undefined) {
      this.#byDerived.set(key, [id]);
    } else {
      ids.push(id);
    }
    this.#orphans.add(id);
    return id;
  }

  /** The values variant `id` read at any depth, through its edges included. */
  leaves(id: VariantId, into: Set<string> = new Set(), seen: Set<VariantId> = new Set()): Set<string> {
    if (seen.has(id)) {
      return into;
    }
    seen.add(id);
    const variant = this.#variants.get(id);
    if (variant === undefined) {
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
  static readonly internals = metered
    ? {
      dump(store: KeptStore): unknown {
        const sorted = (users: Iterable<User>): User[] => [...users].sort((left, right) => left - right);
        const ids = [...store.#variants.keys()].sort((left, right) => left - right);
        return {
          revision: store.revision,
          next: store.#next,
          roots: [...store.#roots].sort(([left], [right]) => (left < right ? -1 : left > right ? 1 : 0)),
          variants: ids.map((id) => {
            const variant = store.#variants.get(id)!;
            return { id, changed: variant.changed, verified: variant.verified, inputs: variant.inputs.map(dumpInput), scoped: variant.scope !== undefined };
          }),
          users: [...store.#users].map(([id, users]) => [id, sorted(users)]).sort(([left], [right]) => (left as number) - (right as number)),
          readers: [...store.#readers].map(([key, users]) => [key, sorted(users)]).sort(([left], [right]) => (left! < right! ? -1 : left! > right! ? 1 : 0)),
          orphans: sorted(store.#orphans),
        };
      },
    }
    : undefined;
}

/** One direct input as plain data: its kind, and what it names. */
export function dumpInput(input: KeptInput): unknown {
  switch (input.kind) {
    case "root":
      return { kind: input.kind, key: input.key, edges: input.edges.slice() };
    case "edge":
      return { kind: input.kind, id: input.id };
    case "override":
      return { kind: input.kind, key: input.key, lookup: input.lookup.slice() };
    case "unchecked":
      return { kind: input.kind, key: input.key };
    case "around":
    case "place":
      return { kind: input.kind };
  }
}
