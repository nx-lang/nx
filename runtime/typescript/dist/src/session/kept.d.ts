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
/** Which variant of a kept result: a number no other variant of the session has had. */
export type VariantId = number;
/**
 * What depends on a kept result or on a root value: a computation of the live tree, as its
 * reference, or a variant, as {@link variantUser} writes it.
 */
export type User = number;
/** The user that is variant `id`: a negative number, which no computation's reference is. */
export declare function variantUser(id: VariantId): User;
/** The user that is the computation `at`. */
export declare function computationUser(at: CompRef): User;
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
export type Validity = "valid"
/** Something it read changed: evaluating it again at the place gives its replacement. */
 | "stale"
/** It was kept for another place: a read is supplied otherwise here, or an override gives another value. */
 | "other";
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
export declare class KeptStore implements KeptView {
    #private;
    revision: number;
    /** A new store, or a copy of `from` that shares nothing with it that either writes. */
    constructor(from?: KeptStore);
    /** The revision at which the root value of `key` last changed. */
    rootRevision(key: string): number;
    variant(id: VariantId): Variant | undefined;
    /** The variants of the kept result `key`, in the order they were kept. */
    variantsOf(key: unknown): readonly VariantId[];
    /** Whether a sweep has anything to look at. */
    get swept(): boolean;
    /**
     * Starts a new revision in which the root values of `keys` changed. The variants the indexes
     * reach from them, transitively, are possibly stale. Everything else that was valid at the
     * revision before is valid at the new one, since nothing it read changed.
     */
    changeRoots(keys: ReadonlySet<string>): void;
    /** Records that `user` holds `inputs`, in the reverse indexes. */
    link(user: User, inputs: readonly KeptInput[]): void;
    /** Takes `user`'s `inputs` out of the reverse indexes. */
    unlink(user: User, inputs: readonly KeptInput[]): void;
    /**
     * Drops every variant no computation's record and no other variant's record holds an edge to,
     * and in turn what only those held. Done when a call ends, starting from the variants kept or
     * left without a user since the last sweep, so it costs what changed.
     */
    sweep(): void;
    /** Marks variant `id` as found valid at revision `verified`. */
    verify(id: VariantId, verified: number): void;
    /**
     * Puts the result just evaluated in place of the stale variant `id`: its inputs and its scope,
     * found valid now, and its value unless `same`, in which case the revision at which it last
     * changed stays and nothing that used it is evaluated or run again.
     */
    replace(id: VariantId, value: NxCanonicalValue, same: boolean, inputs: readonly KeptInput[], scope: ScopeRef | undefined): void;
    /** Keeps a new variant of the result `key`, and returns it. Its use's record has not been linked yet. */
    add(key: unknown, source: DerivedSource, value: NxCanonicalValue, inputs: readonly KeptInput[], scope: ScopeRef | undefined): VariantId;
    /** The values variant `id` read at any depth, through its edges included. */
    leaves(id: VariantId, into?: Set<string>, seen?: Set<VariantId>): Set<string>;
    /** @internal The store as plain data, in the metered build: the revisions, each variant with its inputs, and the reverse indexes. */
    static readonly internals: {
        dump(store: KeptStore): unknown;
    } | undefined;
}
/** One direct input as plain data: its kind, and what it names. */
export declare function dumpInput(input: KeptInput): unknown;
