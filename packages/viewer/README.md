# @nx-lang/viewer

An `<nx-viewer>` custom element that shows NX source as a reading: the document's own text, with each
element read the way a design tool's layers read rather than as tags. An element whose properties
fit on one line reads as its name and properties; one whose properties do not, or that holds
elements, reads as a group under its name, with no angle brackets or closing tag; values lose their
quotes; and the rest reads as written, in the colors of the host's editor. It has no framework dependency and keeps its
markup and styles in a shadow root, so it drops into a plain page, a React app, a docs site or a VS
Code webview alike.

What it shows is the source tree the NX language service answers for a document: `sourceTree(uri)`
on a language snapshot of [`@nx-lang/sdk-wasm`](../../bindings/wasm/README.md), or the same query
through any `NxLanguageService`. With nothing folded, the reading keeps every node: each node of the
tree is rendered once and carries its key, so a host can move between the reading and its editor.
What is folded is not rendered, and selecting a node folded away opens what hides it.

## A plain page

```html
<nx-viewer id="reading"></nx-viewer>

<script type="module">
  import "@nx-lang/viewer";
  import { createNxHost, compileNxModule } from "@nx-lang/sdk-wasm";
  // With a bundler such as Vite; otherwise, wherever the page serves the package's `nx.wasm`.
  import nxModuleUrl from "@nx-lang/sdk-wasm/nx.wasm?url";

  const text = `type User = { id:string name:string? active:bool = true }

let users = {
  <User id="1" name="Ada" />
}`;
  const host = createNxHost(await compileNxModule(fetch(nxModuleUrl)));
  const snapshot = host.createLanguageSnapshot([{ uri: "nx:///user.nx", source: text }]);
  const viewer = document.getElementById("reading");
  try {
    viewer.text = text;
    viewer.tree = snapshot.sourceTree("nx:///user.nx", { visualizers: {} });
  } finally {
    snapshot.dispose();
  }
</script>
```

The type reads as written, and the element reads `User  id=1  name=Ada`.

Importing the package defines the element. Where there is no DOM, as in a server render, importing
it does nothing, and `defineNxViewerElement(registry)` defines it in a registry of your choosing.

## React

React 19 passes properties to custom elements directly, so no wrapper is needed:

```tsx
import { useEffect, useRef } from "react";
import "@nx-lang/viewer";
import { NX_SELECT_EVENT, type NxSelectDetail, type NxViewerElement } from "@nx-lang/viewer";
import type { SourceTree } from "@nx-lang/language-protocol";

export function Reading(props: { tree: SourceTree; text: string; onSelect: (key: string) => void }) {
  const viewer = useRef<NxViewerElement>(null);
  useEffect(() => {
    const element = viewer.current!;
    const listener = (event: Event) => props.onSelect((event as CustomEvent<NxSelectDetail>).detail.key);
    element.addEventListener(NX_SELECT_EVENT, listener);
    return () => element.removeEventListener(NX_SELECT_EVENT, listener);
  }, [props.onSelect]);
  return <nx-viewer ref={viewer} text={props.text} tree={props.tree} />;
}
```

Set `text` before `tree`, as above: each renders, and the tree is read against the text. Declare the
element for JSX once in your app:

```ts
import type { NxViewerElement } from "@nx-lang/viewer";

declare module "react" {
  namespace JSX {
    interface IntrinsicElements {
      "nx-viewer": React.DetailedHTMLProps<React.HTMLAttributes<NxViewerElement>, NxViewerElement> &
        Partial<Pick<NxViewerElement, "tree" | "text" | "colors" | "icons" | "folded" | "stale" | "selection">>;
    }
  }
}
```

## Properties and attributes

### Rows and inspectors

Each composition element reads as one row, as a design tool's layer list does: its icon, its kind
and one value that names it, with no label. That value is the visualizer's `title`, such as a
button's label; else the text the element holds, such as that of `<Text>NX graphics</Text>`; else
its `id`. An element with none of these shows its icon and kind alone. The value reads on one line,
faded where it is cut. Clicking it opens the element's inspector with that property's field ready to
edit; every other property is edited in the inspector.

A row starts open, its inspector under it, and its chevron folds what it sets with what it holds. An
item another row's content holds starts as one line instead: selecting it opens its inspector, and
**Pin** keeps that open while another row is selected, so two elements can be compared. Its
visualizer's `collapsed=false` starts it open, and `collapsed=true` starts any row as one line.
Clicking the selected row, or pressing Enter, closes and reopens its inspector. The inspector lists the element's properties one to a line, each label beside its value:
the label from its visualizer, or else one derived from its name, so
`outerRadius` reads `Outer radius`. Labels share a column as wide as the longest, up to 40% of the
inspector. A value over several lines, such as a list of elements, reads under its label. Only the
properties the element sets show, and its title property. A quiet `+3` at the end of the element's
header line, there while the pointer is over the element or the selection is in it, counts the rest;
clicking it, or pressing `+`, lists them, each with its default, or else its choices or its type, and
its doc comment's first paragraph. Booleans read as checkboxes. A short element value, such as
`<Rect x=0 y=0 width=400 height=240/>`, reads its properties on its label's line as
`X 0  Y 0  Width 400  Height 240`, each edited there, with no kind where its property's type implies it;
a visualizer's `inline=true` or `inline=false` decides instead. A value written in braces keeps them,
quiet, so `{width / 2}` reads as computed; a reference to a color, as `{blue}`, leads with its swatch,
and its `⋯` menu's Go to selects the `let` it names. An element value reads on its label's line, its
fold left of the label, then its icon and its kind, a quiet chip, only where the property's type
leaves the kind open: `Standalone appearance  Focused standalone chat appearance`. A kind reads in
words, or by its visualizer's `label`. A union's case reads as its bare name, as written, however
source qualifies it; on a property's line, the description its union's `UnionVisualizer` gives it
follows, quieter: `Kind  person  round mark`. Element values start unfolded in place, under their label, a step in; [Folding](#folding) says which start folded. Dragging a number field's label scrubs its value: Shift steps ten
times faster, Alt ten times finer, and the change commits once, as one undo step.

```ts
import { NX_DETAILS_EVENT, type NxDetailsDetail } from "@nx-lang/viewer";

viewer.detailsState = { pinned: [] };
viewer.addEventListener(NX_DETAILS_EVENT, (event) => {
  const { state, selection } = (event as CustomEvent<NxDetailsDetail>).detail;
  // Keep these alongside folds when switching between Visual and Source.
  rememberDetails(state, selection);
});
```

`detailsState` holds the `pinned` keys and an optional `suppressed` key, the selected row whose
inspector the reader closed. Assigning `undefined` clears them, and assigning state does not echo an
event. Reader changes and source-update reconciliation emit `nx-details` (`NX_DETAILS_EVENT`) with
`{ state, selection }`. The host should restore state before selection, and give a different
document an element of its own, with no state. These are view choices, separate from source edits, undo and share data. An
invalid entry keeps its inspector open until it is fixed or cancelled. Hosts should call
`finishEditing()` before hiding Visual; it commits a valid editor and returns false when an invalid
entry must stay visible.

Pins follow moved items; source changes keep unambiguous identities and clear ambiguous ones. A
deleted pin is not brought back by undo. Expressions stay source expressions; Visual does not run or
need a preview.

`collapseAll()` and `expandAll()` affect outline folds and leave pins, and inspectors a selection opens, as they are. The
rows form a tree (`role="tree"`): arrows move between rows, Tab goes into the open inspector, and the
selected row's pin button is a Tab stop. Inspectors stay available with `editable = false`.

With every outline fold expanded and every inspector open, the reading draws every source-tree node
exactly once.

### Property reference

| Name        | Kind                   | Meaning                                                                      |
| ----------- | ---------------------- | ---------------------------------------------------------------------------- |
| `tree`      | property               | The `SourceTree` to show                                                     |
| `detailsState` | property            | Pinned keys and the optional suppressed row; undefined clears them           |
| `text`      | property               | The document's text, which the tree's byte ranges index                      |
| `colors`    | property               | The text's colors, as ranges over `text`, from the host's highlighter        |
| `icons`     | property               | Draws an icon by its Lucide name, for each element that starts a line of its own; no icons without it |
| `markdown`  | property               | Renders a doc comment's Markdown for the hover cards, as a `Node`; a built-in renderer without it |
| `folded`    | property               | The keys of what is folded; `undefined`, the default, folds [what starts folded](#folding) |
| `stale`     | property and attribute | The reading is muted and badged "Out of date"; selection still works         |
| `selection` | property               | The selected node's key; setting it scrolls the node into view               |
| `editable`  | property               | Values edit in place, and edits fire `nx-edit`; off by default               |
| `liveTypingDelay` | property         | How long typing pauses, in ms, before its entry goes live; 300 by default, 0 for every keystroke; `undefined` puts back 300 |

## How it reads

How an element reads depends on the pane's width, not on where the source breaks its lines. The
element measures what fits as it draws, and again once a change in the pane's width settles (not on
every step of a dragged divider) or its fonts load, keeping what is at the top where it was.

- **An element whose properties fit on one line** reads as a line: its icon and name, its title's
  value alone, each other attribute as `name=value`, and any text it holds. So does one with a single
  property, which wraps if it must.
- **An element that holds elements, or whose properties do not fit on one line,** reads as a group:
  a header with its icon, its name in bold and its id; its properties on the header as `name=value`
  when they fit there (with `idPosition=end`, the id follows them), or else a row for each, names in
  one quiet column and values in another; then what it holds, indented. A property whose value needs
  lines of its own, such as a list, has a row either way. There are no angle brackets and no closing
  tag. A bracket runs down the group from under its name and turns right at its end. A value of
  several lines reads under its name, and so does every value in a pane narrower than about 64
  characters.
- **A property's element value** (`Padding=<Thickness …/>`) reads on its row, as a line, when it fits
  there, and otherwise, or when it holds elements, as a group under the property's name.
- **A line that shares its line**, with a property's name or a `let`, keeps a quiet `<` and `/>` to
  show where it starts and ends. Alone on its line, in a place typed exactly as its kind (a `Choice`
  in `choices: Choice+`), it leaves out its name, which its icon carries.
- **What a group holds** reads an item to a line. An `if` or a `for` block reads as written, its
  later lines indented from its own start, and so does an element a group cannot show, such as one
  with a comment inside an attribute. A blank line between two items, and the space between two
  siblings where either is a group, becomes a little room. Rows have no room between them: each is one
  source line tall, so a list of rows and the `if` and `for` lines among them keep a steady rhythm.
- **Values**: strings lose their quotes, and booleans read ✓ and ✗. A string typed `uitext` (an alias
  `type uitext = string`, or any alias that leads to it) reads as text shown to people, in the prose
  font. A string a visualizer names as an element's `id`, or formats as `id`, reads as one quiet token; a
  string formatted as `color` reads with a swatch.
- **Everything else** (declarations, function bodies, comments) reads as written, in `colors`.
- **Long lines** wrap a step in from where their unit starts: a row's value, a line with a single
  property, and an item a group holds as written. Code read as written
  elsewhere keeps its lines.

## Visualizer declarations

Ask the language service for the tree with `visualizers`, and the declaration table carries each
declaration's resolved visualizer, from the `visualizer` declarations of the document's program and of any
host modules named:

```ts
viewer.tree = snapshot.sourceTree("nx:///survey/form.nx", { visualizers: { modules: ["tenant/visualizers.nx"] } });
```

The reading uses an element visualizer's `title` (its value reads alone on the element's line), `id` and
`idPosition` (the id reads as a quiet token after the name, or last on the line), and `icon` (the
Lucide icon the element starts with; a kind inherits it), a value's `format` of `id` or `color`, and
each property's editor hints (see [Editing](#editing)). The order of an element visualizer's
`properties` is the order in which a selected element lists the properties it does not write.

## Icons

The element draws no icons of its own. Give it a function that draws one by its Lucide name, and every
element that starts a line of its own starts with an icon: the one its visualizer's `icon` names, or, when
there is none or the function draws nothing for that name, one for its kind (`component`, `box` for a record, `zap` for an action, `tag` for a union case,
`square-function` for a function). The playground loads Lucide apart from the rest of its code:

```ts
import { icons, createElement } from "lucide";

viewer.icons = (name) => {
  const node = icons[name.replace(/(^|-)([a-z0-9])/g, (_, _dash, letter) => letter.toUpperCase())];
  return node === undefined ? undefined : createElement(node);
};
```

## Folding

A group folds to its header, followed by its title or a count of what it hides, such as
`7 properties · 1 child`, and a declaration written over several lines folds to its first line. The
children are counted as the group shows them open: each element, and each expression that gives
elements, such as `{Children}`, once; inside an `if`, a match or a `for`, what every branch or its
body writes. Text and comments are not children. A run of declarations that support the document
(imports, types, actions, components with no body of their own, external or abstract, visualizer
declarations, and functions other than `root` and element functions) folds to one line that says what it holds, such as `8 types · 13
components · 2 visualizers`. `if` and `for` blocks don't fold.

Until the host or the reader folds anything, elements start open, but for:

- those runs and their declarations, so a document opens on its own content. A document that holds
  nothing else, as a file of types, starts open;
- an element value, or a row that would start open, whose line shows all it sets, one to four simple
  values, as `X 0  Y 0  Width 400  Height 240`; a value that sets nothing too;
- an element whose visualizer says `collapsed=true`: a kind that comes in lists, takes many lines and
  is known by its title, such as a question.

An element of a collapsed kind opens while the selection is in it and closes when the selection
leaves, so moving through a list, by click or by the arrows, opens one at a time. This changes no
fold and fires no `nx-fold`. Its chevron opens it without selecting it, and it then stays open until
its chevron closes it, so two can be compared; one read as a row has a pin for this, and its chevron
folds what it holds. A click on the selected one's header closes and reopens
it. Once the reader has folded anything, an element a newer tree adds starts as above, firing
`nx-fold`. Each new tree is an edit of the last one, so give each document an element of its
own. An element's first tree folds exactly what `folded` holds.

A chevron hangs left of each unit that folds. It shows while the pointer is over the reading, and
always on what is folded. A click folds or unfolds; an Alt+click does the same to everything inside.
With a group selected, the left arrow folds it and the right arrow opens it. Selecting something
folded away opens what hides it, and folding what holds the selection keeps it folded and selects it (a run, which is not a node,
clears the selection instead). `collapseAll()` folds everything, `expandAll()` opens everything but
the values whose line shows all they set, and each change fires `nx-fold`, whose `detail.folded` lists the keys folded and `detail.selection` the selection after the fold. A host keeps them in `folded`
to show the document as the reader left it.

## Selection

A click selects the unit it falls in: a group (by its header, or the room beside its rows; the little room between two rows is the nearer one's), a row, an
element on one line, or a block such as an `if`. With `editable` set, a click on a value opens its
editor instead, and leaves the selection as it was. Outside every unit, as in a function's body, it
selects the smallest node under the pointer. Selecting fires `nx-select`, whose `detail` is
`{ key, role, range }`; `range` carries both editor positions and UTF-8 byte offsets, so a host can
put an editor's cursor at the node. Setting `selection` selects without firing the event, and a key
the tree does not hold clears it.

The selected unit and the one under the pointer are drawn as full-width rows behind the text, a
selected group's first line stronger than the rest of it. From the keyboard, the reading takes focus,
the up and down arrows walk the units, the left arrow selects the group holding the selected unit, and
the right arrow the first unit it holds. A selection that is not a unit, such as a node the host
selects inside a row, moves from the unit that holds it. The selected node carries `aria-current`, and a polite live
region says what was selected.

`nodeAtSpan(tree, startByte, endByte)` finds the node whose range is exactly that span, preferring an
element. A value origin from the IR runtime carries such a span, so a host can select the source of
a value it shows.

Two helpers carry a selection between the reading and a host's editor, both in UTF-16 offsets into
the text the tree was computed from, the way JavaScript strings and Monaco's `getOffsetAt` count:

- `keyAtRange(tree, text, start, end?)` is the key of the smallest node holding the text from
  `start` to `end`, less the whitespace at either end, so a selection of whole lines finds what they
  hold; without `end`, the node at a cursor. It is `undefined` between nodes. Set it as `selection`
  when the reading is shown.
- `rangeOfKey(tree, text, key)` is where that node starts and ends. Select it in the editor when the
  editor is shown again.

Three methods of the element carry the place, so the view switched to shows the same part of the
document. Each measures from the top of what scrolls the reading, its nearest scrolling ancestor or
the page, which must be laid out (hide it with `visibility: hidden`, not `display: none`, to measure
it while the editor shows):

- `keyAtTop()` is the first node drawn at or below that top, as `{ key, top }`, `top` in pixels.
- `topOf(key)` is how far below that top the node is drawn, or the nearest drawn node holding it,
  as a folded group.
- `scrollToKey(key, top)` scrolls the reading so that node is drawn `top` pixels below it.

```ts
import { keyAtRange, rangeOfKey } from "@nx-lang/viewer";

// Into the reading: the editor's selection, and the line at the editor's top at the same height.
const selection = editor.getSelection();
viewer.selection = keyAtRange(tree, text, model.getOffsetAt(selection.getStartPosition()), model.getOffsetAt(selection.getEndPosition()));
const line = editor.getVisibleRanges()[0].startLineNumber;
const key = keyAtRange(tree, text, model.getOffsetAt({ lineNumber: line, column: model.getLineFirstNonWhitespaceColumn(line) }));
if (key !== undefined) viewer.scrollToKey(key, editor.getTopForLineNumber(line) - editor.getScrollTop());

// ...and back: the node's text, and the node at the reading's top at the same height.
const range = viewer.selection === undefined ? undefined : rangeOfKey(tree, text, viewer.selection);
if (range !== undefined) editor.setSelection(monaco.Selection.fromPositions(model.getPositionAt(range.start), model.getPositionAt(range.end)));
const atTop = viewer.keyAtTop();
const start = atTop === undefined ? undefined : rangeOfKey(tree, text, atTop.key)?.start;
if (atTop !== undefined && start !== undefined) {
  editor.setScrollTop(editor.getTopForLineNumber(model.getPositionAt(start).lineNumber) - atTop.top);
}
```

## Editing

With `editable` set, a reader changes a value where it reads, with an editor that fits its type.
The element never changes the text or the tree itself: each edit fires `nx-edit`, whose `detail` is
`{ key, edit }`, the node's key and the edit as the language service's `sourceEdit` query takes it.
The host asks its language service for the text edits, applies them to its own text, so the edit
joins its editor's undo history, and sets the new text and tree. Until it does, the edited value
reads muted; a host that sets the same tree again, as after a refused edit, has it read as before.

While a value is still changing, as with the arrows, scrubbing a number's lead, the color picker or a
pause in typing, `nx-edit` fires with `live: true` on each change, for the host to show at once,
outside its undo history. Each live value replaces the one before, and the change ends with an edit
without `live`: the value committed (Enter, leaving the field, closing the popover, or releasing a
scrub) or, when it is cancelled with Escape, the value it began from.
A host that ignores live edits sees only the commits, as before.

Typing goes live once it pauses for `liveTypingDelay`, 300 ms by default. A host that shows a change
quickly sets it to 0, so typing goes live with every keystroke. An entry being composed, as with an
input method or a dead key, goes live once it is composed. The host may draw the new text and tree
as it handles a live edit: the open field is drawn again holding what was typed, with its caret.

```ts
viewer.liveTypingDelay = 0; // every keystroke goes live
```

| Value                                              | Editor                                                        |
| -------------------------------------------------- | ------------------------------------------------------------- |
| A string, `uitext` or an id                        | A field in the value's place, holding it without quotes or escapes |
| An `int`, `float32` or `float64`, or an alias of one | A number field: the up and down arrows step by 1, Shift by 10; dragging the field's lead sideways scrubs it, committed once on release |
| A number with a unit, as `85%` or `1.5s`           | A number field with the unit beside it, which an edit keeps; a number typed with another unit its type takes changes it, and one it does not take stays in the field with a note, as `Takes ms or s`. The range, the steps and the choices read in the unit written, as `At most 100%` |
| A boolean                                          | Toggles: a click on its mark, or Space                         |
| A bare case of a union                             | A popover listing the union's cases that hold no properties, each with its description or else its doc under its name, filtered as the reader types; five or fewer list with the filter out of sight until something is typed |
| A string formatted as `color`                      | A popover with a hex field and the browser's color picker      |
| A color literal, as `#2563eb` or `#2563ebcc`        | In an inspector, its parts in place, as a design tool shows them: a click on the swatch opens the color picker, a click on the hex or the opacity edits it, and dragging the `%` sideways scrubs the opacity. Elsewhere, the same popover, with the hex of the color alone and its opacity in whole percent |
| A run of text on one line                          | A one-line field                                              |

Editor hints from the tree's visualizers shape the editors:

| Hint                                         | Editor                                                     |
| -------------------------------------------- | ---------------------------------------------------------- |
| `editor=field`                               | The number field every number has                          |
| `min`, `max`, `step`                         | Arrows and scrubbing stay in the range and step by `step`; a typed number outside it stays in the field with a note, as `At most 64` |
| `ValueChoice` content (`choices`)            | A list under a number's or a string's field: each choice's label, then its value, quieter, or the value alone when none has a label; the default's row, `Default 16`, leads it |
| `multiline`                                  | Enter breaks the line, and Ctrl or Cmd+Enter commits      |
| `placeholder`                                | Shown, quieter, in the empty field; never written         |

In any string's field Shift+Enter breaks the line, and a string written over several lines edits too.

A field with choices shows a chevron just past it, and so does the value while its property is
selected; a click on that chevron opens the field with its list. A click on the
chevron, Alt+Down, or typing lists them, typing keeping those whose label or value holds what was
typed; the current value's row is marked. While the list is closed, Up and Down step a number; while it is open, they move through it, from the current value's row,
Enter picks the active row, and Escape closes the list before the field. Picking a choice commits its
value, never its label; picking the default's row fires `{ kind: "remove" }` for the attribute, as
Reset to default does, or, for an unset property, adds nothing. The field stays typeable: a choice is a
suggestion, and any entry the field takes commits. A choice the field would refuse, as one past
`max`, stays in the field with the field's note. A color's choices lead its popover, over its hex
field.

In an inspector, pressing a number field's label and dragging left
or right scrubs the number: a step for every three pixels from the press, ten with Shift, a tenth with
Alt (never below one for a whole number), within the range. The pointer reads as a horizontal resize
there. Each new value goes live, and release commits once, as one undo step; a press that moves less
than four pixels focuses the field instead. On touch, a sideways drag on the lead scrubs and a tap
focuses. A case's chevron and a value's choices chevron sit inside the field, so nothing moves.

Only whole values edit: an attribute's value, an item of a braced list, or the value of a `let`
with no parameters. A click on a value edits it, as a form's field does, and selects its property,
so its chevron and `⋯` stay once the editor closes: a field opens with the
caret where the click fell, a boolean toggles, and a case or a color opens its popover. A selected case shows a
chevron past it, drawn and placed as a value's choices chevron is; a click
on it opens the popover, or closes it. A click on
anything else, as a property's name, selects. Enter or F2 opens the selected unit's first value
with its text selected. Enter or leaving the field commits, Escape cancels, and Tab and Shift+Tab
commit and open the next or previous value, selecting its property. An entry an editor cannot take, such as `12px` in a
number field, stays in the field, marked, and once typing pauses, or at once on Enter, a note beside
it says why. Fields take the value's own place and popovers open over the reading, so nothing else
moves. A string's field holds its value without quotes or escapes; a string with an escape other
than `\"` or `\\`, as `\n`, opens in the source instead. Where the reading shows a string without
quotes, as in a property sheet, as UI text or as an id, it reads `\"` and `\\` as the quote and
backslash they stand for; a string drawn as code, between its own quotes, reads as written.

On a selected row whose property has a default or is optional, Delete, or Cmd+Backspace (a Mac
laptop's delete key), fires `nx-edit` with `{ kind: "remove" }` for the attribute, and the element it
was on is selected. Backspace alone does not, since a reader who meant to change the text would
press it. A written row shows a quiet `⋯` at the end of its first line, in one column with every other row's, under the pointer and when selected; it opens a
menu, as do the context menu key and Shift+F10, offering Reset to default for a property with a
default (with the default, quieter, as `Reset to default  8`), Remove for an optional one, and Show in Source, which fires `nx-open` with the row's value.
A property written on a line has the same menu: a click on its name selects it, and its `⋯` shows
right after it while it is selected; Delete removes it as it removes a row.

### Named values

When the tree carries suggestions (ask for it with `sourceTree(uri, { visualizers: {}, suggestions:
true })`), a property whose type has a `suggestionKey` offers the named values of that type: the
environment's tokens first, then the enclosing component's own properties, this document's values
and those of what it imports. A union with an implicit case also offers the values that fit that
case, so a plain `fill=#2563eb` offers the color tokens. A quiet hexagon just past the value (before the `⋯` of a property on a line) shows under the
pointer, while the property is selected and while its field is open, on written and unset
properties and after a typed `let`'s value; it is not a Tab stop. A click on it, Ctrl+Space, or
Alt+Escape (Option+Esc on a Mac) opens the named-values popover: a search field over the values by
group, each with its preview (a swatch and hex for a color, the number, text or case otherwise), a
`Default` row when the property has a default, and the current name marked. Typing keeps the names
that hold every word, `.` read as a space; Up, Down and Enter choose, and Escape closes it. Previews
show default values: they follow names and environment defaults statically, not the program's
`provide`s.

Choosing fires `nx-edit` with `{ kind: "setValue", value: { kind: "name", name } }`, or
`addProperty` for an unset property; the `Default` row leaves the property out. The name then reads
as a token, `{env.space.md}`, with a swatch when its preview is a color, and a click on a token
opens the popover again. A token's `⋯` menu offers Go to for a name that starts from this document,
and Replace with value, which opens the property's own editor holding the preview; a color is
offered only inside sRGB, where it is written as hex. The host draws the button's icon when its
`icons` function draws `named-values`; otherwise the viewer draws a hexagon.

### Moving and deleting items

An element that is an item of a list (a braced sequence, as `choices={ … }`, or what an element
holds, as a flow's steps) moves within that list and can be deleted, when the list holds no text and
the item is not inside an `if` branch or a `for` body. An `if` or a `for` that is itself an item stays
where it is unless moved past, and items it makes do not move.

- **Drag.** Where the reading draws the list an item to a line, an item of two or more is dragged by
  its icon and its name: the pointer stays as it is there, a closed hand only while dragging, and the hover card ends with `Drag to
  reorder`. A press that moves 4 pixels starts the drag; a click still selects. The item is muted
  where it stands, a copy of one line follows the pointer, and a line in the selection's color marks
  the gap it would land in, above the comments directly over the item there; nothing else moves.
  Releasing on that line fires `nx-edit` with `{ kind: "move", to }`, the position the item takes;
  releasing elsewhere, beside the item, or Escape fires nothing. Near the top or bottom of what
  scrolls the reading, the drag scrolls it. A mouse, a pen and a touch all drag.
- **Keys.** With an item selected, Alt+Up and Alt+Down move it one place, in a list drawn on one line
  too; nothing happens at the ends. Delete, or Cmd+Backspace, deletes it with `{ kind: "remove" }`,
  without asking, since the host's undo takes it back, except the only item of a list whose type
  needs one or more (`Step+`).
- **Menu.** A movable or deletable item shows a quiet `⋯` at the end of its first line, in the column
  every row's is in, under the pointer and when selected; one that shares its line with others shows
  it right after it while selected. It opens a menu, as do the context menu key and Shift+F10, with Move up,
  Move down (each where the item has a neighbour that way), Delete and Show in Source, which fires
  `nx-open` with the item's key.

Items are keyed by their position (`steps[2]`), so a move changes keys. The element remembers the
moves and deletes it fired and reads the host's next tree with them: the moved item is selected,
or after a delete the item that took its place, else the one before it, else what held the list;
each fold on the list's items stays on its item, firing `nx-fold` with the new keys; and the live
region says `Moved to 3 of 8` or `Deleted`. A host sets `text` before `tree`, as it does after any
edit; a tree of the same text, as after a refusal, moves nothing. Until a tree comes, drags and the
other lists' moves and deletes wait, so a host sets the tree again after an edit it does not make
(refused, or answered with no edits). Keys pressed again before the next
tree, as Alt+Down held, fire edits keyed as the text will be once the ones before are made, so a host
that applies edits in order makes them all.

The list an element's `+N` opens holds the properties it does not write; one written under a
property-list `if` or match counts as written, and an element of a union's case offers its case's
properties. Up, Down and Enter choose one, typing filters them, and Escape closes the list. Choosing
one shows its field in its place in the inspector, dashed, with its editor open on its default; a
boolean turns to its other value at once. A commit fires `nx-edit` with the element's key and
`{ kind: "addProperty", name, value }`, and the field reads as written until the host's tree. A field
left with nothing written goes away. A property no editor takes, such as a record, fires `nx-open`
with the element's key. With `editable = false`, the list only reads.

Enter or a double-click on a value the reading cannot edit, such as an expression or a reference to
a named value, fires `nx-open` with the node's `{ key, role, range }`, for the
host to show it in its editor. With the reading focused and no editor open, Ctrl or Cmd with Z or Y
are left to the host; inside a field, they are the field's. The element fires `nx-draft`, whose
`detail` is `{ changed }`, when an open editor comes to hold an entry that differs from its value and
when it no longer does, so a host can offer Undo for an edit not yet committed: pressing it moves
the focus, which commits the field, and the host then takes that edit back.

```ts
import { NX_EDIT_EVENT, NX_OPEN_EVENT, type NxEditDetail, type NxOpenDetail } from "@nx-lang/viewer";

viewer.editable = true;
viewer.addEventListener(NX_EDIT_EVENT, async (event) => {
  const { key, edit } = (event as CustomEvent<NxEditDetail>).detail;
  const text = model.getValue();
  const answer = await service.sourceEdit({ documents: [{ uri, source: text }], uri, key, edit });
  // Applied against the text the request carried; a refusal answers no edits.
  if (answer.edits.length > 0 && model.getValue() === text) {
    editor.pushUndoStop();
    for (const { range, newText } of answer.edits) {
      editor.executeEdits("visual", [{ range: toMonacoRange(range), text: newText }]);
    }
    editor.pushUndoStop();
  }
  // ...then set viewer.text and viewer.tree from the new text, as after any edit.
});
viewer.addEventListener(NX_OPEN_EVENT, (event) => showInEditor((event as CustomEvent<NxOpenDetail>).detail.range));
```

A host applies edits in the order they fire, each against the text the one before left.
`createEditQueue` does that for a host whose editor keeps the text, as Monaco does:

```ts
import { createEditQueue, NX_EDIT_EVENT, type NxEditDetail } from "@nx-lang/viewer";

const queue = createEditQueue(
  service, // anything with the language service's `sourceEdit`
  uri,
  {
    text: () => model.getValue(),
    // Every range is in the text as it is now; applied together, as one undo step.
    apply: (edits) => {
      editor.pushUndoStop();
      editor.executeEdits("visual", edits.map(({ range, newText }) => ({ range: toMonacoRange(range), text: newText })));
      editor.pushUndoStop();
    },
    // Optional: shows a live edit at once, outside the undo history. The commit takes the preview
    // back and applies the whole change with `apply`, as one undo step.
    preview: (edits) => model.applyEdits(edits.map(({ range, newText }) => ({ range: toMonacoRange(range), text: newText }))),
  },
  (text) => showTreeOf(text), // an edit changed the text: read it at once
  () => (viewer.tree = tree), // refused, unchanged or failed: give the element its tree again
);
// A failed edit rejects here too, after onUnchanged has been called.
viewer.addEventListener(NX_EDIT_EVENT, (event) => void queue((event as CustomEvent<NxEditDetail>).detail).catch(() => undefined));
// Undo after the edits fired before it, as one pressed while a field's edit is still being asked.
const undo = () => queue.after(() => editor.trigger("visual", "undo", null));
```

An answer for text that changed while it was asked is not applied, and a failed edit does not hold
up the ones after it. A live edit is asked against the text before its change began, so previews
replace each other; one superseded before its turn is skipped, and an edit of another value, or
`after`, first records a change still open as one step. Without `preview`, live edits are ignored.

## Hover cards

Resting the pointer on a name or a value for a second opens a card that says what it is, in the
editor's hover's style, from the source tree alone, so a host wires nothing. It is shorter than the
editor's where the reading shows the rest: a component reads as its name and base, not its tag with
every property, and a property reads unqualified, with its default:

| Under the pointer                                  | The card                                                 |
| -------------------------------------------------- | -------------------------------------------------------- |
| An element's icon (its name, with no icon), or its inspector's doc line | a `component` chip, **Shape** `extends Node` as a title, and the declaration's doc |
| A property's name, on a row or a line              | `(property) Type: ShapeType = Rectangle` and its doc     |
| A title in a field, shown without its property's name | That property's card                                  |
| A union case, bare or qualified                    | `(case) ShapeType.Circle` and the case's doc             |
| A reference, a member or a call                    | `size: int`, or the function's `let twice(n:int): int`, and the doc of what it names |

A literal, a comment, punctuation and a unit's room open nothing, and so do a row's name beside its
icon and the value that names a row, so resting there to drag or select opens nothing. Once a card
has shown, the next opens at once for a second and a half, as a design tool's tooltips do. None opens
under a held button, as in a drag, nor for what the pointer pressed on, until it moves onto something else, nor
for what a scroll brings under a still pointer, until the pointer moves. The browser's own tooltips never repeat a card. The card stays while the pointer
moves onto it, so its text can be selected and its links followed, and closes once the pointer has
left both, on a press, when anything scrolls, on Escape, or when the text or the tree changes. It never moves the
selection, the folds or the scroll. With the reading focused, `i` shows the card of the selected unit
(an element's declaration, a row's property), and the live region reads it, or says "No information";
that card stays while the pointer moves, until Escape or the selection moves.

A card opens below what it describes, or above it where there is no room. It starts 8 pixels past
that thing's right end (12 past the pointer when the thing is wide, such as a doc line), so the
names and icons down the left stay readable while the reader moves down the list; it moves left
only as far as it must to stay inside the viewer.

A doc's Markdown is rendered by a small built-in renderer that makes text and elements only:
paragraphs, inline and fenced code, emphasis, lists, and links, a link only to an `http:` or `https:`
address and opening in a new tab. Anything else, raw HTML included, reads as its text. A host that
renders Markdown its own way sets `markdown`, and answers for what it returns:

```ts
viewer.markdown = (doc) => {
  const holder = document.createElement("div");
  holder.innerHTML = sanitize(marked.parse(doc));
  return holder;
};
```

## Styling

The element follows the page's `color-scheme` through `light-dark()`. These custom properties
restyle it:

| Property                              | Default                                   |
| ------------------------------------- | ----------------------------------------- |
| `--nx-viewer-source-font-family`      | the system monospace stack                |
| `--nx-viewer-prose-font-family`       | the code's font, for comments and text shown to people |
| `--nx-viewer-indent-font-family`      | the system monospace stack, so indentation keeps its width |
| `--nx-viewer-source-font-size`        | `13px`                                    |
| `--nx-viewer-source-line-height`      | `18px`                                    |
| `--nx-viewer-foreground`              | `CanvasText`                              |
| `--nx-viewer-background`              | `transparent`                             |
| `--nx-viewer-selection`               | a light or dark blue tint                 |
| `--nx-viewer-selection-inactive`      | a gray tint, when the reading is not focused |
| `--nx-viewer-hover`                   | a faint tint                              |
| `--nx-viewer-group-gap`               | `0.25lh`, the room between groups         |
| `--nx-viewer-card-background`         | white, or a dark gray                     |
| `--nx-viewer-card-border`             | a light or dark gray                      |
| `--nx-viewer-link-color`              | a light or dark blue, for a card's links  |
| `--nx-viewer-edit-hover`              | a faint tint, on an editable value under the pointer |
| `--nx-viewer-field-background`        | white, or a dark gray, inside an open field |
| `--nx-viewer-field-border`            | a light or dark blue, the ring around an open field |
| `--nx-viewer-field-selection`         | a light or dark blue, selected text in a field |
| `--nx-viewer-invalid`                 | a light or dark red, the ring around an entry a field cannot take, and the border of the note saying why |
| `--nx-viewer-quiet-color`             | a gray, for a placeholder, an element's `+N`, an unset property's default and a choice's value |

## Development

```bash
pnpm install
pnpm --filter @nx-lang/viewer test
```

The tests run the element under jsdom with `node --test`, on source trees computed through
`@nx-lang/sdk-wasm` at test time from `test/fixtures/sources.json`. The coverage test renders every
`.nx` file in the repository and fails, naming the file and the key, for any node not rendered
exactly once.
