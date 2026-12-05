## MODIFIED Requirements

### Requirement: The player stays loaded across runs
The player SHALL be loaded once per page and SHALL take each later program without being reloaded.
Each run SHALL start a new session, from its initial state: no component or cell state SHALL survive
a run. A run that changes only property values SHALL update the controls already drawn, so that what
the engine holds for them, such as a scroll position, is kept. To do this, the player SHALL match the
new session's first rendered value against the controls that stand, by position, keeping a control
whose name, bound events and templated-ness are unchanged. It SHALL then take the new node ids and
tokens for the kept controls, drop the old session's cells, and have DrawnUI bind its cells again
against the new session. This match SHALL be the only whole-drawing comparison the player makes. A program handed to the player starts
from its initial state, so a run the page makes by itself SHALL hand the player nothing when the
player already holds that program.

#### Scenario: An edit does not reload the player
- **WHEN** the visitor edits a snippet and it is drawn again
- **THEN** the frame's page SHALL be the one that drew the previous run, and the player's
  WebAssembly module SHALL NOT be fetched or instantiated again

#### Scenario: A scroll position survives a value edit
- **WHEN** a snippet draws a scrolled list, and an edit changes a color in it
- **THEN** the list SHALL be drawn with the new color at the same scroll position

#### Scenario: Another shape of drawing replaces the old one
- **WHEN** an edit replaces a control with one of another type
- **THEN** the new control SHALL be drawn in its place and nothing of the old one SHALL remain

#### Scenario: One Run starts the program once
- **WHEN** the visitor runs a snippet, and the page then runs the same code by itself
- **THEN** the player SHALL be handed the program once, and state a handler changed after the Run
  SHALL still be there

#### Scenario: The player loads on first use
- **WHEN** a visitor uses the editor without ever selecting `nx-rust`
- **THEN** the player's page and module SHALL NOT be requested

#### Scenario: A run resets cell state and keeps the list
- **WHEN** a component in a cell has changed state, and the visitor edits a color and runs again
- **THEN** the list control and its scroll position SHALL be kept, and the cell SHALL show the
  component's initial state

### Requirement: Authored components and their handlers run
The player SHALL run each program as a session of the NX Rust runtime (`reactive-runtime`), started
on `root`. It SHALL draw the session's batches by applying their ops to DrawnUI for Rust controls by
node id, without walking or diffing the whole drawing. A control SHALL be kept while a batch only sets
its properties, and SHALL be built again in place when a batch changes which of its events are bound
or whether it is templated, since DrawnUI for Rust fixes those when it builds a control. The player SHALL turn each handler
on a drawn control into that control's DrawnUI for Rust event. On the event, it SHALL send the
handler's token to the session in a dispatch batch and flush. It SHALL take the batch's node ids,
tokens and cells into its tables at once, and change the controls after the event returns, since
DrawnUI for Rust holds the firing control out of the tree while its event runs. It SHALL resolve ids
through those tables, and SHALL drop an event from a control of an earlier program before it reaches
the session. An
event's payload SHALL reach the handler under the field names the catalog records for that event.

#### Scenario: A tap changes state and the drawing follows
- **WHEN** a snippet's component binds `onTapped` to an action that increments its state, and the
  visitor taps the control
- **THEN** the drawing SHALL show the incremented value

#### Scenario: A tap sets only what changed
- **WHEN** a tap changes one label of a component of 65 controls
- **THEN** the player SHALL set that label's text and touch no other control
- **AND** the time the event costs SHALL be recorded beside the 709 µs the instance tree took

#### Scenario: Components below the root keep their own state
- **WHEN** a snippet draws two uses of a stateful component, and the visitor taps one
- **THEN** only that use SHALL change, and the other SHALL keep its state

#### Scenario: An emitted action reaches the parent
- **WHEN** a child component emits an action its parent bound a handler for
- **THEN** the parent's handler SHALL run and the drawing SHALL follow the parent's new state

#### Scenario: An event carries its payload
- **WHEN** a snippet binds `onToggled` on a switch and the visitor toggles it
- **THEN** the handler SHALL receive an action whose `value` field is the new value

#### Scenario: Two events in one frame both run
- **WHEN** two events reach the same control before the first one's batch is drawn, and the first
  changes a prop the handler captures, so its batch gives the control a new token
- **THEN** the second event SHALL be sent with the new token, and both handlers SHALL run, each
  against the state the one before it left

#### Scenario: An event for a drawing that was replaced changes nothing
- **WHEN** an event arrives for a control that a newer batch has replaced, or that an earlier program
  drew
- **THEN** no handler SHALL run, and the drawing SHALL stay as it is: the session SHALL report a
  replaced control's token stale, and the player SHALL drop an earlier program's event itself

#### Scenario: Binding a new event rebuilds the control
- **WHEN** a handler change makes a control bind `onTapped`, which it did not bind before
- **THEN** the control SHALL be built again in its place with the new hook, and its other properties
  SHALL be as the session's value gives them

#### Scenario: Gaining a template rebuilds the control
- **WHEN** a handler change sets `ItemTemplate` on a control that had none
- **THEN** the control SHALL be built again in its place as a templated control

#### Scenario: An unsupported event is named once
- **WHEN** a snippet binds a handler to an event listed as unsupported
- **THEN** the rest of the drawing SHALL stand, and the console SHALL carry one line naming the
  control and the event

### Requirement: A templated control draws its cells
A control bound to an item collection and a template SHALL draw one cell per item DrawnUI for Rust
realizes. When DrawnUI for Rust binds a cell, the player SHALL open a session cell for the control's
node, its template property, its items property and the item's index, and SHALL draw the cell's
content in it. The player SHALL keep a cell open while DrawnUI recycles its host, so that an
authored component inside it keeps its state, up to 1,000 open cells, past which it SHALL close the
cells bound least recently. The session closes a cell when its item leaves the collection or the
control leaves the drawing, and the player SHALL NOT close a cell a batch closed. A cell the session
discarded with a failed flush SHALL be opened again when DrawnUI next binds it. A template that
fails for one item, when the cell is opened or in a later flush, SHALL leave the cell empty and the
rest of the drawing standing, and SHALL be reported in the console with the template and the index. A cell SHALL be drawn in the environment of the control's place in
the drawing.

#### Scenario: Only realized cells are built
- **WHEN** a snippet binds a collection far larger than the visible area through `ItemsSource` with
  an `ItemTemplate`
- **THEN** the drawing SHALL show the cells for the visible items, and the session SHALL hold no cell
  for an item that was never realized

#### Scenario: A cell is bound to its item and index
- **WHEN** a cell is bound to an item
- **THEN** its content SHALL be what the template returned for that item and its index

#### Scenario: A failing template is reported, not fatal
- **WHEN** a template call fails for one item, when its cell opens or after a handler changes the
  item
- **THEN** the rest of the drawing SHALL stand, and the console SHALL carry one line naming the
  template and the index

#### Scenario: A component in a cell keeps its state while scrolled away
- **WHEN** the visitor changes the state of a component in a cell, scrolls the cell out of view and
  back
- **THEN** the cell SHALL show the changed state

#### Scenario: A cell keeps its state when its item moves
- **WHEN** the item type has a key, the visitor changes the state of a component in an item's cell,
  and a handler inserts an item before it
- **THEN** the cell SHALL show the changed state at the item's new index

#### Scenario: A list in a provide block draws its cells with its tokens
- **WHEN** a snippet draws a templated list inside `provide env.colorMode=dark { … }`, and the
  template's controls read color tokens
- **THEN** every cell SHALL be drawn with the dark tokens

#### Scenario: A handler in a template runs
- **WHEN** a template binds a handler on a control it draws, outside any component's body, and the
  handler returns the catalog's print action
- **THEN** the print's text SHALL appear in the console

### Requirement: A snippet cannot take the page down
A program that reaches a session limit, or nests controls deeper than the player draws, SHALL
end with a diagnostic under the editor. The player SHALL count the controls a batch nests,
with a cell continuing the depth of its control, and SHALL leave components to the session's
component depth (`maxComponentDepth` 100 and `maxInstanceDepth` 500, the session's defaults). It
SHALL check a batch's nesting before taking it, and SHALL restore the session as it was before the
event or cell bind when the batch nests too deep, so the session never runs ahead of the drawing. An
event's effects SHALL be held until its batch is taken. Where it is a
cell that nests too deep, the cell SHALL be left empty and named in
the console, and the rest of the drawing SHALL stand. The player SHALL stay loaded and SHALL draw the
next program.

#### Scenario: Deep recursion ends with a diagnostic
- **WHEN** a snippet's function calls itself without end
- **THEN** the run SHALL fail with the runtime's resource-limit diagnostic, and the frame's page
  SHALL NOT crash

#### Scenario: A component that draws itself ends with a diagnostic
- **WHEN** a snippet's component draws itself, with or without a control between one use and the
  next
- **THEN** the run SHALL fail with a diagnostic that says the drawing nests too deep: the
  session's, naming `maxComponentDepth` or `maxInstanceDepth`, or the player's, where controls pass
  what the player draws
- **AND** the drawing that stood SHALL still answer events

#### Scenario: A template that draws a list of itself ends in its cell
- **WHEN** a snippet's template draws a templated control whose template is itself
- **THEN** the cells SHALL be drawn down to the depth a drawing may have, the cell past it SHALL
  be left empty, and the console SHALL carry one line naming the template and the nesting
- **AND** the player SHALL stay loaded

#### Scenario: The next run draws
- **WHEN** a run has failed at a limit and the visitor fixes the snippet
- **THEN** the fixed snippet SHALL be drawn by the same player
