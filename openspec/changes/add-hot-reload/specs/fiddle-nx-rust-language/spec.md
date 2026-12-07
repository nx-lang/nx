## MODIFIED Requirements

### Requirement: The player stays loaded across runs
The player SHALL be loaded once per page and SHALL take each later program without being reloaded.
A Run SHALL start a new session, from its initial state: no component or realized item state SHALL
survive a Run. A run HotReload makes from an edit SHALL instead reload the session the player holds
with the new program (`reactive-runtime`, "A session reloads a new program and writes a reset
batch"), so component instances keep their state as that capability's rule allows, and realized
items start over. A reload that fails SHALL leave the drawing and the session as they were and end
with the diagnostic under the editor. A run that changes only property values SHALL update the
controls already drawn, so that what the engine holds for them, such as a scroll position, is kept.
To do this, the player SHALL match the new session's first batch, or the reload batch, read as a
rendered value, against the controls that stand, by position, keeping a control whose name, bound
events and templated-ness are unchanged. It SHALL then take the new node ids and tokens for the kept
controls, drop the old realized items, and have DrawnUI bind its cells again against the session.
This match SHALL be the only whole-drawing comparison the player makes. A program handed to the
player by a Run starts from its initial state, so a run the page makes by itself SHALL hand the
player nothing when the player already holds that program.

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

#### Scenario: A run resets realized item state and keeps the list
- **WHEN** a component in a realized item has changed state, and the visitor edits a color and runs
  again
- **THEN** the list control and its scroll position SHALL be kept, and the realized item SHALL show the
  component's initial state

#### Scenario: A HotReload edit keeps a counter's count
- **WHEN** HotReload is on, a snippet's counter component shows `3` after three taps, and the visitor
  changes its label text
- **THEN** the counter SHALL be drawn with the new label and `3`

### Requirement: A snippet cannot take the page down
A program that reaches a session limit, or nests controls deeper than the player draws, SHALL end
with a diagnostic under the editor. The player SHALL count the controls a batch nests, with a
realized item continuing the depth of its control, and SHALL leave components to the session's
component depth (`maxComponentDepth` 100 and `maxInstanceDepth` 500, the session's defaults). It
SHALL start its sessions with `keep_undo`, SHALL check a batch's nesting before taking it, and when
the batch nests too deep it SHALL call the session's `undo_flush` (`reactive-runtime`, "A session
undoes its last flush") and not apply the batch, so the session never runs ahead of the drawing and
keeps every other state. It SHALL NOT clone or restart the session for this. An event's effects
SHALL be held until its batch is taken. Where it is a realized item that nests too deep, the
realized item SHALL be left empty and named in the console, and the rest of the drawing SHALL stand.
Where it is a reload batch, the old program's drawing and session SHALL stand. The player SHALL stay
loaded and SHALL draw the next program.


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

#### Scenario: A template that draws a list of itself ends in its realized item
- **WHEN** a snippet's template draws a templated control whose template is itself
- **THEN** the realized items SHALL be drawn down to the depth a drawing may have, the realized item
  past it SHALL be left empty, and the console SHALL carry one line naming the template and the
  nesting
- **AND** the player SHALL stay loaded

#### Scenario: The next run draws
- **WHEN** a run has failed at a limit and the visitor fixes the snippet
- **THEN** the fixed snippet SHALL be drawn by the same player

#### Scenario: A refused event keeps the other state
- **WHEN** a snippet holds a counter at `5` and a toggle, and tapping the toggle makes a batch that
  nests too deep
- **THEN** the drawing SHALL stand, the counter SHALL still read `5` and answer taps, and the toggle
  SHALL hold its earlier value
