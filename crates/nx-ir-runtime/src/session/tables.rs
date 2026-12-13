//! What a session holds beside its live tree and writes in place: the stream tables, the handler
//! table, the marks of the next flush, and the journal that takes their writes back.
//!
//! <para>The live tree is restored after a failed call by putting back the tree the call started
//! from, which is cheap because the tree is in shared pages. The id tables here are plain maps:
//! a snapshot would share them, and the first write of a call would then copy them whole. So the
//! session owns them outright, a call writes them in place, and every write pushes one record
//! onto the [`Journal`] that says how to undo it. A call that fails, panics or has its result
//! discarded undoes back to where it started; a failed flush undoes back to the last successful
//! flush; a successful flush drops the journal. No call copies a table.</para>
//!
//! <para>A session started with `keep_undo` keeps one more interval of the journal, so that
//! [`Session::undo_flush`](super::Session::undo_flush) can take the tables back past the last
//! successful flush. The journal is then two segments: the records of the last flush interval,
//! the inputs before the last successful flush and that flush itself, and the records since.
//! [`Journaled::settled`] is the length of the first. A successful flush drops the first segment
//! and makes the second the first; a failed flush undoes the second; an undone flush undoes
//! both. Without `keep_undo` the first segment is always empty.</para>
//!
//! <para>The marks are here for the same reason. A mark is set on a slot and cleared again within
//! a call or two, and as a field of the slot each of those writes copied the slot and its page.
//! As three maps that hold only what is marked, journaled like the tables, setting and clearing
//! a mark copies nothing, and neither a call's copy of the tree nor the snapshot of a guarded
//! item step holds them. No map is walked to choose what runs next: a flush's order comes from
//! its walk of the tree alone, and the maps answer for the slot the walk is at.</para>
//!
//! <para>The fields of the tables are private to this module, and the only methods that change
//! them are the ones of [`Journaled`], each of which journals what it does: a write that skips
//! the journal does not compile.</para>

use super::engine::Key;
use super::live::{reads_any, At, CompRef, Id, Live, Mark};
use super::probe;
use crate::environment::EnvKey;
use crate::value::Handler;
use nx_value_stream::TypeKey;
use std::cell::{RefCell, RefMut};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};
use std::rc::Rc;
use std::sync::Arc;

/// A hasher for keys the session hands out itself: slot ids, computations, handler tokens. They
/// are small integers no host chooses, so a multiply mixes them well enough and hash flooding
/// is no concern. Maps keyed by strings and by names from images and hosts keep the default
/// hasher.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct IdHasher(u64);

impl IdHasher {
    #[inline]
    fn add(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

impl Hasher for IdHasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.add(u64::from(*byte));
        }
    }

    #[inline]
    fn write_u32(&mut self, value: u32) {
        self.add(u64::from(value));
    }

    #[inline]
    fn write_u64(&mut self, value: u64) {
        self.add(value);
    }

    #[inline]
    fn write_usize(&mut self, value: usize) {
        self.add(value as u64);
    }

    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
}

/// The hasher of a map keyed by ids the session hands out.
pub(crate) type IdBuild = BuildHasherDefault<IdHasher>;

/// A handler the session has placed in the stream or holds for a dispatch.
#[derive(Debug, Clone)]
pub(crate) struct Held {
    pub handler: Arc<Handler>,
    /// The token the stream knows it by, once a batch has sent it.
    pub token: Option<u32>,
}

/// A string the session has sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SentString {
    /// The id the string was sent with, once a batch has named it.
    pub id: Option<u32>,
    /// How many values of live nodes hold it.
    pub count: u32,
    /// Whether a type or template entry names it, which holds it for the session.
    pub pinned: bool,
}

/// What the value stream has taught the host, so that later ops send a number: the strings with
/// their counts and pins, the types, the templates, and their counters.
#[derive(Debug, Clone, Default)]
pub(crate) struct StreamTables {
    strings: HashMap<Arc<str>, SentString>,
    next_string: u32,
    types: HashMap<TypeKey, u32>,
    /// The key of each type, by its id: type ids are handed out densely from `0`.
    type_keys: Vec<TypeKey>,
    templates: HashMap<Key, u32>,
    /// The strings that may be unheld: each was counted out to zero, or was sent with no count
    /// and no pin, since the last batch. The free step of a batch checks these and no others.
    noted: Vec<Arc<str>>,
}

impl StreamTables {
    /// The id the next string sent takes.
    pub(crate) fn next_string(&self) -> u32 {
        self.next_string
    }

    /// The id a type was sent with.
    pub(crate) fn type_id(&self, key: TypeKey) -> Option<u32> {
        self.types.get(&key).copied()
    }

    /// The key of each type sent, by its id.
    pub(crate) fn type_keys(&self) -> &[TypeKey] {
        &self.type_keys
    }

    /// The id a template was sent with.
    pub(crate) fn template_id(&self, key: &Key) -> Option<u32> {
        self.templates.get(key).copied()
    }

    /// How many strings, types and templates the tables hold.
    #[cfg(test)]
    pub(crate) fn sizes(&self) -> (usize, usize, usize) {
        (self.strings.len(), self.types.len(), self.templates.len())
    }
}

/// The handlers a host can call, by token: ids the session hands out for things the host may
/// call back.
#[derive(Debug, Clone, Default)]
pub(crate) struct HandlerTable {
    /// The handlers held, by the handle their placed value carries. A handle is internal: no
    /// batch carries one.
    held: Vec<Option<Held>>,
    /// The handles no handler holds, which the next handlers held take.
    free: Vec<u32>,
    /// The handles released since the last batch was written. An op of that batch may still
    /// name one, so they are free only once the batch is encoded.
    released: Vec<u32>,
    /// The handle of each token: one entry for each held handler a batch has sent.
    tokens: HashMap<u32, u32, IdBuild>,
    next_token: u32,
}

impl HandlerTable {
    /// The handler a token names, while the session holds it.
    pub(crate) fn handler(&self, token: u32) -> Option<&Arc<Handler>> {
        let handle = self.tokens.get(&token)?;
        self.held
            .get(*handle as usize)?
            .as_ref()
            .map(|held| &held.handler)
    }

    /// How many tokens the table holds, and how many handles its slab has given out.
    #[cfg(test)]
    pub(crate) fn sizes(&self) -> (usize, usize) {
        (self.tokens.len(), self.held.len())
    }
}

/// What the next flush has to do: the slots it must visit, the slots that hold one of those
/// below them, and the mark of each marked computation. Each map holds only what is marked, so
/// all three are empty after a flush.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Marks {
    marked: HashSet<Id, IdBuild>,
    below: HashSet<Id, IdBuild>,
    comps: HashMap<CompRef, Mark, IdBuild>,
}

impl Marks {
    /// Whether a flush must visit slot `id`: a computation of it is marked, or it was marked
    /// itself.
    pub(crate) fn is_marked(&self, id: Id) -> bool {
        self.marked.contains(&id)
    }

    /// Whether a slot below slot `id` is marked.
    pub(crate) fn is_below(&self, id: Id) -> bool {
        self.below.contains(&id)
    }

    /// The mark of a computation.
    pub(crate) fn comp(&self, at: CompRef) -> Mark {
        self.comps.get(&at).copied().unwrap_or_default()
    }

    /// Whether a computation of slot `id` is marked.
    pub(crate) fn holds(&self, live: &Live, id: Id) -> bool {
        !self.comps.is_empty()
            && live
                .computations(id)
                .indices()
                .any(|index| self.comp(CompRef { slot: id, index }) != Mark::Clean)
    }

    /// Whether nothing is marked.
    pub(crate) fn is_empty(&self) -> bool {
        self.marked.is_empty() && self.below.is_empty() && self.comps.is_empty()
    }

    /// The marked computations with their marks, in ascending order, for a test to read.
    #[cfg(test)]
    pub(crate) fn listed(&self) -> Vec<(CompRef, Mark)> {
        let mut listed: Vec<(CompRef, Mark)> =
            self.comps.iter().map(|(at, mark)| (*at, *mark)).collect();
        listed.sort_unstable();
        listed
    }
}

/// What a reset took out of the tables whole.
#[derive(Debug, Clone)]
struct ResetState {
    strings: HashMap<Arc<str>, SentString>,
    next_string: u32,
    types: HashMap<TypeKey, u32>,
    type_keys: Vec<TypeKey>,
    templates: HashMap<Key, u32>,
    noted: Vec<Arc<str>>,
    tokens: HashMap<u32, u32, IdBuild>,
    next_token: u32,
}

/// One write to the tables, as what takes it back.
#[derive(Debug, Clone)]
enum Record {
    /// A string's entry was this before: `None` for an entry the write made.
    String(Arc<str>, Option<SentString>),
    /// The next string id was this.
    NextString(u32),
    /// A string was noted for the free step.
    Noted,
    /// The free step took the noted strings.
    Checked(Vec<Arc<str>>),
    /// A type was given the next type id.
    Type(TypeKey),
    /// A template was given the next template id.
    Template(Key),
    /// A handler was held under a handle, which came from the free list or was new.
    Hold {
        handle: u32,
        reused: bool,
    },
    /// A handler was released.
    Release(u32, Held),
    /// A handler value was sent with the next token. `old` is the token its handler had, or
    /// `None` when no handler was held under the handle.
    Sent {
        handle: u32,
        token: u32,
        old: Option<Option<u32>>,
    },
    /// This many released handles joined the free list.
    Freed(usize),
    /// A reset took the tables out whole.
    Reset(Box<ResetState>),
    /// A slot was marked for the flush to visit, or its mark was cleared.
    Marked(Id),
    Unmarked(Id),
    /// A slot was noted as holding a marked slot below it, or the note was cleared.
    Below(Id),
    NotBelow(Id),
    /// A computation's mark was this before: `None` for one that was not marked.
    Comp(CompRef, Option<Mark>),
}

/// The undo records of the writes since the last successful flush, oldest first, after those
/// of the flush interval before it when the session keeps them to undo that flush.
#[derive(Debug, Clone, Default)]
struct Journal {
    records: Vec<Record>,
    /// How many of the first records are of the last flush interval: what a failed flush
    /// leaves and an undone flush takes back. `0` in a session that keeps no undo.
    settled: usize,
}

/// The tables a session writes in place, with the journal of their writes.
#[derive(Debug, Default)]
pub(crate) struct Journaled {
    stream: StreamTables,
    handlers: HandlerTable,
    marks: Marks,
    journal: Journal,
}

/// A copy of the tables and the journal, whole, for a clone of a session: the clone must be
/// able to undo its own next failed flush. No call makes one, and the test build counts the
/// entries copied so that a call that did would show.
impl Clone for Journaled {
    fn clone(&self) -> Self {
        probe::table_copy(
            [
                self.stream.strings.len(),
                self.stream.types.len(),
                self.stream.templates.len(),
                self.handlers.held.len(),
                self.handlers.tokens.len(),
            ]
            .iter()
            .sum(),
        );
        Journaled {
            stream: self.stream.clone(),
            handlers: self.handlers.clone(),
            marks: self.marks.clone(),
            journal: self.journal.clone(),
        }
    }
}

impl Journaled {
    pub(crate) fn stream(&self) -> &StreamTables {
        &self.stream
    }

    pub(crate) fn handlers(&self) -> &HandlerTable {
        &self.handlers
    }

    pub(crate) fn marks(&self) -> &Marks {
        &self.marks
    }

    /// Opens the guard of one call: what the call writes is undone when the guard is dropped
    /// without a [`commit`](TablesGuard::commit).
    pub(crate) fn guard(&mut self) -> TablesGuard<'_> {
        probe::journal_call();
        debug_assert!(self.journal.settled <= self.journal.records.len());
        TablesGuard {
            start: self.journal.records.len(),
            lent: Rc::new(RefCell::new(std::mem::take(self))),
            home: self,
            committed: false,
        }
    }

    /// How many writes the journal holds: a position to undo back to.
    pub(crate) fn position(&self) -> usize {
        self.journal.records.len()
    }

    /// How many of the journal's first records are of the last flush interval: where a failed
    /// flush undoes back to.
    #[cfg(test)]
    pub(crate) fn settled(&self) -> usize {
        self.journal.settled
    }

    /// Ends a flush interval: what the tables hold is what a successful flush left. With
    /// `keep`, the records of the interval stay as the journal's first segment, in place of the
    /// ones of the interval before it, so that the flush can be undone. Without, the journal is
    /// dropped.
    pub(crate) fn settle(&mut self, keep: bool) {
        if keep {
            let journal = &mut self.journal;
            journal.records.drain(..journal.settled);
            journal.settled = journal.records.len();
        } else {
            self.clear();
        }
    }

    /// Drops every record: the tables of a first build, which no call undoes.
    pub(crate) fn clear(&mut self) {
        self.journal.records.clear();
        self.journal.settled = 0;
    }

    /// Undoes every write since the last successful flush.
    pub(crate) fn undo_all(&mut self) {
        self.undo_records(self.journal.settled);
    }

    /// Undoes every write since the successful flush before the last one: the last flush
    /// interval with what came after it.
    pub(crate) fn undo_flush(&mut self) {
        self.undo_records(0);
        self.journal.settled = 0;
    }

    fn push(&mut self, record: Record) {
        self.journal.records.push(record);
        // After the record is kept, so a panic here leaves a journal that undoes the write.
        probe::journal_write();
    }

    // -------------------------------------------------------------------------------- strings

    /// Counts one more occurrence of a string in a value a live node holds.
    pub(crate) fn hold_string(&mut self, text: &Arc<str>) {
        let old = match self.stream.strings.get_mut(text) {
            Some(entry) => {
                let old = *entry;
                entry.count = entry.count.saturating_add(1);
                Some(old)
            }
            None => {
                self.stream.strings.insert(
                    Arc::clone(text),
                    SentString {
                        id: None,
                        count: 1,
                        pinned: false,
                    },
                );
                None
            }
        };
        self.push(Record::String(Arc::clone(text), old));
    }

    /// Takes back the count of one occurrence of a string in a value a live node no longer
    /// holds, and notes the string for the free step when nothing holds it any more.
    pub(crate) fn release_string(&mut self, text: &Arc<str>) {
        let Some(entry) = self.stream.strings.get_mut(text) else {
            return;
        };
        if entry.count == 0 {
            return;
        }
        let old = *entry;
        entry.count = entry.count.saturating_sub(1);
        let unheld = entry.count == 0 && !entry.pinned;
        self.push(Record::String(Arc::clone(text), Some(old)));
        if unheld {
            self.note(Arc::clone(text));
        }
    }

    fn note(&mut self, text: Arc<str>) {
        self.stream.noted.push(text);
        self.push(Record::Noted);
    }

    /// The id of a string, and whether this call gave it: a string is sent the first time a
    /// batch names it. A type's or a template's use (`pinning`) holds the string for the
    /// session; a value's is counted when the value is placed, and not here.
    pub(crate) fn string_id(&mut self, text: &str, pinning: bool) -> (u32, bool) {
        let next = self.stream.next_string;
        match self.stream.strings.get_key_value(text) {
            Some((key, entry)) => {
                let old = *entry;
                let new = SentString {
                    id: old.id.or(Some(next)),
                    pinned: old.pinned || pinning,
                    ..old
                };
                if new != old {
                    let key = Arc::clone(key);
                    if let Some(entry) = self.stream.strings.get_mut(text) {
                        *entry = new;
                    }
                    self.push(Record::String(key, Some(old)));
                }
                if let Some(id) = old.id {
                    return (id, false);
                }
            }
            None => {
                let key: Arc<str> = Arc::from(text);
                self.stream.strings.insert(
                    Arc::clone(&key),
                    SentString {
                        id: Some(next),
                        count: 0,
                        pinned: pinning,
                    },
                );
                self.push(Record::String(Arc::clone(&key), None));
                if !pinning {
                    // Sent with no count and no pin: unheld unless a value takes it.
                    self.note(key);
                }
            }
        }
        self.stream.next_string = next.saturating_add(1);
        self.push(Record::NextString(next));
        (next, true)
    }

    /// The free step of a batch: forgets every string no live value holds and no type or
    /// template names, and returns the ids of the ones that were sent, in ascending order. Only
    /// the noted strings are visited: a string comes to be unheld by being counted out or by
    /// being sent unheld, and both note it. One that a value took again is kept.
    pub(crate) fn free_strings(&mut self) -> Vec<u32> {
        if self.stream.noted.is_empty() {
            return Vec::new();
        }
        probe::strings_visited(self.stream.noted.len());
        let mut freed = Vec::new();
        // The list stays in the tables while its strings are removed, and is taken by a record
        // only after: a panic at any write here leaves a journal that gives back all of it.
        for index in 0..self.stream.noted.len() {
            let Some(text) = self.stream.noted.get(index).map(Arc::clone) else {
                break;
            };
            let unheld = self
                .stream
                .strings
                .get(&text)
                .is_some_and(|entry| entry.count == 0 && !entry.pinned);
            if !unheld {
                continue;
            }
            if let Some(old) = self.stream.strings.remove(&text) {
                freed.extend(old.id);
                self.push(Record::String(text, Some(old)));
            }
        }
        let noted = std::mem::take(&mut self.stream.noted);
        self.push(Record::Checked(noted));
        freed.sort_unstable();
        freed
    }

    // --------------------------------------------------------------------- types and templates

    /// Gives a type the next type id.
    pub(crate) fn add_type(&mut self, key: TypeKey) -> u32 {
        debug_assert_eq!(self.stream.types.len(), self.stream.type_keys.len());
        let id = u32::try_from(self.stream.types.len()).unwrap_or(u32::MAX);
        self.stream.types.insert(key, id);
        self.stream.type_keys.push(key);
        self.push(Record::Type(key));
        id
    }

    /// Gives a template the next template id.
    pub(crate) fn add_template(&mut self, key: Key) -> u32 {
        let id = u32::try_from(self.stream.templates.len()).unwrap_or(u32::MAX);
        self.stream.templates.insert(key, id);
        self.push(Record::Template(key));
        id
    }

    // -------------------------------------------------------------------------------- handlers

    /// Holds a handler for a dispatch, and returns the handle its placed value carries.
    pub(crate) fn hold(&mut self, handler: Arc<Handler>) -> u32 {
        let held = Some(Held {
            handler,
            token: None,
        });
        let handlers = &mut self.handlers;
        let (handle, reused) = match handlers.free.pop() {
            Some(handle) => {
                if let Some(entry) = handlers.held.get_mut(handle as usize) {
                    debug_assert!(entry.is_none(), "a free handle holds a handler");
                    *entry = held;
                }
                (handle, true)
            }
            None => {
                let handle = u32::try_from(handlers.held.len()).unwrap_or(u32::MAX);
                handlers.held.push(held);
                (handle, false)
            }
        };
        self.push(Record::Hold { handle, reused });
        handle
    }

    /// Lets go of the handler held under `handle` and retires its token. The handle is free
    /// once the batch being written is encoded: an op of it may still name the handle.
    pub(crate) fn release(&mut self, handle: u32) {
        let handlers = &mut self.handlers;
        let Some(held) = handlers
            .held
            .get_mut(handle as usize)
            .and_then(Option::take)
        else {
            return;
        };
        if let Some(token) = held.token {
            handlers.tokens.remove(&token);
        }
        handlers.released.push(handle);
        self.push(Record::Release(handle, held));
    }

    /// The token a handler value is written with: the next one, which replaces the token its
    /// handler had. A value whose handler the session let go of takes a token no dispatch
    /// finds.
    pub(crate) fn send_handler(&mut self, handle: u32) -> u32 {
        let handlers = &mut self.handlers;
        let token = handlers.next_token;
        handlers.next_token = token.saturating_add(1);
        let old = match handlers
            .held
            .get_mut(handle as usize)
            .and_then(Option::as_mut)
        {
            Some(held) => {
                let old = held.token.replace(token);
                if let Some(old) = old {
                    handlers.tokens.remove(&old);
                }
                handlers.tokens.insert(token, handle);
                Some(old)
            }
            None => None,
        };
        self.push(Record::Sent { handle, token, old });
        token
    }

    /// Frees the handles released since the last batch: the batch that could name them is
    /// encoded.
    pub(crate) fn free_released(&mut self) {
        let handlers = &mut self.handlers;
        let count = handlers.released.len();
        if count == 0 {
            return;
        }
        handlers.free.append(&mut handlers.released);
        self.push(Record::Freed(count));
    }

    // ----------------------------------------------------------------------------------- reset

    /// Forgets everything the stream was taught, for a reset batch that teaches it again from
    /// id `0`. The held handlers stay held, with no token. One record takes the old maps out
    /// whole, so a reset that fails puts them back without having copied them.
    pub(crate) fn reset(&mut self) {
        let stream = &mut self.stream;
        let handlers = &mut self.handlers;
        let old = Box::new(ResetState {
            strings: std::mem::take(&mut stream.strings),
            next_string: std::mem::take(&mut stream.next_string),
            types: std::mem::take(&mut stream.types),
            type_keys: std::mem::take(&mut stream.type_keys),
            templates: std::mem::take(&mut stream.templates),
            noted: std::mem::take(&mut stream.noted),
            tokens: std::mem::take(&mut handlers.tokens),
            next_token: std::mem::take(&mut handlers.next_token),
        });
        for held in handlers.held.iter_mut().flatten() {
            held.token = None;
        }
        self.push(Record::Reset(old));
    }

    // ----------------------------------------------------------------------------------- marks

    /// Marks slot `id` for the flush to visit. Returns whether it was not marked.
    fn set_marked(&mut self, id: Id) -> bool {
        let new = self.marks.marked.insert(id);
        if new {
            self.push(Record::Marked(id));
        }
        new
    }

    /// Clears the mark of slot `id`, and returns whether it was marked.
    pub(crate) fn clear_marked(&mut self, id: Id) -> bool {
        let was = self.marks.marked.remove(&id);
        if was {
            self.push(Record::Unmarked(id));
        }
        was
    }

    /// Notes that a slot below slot `id` is marked. Returns whether it was not noted.
    fn set_below(&mut self, id: Id) -> bool {
        let new = self.marks.below.insert(id);
        if new {
            self.push(Record::Below(id));
        }
        new
    }

    /// Clears the note that a slot below slot `id` is marked.
    pub(crate) fn clear_below(&mut self, id: Id) {
        if self.marks.below.remove(&id) {
            self.push(Record::NotBelow(id));
        }
    }

    /// Clears the mark of a computation, and returns it. Every place that takes a mark, writes
    /// a record over a marked computation or drops one clears the mark here: the mark is no
    /// field of the record, so replacing the record does not clear it.
    pub(crate) fn clear_mark(&mut self, at: CompRef) -> Mark {
        if self.marks.comps.is_empty() {
            return Mark::Clean;
        }
        match self.marks.comps.remove(&at) {
            Some(old) => {
                self.push(Record::Comp(at, Some(old)));
                old
            }
            None => Mark::Clean,
        }
    }

    /// Marks a computation of `live`, and every slot above it as holding a marked one. A mark
    /// that is no more than the one it has changes nothing.
    pub(crate) fn mark(&mut self, live: &Live, at: CompRef, mark: Mark) {
        if live.comp(at).is_none() || self.marks.comp(at) >= mark {
            return;
        }
        let old = self.marks.comps.insert(at, mark);
        self.push(Record::Comp(at, old));
        // A mark one computation of a slot puts on another while the flush runs the slot is
        // taken before the slot is left, so it does not mark the slot again.
        if live.running == Some(at.slot) {
            return;
        }
        self.mark_slot(live, at.slot);
    }

    /// Marks slot `id` of `live` for the next flush to visit, with no computation of it marked.
    pub(crate) fn mark_slot(&mut self, live: &Live, id: Id) {
        let Some(slot) = live.get(id) else {
            return;
        };
        self.set_marked(id);
        let mut above = slot.parent;
        while let Some(id) = above {
            let Some(slot) = live.get(id) else {
                break;
            };
            // A slot that is noted already has every slot above it noted.
            if !self.set_below(id) {
                break;
            }
            above = slot.parent;
        }
    }

    /// Marks the computations that take from `source`, a slot or a level, what changed there. `keys` is the
    /// environment values whose entries changed, or `None` when any may have: a computation
    /// that read one of them, or a kept result, has its record checked. `around` is whether
    /// the entries are also what a fragment or a handler made under the slot captures: a
    /// computation that captured them runs.
    pub(crate) fn mark_watchers(
        &mut self,
        live: &Live,
        source: At,
        environment: bool,
        keys: Option<&BTreeSet<EnvKey>>,
        around: bool,
    ) {
        let Some(watchers) = live.watchers_of(source) else {
            return;
        };
        // The watchers are an ordered set: the marks are set in that order, though no order of
        // the flush follows from it.
        for watcher in watchers.iter().copied() {
            let Some(comp) = live.comp(watcher) else {
                continue;
            };
            let captures = around
                && comp.captured
                && comp
                    .sources
                    .iter()
                    .take(comp.around as usize)
                    .any(|held| *held == source);
            let mark = if captures || (environment && comp.overridden) {
                Mark::Run
            } else if environment && reads_any(&comp.inputs, keys) {
                Mark::Check
            } else {
                continue;
            };
            self.mark(live, watcher, mark);
        }
    }

    /// Clears every mark of slot `id` of `live`, which is about to be freed: its computations'
    /// marks and its own, so that a slot that takes the id later inherits nothing.
    pub(crate) fn clear_slot(&mut self, live: &Live, id: Id) {
        if self.marks.is_empty() {
            return;
        }
        for index in live.computations(id).indices() {
            self.clear_mark(CompRef { slot: id, index });
        }
        self.clear_marked(id);
        self.clear_below(id);
    }

    // ------------------------------------------------------------------------------------ undo

    /// Undoes every write after the first `position`, newest first: a call's own writes, or
    /// a guarded step's. Neither started before the last successful flush.
    pub(crate) fn undo_to(&mut self, position: usize) {
        debug_assert!(
            position >= self.journal.settled,
            "a call undoes into the flush interval before it"
        );
        self.undo_records(position);
    }

    fn undo_records(&mut self, position: usize) {
        while self.journal.records.len() > position {
            let Some(record) = self.journal.records.pop() else {
                break;
            };
            self.undo(record);
        }
    }

    fn undo(&mut self, record: Record) {
        let stream = &mut self.stream;
        let handlers = &mut self.handlers;
        let marks = &mut self.marks;
        match record {
            Record::Marked(id) => {
                marks.marked.remove(&id);
            }
            Record::Unmarked(id) => {
                marks.marked.insert(id);
            }
            Record::Below(id) => {
                marks.below.remove(&id);
            }
            Record::NotBelow(id) => {
                marks.below.insert(id);
            }
            Record::Comp(at, Some(old)) => {
                marks.comps.insert(at, old);
            }
            Record::Comp(at, None) => {
                marks.comps.remove(&at);
            }
            Record::String(text, Some(old)) => {
                stream.strings.insert(text, old);
            }
            Record::String(text, None) => {
                stream.strings.remove(&text);
            }
            Record::NextString(next) => stream.next_string = next,
            Record::Noted => {
                stream.noted.pop();
            }
            Record::Checked(noted) => stream.noted = noted,
            Record::Type(key) => {
                stream.types.remove(&key);
                stream.type_keys.pop();
            }
            Record::Template(key) => {
                stream.templates.remove(&key);
            }
            Record::Hold { handle, reused } => {
                if reused {
                    if let Some(entry) = handlers.held.get_mut(handle as usize) {
                        *entry = None;
                    }
                    handlers.free.push(handle);
                } else {
                    handlers.held.pop();
                }
            }
            Record::Release(handle, held) => {
                handlers.released.pop();
                if let Some(token) = held.token {
                    handlers.tokens.insert(token, handle);
                }
                if let Some(entry) = handlers.held.get_mut(handle as usize) {
                    *entry = Some(held);
                }
            }
            Record::Sent { handle, token, old } => {
                handlers.next_token = token;
                if let Some(old) = old {
                    handlers.tokens.remove(&token);
                    if let Some(old) = old {
                        handlers.tokens.insert(old, handle);
                    }
                    if let Some(held) = handlers
                        .held
                        .get_mut(handle as usize)
                        .and_then(Option::as_mut)
                    {
                        held.token = old;
                    }
                }
            }
            Record::Freed(count) => {
                let from = handlers.free.len().saturating_sub(count);
                handlers.released = handlers.free.split_off(from);
            }
            Record::Reset(old) => {
                let old = *old;
                // Every handler held at the reset is held again by now, and the old token map
                // names the handle of each token.
                for (token, handle) in &old.tokens {
                    if let Some(held) = handlers
                        .held
                        .get_mut(*handle as usize)
                        .and_then(Option::as_mut)
                    {
                        held.token = Some(*token);
                    }
                }
                stream.strings = old.strings;
                stream.next_string = old.next_string;
                stream.types = old.types;
                stream.type_keys = old.type_keys;
                stream.templates = old.templates;
                stream.noted = old.noted;
                handlers.tokens = old.tokens;
                handlers.next_token = old.next_token;
            }
        }
    }
}

/// The tables and the marks as a test compares them: what they hold, and not the journal.
impl PartialEq for Journaled {
    fn eq(&self, other: &Self) -> bool {
        let held = |left: &Option<Held>, right: &Option<Held>| match (left, right) {
            (None, None) => true,
            (Some(left), Some(right)) => {
                Arc::ptr_eq(&left.handler, &right.handler) && left.token == right.token
            }
            _ => false,
        };
        let (left, right) = (&self.stream, &other.stream);
        let stream = left.strings == right.strings
            && left.next_string == right.next_string
            && left.types == right.types
            && left.type_keys == right.type_keys
            && left.templates == right.templates
            && left.noted == right.noted;
        let (left, right) = (&self.handlers, &other.handlers);
        stream
            && self.marks == other.marks
            && left.held.len() == right.held.len()
            && left
                .held
                .iter()
                .zip(&right.held)
                .all(|(left, right)| held(left, right))
            && left.free == right.free
            && left.released == right.released
            && left.tokens == right.tokens
            && left.next_token == right.next_token
    }
}

/// The tables for the length of one call. Opening it lends the tables out of the session into
/// a cell the engine of the call shares, since the engine is shared with the evaluator for the
/// whole of its life and so can hold no exclusive borrow. The engine writes the tables through
/// that cell, and so does the encoder of the call's batch. Dropping the guard puts the tables
/// back in the session: as they are after a [`commit`](Self::commit), and otherwise, for a call
/// that failed, panicked or whose result the session discards, with every write of the call
/// undone. The undoing costs a step for each write, so a caller that throws the tables away
/// after a call that went through commits too.
#[derive(Debug)]
pub(crate) struct TablesGuard<'t> {
    home: &'t mut Journaled,
    lent: Rc<RefCell<Journaled>>,
    /// The journal's length when the call started.
    start: usize,
    committed: bool,
}

impl TablesGuard<'_> {
    /// The tables, for the engine of the call to hold.
    pub(crate) fn lend(&self) -> Rc<RefCell<Journaled>> {
        Rc::clone(&self.lent)
    }

    /// The tables, to write.
    pub(crate) fn tables(&self) -> RefMut<'_, Journaled> {
        self.lent.borrow_mut()
    }

    /// Keeps what the call wrote: the session takes the tree the call computed.
    pub(crate) fn commit(self) {
        self.keep(true);
    }

    /// Ends the call: with `taken`, the session takes the tree the call computed and the tables
    /// keep what the call wrote; without, the writes are undone with the tree that is dropped.
    pub(crate) fn keep(mut self, taken: bool) {
        self.committed = taken;
    }
}

impl Drop for TablesGuard<'_> {
    fn drop(&mut self) {
        // The engine is gone by now, with every borrow it took: it lives inside the call, and
        // the guard outside it.
        let Ok(mut lent) = self.lent.try_borrow_mut() else {
            // Not reached: it would leave the session with empty tables.
            debug_assert!(
                std::thread::panicking(),
                "the tables are still borrowed when the call's guard is dropped"
            );
            return;
        };
        let mut tables = std::mem::take(&mut *lent);
        if !self.committed {
            tables.undo_to(self.start);
        }
        *self.home = tables;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::panic::{catch_unwind, AssertUnwindSafe};

    /// A panic at any write of the free step, the removal of a string or the taking of the
    /// noted list, leaves tables the guard puts back as they were: the strings, and the list
    /// of the ones a later free step is to visit.
    #[test]
    fn a_panic_inside_the_free_step_leaves_the_noted_strings() {
        let mut tables = Journaled::default();
        for text in ["one", "two", "three"] {
            // Sent with no count and no pin: noted, and freed by the next free step.
            tables.string_id(text, false);
        }
        // Kept as the journal's first segment, as a session with `keep_undo` keeps a flush
        // interval: the call's guard then starts above it.
        tables.settle(true);
        assert_eq!(tables.settled(), tables.position());
        assert!(tables.settled() > 0);
        let before = tables.clone();
        assert_eq!(before.stream.noted.len(), 3);
        let writes = {
            let mut counted = tables.clone();
            let guard = counted.guard();
            assert_eq!(guard.tables().free_strings().len(), 3);
            probe::writes()
        };
        // A record for each string removed, and one for the list.
        assert_eq!(writes, 4);
        for point in 1..=writes {
            let mut tables = tables.clone();
            let panicked = catch_unwind(AssertUnwindSafe(|| {
                let guard = tables.guard();
                probe::panic_after_writes(point);
                guard.tables().free_strings();
            }))
            .is_err();
            probe::panic_never();
            assert!(panicked, "write {point} of {writes} panics");
            assert!(tables == before, "write {point} of {writes}");
            assert_eq!(tables.position(), tables.settled());
            // The free step then frees what it would have.
            let guard = tables.guard();
            assert_eq!(guard.tables().free_strings().len(), 3);
        }
    }
}
