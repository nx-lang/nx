## ADDED Requirements

### Requirement: An `envContent` node is a hole
An `envContent` node SHALL never be a construction node. In a template it SHALL be an items hole when
it is a content item of a field that admits many items, and a value hole when it is the whole body of
a single-valued content field or the value of a property. Its body, when it is a construction node,
SHALL be the root of a template of its own; otherwise the construction nodes in it SHALL root
templates as they do under any hole. A consumer that rebuilds a value from templates SHALL
yield, for such a hole, the markup formula that evaluating the node gives, and SHALL NOT instantiate
the template beneath it until the formula is run.

#### Scenario: Deferred markup splits the template
- **WHEN** a component's body renders `<main><Box><b>{env.mode}</b></Box></main>`, where `Box` is an
  authored component
- **THEN** the `main` and `Box` template nodes SHALL be one template, and `Box`'s content SHALL hold
  one items hole whose node is the `envContent` node
- **AND** the `b` SHALL be the root of a template of its own
