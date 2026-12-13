# Comparing the Codex and Fable reviews of D10

The two reviews being compared:

- **Fable 5.2**, in `review.md`. It ran three rounds on D10, each followed by fixes:
  - RF35–RF48, on the element-only text (`e1eae2e`);
  - RF49–RF54, on the general text (`6b7d292`);
  - a verification round that opened RF55–RF57.
- **Codex** (`gpt-6.3-astra`, high effort), in `review-codex.md`. It made one 9-minute pass over
  the text after all of those fixes (`016ec6e`) and did not read `review.md`.

Each Codex finding was checked by hand against both runtimes at `7818951`, which differs from
`016ec6e` only by `review-codex.md`. Where it was cheap, a probe confirmed the finding. The probes
were small scripts over the metered TypeScript session's `$session.dump` and a compile of a small
NX program. No probe was kept, and the spec was not changed.

## The ten Codex findings

| # | Codex finding (its severity) | Verdict | Severity judged | Evidence |
| --- | --- | --- | --- | --- |
| 1 | A held construction can have `listed = true` (High) | **Valid, new.** It also refutes a claim in Fable's verification of RF49 | Medium–High | Probe: in `environment-placed-handlers` `Framed`, the held `Box` slot has `held.listed = true`, because it is normalized at `Panel.children: object+` (`items_of`, `place.rs:708-720`; `itemsOf`, `place.ts:548-562`). D10's position table says "false, since it holds one construction", and RF49's verification says "false for every held construction". The spec's SHALL (line 172: "the `listed` flag of that held position") is right, so the error is in the design table, and also in the shared empty held record, which would lose the flag |
| 2 | Declaration-wide prop-entry sums cannot be exact (High) | **Valid, new.** The flaw came from the fix of RF57 (2) | Low–Medium | Probe: `Badge` under `Shown` has aliases `[cell, none]`, so it has one entry. Under `Spread` it is evaluated whole, has no alias and has two entries. D10 says aliases take no number, and also stores "the prop entries of every level" per declaration. Level 0's aliases depend on the site. The error matters only at the bounds (`0x10000` cells, `0xFF` levels), which only a test-only lowered bound reaches. Counting all declared props as an upper bound would settle it |
| 3 | The fixed group computation is missing from the prop-entry model (High) | **Valid, new** | Medium | `PropHoles.fixed` is evaluated as one uncharged plain computation at index `holes.len()` that records reads (`place.rs:2086-2100`; TypeScript `computations = holes + (fixed ? 1 : 0)`, `place.ts:1327`, `:1390` with `sites: []`). Probe: in `Forwarded`, `Wrap`'s plain computation 1 reads the cell for `n` and holds the `RowData`. D10 has static entries "with no computation" and charged prop runs, and neither covers this group. The bound sums also omit it. It is not High: the existing `Forwarded` script dispatches Next and then Picked, so the goldens of task 5.7 would catch a stale value |
| 4 | The TypeScript identity reporter keys reload paths by slot id (Medium) | **Valid, new.** It is a site next to RF48 and RF53 that neither names | Low–Medium | `session.ts:1472-1478` builds `new Map(found.map(held => [held.id, …]))`, and `enclosing` looks up `written.get(above)` by id. RF53 makes `reloadStates` list one entry per level, but those entries share one id, so later paths overwrite earlier ones. Task 5.8 does not name `session.ts`. The identity goldens would catch it, and it is test-only (metered) |
| 5 | D10 permits aliases on a stateful component end (Medium) | **Partially valid.** It is a wording slip | Low | "an alias of a nested level or of a component instance end may name it" is wrong as written: stateful components have no aliases (`lean.rs:289`, `lean.ts:203`). But the next sentence says the end "keeps its own prop cells and plain computations as today". The `Frame` scenario already requires that "the `step` prop run SHALL write the `Counter`'s prop cell" |
| 6 | TypeScript deferral is keyed by the physical slot (Medium) | **Valid, new** | Medium | In `runsToSame`, the guard `live.running === id` (`flush.ts:121`) would stop deferral between levels of one slot. That costs performance only, since a deferral charges what a run charges. `deferredSite` (`flush.ts:300-324`) switches on the slot's kind and indexes `entries[index - plain.length]`. A level index from `LEVEL` would therefore get a block's site (wrong meter attribution) or fall through to `internal(...)`. Neither name appears in D10 or the tasks |
| 7 | The stack exception does not cover TypeScript (Medium) | **Valid. It refines RF43** | Low–Medium | TypeScript validates `maxStackBytes` and ignores it (`session.ts:60`, `:271`). Native exhaustion becomes `nx-ir-resource-limit` with limit name `engine` (`evaluate.ts:402-411`, `:494-496`; `items.ts:681`). RF43's exception names only `maxStackBytes`, so read literally it does not cover the TypeScript outcome |
| 8 | The abstract-component scenario cannot be authored (Medium) | **Valid, new** for the main claim. The sub-claim is weak | Medium | Probe: `component <Shell /> = { <Missing /> }` with `Missing` abstract fails to compile with "Cannot instantiate abstract component" (`infer.rs:4176`), and codegen refuses it too (`builder.rs:3242`). Task 5.9's "unfolded goldens from source" cannot be made, so the scenario needs a hand-made IR fixture. The sub-claim, that a bodyless external target conflicts with "no own part", misreads the walk: an external construction is its own end row ("its template instance"), and is not a "bodyless component" target |
| 9 | The `LIST_SET` scenario names the wrong op for a value hole (Medium) | **Valid, new.** The wording came from the fix of RF55 | Medium | `changed` (`flush.rs:1384-1393`) writes list ops only when `len >= 2 && was >= 2`. Otherwise it writes `SET` of the whole field from `hole_value`. The scenario's leaf "in a hole as a prop" with one item gives `SET`, not `LIST_SET`. Its value is composed by the leaf's own `listed` (RF55 itself notes that `block_refs` flattens the new item), so the RF49 distinction is not shown. A list sink, or a sibling that keeps both lengths at 2 or more, is needed |
| 10 | The realized-item scenario conflates a leaf with a held fragment (Medium) | **Valid, new.** The wording came from the fix of RF45 | Low–Medium | `build_item` (`items.rs:708-735`) builds the function body as a block and `fill`s it. A construction there takes the leaf path (`place.rs:297-300`) and keeps its fragment. Yet the scenario says "the item's fragment, rebuilt from the outermost level". D10's own `Held.value` row says correctly that a leaf keeps its fragment, so the scenario contradicts D10 and would test the wrong path |

**Counts:**

| Verdict | Findings | Count |
| --- | --- | --- |
| Valid and new | 1, 2, 3, 4, 6, 8, 9, 10 | 8 |
| Valid and already covered by Fable | none in full; 7 refines RF43 | 1 |
| Partially valid | 5 | 1 |
| Invalid or false positive | none | 0 |

Severity: 4 of Codex's 10 ratings are about right (1, 6, 8, 9). Five are one notch high (2, 3, 4,
7 and 10, with 2 the furthest off) and one (5) is high for a wording slip. All three Highs are
real gaps, but only #1 is close to High.

**Where four of the findings come from.** Four findings fall on text that Fable's own fix loop
produced or vouched for:

- #2 is on the fix of RF57 (2);
- #9 is on the fix of RF55;
- #10 is on the fix of RF45;
- #1 contradicts RF49's verification.

RF55 to RF57 are marked "Fixed" and "self-checked by the fixer", and were not independently
verified, so Codex in effect did part of the verification round that was still owed.

## What Fable found that Codex did not see

Codex read the text after all the fixes, so the major Fable findings were no longer there to find:

- RF35: environment sources, watchers and `around` are per slot;
- RF36: the `around` of a body's fragment is empty;
- RF37: the fold rule was not decidable as stated, through cycles, the fallback and failing
  targets;
- RF49: one slot id stands for two positions;
- RF38 and RF46: the building order and the instance depth;
- RF51 and RF56: the encodings and the two index ranges.

Would Codex's method have caught them? Probably most of them. Codex's valid findings are of the
same kind: a D10 claim set against a mechanism that is keyed by slot or by kind.

- #4 and #6 are the "keyed by slot id" pattern of RF35 and RF56.
- #1 is a `listed`-per-position finding, one step past RF49.

Codex also checked decidability explicitly ("the declaration walk is finite and decidable"),
which suggests it would have raised RF37's cycle problem. RF36 depends on reading
`around_under`'s body test, and RF38 on noticing the event order. Both are within its reach, but
nothing in this one pass shows it. Fable's 57 findings across many rounds cover far more of the
design, including the copy and barrier model, gains, bounds, open questions and terms. A single
pass that saw only the final text is not a fair test of breadth.

## Style and precision

| | Codex | Fable |
| --- | --- | --- |
| Depth | One pass of 10 findings, each focused | Many rounds, 23 findings on D10 alone, with tables checking every job of a slot and every kind of end slot, plus answers to the open questions |
| Evidence | Ran the TypeScript session-script suite (131 tests) and in-memory probes. Two findings say "confirmed against the running engine" | Reading only ("nothing was run; every finding is from reading") |
| Line references | Accurate: every reference spot-checked here (Rust `lean`, `place`, `flush`, `items`, `engine`; TypeScript `place`, `flush`, `session`, `identity`; `infer.rs`, `builder.rs`; spec lines) points at the code described | Accurate and denser. Errors appear in conclusions rather than in references (RF49's "`listed` false for every held construction") |
| Actionability | Each finding has a concrete fix and the test to add. Several fixes are generic ("specify explicitly") | Fixes are precise down to field layouts and task numbers, and are then applied and re-verified |
| False positives | 0 of 10. One finding is a wording slip rated Medium, and one sub-claim is weak | Low within its verified rounds. Its later fixes introduced 3 of the defects Codex found |
| Calibration | Runs about one notch high (3 Highs, of which about 1 is High) | Conservative: most D10 findings are Low |
| Cost and time | 9 min wall time, single pass | About 10–15 min per round, several rounds, plus fix time |

## Bottom line

Codex earned its 9 minutes. It found eight valid new defects and one refinement, with no false
positives, in text that had already been through three Fable rounds and their fixes. Three of
them are on text Fable's own fixes introduced, and one overturns a claim Fable had verified. Its
references are accurate, and it ran probes, where Fable only reads. Its severities run about one
notch high, and it does not replace Fable's breadth or Fable's fix-and-verify loop.

Recommendation for this project's review loop:

- **Keep Fable as the primary reviewer and fixer.**
- **Add one independent Codex pass:**
  - after each fix round, and before a change is marked ready for implementation, as a cross-check
    of the fixes and of verification claims;
  - without access to `review.md`, so its view stays independent.
- **Feed its findings into Fable's next round** as new RF entries for triage. Re-rate severity
  there instead of accepting Codex's ratings.
- **Ask Codex to probe the running engines** where a claim is observable, as it did here. That is
  where it adds most over reading alone.
- **Do not use Codex as the only reviewer** of a first draft. One pass did not show the breadth
  that Fable's rounds had.
