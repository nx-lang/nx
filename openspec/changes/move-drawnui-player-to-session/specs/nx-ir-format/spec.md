## ADDED Requirements

### Requirement: A record declaration carries its key fields behind `record-keys-v1`
A record declaration whose type has a key clause, its own or inherited (`type-keys`), SHALL carry
its key fields as a trailing list of the declaration's field indexes, in the key clause's written
order. A module that holds such a declaration SHALL list the required feature `record-keys-v1`, and
a module that holds none SHALL NOT. The compiler SHALL write the list for every record declaration
it emits whose type has a key clause, whether or not a loop of the program uses the key. A reader
SHALL validate the list as it validates the declaration's other indexes: each index names a field of
the declaration, none repeats, and the list is not empty. It SHALL refuse a declaration with a key
list in a module that does not list `record-keys-v1`, with the malformed-image diagnostic naming the
feature. A runtime that does not key session realized items SHALL accept the feature and ignore the
list after validating it.

#### Scenario: A keyed record declares its key fields
- **WHEN** a module declares `type Contact = { key email name: string email: string }` and emits its
  record declaration
- **THEN** the declaration SHALL carry the key list `[1]`, and the module SHALL list `record-keys-v1`

#### Scenario: An inherited composite key
- **WHEN** `abstract type Member = { key { workspace email } email: string workspace: string }` and
  `type Admin extends Member = { level: int }` are emitted, with `Admin`'s fields in that order
- **THEN** `Admin`'s declaration SHALL carry the indexes of `workspace` and then `email`

#### Scenario: A record without a key clause carries none
- **WHEN** a module's only record type has no key clause
- **THEN** its declaration SHALL carry no key list, and the module SHALL NOT list `record-keys-v1`

#### Scenario: An undeclared feature is refused
- **WHEN** an image holds a record declaration with a key list and its module does not list
  `record-keys-v1`
- **THEN** opening it SHALL fail with the malformed-image diagnostic naming `record-keys-v1`, in both
  IR runtimes
