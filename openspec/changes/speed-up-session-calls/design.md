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
freeing is about a third of the warm cost, the flag pages about 14%.

## Goals / Non-Goals

**Goals:**

- No call copies a stream, handler or token table. A call pays for the table entries it writes.
- A batch visits only the strings whose count reached zero, not the whole string table.
- Setting and clearing marks copies no slot page.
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
- Changing `Pages` beyond what decision 2 needs.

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
`&mut StreamTables`, `&mut HandlerTable`, `&mut Journal` and the journal length to undo to. The engine borrows the tables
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

### 2. Marks live in flag pages and a small map beside the slots

`Slot::marked`, `Slot::below` and `Comp::mark` move out of the slots into a `Marks` value in `Live`:

- `flags: Pages<u8>`, one byte per slot index beside `slots`, with bit 0 for marked and bit 1 for
  below. It grows with `slots`.
- `comps: HashMap<CompRef, Mark, IdHasher>`, the mark of each marked computation.

*Why flag pages, not sparse sets?* The flush reads the flags of every child of every slot it enters,
on entry (`flush.rs:139-143`), in the "marked a computation it had already passed" check
(`flush.rs:171-176`) and per realized item (`items.rs:1495`): under a `for` block of 10,000 rows
that is tens of thousands of reads, which a `Pages<u8>` answers by indexing and a hash set by
hashing. A clone of `Live`, which every call and every guarded item step makes (`items.rs:1009`),
copies one pointer per flag page, as for the slots, instead of every entry of a set that
`set_environment` may have filled with every watcher of the root. A write copies one 256-byte page
the first time in a call, with no reference counts to adjust. *Why not a flat bitset?* Its clone
costs the whole tree. The flag pages are still outside the slot pages, which is the owner's decision.

The per-computation map is read only for a slot whose marked bit is set (`take_mark`, `holds_mark`).
It holds only what is marked; a guarded step's clone costs the marks not yet taken, which the bench
case with many marks and many guarded items measures. Nothing iterates the map to choose an order:
the flush's order comes from the tree walk, and the only whole-map use is the debug check that it is
empty, so batches stay byte-identical. `IdHasher` is a small multiplicative hasher in the crate for
keys the session hands out (`CompRef`, tokens), no new dependency.

Marking walks up the parents setting `below` exactly as it sets the field today. A flush clears bits
and removes entries as it visits.

**Every place a mark is cleared** goes through one method, `Live::clear_mark(at)`, since with `mark`
a field of `Comp` these sites clear it today without a line of code:

- `Live::record` (`live.rs:1095`, `comp.mark = Mark::Clean`).
- `take_mark` (`flush.rs:229`).
- A record replaced in place: a healed realized item, `realized.comp = Comp::default()`
  (`items.rs:1519`).
- `Live::forget` (`live.rs:1100`), called wherever a computation is dropped (`flush.rs:1452`,
  `flush.rs:1466`, `flush.rs:1496`, `flush.rs:1510`, `items.rs:1115`, `items.rs:1158`,
  `items.rs:1221`).
- `Live::remove`: before the slot is taken, it clears the marks of `0..computations(id)`, since
  `computations` reads the slot (`live.rs:948-960`), and zeroes the slot's flag byte, so a reused index
  inherits nothing.

Where a slot's computations are built or rebuilt (`place.rs:260`, `place.rs:1294`,
`place.rs:1861`), a debug assertion checks none of them is marked. After a successful flush a debug
check asserts that no flag bit is set on the root and the map is empty.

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
(`live.rs:1160-1172`). The spec scenario and task 3.3 use the first.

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
  `dispatch` writes no table, so the test checks only that its journal length is unchanged.
- **Marks out of step with the slots.** Every clearing site goes through `clear_mark`, and the
  flush's existing internal checks ("left a computation marked", "marked a computation it had
  passed") move to the flags and keep catching it, with the debug checks above.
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
  it builds); `set_arguments`, `set_environment`, `dispatch` and `release_item` write none. So the
  journal grows with the content realized, which the session already holds in the tree, and a
  successful flush clears it. No bound is added.

## Measurements

To fill in during implementation, with the same method as `move-drawnui-player-to-session`:
`session_bench` warm dispatch-and-flush, callgrind instruction counts, and the fiddle presets
(Controls, UI, Tokens, Cards) through Remote Control on BretPC. Expected: warm events from about
14 µs to 8 to 10 µs.
