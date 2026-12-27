## MODIFIED Requirements

### Requirement: Property-list fragments type check possible property paths
Type checking SHALL validate each possible property path produced by conditional property
fragments. A required property MUST be provided on every reachable path, by a written property or by a
spread that always sets it. A duplicate property MUST be rejected when two written bindings for the same
property can occur on the same path; where one of them comes from a spread, the rules of `property-spread`
apply instead. The same property MAY appear in mutually exclusive branches.

#### Scenario: Required property supplied by every branch is accepted
- **WHEN** a component requires `label:string`
- **AND** a call site contains `<Button if primary { label="Save" } else { label="Cancel" } />`
- **THEN** type checking SHALL accept the invocation because every branch supplies `label`

#### Scenario: Required property missing on one branch is rejected
- **WHEN** a component requires `label:string`
- **AND** a call site contains `<Button if primary { label="Save" } else { } />`
- **THEN** type checking SHALL reject the invocation because one reachable branch omits `label`

#### Scenario: Same property in mutually exclusive branches is accepted
- **WHEN** a component accepts `tone:string`
- **AND** a call site contains `<Badge if isError { tone="danger" } else { tone="neutral" } />`
- **THEN** type checking SHALL accept the invocation because only one `tone` binding can occur at
  runtime

#### Scenario: Static property colliding with conditional branch is rejected
- **WHEN** a component accepts `tone:string`
- **AND** a call site contains `<Badge tone="neutral" if isError { tone="danger" } />`
- **THEN** type checking SHALL reject the invocation because `tone` can be supplied twice on the
  `isError` path

#### Scenario: Duplicate properties on the same branch are rejected
- **WHEN** a component accepts `tone:string`
- **AND** a call site contains `<Badge if isError { tone="danger" tone="warning" } />`
- **THEN** type checking SHALL reject the invocation because one reachable path supplies `tone`
  twice

#### Scenario: A spread supplies a required property
- **WHEN** a component requires `label:string`
- **AND** a call site contains `<Button ...saved />` where `saved` is a `Button.Props`
- **THEN** type checking SHALL accept the invocation because the spread always sets `label`

### Requirement: Property-list fragments evaluate to active invocation properties
Runtime evaluation SHALL evaluate property-list fragments into the ordered active property bindings
for the selected execution path before invoking the target component, function, record, or union
case constructor. Two written bindings for one property SHALL never reach runtime evaluation. Where a
spread takes part, evaluation SHALL apply the bindings in their written order, so that the later one wins.

#### Scenario: Simple conditional selects then properties
- **WHEN** a component call contains `<Button if enabled { label="Save" } else { label="Disabled" } />`
- **AND** `enabled` evaluates to true
- **THEN** runtime evaluation SHALL invoke `Button` with property `label="Save"`

#### Scenario: Simple conditional selects else properties
- **WHEN** a component call contains `<Button if enabled { label="Save" } else { label="Disabled" } />`
- **AND** `enabled` evaluates to false
- **THEN** runtime evaluation SHALL invoke `Button` with property `label="Disabled"`

#### Scenario: Match fragment selects matching arm properties
- **WHEN** a component call contains `<Notice if state is { LoadState.failed => message=state.message else => message="" } />`
- **AND** `state` evaluates to `LoadState.failed`
- **THEN** runtime evaluation SHALL invoke `Notice` with `message` set from the failed case
