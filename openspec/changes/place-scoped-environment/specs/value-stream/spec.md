## ADDED Requirements

### Requirement: A markup formula is sent as a node of the reserved content type
The schema SHALL have a type kind `6`, content. A program that can hold a markup formula in a value
the stream sends SHALL send one type of that kind, named `$content`, with module `none`, before or in
the batch of its first use, whose fields are, in order: `module` (string), `declaration` (string),
`node` (int), `fingerprint` (string), `locals` (any, an open record by local name), `$env` (record,
`*`) and `around` (record, `*`). A markup formula SHALL be a node of that type, sent with `CREATE`
like any node, wherever a field's value kind is node or any, an authored component's typed content
and prop fields included. A mirror SHALL read such a node back as the host form
`{ "$type": "$content", … }`. A host SHALL NOT run it, and SHALL hand it back unchanged, in a dispatch
value or when it initializes the child. Its fields SHALL NOT change once created; a new formula SHALL
be a new node. The reference producer SHALL write it, and the goldens SHALL hold a producer golden
whose result holds an authored descriptor with a markup formula in a prop.

#### Scenario: An unrendered descriptor carries its markup
- **WHEN** the reference producer encodes `let root() = { <Box><b>{env.mode}</b></Box> }`, where `Box`
  is an authored component with `content body: Element+`
- **THEN** the `Box` node's `body` field SHALL hold one node of the `$content` type
- **AND** the mirror SHALL read the result back equal to the result, with `body` holding the host
  form

#### Scenario: Both mirrors read the content type
- **WHEN** the Rust and JavaScript mirrors apply that golden
- **THEN** both SHALL read back the recorded values
