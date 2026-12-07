## Context

A `Session` holds two copies of its state between calls: `now`, what it holds after its last call,
and `flushed`, what it held after its last successful flush. Each call runs the engine over a clone
of `now.live` and takes the result only if the whole call succeeds, so a failed or panicking call
leaves `now` as it was. A failed `flush` goes further and restores `flushed`, discarding every input
since (the `A failed call changes nothing` requirement).

`Live` keeps the large parts in shared structures so that a clone is cheap: slots, generations,
owners and realized items in `Pages<T>` (copy-on-write pages of 256 entries), and the stream tables
in one `Arc<Tables>`. Two of those choices cost more than they save:

- `Tables` is cloned by `now.live.clone()` at the start of every call and again by
  `flushed = now.clone()`, so its `Arc` is never unique. The first write in a call
  (`Arc::make_mut`) deep-copies the string, type, template, handler and token maps.
- The flags that drive a flush (`Slot::marked`, `Slot::below`, `Comp::mark`) are fields of the slot.
  Setting one copies the slot's page (and the slot's `Arc`). A flush then clears them, copying the
  page again in the call's copy, often for a slot whose computations all verify unchanged.

The engine already has a small undo log, `Undo` in `engine.rs`, for string counts and held handlers
inside one guarded item step (`items.rs:1002-1064`), which keeps the tables out of its snapshot and
undoes them from the log. The journal below extends that tested pattern to the whole call.

Measured on the fiddle (2026-12-06, valgrind callgrind and wall clock, Rust player under DrawnUI):
about 14 µs per warm event on every preset, 45 to 55 µs right after a draw. The table copy and
freeing is about a third of the warm cost, the slot pages copied for flags about 14%.

## Goals / Non-Goals

**Goals:**

- No call copies a stream, handler or token table. A call pays for the table entries it writes.
- A batch visits only the strings whose count reached zero, not the whole string table.
- Setting and clearing marks copies no page of the tree.
- Dispatch builds no map from the tables.
- Rollback behaves exactly as today for a failed call, a discarded call result, a panic and a
  failed flush.
- A counted test guards the first three, so a later change can't quietly bring the copies back.

**Non-Goals:**

- Re-evaluating whole lists for a one-item edit (8 to 10 ms on 10,000 items). That is the program's
  cost and is in `specs/future.md`.
- The cold-cache cost after a draw. Less work helps it somewhat, but caches are the host's.
- Time travel. The journal is shaped so a later tool could keep per-step records, but this change
  keeps one rollback point, as today.
- The other whole copies a call still makes. The counted test reports each, so the bench shows what
  is left, and task 5.5 records them in `specs/future.md`:
  - `self.caches.clone()` on every call (`mod.rs:372`) copies the engine's four cache maps
    (`streams`, `derived`, `props`, `captures`, `engine.rs:956-962`). Their size follows the program,
    not the session, so they do not break the goal above; lending them to the call instead of cloning
    is a small follow-up.
  - The kept-results store is copied whole by every keeping call (each flush, each `realize_item`):
    `call` holds a second `Arc` to it (`mod.rs:69`) and then calls `Arc::make_mut` (`mod.rs:84`), and
    `flushed` shares it too. It grows with the session. It is the largest copy left and the first
    follow-up; it needs its own design (the same journal, or a store split into pages).
  - The slot free list `free: Arc<Vec<Id>>` is copied whole by the first insert or remove of a call
    (`live.rs:659`, `live.rs:690`), and `items_free` by the first item held or let go
    (`live.rs:595-613`).
  - The node runs `runs: Arc<NodeRuns>` are copied by a call's first allocation and by `batch`
    (`place.rs:68`, `mod.rs:119`).
- Changing `Pages`.

## Decisions

### 0. `Tables` splits into `StreamTables` and `HandlerTable`

Today one `Tables` holds two different jobs. This change rewrites the struct anyway, so it splits
and renames it (owner's choice, 2026-12-06):

- **`StreamTables`**: what the value stream has taught the host, so later ops send a number: the
  strings with their counts and pins, the type map and its `type_keys`, the template map, and their
  counters. The name follows the specs' "stream tables" and HTTP/2's HPACK *dynamic table*, which
  an encoder and decoder keep in step the same way.
- **`HandlerTable`**: the handlers a host can call, by token: the `held` slab, the `tokens` map and
  their counters. It follows Cap'n Proto's export table: ids one side hands out for things the other
  side may call. The specs' "token table" becomes "handler table".

Both are owned by `Session` and write through the one `Journal`. Below, "the tables" means both.

### 1. Tables are owned by the session and journaled, not shared

`StreamTables` and `HandlerTable` move out of `Live` into `Session`, owned outright, beside a
`Journal`. Their fields become private. Lookups read plain maps, as today. Every write goes through a method that pushes one undo
record; the records the code needs are:

- **Insert** of a key into `strings`, `types` (with the push onto `type_keys`), `templates`,
  `tokens`, or a handle into `held`: undo removes it.
- **Remove** with the old entry: a string freed by the free step, a handler released
  (`flush.rs:1388`), a token retired (`flush.rs:1390`, `encode.rs:278`): undo puts it back.
- **Edit** of an entry with its old value: a string's `count` (`hold_strings`, `release_strings`,
  `encode.rs:175-198`), its `pinned` and `id` (`string_id`, `encode.rs:133-138`), a held handler's
  `token` (`encode.rs:276-279`).
- **Counter** with its old value: `next_string`, `next_token`, `next_handle`.
- **Reset**: `Engine::reset` (`flush.rs:1792-1801`) clears `strings`, `types`, `type_keys`,
  `templates` and `tokens`, zeroes `next_string` and `next_token`, and clears every held handler's
  token. One record moves the old maps and counters into the journal whole (`std::mem::take`, no
  copy) and leaves empty ones; undo moves them back, and the held handlers' tokens are restored from
  the old `tokens` map, which names the handle of each token. A reset costs its table once, as it
  does today, not twice.
- **Noted string**: the push onto the list of strings counted out to zero (decision 1a); undo pops.

`encode` takes the journaled tables, not the raw maps: `HashMap::retain` and `get_mut` on the
tables go away with the private fields.

**The guard and the commit point.** Each public call (`set_arguments`, `set_environment`,
`realize_item`, `release_item`, `dispatch`, `flush`, `reset`) opens a `TablesGuard` that holds
`&mut StreamTables`, `&mut HandlerTable`, `&mut Marks` (decision 2), `&mut Journal` and the journal
length to undo to. The engine borrows the tables
through the guard, and `batch()` takes the same guard after `engine.finish()`, so `encode`'s writes
and a batch refused on `max_batch_cells` or an unencodable value are covered. `Session::call` becomes
a function over the session's fields, so the guard's borrow of `tables` and `journal` is disjoint
from `now`. The call commits on the line that takes the tree, and only there:

- `set_arguments` commits only `if changed` (`mod.rs:405-408`), `realize_item` only `if new`
  (`mod.rs:497-500`), `release_item` only `if held` (`mod.rs:509-512`). In the other branch the
  call succeeded but its tree is discarded, so its table writes are undone with it.
- `dispatch` and `set_environment` commit when they take the tree; a dispatch whose handler failed
  drops the guard (it writes no table today, see the questions below).
- `flush` and `reset` commit after `batch()` has returned and before `self.flushed = self.now.clone()`,
  and then clear the journal.

Every guard, a flush's and a reset's included, opens at the journal's current length, the call
start: a call cannot know it will fail. A guard dropped without a commit undoes to the call start,
so a panic unwinding through the call, or through `batch()`, restores the tables to what they held
before the call, while `now` stays as it was, as today. When `flush` or `reset` returns an error,
`fail_flush` (`mod.rs:732-738`) then undoes the journal to `0`, the last successful flush, in the
same step that restores `now` from `flushed`, so the writes of the calls since that flush (a
`realize_item`'s string counts and held handlers) are undone with the tree they belong to. A panic
never undoes past the call start: the tree it leaves still holds those calls' content.

**`Session: Clone`.** `Session` derives `Clone` (`mod.rs:276-277`) and tests tap handlers in a
clone. The clone copies the tables and the journal whole: a clone is rare and must be able to undo
its own next failed flush.

The existing `Undo` records (string counts, held handlers, the next handle) fold into this journal.
The item guard keeps the tree snapshot it takes today and records the journal length instead of
`undo.len()`.

*Why not persistent maps (HAMTs)?* They make cheap snapshots, but every lookup is two to three times
slower and every insert allocates, so every event pays to make the rare failure cheap. The tables
are append-mostly interning maps: inserts are common, removes are only of handlers and strings, and
rollback is rare. A journal costs nothing on lookups and a push per write. Persistent maps win only
with many live snapshots, and the session keeps one rollback point.

*Why not copy the tables less often?* Any snapshot that holds the tables shares them, and a write
then copies them. Only taking the tables out of the snapshot removes the copy.

The risk of a journal is a write that skips it. Private fields close that at compile time: the only
way to change a table is a method that journals.

### 1a. Freed strings come from a list, not a scan

Today each batch scans the whole string table twice: `values().filter(…)` and `retain(…)`
(`encode.rs:568-576`). That is per flush and grows with the session. Instead, the method that counts
a string out notes it when its count reaches zero, and `string_id` notes a string it inserts with no
count and no pin. The free step visits only the noted strings, checks each again (a string that came
back within the batch is kept, as the spec asks), removes the ones still unheld through the
journaled remove, and sorts the freed ids as today, so the batch is byte-identical. The list is
cleared by the free step and journaled like any other write. The counted test counts string entries
visited by the free step as well as entries copied.

### 2. Marks live in journaled maps in the session, beside the tables

`Slot::marked`, `Slot::below` and `Comp::mark` leave the slots, and the marks leave `Live`
altogether (owner's decision, 2026-12-06, reversing the flag pages of the first fix round). The
session owns a `Marks` value beside the tables, with three maps that hold only what is marked now:

- `marked: HashSet<Id, IdHasher>`, the slots the next flush must visit;
- `below: HashSet<Id, IdHasher>`, the slots holding a marked slot below them;
- `comps: HashMap<CompRef, Mark, IdHasher>`, the mark of each marked computation.

`IdHasher` is a small multiplicative hasher in the crate for keys the session hands out (`Id`,
`CompRef`, tokens), no new dependency.

**Journaled like the tables.** Every write to the marks goes through the same `Journal` and the same
guards as the tables: setting a slot's mark, setting `below`, setting or raising a computation's mark,
and clearing each, every record with the old value. So the rules of decision 1 hold for marks:

- A failed or panicking call undoes to the call start, restoring the marks it set or cleared. A
  dispatch whose handler failed drops its guard and so drops the marks its writes set.
- A failed flush undoes to `0`, the last successful flush. The marks are then empty, which is right:
  the failure discards every input since, and those inputs are what set them.
- A successful flush leaves the maps empty and clears the journal.
- The item guard (`items.rs:1002-1064`) undoes the failed item's own mark changes from the journal,
  back to the length it recorded, instead of restoring them from its snapshot of `Live`.

Since the marks are not in `Live`, neither the per-call copy of `Live` nor the item guard's snapshot
(`items.rs:1009`) copies them, however many there are. That is the reason for the reversal: with the
marks in `Live`, a `set_environment` that marks every watcher of the root made every guarded item
step of the next flush pay for all of them.

**Order never comes from a map.** None of the three maps is iterated to choose what to do next. The
flush's order comes only from its walk of the tree in pre-order; the maps answer "is this slot
marked", "is something below it marked" and "what is this computation's mark" for the slot the walk
is at. `holds_mark(id)` looks up `0..computations(id)`. The only whole-map uses are the emptiness
checks below. So batches and metered reports stay byte-identical.

**Who reaches the marks.** Marking needs the tree (a slot's parents, a computation's record) and the
marks: `mark`, `mark_slot` and `mark_watchers` (`live.rs:897-946`, `live.rs:1124-1157`) become
functions of the engine over `&Live` and the marks guard. `Engine::write` (`flush.rs:74-94`),
`set_environment`'s marking (`mod.rs:457`, now inside its guard rather than on a copy of `Live`),
the flush visit and the realized-item paths go through them. `Live::running` stays in `Live`.

**Every place a mark is cleared** goes through one method, `clear_mark(at)`, since with `mark` a
field of `Comp` these sites clear it today without a line of code:

- `Live::record` (`live.rs:1095`, `comp.mark = Mark::Clean`).
- `take_mark` (`flush.rs:229`).
- A record replaced in place: a healed realized item, `realized.comp = Comp::default()`
  (`items.rs:1519`).
- `forget`, called wherever a computation is dropped (`flush.rs:1452`, `flush.rs:1466`,
  `flush.rs:1496`, `flush.rs:1510`, `items.rs:1115`, `items.rs:1158`, `items.rs:1221`).
- Freeing a slot: the engine's `free_slot` wraps `Live::remove` and, before the slot is taken,
  clears the marks of `0..computations(id)` (which reads the slot, `live.rs:948-960`) and the slot's
  `marked` and `below` entries, so a reused slot id inherits nothing.

Where a slot's computations are built or rebuilt (`place.rs:260`, `place.rs:1294`,
`place.rs:1861`), a debug assertion checks none of them is marked. After each successful flush a
debug check asserts that all three maps are empty.

**Internal checks, clones and the rebuild model.** The flush's checks "left a computation marked"
(`flush.rs:119-129`), "left a computation of a slot it ran marked" (`flush.rs:160-162`) and "marked a
computation it had already passed" (`flush.rs:171-177`) read the maps. `Session: Clone` copies the
marks with the tables and the journal. The rebuild model (`rebuilt`, `Engine::fresh`) starts its own
session with empty marks, tables and journal.

**Cost.** The flush walk does a hash lookup per child it reads (on entry, `flush.rs:139-143`, in the
"already passed" check and per realized item, `items.rs:1495`) where it now reads a field, and the
journal takes entries in proportion to the marks set and cleared. Marking and clearing copy no page
at all. Task 1.1's bench case with many marks and many guarded items measures both against today.

**`Comp::verified` stays in the record.** A `Check` mark that verifies writes `comp.verified =
revision` through `comp_mut` (`flush.rs:265-270`, likewise `place.rs:584`). That revision is what
the next check of the record compares input revisions against (`kept.rs:628-660`). Skipping it would
make a later check find an input newer than the stale revision and run the computation again: the
output would be the same, but the metered report's counts, which the corpus records, would change.
Moving it beside the marks would need an entry for every computation, not only the marked ones. So
the verified computation's own slot page is written once per call that verifies it, and that is
a real record write, not a flag. The spec scenario says so.

Which `Check` marks verify: a computation that read the changed root value directly holds an
`Input::Root` for it, whose revision `change_roots` has just raised (`kept.rs:124-133`), so
`input_holds` finds it `Stale` (`kept.rs:658`) and the computation runs. A `Check` mark verifies
when the computation holds an edge to a kept result (`Input::Edge`, or `Input::Root` with edges) and
a different root value changed, or when it read the value under a `provide` above it that sets it
(`Input::Override`, whose lookup still gives the same value). `reads_any` marks both to be checked
(`live.rs:1160-1172`). The spec scenario and task 3.4 use the first.

### 3. Type keys by id

Type ids are handed out densely from `0` and only `reset` clears them. `StreamTables` keeps
`type_keys: Vec<TypeKey>` beside the type map, appended (and journaled) when a type is added, and
cleared with the type map by the reset record. Dispatch reads it by id. Nothing needs invalidating.

### 4. Held handlers in a slab, tokens in a map with a cheap hasher

Handles and tokens are ids the session hands out itself. The host only looks tokens up, so hash
flooding is not a concern, and neither map needs SipHash. But only handles can be kept dense:

- **Tokens** are not dense over time. `encode` gives a new token each time a handler value is
  written and retires the old one (`encode.rs:273-281`); only `reset` starts them over. A vector
  indexed by token would hold one entry per token ever sent, so a handler written again on each event
  would grow the session without bound. `tokens` stays a map from token to handle, one entry per live
  handler, with `IdHasher`.
- **Handles** are internal. A batch never carries one: `Wire::Handler` holds the token, the side and
  the action (`encode.rs:282-286`), so reusing a handle cannot change a batch. What reuse could
  change is which handler a queued `Sv::Handler { handle }` names, since `encode` looks the handle up
  when the batch is written (`encode.rs:276`), after the flush has released and held handlers. So
  `held` becomes a slab of `Option<Held>` with two lists: handles released in this flush wait on a
  `released` list, and move to the free list only after the flush that released them has encoded
  its batch, in `batch()`, journaled like the rest. A rollback puts them back as held. Realized items'
  pending ops (`live.rs:339`) carry handles across calls; they are content the item still holds,
  and a debug assertion in `encode` checks that every handle it looks up is held (today a missing
  one is skipped silently).

A test like the string one guards both: 10,000 taps that each write a handler again leave the token
map and the handle slab no larger than after the first.

## Risks / Trade-offs

- **A write that skips the journal leaves a failed call half-undone.** Private fields guard this at
  compile time. Tests drive a flush that fails after inserting strings, types, templates and
  handlers; a reset that fails after `Engine::reset` (a low `max_batch_cells` does it); a flush whose
  batch is refused after `encode` wrote ids; and a successful call whose tree is discarded. Each
  checks the tables equal what they were. The existing session-versus-ordinary validation and stress
  tests also run every failure path.
- **A panic in the middle of a call.** Today a panic leaves `now` untouched because the call works on
  a copy. With tables mutated in place, the drop guard must undo them. `probe::panic_point()` is the
  first line of `Session::call` (`mod.rs:365`), before anything is written, so it cannot test this. A
  second test-only probe, `probe::panic_after_writes(n)`, panics on the `n`-th journaled write of the
  call. A test first counts the writes `w` of a call, then panics at several `n` up to `w` (the last
  ones land in `encode`, inside `batch()`), for `realize_item`, `flush` and `reset`, and checks the
  tables, the journal length and the marks, then that a later flush matches the rebuild model. The
  `flush` and `reset` cases run a `realize_item` first, so the call start and the last successful
  flush are different journal positions, and the tables must come back to the first.
  `dispatch` writes no table but writes marks through the journal, so it runs the same test: after
  a panic its marks are as before the call.
- **Marks out of step with the slots.** Every clearing site goes through `clear_mark`, freeing a
  slot clears its marks before the id can be reused, and the flush's existing internal checks ("left
  a computation marked", "marked a computation it had passed") move to the maps and keep catching
  it, with the debug check that all three maps are empty after each successful flush.
- **A mark write that skips the journal.** As for the tables, the maps are private to `Marks` and
  only journaling methods write them. The rollback tests check the marks with the tables.
- **The walk's lookups.** A hash lookup per child read on the flush walk replaces a field read, and
  journal entries grow with the marks. The bench case with many marks and many guarded items
  (task 1.1) measures it; the gain is that no call or guarded step copies a mark or a page for one.
- **Byte-identical output.** None of this may change a batch or a metered report. The corpus goldens,
  the recorded meter reports and value-stream tests are the check.
- **How copies are counted.** The counted test counts through `probe.rs` in the test build (a copy
  of a page or a table entry, string entries visited by the free step), as `probe::guard` counts
  guarded steps today. These counts belong to this implementation, so they stay out of the metered
  report, whose counts a second runtime must reproduce.

## Questions answered

- **Two lookups for a dispatched token.** `Session::dispatch` looks each token up to check it is held
  and to compare its action (`mod.rs:576-585`), and the engine looks it up again
  (`dispatch.rs:20-27`). A dispatch writes only state cells (`dispatch.rs:252`); it releases and holds
  no handler, since that happens only when a flush places or drops content (`flush.rs:1404`). So the
  check's answer holds for the whole call: `Session::dispatch` keeps the `Arc<Handler>` it found and
  passes it into the call, and `Engine::held` goes away. One lookup per dispatch.
- **Many inputs with no flush.** The journal then grows until the next flush, as `inputs` does today.
  Only `realize_item` writes tables between flushes (string counts and held handlers of the content
  it builds); every input writes marks. A mark is journaled when it is set or raised, at most twice
  per computation (`Check`, then `Run`) and once per slot for `marked` and `below`, so the journal
  grows with the content realized and the computations marked, both bounded by the tree, and a
  successful flush clears it. No bound is added.

## Measurements

Taken in the cloud container this change was implemented in (4 cores, Linux, `valgrind` 3.22), on
`session_bench` built `--release`. Compare runs of one machine only. The fiddle presets on BretPC
are below.

**Method.** Wall time is the bench's median. Instruction counts are callgrind's, limited to the
session calls the bench times (`measured_dispatch`, `measured_flush`, `measured_set_environment`,
which are never inlined):

```text
valgrind --tool=callgrind --callgrind-out-file=/dev/null --collect-atstart=no \
  --toggle-collect='session_bench::measured_*' target/release/examples/session_bench --tables 5000 101
```

A workload is run with `1` and with `n + 1` measured rounds and the difference divided by `n`, so
the count is of one warm round and nothing of the build.

The two workloads added by task 1.1:

- *large tables* (`--tables <rows> [taps]`): a page of `rows` rows, each with a string and a
  handler of its own, and 200 element types. A tap changes one state cell; the flush rewrites the
  hole that reads it and sends the tapped handler again (23 cells).
- *many marks* (`--marks <labels> <realized> [sets]`): `labels` labels and `realized` realized
  items that each read the root value `locale`. `set_environment` marks every one; the flush runs
  each label and, as a guarded step, each realized item.

### Before (commit `cfdad38c` plus the bench cases and counters)

| Workload | dispatch µs | flush µs | instructions per round |
| --- | ---: | ---: | ---: |
| large tables, 1,000 rows | 23.9 | 69.7 | 266,335 |
| large tables, 5,000 rows | 38.7 | 310.4 | 761,317 |
| large tables, 20,000 rows | 119.4 | 2,769.5 | not taken |

| Workload | set_environment µs | flush µs | instructions per round |
| --- | ---: | ---: | ---: |
| many marks, 2,000 labels, 200 items | 5,578.8 | 22,487.1 | 116,763,256 |
| many marks, 10,000 labels, 1,000 items | 48,645.3 | 176,667.7 | not taken |

The other workloads of the bench, before, for the check that nothing else moved:

| Workload | µs |
| --- | ---: |
| rows 1,000: select a row (dispatch / flush) | 1,750.4 / 4,354.1 |
| rows 1,000: update every tenth row | 1,154.5 / 2,604.0 |
| rows 1,000: append as many rows | 3,004.1 / 17,298.8 |
| rows 1,000: clear | 3,712.4 / 24,221.0 |
| one cell, 1,000 rows (set_arguments / flush) | 7.6 / 16.6 |
| one cell, 100,000 rows | 303.8 / 146.3 |
| realized items 2,000 / 1,000 realized: edit one (set / flush) | 188.3 / 2,971.3 |
| realized items 2,000 / 2,000 realized: insert at 0 | 634.7 / 34,565.8 |

**The counted test** (`a_one_hole_dispatch_and_flush_copy_no_table`, `session/mod.rs`): root `sized`
of the corpus program `session-updates` with 2,000 counters, so the session holds about 2,000
strings and 2,000 handlers (the corpus has no program with thousands of element types). One tap of
one counter, then the flush. Before:

| Count | dispatch | flush |
| --- | ---: | ---: |
| table entries copied | 0 | 6,019 |
| slot pages copied | 2 | 2 |
| string entries visited by the free step | 0 | 4,024 |
| cache entries copied (reported only) | 5 | 5 |
| kept-store copies (reported only) | 0 | 1 |
| free-list copies (reported only) | 0 | 0 |
| node-run copies (reported only) | 0 | 0 |

### After (commit `899735da`)

| Workload | dispatch µs | flush µs | instructions per round |
| --- | ---: | ---: | ---: |
| large tables, 1,000 rows | 19.8 (was 23.9) | 22.9 (was 69.7) | 65,952 (was 266,335) |
| large tables, 5,000 rows | 31.8 (was 38.7) | 30.4 (was 310.4) | 76,080 (was 761,317) |
| large tables, 20,000 rows | 113.8 (was 119.4) | 72.9 (was 2,769.5) | not taken |

| Workload | set_environment µs | flush µs | instructions per round |
| --- | ---: | ---: | ---: |
| many marks, 2,000 labels, 200 items | 855.5 (was 5,578.8) | 13,348.2 (was 22,487.1) | 70,088,673 (was 116,763,256) |
| many marks, 10,000 labels, 1,000 items | 9,640.8 (was 48,645.3) | 110,826.8 (was 176,667.7) | not taken |

A one-hole dispatch and flush now costs about 66,000 instructions on 1,000 rows and 76,000 on
5,000, where it cost 266,000 and 761,000: the part that grew with the tables is gone. What is left
of the growth in wall time (the dispatch at 20,000 rows) is not instructions. The bench's mirror
walks the whole output between taps to find the handler, so each measured call starts on a cold
cache, as an event right after a draw does in the fiddle.

The many-marks workload answers the question decision 2 left to it: with the marks in maps, the
walk's hash lookups and the journal entries cost less than the page copies they replace.
`set_environment`, which only marks, is 6.5 times faster, and the flush, which is mostly the 2,200
computations it runs and the 200 guarded steps, is 1.7 times faster.

The other workloads, for the check that nothing else moved:

| Workload | before µs | after µs |
| --- | ---: | ---: |
| rows 1,000: select a row (dispatch / flush) | 1,750.4 / 4,354.1 | 577.1 / 3,235.4 |
| rows 1,000: update every tenth row | 1,154.5 / 2,604.0 | 1,168.8 / 2,337.2 |
| rows 1,000: append as many rows | 3,004.1 / 17,298.8 | 2,855.2 / 16,948.4 |
| rows 1,000: clear | 3,712.4 / 24,221.0 | 519.7 / 21,773.9 |
| rows 1,000: create (start) | 16,425.9 | 16,214.4 |
| corpus build, 49 scripts | 3,935.4 | 4,212.3 |
| one cell, 1,000 rows (set_arguments / flush) | 7.6 / 16.6 | 7.7 / 14.5 |
| one cell, 100,000 rows | 303.8 / 146.3 | 313.0 / 144.0 |
| realized items 10,000 / 20 realized: edit one (set / flush) | 531.7 / 11,472.1 | 14.0 / 11,545.9 |
| realized items 2,000 / 1,000 realized: edit one | 188.3 / 2,971.3 | 37.9 / 3,077.3 |
| realized items 2,000 / 2,000 realized: insert at 0 | 634.7 / 34,565.8 | 191.5 / 25,266.1 |

A build journals every write it makes, since it goes through the same methods, and drops the
journal when its batch is written. The two build rows show no cost for it beyond the noise of the
machine: three more runs of each binary gave 4.8 to 5.2 ms for the corpus build with both.

**The counted test**, after:

| Count | dispatch | flush |
| --- | ---: | ---: |
| table entries copied | 0 | 0 (was 6,019) |
| slot pages copied | 1 (was 2) | 1 (was 2) |
| string entries visited by the free step | 0 | 1 (was 4,024) |
| cache entries copied (reported only) | 5 | 5 |
| kept-store copies (reported only) | 0 | 1 |
| free-list copies (reported only) | 0 | 0 |
| node-run copies (reported only) | 0 | 0 |

The dispatch's page is the one that holds the tapped counter's state cell. The flush's page is the
one that holds the two computations it runs, the title's and the handler's. The one string visited
is the title counted out. The test asserts these counts exactly.

**The fiddle presets** (Controls, UI, Tokens, Cards on BretPC, task 5.4) are not measured yet: they
need the fiddle built against this branch and run on that machine, which the coordinator does
through Remote Control.

### The DrawnUI fiddle on BretPC (task 5.4)

The fiddle's Rust player built natively in release mode, run headless, before = #98 as merged,
after = this change, each with images compiled by its own packs. Per event is dispatch plus flush
over 200 taps (`the_walk_an_event_costs`), two runs each. First render is the median of 15 loads,
including DrawnUI's layout.

| Preset | Per event before (µs) | Per event after (µs) | First render before → after |
| --- | --- | --- | --- |
| NxControls (65 controls) | 39.6 / 39.2 | 36.3 / 35.9 | 4.52 → 4.51 ms |
| NxWelcome (6 controls) | 42.5 / 40.8 | 36.2 / 38.1 | 2.71 → 2.74 ms |
| NxSettings (27 controls) | 42.1 / 42.5 | 37.4 / 39.9 | 4.52 → 4.50 ms |
| NxCells (100,000 rows) | | | 280 → 290 ms |
| NxUnevenCells (1,204 controls) | | | 20.5 → 18.5 ms |

Scrolling NxCells (300 wheel steps, settling after each) went from 351 to 176 ms per step, with
the same 132,918 controls built. Events are about 10% cheaper; first render is within noise. The
fiddle builds about 443 controls per NxCells wheel step on both sides, which is a fiddle-side
recycling question, not this change's. Its Rust (35) and TS (156) test suites pass on the new packs.

## Deviations

What the implementation does otherwise than the decisions above say, each in the spirit of the
decision it departs from.

- **The guard lends the tables through a shared cell; the engine holds no `&mut` to them**
  (decision 1). The evaluator's machine takes `&'p Engine<'p>` (`eval.rs`, `Machine::for_engine`),
  which only compiles while `Engine` is covariant in `'p`. An `&'p mut` to the tables inside the
  engine makes it invariant, and the engine could then not be consumed by `finish()`. So
  `TablesGuard` moves the tables out of the session into an `Rc<RefCell<Journaled>>` when a call
  opens (a move of a few hundred bytes, no copy of an entry), the engine and `batch()` write
  through that cell, and dropping the guard moves them back, undone to the call start unless the
  call was committed. A panic drops the engine first and the guard after it, so the tables come
  back as the design asks. The commit points are the ones the design lists.
- **One struct holds the four values** (decisions 1 and 2). `StreamTables`, `HandlerTable`, `Marks`
  and the `Journal` are the fields of one `Journaled` value in `session/tables.rs`, which is the
  session's `tables` field. Their fields are private to that module and every write method is a
  method of `Journaled`, so the journal cannot be skipped. `Session::call` became `Session::open`,
  which splits the session's fields, and `Parts::run`.
- **The record kinds are fewer than listed** (decision 1). One record, a string with its old entry
  or none, undoes an insert, an edit and a remove. Handles need no counter record: with the slab a
  new handle is the slab's length. The noted list has a push record and one record for the free
  step taking the list.
- **A handle that is not held when its value is encoded gets a token no dispatch finds**
  (decision 4). The debug assertion is there, and no test trips it. In a release build such a
  value takes the next token, as today, but the token is not entered in the token map, where today
  it was entered pointing at a handle nothing held. With handles reused, that entry could have come
  to name another handler. A dispatch of such a token is stale either way, and no batch changes.
- **Marking and clearing are methods of `Journaled` that take `&Live`**, with thin wrappers on the
  engine (decision 2), since `set_environment` marks before an engine exists. `clear_mark` is one
  method, called from `record`, `take_mark`, `forget`, the healed item and `free_slot`.
- **The counted test's program** (task 1.2, the first spec scenario). The corpus has no program
  with thousands of element types, and the runtime crate's tests may not depend on the compiler.
  The test uses root `sized` of `session-updates` with 2,000 counters: about 2,000 strings and
  2,000 handlers, and a handful of types. The bench's large-tables workload has 200 types. A copy
  of the tables would copy all of them together, so the count of entries copied covers the types.
- **The verify scenario's test names the values the other way round** (task 3.4, the second spec
  scenario). In `sized` the label reads `locale` and holds an edge to that value's kept result, so
  the test changes `mode`, which nothing reads: the computation did not read the changed value,
  its edge is to a result that did not read it, it is marked to be checked and its record holds.
  That is the scenario with the two names swapped. With 2,000 counters the label's slot is on a
  page of its own, so the count of one page is that page. The override case uses `Page` of
  `environment-placed-handlers`, whose tree is one page: the test checks that marking copies no
  page and that the flush copies one, with no batch written.
- **`visit_item` no longer writes an item it has nothing to say about.** It used `get_mut` to clear
  the flags and then to read `dirty`; it now returns before writing when the item is not dirty.
  The output is the same.
