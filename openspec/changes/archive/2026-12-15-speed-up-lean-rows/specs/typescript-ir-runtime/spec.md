## MODIFIED Requirements

### Requirement: TypeScript session optimizations change no output
An optimization of the TypeScript engine SHALL leave every batch, fuel count, meter count and
failure unchanged, and also every census, identity path, reload report and render-once record, so
that no golden Rust writes is written again for it. A hole whose static read set is exact MAY be
marked through its instance's dirty bitmask without recording its slot reads, and an equality check
MAY compare references before structure; a hole whose reads depend on a condition, a call or the
environment SHALL keep its run-time record. A keyed loop that runs again and gives the rows it holds
in their order, followed by new rows, MAY write its new rows without a plan of moves, as long as it
writes the changes the general path writes, and none where the general path writes none. That
append shortcut SHALL be checked against the general path's plan in the metered build, on every
session script and on the replay of the Rust stress scripts; the test SHALL fail on a difference,
and SHALL fail if no script appended to a list that held rows. The runtime's performance harness SHALL measure
`renderOnce` against `evaluateFunction` on the harness programs, the first build of the `rows`
program and a session's flushes on it, and SHALL report each measurement.

#### Scenario: A conditional read keeps its record
- **WHEN** a hole reads `a` only when `flag` is true, `flag` is false, and `a` changes
- **THEN** the hole SHALL NOT run, and the meter SHALL count no hole run for it

#### Scenario: Equal rows are found by reference
- **WHEN** a dispatch updates every 10th row of 1,000 and the iterable's other items are the same
  record values as before
- **THEN** the flush SHALL run only the holes of the 100 changed rows, as the Rust session does

#### Scenario: Rows appended to a keyed list
- **WHEN** a dispatch appends 1,000 rows to a keyed list of 1,000 whose items are unchanged
- **THEN** the flush SHALL write the batch, fuel and meter counts the Rust session writes, one
  splice at the end of the list, and SHALL run no hole of the 1,000 rows it held

#### Scenario: An append that also changes a row
- **WHEN** a dispatch appends rows to a keyed list and changes the item of a row it held
- **THEN** the flush SHALL run that row's readers of its item and SHALL write the batch the Rust
  session writes

#### Scenario: Appended rows that hold no items
- **WHEN** a dispatch appends rows to a keyed list and each new row's body is empty
- **THEN** the flush SHALL write no op for the list, as the Rust session writes none

#### Scenario: An appended key that repeats
- **WHEN** a dispatch appends to a keyed list a row whose key a held row has
- **THEN** the flush SHALL fail with `nx-ir-duplicate-key`, with the diagnostic, fuel and meter
  counts of the Rust session, and SHALL write no op

#### Scenario: A shortcut that differs from the general path fails the test
- **WHEN** the metered build's shortcut check is on and an appended rerun gives changes other than
  the general path's for the same rows
- **THEN** the session test SHALL fail, naming the script and the step
