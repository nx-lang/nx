## MODIFIED Requirements

### Requirement: Every construct of the source has a role
Each node SHALL have exactly one of these roles, covering the source shown:

- `import`: an import statement.
- `declaration`: a `let`, `type`, `action`, `component`, `visualizer` or function declaration, with its
  name; a `visualizer` declaration's name is its target as written.
- `parameter`, `stateField`, `field`, `unionCase`, `emit`: one member of a declaration, with its
  name, its declared type and, when it has one, its default as a child.
- `keyClause`: a record's key clause, with one `reference` child for each field it names, in
  written order, each referring to the record that declares the field. Its key segment SHALL be
  `$key`, which no name can spell, and its references SHALL be keyed by position, `$key[0]`,
  `$key[1]`.
- `typeReference`: a type written in the source, with the type spelled in NX.
- `element`: an element construction, with the declaration of its kind when it resolves; a union
  case's element, as `<Status.shipped … />`, refers to its union.
- `attribute`: a `name=value` attribute, or the run of element content bound to a content
  property, with the property's name.
- `spread`: a spread in a property list, with its operand as its child and the names of the properties
  that it always sets and of those that it may set, leaving out the ones that a later entry always sets.
  Of those left out it SHALL list the ones it would otherwise always set.
  Its key segment SHALL be `$spread` with its position among the element's spreads, as `$spread[0]`, which
  no property can spell. The tree SHALL have no `attribute` nodes for the properties it sets.
- `text`: a run of element text, with its text type when it has one (`markdown` in
  `<Note:markdown>`); `embed`: an `@{…}` inside it.
- `literal`: a string, number or boolean, with its value; `empty`: `{}`.
- `case`: a union case, written bare or qualified, with the case name and the union's declaration.
- `reference`: a name that refers to a declaration, a parameter, a state field or a local binding, or
  `props`, which refers to the declaration whose props it holds;
  `member`: a member access, with the member name and the object as its child.
- `operator`: a prefix, binary or postfix operator, with the operator token as written (`&&`,
  `!=`, `??`, `..=`, the `?` of `x?`) and its operands as children; `call`: a call, with the callee
  and arguments as children; `sequence`: a braced list of values, with its items as children.
- `condition`: an `if`, with its test and branches, or its arms, as children; `match`: an `is`
  expression, with the scrutinee and its arms; `matchArm`: one arm of an `is` expression or of a
  condition list, with its patterns or test and its result; `loop`: a `for`, with its bindings, its
  iterable, its key expression when it writes one, in the slot `$key`, and its body; `binding`: a name a `for` binds, its item or its index.
- `comment` and `docComment`: a comment, with its text.
- `unparsed`: a region the parser could not read.

A node SHALL carry its resolved type spelled in NX whenever the type checker gives the construct
one, and the index of the declaration it refers to in the declaration table whenever it refers to
one.

#### Scenario: An element and its attributes
- **WHEN** a document holds `<SingleChoice id="role" layout=chips allowsOther={true}>` with
  `<Choice … />` children bound to the content property `choices`
- **THEN** the tree SHALL hold an `element` node referring to `SingleChoice`
- **AND** `attribute` nodes named `id`, `layout`, `allowsOther` and `choices`, the last marked as
  bound by content
- **AND** a `literal` node with the value `"role"`, a `case` node named `chips` referring to
  `ChoiceLayout`, and a `literal` node with the value `true` marked as braced

#### Scenario: An operator keeps its token
- **WHEN** a document holds `if step == 3 && role != "engineer" { … }`
- **THEN** the tree SHALL hold a `condition` node whose test is an `operator` node with the token
  `&&`, whose operands are `operator` nodes with the tokens `==` and `!=`

#### Scenario: A handler attribute
- **WHEN** a component binds `onTapped=<State.Update count={count + 1} />` inside its body
- **THEN** the `attribute` node for `onTapped` SHALL be marked as a handler
- **AND** the `element` node for the update SHALL be marked as an update of the enclosing
  component's state

#### Scenario: Comments are nodes
- **WHEN** a document holds a line comment above a `let`
- **THEN** the tree SHALL hold a `comment` node with the comment's text

#### Scenario: A document that does not parse
- **WHEN** a document holds a declaration followed by a line the parser cannot read
- **THEN** the tree SHALL hold the declaration's nodes and an `unparsed` node covering the unread
  region

#### Scenario: A visualizer declaration
- **WHEN** a document holds `visualizer Choice = <ElementVisualizer title=label />`
- **THEN** the tree SHALL hold a `declaration` node named `Choice` and marked as a visualizer declaration
- **AND** an `element` node referring to `ElementVisualizer` and an `attribute` node named `title` whose
  value is a `case` node named `label` referring to `Choice.Property`

#### Scenario: A key clause
- **WHEN** a document holds `type Member = { key { workspace email } email: string workspace: string }`
- **THEN** the tree SHALL hold a `keyClause` node keyed `Member.$key` whose children are `reference`
  nodes named `workspace` and `email`, keyed `Member.$key[0]` and `Member.$key[1]`, each referring to
  `Member`
- **AND** the `key` keyword and the braces SHALL belong to the `keyClause` node

#### Scenario: A record keyed by a field named key
- **WHEN** a document holds `type Pair = { key key key: string value: int }`
- **THEN** the `keyClause` node SHALL be keyed `Pair.$key` and the field `Pair.key`, and no two nodes
  SHALL share a key

#### Scenario: A loop's written key
- **WHEN** a document holds `for m in members key m.email { <MemberRow member={m} /> }`
- **THEN** the `loop` node SHALL have, between its iterable and its body, a `member` child named
  `email` in the slot `$key`, whose object is a `reference` to `m`
- **AND** the `key` keyword SHALL belong to the `loop` node

#### Scenario: A spread between attributes
- **WHEN** a document holds `<Box key="a" ...cardLook padding=24 />`, where `cardLook` is a `Box.Props.Update`
- **THEN** the element SHALL have an `attribute`, a `spread` and an `attribute`, in that order
- **AND** the spread's child SHALL be a `reference` to `cardLook`, and it SHALL always set nothing and may set `Box`'s properties except `padding`

#### Scenario: A component's props
- **WHEN** the body of `component <Button extends UIElement label: string />` holds `<Pressable ...props />`, and `Pressable` has `UIElement`'s properties and no `label`
- **THEN** the spread's child SHALL be a `reference` named `props` that refers to `Button`
- **AND** the spread SHALL list `UIElement`'s properties as always set, and not `label`
