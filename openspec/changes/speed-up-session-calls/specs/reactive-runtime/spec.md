## ADDED Requirements

### Requirement: A call copies only what it writes
A session call SHALL NOT copy a stream table, a handler table or a token table whole, and SHALL
NOT copy a slot page only to set or clear a mark. The tables SHALL be restored for a failed call, a
call that panics, and a failed flush, by undoing the writes made since the call started or since the
last successful flush, so that `A failed call changes nothing` holds as before. Dispatch SHALL read
a type key by its id without building a map. The session SHALL write the same batches as before.

#### Scenario: A one-hole dispatch copies no table
- **WHEN** a session holds thousands of strings, types and handlers, and a dispatch changes one hole
  that the next flush rewrites
- **THEN** the counted build SHALL report no table entry copied by either call, and only the slot
  pages the flush writes for the changed hole

#### Scenario: Marks copy no page
- **WHEN** a dispatch marks a computation whose kept result verifies unchanged in the next flush
- **THEN** neither call SHALL copy the slot page of that computation or of any slot above it

#### Scenario: A failed flush undoes its table writes
- **WHEN** a flush adds strings, types, templates and handlers, and then fails
- **THEN** the session's tables SHALL equal what they held after the last successful flush, and the
  next successful flush SHALL write the same batch a session that never ran the failed flush writes

#### Scenario: A panicking call leaves the tables
- **WHEN** a call writes to the tables and then panics
- **THEN** the session's tables SHALL equal what they held before the call
