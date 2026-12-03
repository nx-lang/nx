## ADDED Requirements

### Requirement: NX IR encodes a loop's key as a trailing operand behind `keys-v1`
NX IR SHALL encode a `for` or `forRange` node of a loop that has a key, written or taken from its
item type, with one trailing node operand after its body, the *key*:
`[13, slot, str, slot?, str?, node, node, node]`, and the same for kind `22`. Any other `for` or
`forRange` node SHALL be encoded as before, with no trailing cell, and so SHALL every `for` node the
compiler writes for a binding that is not a loop, such as the one the `with` rewrite makes. A loop
over an optional, which yields its body's value rather than a list, SHALL carry its key like any
other loop. The key node SHALL be evaluated in the loop's frame with the item slot, and the index
slot when there is one, bound to an item and its position. It SHALL read those slots only through
ordinary `slot` nodes, and SHALL yield the loop's key value:

- for a type's key of one field, the node `[14, s, f]`: a `member` node (never `optionalMember`)
  reading the field's name `f` from `s`, a `slot` node `[4, item slot, item name]`;
- for a type's key of several fields, an `array` node of those `member` nodes in clause order, each
  over its own `slot` node;
- for a written key, the written expression, and for a written one-item brace, that item.

The nodes of the key SHALL follow the nodes of the body in the node table, and precede the `for`
node, as every child does. The debug span of every node of a key taken from the item type SHALL be
the span of the loop's item binding, and the nodes of a written key SHALL carry their own spans.

The key SHALL be a child of its node for every analysis but evaluation: the required features a
module lists, the module table and the declarations a module references, the slots and overrides a
formula or an action handler captures, the templates section, the debug section and every walk a
runtime makes over a node's children. A construction inside a key SHALL be the root of a template
like any other.

A module that contains a `for` or `forRange` node with a key SHALL list the required feature
`keys-v1`, and a module that contains none SHALL NOT. The reader SHALL validate the key operand like
any node operand, and SHALL refuse, as malformed, a module that holds a key without listing
`keys-v1`, as it refuses a `standardMath` node without `standard-math-v1`, so every runtime and
`ir explain` refuse it alike. The `explain` text SHALL print a key after the iterable, as
`for <item>[, <index>] in <iterable> key <key> yield`. Adding the operand and the feature SHALL NOT
change the IR schema version or the runtime ABI.

#### Scenario: A loop over keyed items carries the key
- **WHEN** NX source declares `type Member = { key email email: string name: string }` and
  `let names(members: Member*) = { for m in members { m.name } }`
- **THEN** the body of `names` SHALL be a `for` node whose trailing operand is a `member` node
  reading `email` from a `slot` node of the item slot
- **AND** the module SHALL list `keys-v1`
- **AND** `ir explain` SHALL print the loop as `for m in members key m.email yield`

#### Scenario: A composite key is an array of field reads
- **WHEN** a loop iterates items whose type declares `key { workspace email }`
- **THEN** its key operand SHALL be an `array` node of two `member` nodes, reading `workspace` and
  then `email` from the item slot

#### Scenario: A written key on a range
- **WHEN** NX source contains `let stars(count: int) = { for i in 0..count key i { i } }`
- **THEN** the body SHALL be a `forRange` node whose trailing operand is a `slot` node of the item
  slot, and the module SHALL list both `ranges-v1` and `keys-v1`

#### Scenario: A loop with no key is emitted as before
- **WHEN** NX source contains `let squares = { for i in 0..4 { i * i } }` and no loop with a key
- **THEN** the `forRange` node SHALL have no trailing cell, the module SHALL NOT list `keys-v1`, and
  the image SHALL be the one emitted before this change

#### Scenario: A key without the feature is refused
- **WHEN** an image holds a `for` node that has a key operand and its module does not list `keys-v1`
- **THEN** opening it SHALL fail with the malformed-image diagnostic naming `keys-v1`, in both
  runtimes and in `ir explain`

#### Scenario: A loop over an optional keyed item carries the key
- **WHEN** NX source contains `let name(m: Member?) = { for x in m { x.name } }` and `Member`'s key is
  `email`
- **THEN** the `for` node SHALL carry the key `x.email`, and its value SHALL be what it is without one

#### Scenario: The key is a child for static analysis
- **WHEN** a loop's written key is `key lib.slug(m.title ?? "")`, where `lib` is another module, and
  the loop sits inside a formula override that captures locals
- **THEN** the module SHALL list `occurrence-v1` and `keys-v1`, its module table SHALL name `lib`'s
  module, and the formula SHALL capture the slots the key reads

### Requirement: A runtime that does not match rows by key does not evaluate the key
A runtime SHALL accept `keys-v1` and, when it prepares an image, validate the key operand. A
runtime that evaluates a `for` or `forRange` node only for its value, as both IR runtimes do until
one keeps rows by key, SHALL NOT evaluate the key. The value of the node, and the operations its
evaluation counts, SHALL be what they are for the same node without a key. A runtime that keeps rows
by key SHALL define when it evaluates the key and what that costs.

#### Scenario: A key changes no value and no count
- **WHEN** both IR runtimes evaluate a corpus entrypoint whose loop has a key, and the same loop
  compiled without one
- **THEN** both SHALL give the same value and count the same operations for each

#### Scenario: A key that would fail is not evaluated
- **WHEN** a loop's written key calls a function that fails for one of the items
- **THEN** evaluating the loop's value SHALL NOT fail on the key

### Requirement: NX IR declares a referenced key record as a plain record
Emitted NX IR SHALL declare a derived `T.Key` record that the program references, by constructing
one or by naming it in a type annotation, as a plain record named `<T>.Key` with the key fields in
clause order and no defaults. It SHALL need no required feature. A `T.Key` the program does not
reference SHALL NOT be declared. A loop's key operand SHALL NOT construct or reference `T.Key`, so a
program that iterates keyed items and never names `T.Key` declares none.

#### Scenario: A constructed key record is declared
- **WHEN** NX source declares `type Member = { key email email: string }` and
  `let k = <Member.Key email="a@x.dev" />`
- **THEN** the IR SHALL declare the plain record `Member.Key` with the one field `email: string`
- **AND** the construction SHALL be a `record` node targeting it, whose value carries `$type`
  `Member.Key`

#### Scenario: Iterating keyed items declares no key record
- **WHEN** NX source iterates `Member` items and never names `Member.Key`
- **THEN** the IR SHALL NOT declare `Member.Key`

### Requirement: The conformance corpus holds keyed loops
The conformance corpus SHALL hold a program, `keys`, with entrypoints that iterate: items of a
record with a key of one field; items of a record with a composite key; items of a record that
inherits its key, from a base in the same module and from a base in another module of the program,
and of a union that extends a keyed abstract record; items with a written key that overrides the
type's, of one field and composite; a written key that reads the index; a range with a written key;
a keyed loop in element position inside a component, so the templates section holds a keyed items
hole; and items of a record with no key. One entrypoint SHALL return a constructed `T.Key`, so a
host receives a value with `$type` `<T>.Key`. Its images, explained text, values and operation
counts SHALL be recorded like any corpus program's, and the images of every other corpus program
SHALL be unchanged.

#### Scenario: The keys program is in the corpus
- **WHEN** the corpus tests run
- **THEN** both IR runtimes SHALL prepare and evaluate the `keys` program's images, refuse every
  truncation of them and survive every cell overwrite, and match its recorded values and counts

## MODIFIED Requirements

### Requirement: NX IR encodes iteration over a range as its own node behind a required feature
A `for` whose iterable is a `Range` SHALL be encoded as a `forRange` node, kind `22`, with the
layout of a `for` node — item slot and name, optional index slot and name, iterable, body, and the
optional trailing key that "NX IR encodes a loop's key as a trailing operand behind `keys-v1`"
defines — whose iterable evaluates to a `Range` record. A `for` whose iterable is a sequence SHALL be
encoded as before. A module that contains a `forRange` node SHALL list the required feature
`ranges-v1`, and a module that contains none SHALL NOT, whether or not it constructs a range. The
`explain` text of a `forRange` node SHALL read as a `for` over a range. Adding the node kind and the
feature SHALL NOT change the IR schema version.

#### Scenario: A range loop is a `forRange` node
- **WHEN** NX source contains `let squares() = { for i, n in 0..4 { i * i + n } }`
- **AND** NX IR is emitted for the program
- **THEN** the body of `squares` SHALL be a `forRange` node carrying the item `i`, the index `n`, a `Range` construction and the body
- **AND** the module SHALL list `ranges-v1` among its required features

#### Scenario: Building a range without iterating needs no feature
- **WHEN** NX source contains `let r() = { 1..=5 }` and no `for` over a range
- **THEN** the emitted module SHALL NOT list `ranges-v1`

#### Scenario: A list loop is unchanged
- **WHEN** NX source contains `let doubled(items:int+) = { for item in items { item * 2 } }`
- **THEN** the body SHALL be a `for` node and the module SHALL NOT list `ranges-v1`
