## ADDED Requirements

### Requirement: A call copies no id table and no slot page only to mark it
A session call SHALL NOT copy a stream table, the held-handler table or the token table whole, SHALL
NOT copy any page of the live tree to set or clear a mark, and SHALL NOT visit every string of the
string table to find the ones to free. The tables and the marks SHALL be restored for a failed call, a call whose result
the session discards, a call that panics, and a failed flush, by undoing the writes made since the
call started or since the last successful flush, so that `A failed call changes nothing` holds as
before. Dispatch SHALL read a type key by its id without building a map. The session SHALL write the
same batches, and its metered build SHALL report the same counts, as before.

#### Scenario: A one-hole dispatch copies no table
- **WHEN** a session holds thousands of strings, types and handlers, and a dispatch changes one state
  cell that one hole reads, and the next flush rewrites that hole
- **THEN** neither call SHALL copy an entry of the stream, handler or token tables, and the calls
  SHALL copy no slot page but the page holding the dispatch's state cell and the pages the flush
  writes for the changed hole

#### Scenario: A computation that verifies copies only its own page
- **WHEN** `set_environment` changes a root value `locale`, and a computation that did not read
  `locale` but holds an edge to a kept result that did not read it either is marked to be checked,
  and the next flush finds that the computation's record holds
- **THEN** neither call SHALL copy a slot page other than the page holding that computation, which
  takes the revision it verified at; marking the computation and clearing its mark SHALL copy no
  page

#### Scenario: A failed flush undoes its table writes
- **WHEN** a flush adds strings, types, templates and handlers, and then fails
- **THEN** the session's tables SHALL equal what they held after the last successful flush, and the
  next successful flush SHALL write the same batch as a session that was never given the inputs the
  failed flush discarded

#### Scenario: A panicking call leaves the tables
- **WHEN** a call writes to the tables and then panics
- **THEN** the session's tables SHALL equal what they held before the call

#### Scenario: Resent handlers keep the tables bounded
- **WHEN** a session dispatches 10,000 events whose flushes each write a handler again
- **THEN** the token table and the held-handler table SHALL hold no more entries than after the first
  such flush

## MODIFIED Requirements

### Requirement: The engine mutates only caches it can rebuild
The engine SHALL treat images, templates, values and handlers as immutable, and an action SHALL be a
pure transition from one state to the next. A session SHALL mutate only: its source cells (root
arguments, root environment values, component state), and caches derived from them and the program
(the live tree, its cells and records, kept derived results, the stream tables and the handler table).
Dropping every cache and building again from the source cells SHALL give the same output value.

#### Scenario: A rebuilt session reads the same value
- **WHEN** a session is driven through a sequence of inputs, and a second session is started from the
  same program, given the first session's root arguments and root environment values, and its
  component state is set to the first session's by the test harness
- **THEN** both mirrors SHALL read the same value

#### Scenario: A failed dispatch leaves no marks
- **WHEN** a dispatch's handler writes a state cell, so that its readers are marked, and then fails
- **THEN** the session SHALL hold the marks it held before the dispatch, and the next flush SHALL
  run what it would have run had the dispatch's handler not run
