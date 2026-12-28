---
title: 'Elements'
description: 'Markup syntax, attributes, and advanced element capabilities in NX.'
---

This page describes element syntax and attribute rules. For full grammar, see [nx-grammar.md](https://github.com/nx-lang/nx/blob/main/nx-grammar.md#elements).

## Basic Elements

```nx
type User = { name:string }

let <UserForm user:User isLocked:boolean /> =
  <form>
    <Button variant="primary">Click Me</Button>
    <Input value={user.name} disabled={isLocked}/>
  </form>
```

- A property value needs no braces when it is a literal, a negated numeric literal, a
  [union case name](/reference/syntax/types#short-case-names), a record or a case
  [by position](/reference/syntax/types#records-by-position), or a single element: `variant="primary"`, `count=3`,
  `tone=primary`, `at=(10, 20)`, `turn=rotate(45)`, `padding=<Thickness Left=4.0/>`.
- Braces hold any other expression, and they hold sequences: `value={user.name}`,
  `points={ <Point x=0 y=0/> <Point x=1 y=1/> }`. A sequence keeps its braces even when it holds a
  single item, which is also how a sequence-valued property formats.
- Attribute names are case-sensitive and must match the component signature.

## Nested Markup in Attributes

```nx
<Tooltip
  tip=<span:>
    <strong>Bold</strong> and <em>italic</em> text
  </span>
>
  Hover over me
</Tooltip>
```

Attributes may contain markup as values when the parameter type accepts elements.

## Conditional Property Fragments

Property lists can include conditional fragments. A fragment contributes zero or more properties
to the invocation before the target component, function, record, or union case is bound.

```nx
let <DialogButton primary:boolean /> =
  <Button
    if primary {
      label="Save"
      tone="strong"
    } else {
      label="Cancel"
      tone="neutral"
    }
  />
```

Condition-list fragments choose the first true arm:

```nx
let <StatusBadge isError:boolean isWarning:boolean /> =
  <Badge
    if {
      isError => tone="danger"
      isWarning => tone="warning"
      else => tone="neutral"
    }
  />
```

Match-style fragments use the same union case validation and local identifier narrowing as value
matches:

```nx
type LoadState =
  | idle
  | failed { message:string }

let <StatusNotice state:LoadState /> =
  <Notice
    if state is {
      LoadState.failed => message={state.message}
      else => message=""
    }
  />
```

Required properties must be supplied on every reachable branch. Duplicate property names are
rejected when they can occur on the same path, including a direct property plus a conditional
branch property. The same property name is allowed in mutually exclusive branches.

Content properties follow the same rules. Body content conflicts with a named content property on
any reachable branch, while mutually exclusive named content-property branches are accepted.

## Property Spreads

`...X` sets one property for each field of the record `X`:

```nx
type Look = { padding: int radius: int }
external component <Box padding: int = 0 radius: int = 0 note?: string />

let cardLook = <Look padding=8 radius=4 />

let root() = <Box ...cardLook padding=24 />
```

```nx output
<Box padding=24 radius=4 />
```

It works on every element: components, functions, records, union cases and elements with no declaration.
A name or a dotted path needs no braces, `...theme.card`; anything longer does, `...{cardLook(12)}`.

**`...props`** passes a component's own props on, as `{...props}` does in React, but sets only the
properties that the element has. So one that is meant for the outer component never leaks into the inner
one:

```nx
abstract external component <UIElement opacity: float64 = 1 grow: float64 = 0 />
external component <Pressable extends UIElement enabled: boolean = true content child?: UIElement />
external component <Text extends UIElement text: string />

component <Tag extends UIElement label: string /> = {
  <Pressable ...props opacity={opacity * 0.5}><Text text={label} /></Pressable>
}

let root() = <Tag label="New" grow=1 />
```

A component with a body gets a warning when an inherited prop is neither read nor passed on.
[`props`](/reference/syntax/functions#props) is described with components.

**Later wins**, as in React and in a JavaScript object. A property that can never count, because a spread
after it always sets it, is an error:

| Written | `padding` is |
| --- | --- |
| `...cardLook padding=24` | 24 |
| `padding=24 ...cardLook` | an error: `cardLook` always sets it |
| `padding=24 ...changes`, where `changes` is an update record | the value in `changes`, if it holds one, else 24 |
| `...a ...b` | `b`'s value where it sets one, else `a`'s |

**An update record sets what it holds**, so a `T.Props.Update` is a shared look that may leave anything
out. A field that it clears empties the property. It never counts as supplying a required property, since
it may not hold it.

```nx
external component <Label text: string size: int = 14 color?: string />

let quiet = <Label.Props.Update size=12 color="#666666" />

let root() = { <Label text="One" ...quiet /> <Label text="Two" ...quiet size=20 /> }
```

```nx output
<Label color="#666666" size=12 text="One" />
<Label color="#666666" size=20 text="Two" />
```

- Each field is checked as if its value were written there. A field that the element has no property for
  is an error, except from `...props`. An element with no declaration takes every field.
- A field can't set a handler.
- An optional record, `T?`, sets nothing when it is empty.
- A spread can stand in a [conditional fragment](#conditional-property-fragments), and an expression in
  braces is evaluated only when its fragment applies.
- Body content wins over a spread of its property.

## Namespaces

```nx
<UI.Controls.Button variant="primary">Click</UI.Controls.Button>
```

Namespaces qualify element names and help avoid collisions in large libraries.

A tag that starts with a value, `<theme.button label="Save" />`,
[calls the function](/reference/syntax/functions#invoking-a-function-typed-value) found there.

## Complex Attribute Expressions

```nx
type Check = <function value:string />: boolean
type Rule = { field:string check:Check }

let notBlank(value:string): boolean = { value != "" }

let <SignupForm isLoading:boolean hasErrors:boolean /> =
  <Form
    rules={ <Rule field="email" check={notBlank}/> <Rule field="name" check={notBlank}/> }
    className={"form" + (if isLoading { " loading" } else { "" }) + (if hasErrors { " error" } else { "" })}
  >
    Form content
  </Form>
```

Expressions, conditionals, sequences, and function values are valid attribute values. A function is
passed by name, as a [function value](/reference/syntax/functions#functions-as-values).

## Styling

```nx
let <StyledButton variant:string = "primary"  content body:Element /> =
  <button
    style=<Style
      backgroundColor={if (variant == "primary") { "#007bff" } else { "#6c757d" }}
      color="white"
      border="none"
      padding="8px 16px"
      borderRadius="4px"
      cursor="pointer"
    />
  >
    {body}
  </button>
```

Inline styles follow the same attribute rules as other properties.
When a declaration marks exactly one property with `content`, element body content binds to that
property during invocation.

## Objects as Attributes

```nx
type User = { id:string name:string email:string }
type Point = (x:int, y:int)

external component <DrawingCanvas points:Point+ />

let card = <UserCard user=<User id="456" name="Jane" email="jane@example.com"/> />
let canvas = <DrawingCanvas points={ <Point x=10 y=20/> <Point x=30 y=40/> } />
let shorter = <DrawingCanvas points={(10, 20) (30, 40)} />
```

Attributes may receive typed objects or sequences when the signature permits. A single object
stands on its own; a sequence goes in braces. A type whose fields are declared in parentheses, as `Point`
is, can be written [by position](/reference/syntax/types#records-by-position).

Element-shaped construction also builds patches. Every record `T` has an update record `T.Update`
whose fields are all optional, so the element names only the fields that change. A component is
not a record and has no `T.Update`; inside a component `<State.Update ... />` patches its state:

```nx
type User = { name:string email?:string }

<ProfileEditor changes=<User.Update email={} /> />
```

Here `email` is cleared — present and empty, encoded as JSON `null` — and every other `User` field
is left as it was; the value carries only the `email` key. Clearing is allowed only for a field
declared optional, such as `email?:string`. See [Updating state](/reference/syntax/functions#updating-state).

## See also
- Language Tour: [Elements](/language-tour/elements)
- Grammar: [nx-grammar.md – Elements](https://github.com/nx-lang/nx/blob/main/nx-grammar.md#elements)
