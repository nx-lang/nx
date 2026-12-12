## ADDED Requirements

### Requirement: The compiler marks scalar holes and alias props
A value or items hole's `extra` cell, which is `0` today, SHALL carry two marks the compiler sets:

- bit 0, *scalar*: the static type of the hole's node holds only primitive values, constant union
  cases, and sequences or optional values of these, with no record, element, fragment, component
  descriptor, handler or function in it, so that the value is never placed content;
- bit 1, *alias*: the hole is a prop of an authored component tnode, its node is a bare read of a
  parameter, loop item, loop index, prop or state field, and the compiler proved that the read's
  static type is the prop's declared type, so that normalizing the value at the prop changes nothing.

Every other bit SHALL be `0`. The reader SHALL refuse with `nx-ir-templates` a mark on a default or
spread hole, an alias mark on a hole whose tnode is not an authored component or whose node is not
a read of one of those kinds, and any other bit set. An image whose holes carry no mark SHALL stay
valid: a runtime SHALL run its holes as blocks and its props as entries.

A mark is the compiler's claim, and an image may come from a stranger. A value entry whose value is
not scalar SHALL fail the call with `nx-ir-templates-scalar`, and an alias whose value normalization
at the prop's declared type would change or refuse SHALL fail it with `nx-ir-templates-alias`; each
runtime SHALL check an alias's value when it first reads the cell and whenever the cell changes, and
SHALL make no other check of a mark.

#### Scenario: A string attribute is scalar
- **WHEN** a template holds `class={if row.id == selected { "danger" } else { "" }}` and
  `<td>{row.id}</td>`
- **THEN** both holes SHALL carry the scalar mark

#### Scenario: A prop passed straight through is an alias
- **WHEN** a loop body is `<RowView row={row} selected={row.id == selected} />`, the loop iterates a
  `RowData*` and `RowView` declares `row:RowData`
- **THEN** the `row` hole SHALL carry the alias mark and the `selected` hole SHALL carry none

#### Scenario: A widened prop is not an alias
- **WHEN** a prop `size:float` is given `size={count}` with `count` an `int` parameter
- **THEN** the hole SHALL carry no alias mark

#### Scenario: A false scalar mark fails the call
- **WHEN** a hand-made image marks scalar a hole whose node gives an element
- **THEN** the build SHALL fail with `nx-ir-templates-scalar` in both runtimes, and change nothing
