## ADDED Requirements

### Requirement: An `envContent` node is a hole
An `envContent` node SHALL never be a construction node. In a template it SHALL be an items hole when
it is a content item of a field that admits many items, and a value hole when it is the whole body of
a single-valued content field or the value of a property. Each construction node beneath it that is
not a property value or content item of another construction node beneath it SHALL be the root of a
template of its own. A consumer that rebuilds a value from templates SHALL yield, for such a hole, the
content formula that evaluating the node gives, and SHALL NOT instantiate the templates beneath it
until the formula is run.

#### Scenario: Content that reads the environment splits the template
- **WHEN** a body renders `<main><Box><b>{env.mode}</b></Box></main>`, where `Box` is an authored
  component
- **THEN** the `main` and `Box` template nodes SHALL be one template, and `Box`'s content SHALL hold
  one items hole whose node is the `envContent` node
- **AND** the `b` SHALL be the root of a template of its own
