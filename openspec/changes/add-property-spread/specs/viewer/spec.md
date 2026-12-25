## ADDED Requirements

### Requirement: A spread reads as one line among an element's properties
An element's inspector SHALL show a spread as a line of its own, in its place among the properties, as `...`
and its operand in the style of a reference. Where the host has set `editable`, its menu SHALL offer to
remove it. Properties that a spread sets SHALL count among those that the element does not set, and in the
list of those, each SHALL read `from ...cardLook` in place of its default when the spread always sets it,
and beside its default when it may. Choosing one SHALL add it to the element.

#### Scenario: A shared look
- **WHEN** a reader opens `<Box ...cardLook padding=24 />`
- **THEN** the inspector SHALL show `...cardLook`, then `Padding` with 24

#### Scenario: Overriding a value
- **WHEN** the reader opens the list of unset properties of `<Tag ...saved />`, where `saved` is a `Tag.Props`, chooses `Label`, types `New` and presses Enter
- **THEN** `Label` SHALL have read `from ...saved`, and one `nx-edit` SHALL fire adding `label` with `New`
