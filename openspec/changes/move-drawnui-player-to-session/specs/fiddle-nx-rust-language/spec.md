## MODIFIED Requirements

### Requirement: Authored components and their handlers run
The player SHALL run each program as a session of the NX Rust runtime (`reactive-runtime`), started
on `root`. It SHALL draw the session's batches by applying their ops to DrawnUI for Rust controls by
node id, without walking or diffing the whole drawing. A control SHALL be kept while a batch only sets
its properties, and SHALL be built again in place when a batch changes which of its events are bound,
since DrawnUI for Rust fixes a control's hooks when it builds it. The player SHALL turn each handler
on a drawn control into that control's DrawnUI for Rust event. On the event, it SHALL send the
handler's token to the session in a dispatch batch, flush, and draw the batch after the event
returns, since DrawnUI for Rust holds the firing control out of the tree while its event runs. An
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
- **WHEN** two scroll events reach the same control before the first one's batch is drawn
- **THEN** both handlers SHALL run, each against the state the one before it left

#### Scenario: An event for a drawing that was replaced changes nothing
- **WHEN** an event arrives for a control that a newer batch or a newer program has replaced
- **THEN** the session SHALL report its token stale, no handler SHALL run, and the drawing SHALL stay
  as it is

#### Scenario: Binding a new event rebuilds the control
- **WHEN** a handler change makes a control bind `onTapped`, which it did not bind before
- **THEN** the control SHALL be built again in its place with the new hook, and its other properties
  SHALL be as the session's value gives them

#### Scenario: An unsupported event is named once
- **WHEN** a snippet binds a handler to an event listed as unsupported
- **THEN** the rest of the drawing SHALL stand, and the console SHALL carry one line naming the
  control and the event

### Requirement: A templated control draws its cells
A control bound to an item collection and a template SHALL draw one cell per item DrawnUI for Rust
realizes. When DrawnUI for Rust binds a cell, the player SHALL open a session cell for the control's
node, its template property, its items property and the item's index, and SHALL draw the cell's
content in it. The player SHALL keep a cell open while DrawnUI recycles its host, so that an
authored component inside it keeps its state, and SHALL leave closing cells to the session, which
closes a cell when its item leaves the collection or the control leaves the drawing. A template that
fails for one item SHALL leave the rest of the drawing standing, and SHALL be reported in the console
with the template and the index. A cell SHALL be drawn in the environment of the control's place in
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
- **WHEN** a template call fails for one item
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
component depth. Where it is a cell that nests too deep, the cell SHALL be left empty and named in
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
