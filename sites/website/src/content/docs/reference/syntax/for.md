---
title: 'for'
description: 'Iteration patterns available in NX.'
---

`for` transforms a source sequence into a new sequence by evaluating the body per element. See [nx-grammar.md](https://github.com/nx-lang/nx/blob/main/nx-grammar.md#elements) for formal syntax.

## Value Form

```nx
type Image = { url:string title:string }

let gallery(images:Image+) = {
  for image in images {
    <img src={image.url} alt={image.title}/>
  }
}
```

- `for` returns a sequence.
- The loop variable is scoped to the body.

## Item + Index Form

```nx
type Item = { label:string }

let stripedRows(rows:Item+) = {
  for row, index in rows {
    <tr className={if (index % 2 == 0) { "even" } else { "odd" }}>
      <td>{row.label}</td>
    </tr>
  }
}
```

- The item comes first; the optional second identifier receives its zero-based index.
- Use this form when an item's position matters, as for styling alternate rows. To tell items
  apart, use a [key](#keyed-loops) instead.

## Counting with a range

`for` also iterates a **range**, so counting needs no list:

```nx
let squares = { for i in 0..4 { i * i } }        // 0 1 4 9
let pages = { for page in 1..=3 { page } }       // 1 2 3
let <Stars count:int /> = { for i in 0..count { <Star /> } }
```

- `a..b` counts from `a` up to but **excluding** `b`; `a..=b` includes `b`. Both build the built-in
  [`Range`](/reference/syntax/types#ranges) type.
- The item is each integer in turn, at the range's own integer type, and the optional index counts
  from zero as it does over a list.
- An empty or reversed range yields nothing: `0..0`, `5..2` and `1..=0` each produce no items.
- Only a range of an integer type — `int`, `int32` or `int64` — iterates. `for x in 0..2.5` is a type
  error rather than a guessed step.
- The range is never turned into a list first, so `for i in 0..n` costs one body evaluation per item
  and nothing else.

A range value from anywhere iterates, not only one written with the operators:

```nx
let span:<Range T=int/> = <Range T=int start={2} end={4} endInclusive={true} />
let items = { for i in span { i } }              // 2 3 4
```

## Keyed loops
A loop has a **key** that tells its items apart. By default it is the item type's
[key clause](/reference/syntax/types#keys):

```nx
type Member = {
  key email

  email: string
  name: string
}

let names(members: Member+) = { for m in members { m.name } }   // keyed by m.email
```

A loop over a type with no key clause has no key. To give it one, or to use another key than the
type's, write `key` and an expression after the iterable:

```nx
type Member = { key email email: string name: string workspace: string }

let byName(members: Member+) = { for m in members key m.name { m.email } }
let composite(members: Member+) = { for m in members key { m.workspace m.email } { m.name } }
let stars(count: int) = { for i in 0..count key i { i } }
```

- A written key is one value of a [key type](/reference/syntax/types#key-types), or a braced list
  of them for a composite key. A one-item brace is that item, and an empty one, `key {}`, is
  `invalid-for-key`.
- The first brace after `key` is the key and the next one is the body, so `key { m.workspace
  m.email } { … }` is a composite key followed by the body.
- The key sees the item and the index, so `for m, i in members key i` keys each item by its
  position. That is how a loop opts out of its type's key.
- Write `key` on the loop's header line, after the iterable.
- A list of keyed items must not repeat a key. A list that can show the same item twice, such as
  a list joined with itself, needs another key, or `key i` on the loop.
- A key does not change what the loop yields: `names` above gives the same list with or without
  `Member`'s key clause.

The key is recorded in the compiled program for a runtime that keeps a loop's rows by key, so that
an item that moves keeps its row. No runtime does that yet: today the key changes no value and costs
nothing, and a repeated key is not reported.

## Filtering While Iterating
Because `if` is also an expression, you can yield optional values inside the loop. Returning nothing from a branch omits that item.

```nx
type Person = { name:string age:int }

let adults(people:Person+) = {
  for person in people {
    if person.age >= 18 { person }
  }
}
```

## Nested Loops
Compose loops by nesting `for` expressions without reaching for imperative constructs. A sequence
never holds another sequence, so a grid is a sequence of records that each hold a row's cells:

```nx
type GridRow = { cells:int+ }

let cells(grid:GridRow+) = {
  for row in grid {
    for cell in row.cells {
      <Cell value={cell}/>
    }
  }
}
```

The result is flat: each inner `for` contributes its items to the outer one's sequence.

## See also
- Language Tour: [Expressions & Control Flow](/language-tour/expressions)
- Reference: [if](/reference/syntax/if)
- Grammar: [nx-grammar.md – Elements/for](https://github.com/nx-lang/nx/blob/main/nx-grammar.md#elements)
