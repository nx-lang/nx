/**
 * The element's stylesheet. Colors follow the page's `color-scheme` through `light-dark()`, and a
 * host can override each through the custom properties named here.
 */
export const styles = `
:host {
  display: block;
  position: relative;
  font-family: var(--nx-viewer-font-family, system-ui, -apple-system, "Segoe UI", sans-serif);
  font-size: var(--nx-viewer-font-size, 14px);
  line-height: 1.5;
  color: var(--nx-viewer-foreground, CanvasText);
  background: var(--nx-viewer-background, transparent);
  --blue-soft: light-dark(#e5ecff, #1f2a4d);
  --gold: light-dark(#8a5a00, #ffb020);
  --gold-soft: light-dark(#fff1d1, #3a2d12);
  --mono: var(--nx-viewer-mono-font-family, ui-monospace, SFMono-Regular, Menlo, Consolas, monospace);
}
:host([hidden]) { display: none; }
* { box-sizing: border-box; }
.frame { position: relative; }
/* The toolbar takes no room: what it shows floats over the reading's top right corner, so showing it
   moves nothing. */
.toolbar {
  position: sticky;
  top: 0;
  z-index: 2;
  height: 0;
}
.toolbar:empty { display: none; }
.badge {
  position: absolute;
  top: 4px;
  right: 8px;
  font-size: 11px;
  padding: 0 6px;
  border-radius: 4px;
  background: var(--gold-soft);
  color: var(--gold);
}
.announcer { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
.body:focus-visible { outline: 2px solid var(--blue-soft); outline-offset: 4px; border-radius: 4px; }
.body.by-pointer:focus-visible { outline: none; }

/* The reading: the document's text as an editor shows it, with elements read as groups and lines.
   A node is an inline span, so marking one changes no line's height. */
.source {
  margin: 0;
  /* Text stops 4px inside where a selected or hovered row's highlight ends, as it starts 4px inside
     where the highlight begins. */
  /* The left padding is room for a declaration's fold chevron, which hangs left of its first line. */
  padding: 4px 12px 12px 1.4em;
  font-family: var(--nx-viewer-source-font-family, var(--mono));
  font-variation-settings: var(--nx-viewer-source-font-variation, normal);
  font-feature-settings: var(--nx-viewer-source-font-features, normal);
  font-size: var(--nx-viewer-source-font-size, 13px);
  line-height: var(--nx-viewer-source-line-height, 18px);
  white-space: pre;
  tab-size: 2;
}
/* A tree out of date for a moment, as while an edit's tree is on its way, reads as it is: the muting
   and the badge come only once it stays out of date, and go at once. */
:host([stale]) .source { opacity: 0.55; transition: opacity 0.15s ease-out 0.5s; }
.badge:not([hidden]) { animation: nx-viewer-late 0.15s ease-out 0.5s both; }
@keyframes nx-viewer-late { from { opacity: 0; } }
.source .t { color: light-dark(var(--l, inherit), var(--d, inherit)); }
.source .t.block-brace { color: var(--nx-viewer-quiet-color, light-dark(#8c959f, #858585)); }
.source .n { border-radius: 2px; }
/* Text shown to people, as a \`uitext\` property holds: its words in the prose font and a plain,
   clear color of their own, since they are content and every hue in a theme means code; its quotes
   quiet. The words sit in a box no wider than the room left on their line, so a long string wraps
   and a string of several lines continues under its first. */
.source .uitext-body {
  font-family: var(--nx-viewer-prose-font-family, inherit);
  font-variation-settings: var(--nx-viewer-prose-font-variation, inherit);
  color: var(--nx-viewer-uitext-color, light-dark(#222222, #e4e4e4));
}
/* Its words keep that color even where the highlighter reads one as code, as \`for\` in "for everyone". */
.source .uitext-body > .t { color: inherit; }
/* The quotes are in the words' font, so they sit against the words and not a character away. */
.source .uitext-quote {
  font-family: var(--nx-viewer-prose-font-family, inherit);
  font-variation-settings: var(--nx-viewer-prose-font-variation, inherit);
  color: var(--nx-viewer-uitext-quote-color, light-dark(#8e8e8e, #808080));
}
.source .uitext-block {
  display: inline-flex;
  vertical-align: baseline;
  max-width: max(20ch, calc(100% - var(--column, 0) * 1ch));
}
.source .uitext-block > .uitext-body {
  min-width: 0;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  line-height: var(--nx-viewer-source-line-height, 18px);
}
.source .n.selected > .uitext-block { background: var(--nx-viewer-selection, light-dark(#0969da1f, #388bfd33)); }
/* A string its visualizer formats as an identifier: one quiet token, as products that show ids do,
   in muted gray on a faint tint, with no border and no added height. */
.source .id-value {
  font-family: var(--nx-viewer-source-font-family, var(--mono));
  color: var(--nx-viewer-id-color, light-dark(#8c959f, #858585));
  background: var(--nx-viewer-id-background, light-dark(#0000000a, #ffffff0f));
  border-radius: 6px;
  padding: 0 6px;
}
/* A chip last in its tag closes it with a small gap, less than a space, before the \`/>\`. */
.source .id-end { margin-right: 3px; }
/* An id never breaks inside: it moves to the next line whole. */
.source .id-value { white-space: nowrap; }
.source .id-quote { color: var(--nx-viewer-id-quote-color, light-dark(#afb8c1, #6e6e6e)); }
/* An element as a property sheet: its name, then a row to an attribute, its names in one quiet
   column and its values in another, and what it holds under them. It sits where the element began
   on its line and is no wider than the room left there. */
.source .sheet {
  display: inline-grid;
  grid-template-columns: max-content minmax(0, 1fr);
  column-gap: 2ch;
  vertical-align: top;
  max-width: calc(100% - var(--indent, 0) * 1ch);
}
/* A sheet inside another is already set in by it, so only its container bounds it. */
.source .sheet .sheet { max-width: 100%; }
/* An element of the composition as one row: its chevron, icon, kind and the one value it is named by on one
   line no taller than a source line, its pin at the end, and under it, while open, its inspector. */
.source .row-element {
  grid-template-columns: minmax(0, 1fr);
  width: calc(100% - var(--indent, 0) * 1ch);
}
.source .row-element > .row-head {
  display: flex;
  align-items: baseline;
  gap: 0.8ch;
  white-space: nowrap;
  padding-left: 0;
  text-indent: 0;
  min-width: 0;
}
.source .row-element > .row-head > :is(.element-icon, .sheet-kind, .row-pin, button.fold) { flex-shrink: 0; }
/* A row's icon centers on its line, and its menu's anchor sits at the line's top, so neither moves
   the text off the baseline every row shares; a row is exactly one source line tall. */
.source .row-element > .row-head > .element-icon { align-self: center; }
.source .row-element > .row-head > :is(.item-menu, .named-anchor) { align-self: flex-start; }
/* A row's chevron hangs left of its icon and takes none of the row's gap, so a row that holds
   children starts its icon where its siblings and the lines of an if or a for do. */
.source .row-element > .row-head > button.fold { margin-right: -0.8ch; }
/* A row leads with what the element is: its kind reads in the prose font, then the one value it is
   named by, which a click edits in its inspector. */
.source .row-element > .row-head > .sheet-kind,
.source .row-element > .row-head > .sheet-kind * {
  font-family: var(--nx-viewer-prose-font-family, inherit);
  font-weight: 500;
}
.source .row-title {
  flex: 0 1 auto;
  cursor: text;
  min-width: min(8ch, 100%);
  overflow: hidden;
  font-weight: 400;
  font-family: var(--nx-viewer-prose-font-family, inherit);
}
/* A title stays on its row's line, as a layer's name does, faded where it is cut. */
.source .row-title, .source .row-title * { white-space: nowrap; }
.source .row-title .uitext-block { display: inline; max-width: none; }
.source .row-title .uitext-block > .uitext-body { white-space: nowrap; }
.source .row-title.clipped {
  -webkit-mask-image: linear-gradient(to right, #000 calc(100% - 3ch), transparent);
  mask-image: linear-gradient(to right, #000 calc(100% - 3ch), transparent);
}
.source .reference-token :is(.n, span:not(.swatch)), .source .reference-token {
  font-family: var(--nx-viewer-source-font-family, var(--mono));
}
/* A row's pin: shown under the pointer, while the selection is in the row, when it is a stop for Tab,
   and always while pinned. */
.source .row-pin {
  margin-left: auto;
  align-self: center;
  display: inline-flex;
  padding: 1px 3px;
  border: 0;
  border-radius: 4px;
  background: none;
  color: var(--nx-viewer-fold-color, light-dark(#8c959f, #7a7a7a));
  cursor: pointer;
  visibility: hidden;
}
.source .row-pin > svg { width: 13px; height: 13px; }
.source .row-head:hover > .row-pin, .source .row-element.hovered > .row-head > .row-pin, .source .row-pin[tabindex="0"],
.source .row-element.pinned > .row-head > .row-pin, .source .row-pin:focus-visible { visibility: visible; }
.source .row-pin:hover { color: var(--nx-viewer-foreground, CanvasText); }
.source .row-pin[aria-pressed="true"] { color: var(--nx-viewer-pin-color, light-dark(#9a6700, #e3b341)); }
.source .row-pin[aria-pressed="true"] > svg { fill: currentColor; }
.source .row-pin:focus-visible, .source button.fold:focus-visible {
  outline: 2px solid light-dark(#0969da, #b8a4ff);
  outline-offset: 1px;
}
/* The inspector: its labels under its element's kind, whatever the depth and wherever the row's
   icon sits, as the element measures; a field to a line. */
.source .inspector {
  display: block;
  margin: 2px 0 4px var(--inspector-inset, 2ch);
  padding: 2px 0 4px;
  white-space: normal;
  font-weight: 400;
}
/* How many properties an element does not set, at the end of its header, which lists them: shown
   under the pointer, while the element or something in its inspector is selected, and while its
   list is open. */
.source .unset-mark {
  flex-shrink: 0;
  display: inline-flex;
  align-items: center;
  align-self: center;
  height: 1lh;
  margin: 0;
  padding: 0;
  border: 0;
  background: none;
  font: inherit;
  color: var(--nx-viewer-quiet-color, light-dark(#6e7781, #8b949e));
  cursor: pointer;
  visibility: hidden;
}
.source .unset-mark > span {
  padding: 0 4px;
  border-radius: 4px;
  font-family: var(--nx-viewer-prose-font-family, inherit);
  font-size: 0.85em;
  font-weight: 400;
  line-height: 1.3;
}
.source .row-head > .unset-mark { margin-left: auto; }
.source .row-head > .unset-mark + .row-pin { margin-left: 0; }
/* An element value's is at the end of its field's first line, over whatever reaches there, so it
   takes no room in the line: a folded one's field is that line alone. */
.source .nested-head > .unset-mark { position: absolute; top: 0; right: var(--value-end, 0px); }
.source .nested-head:has(~ .row-anchor) > .unset-mark { right: calc(var(--value-end, 0px) + 3ch); }
.source .nested-head:has(~ .row-anchor.with-named) > .unset-mark { right: calc(var(--value-end, 0px) + 6.4ch); }
.source .nested-head > .unset-mark > span { background: var(--nx-viewer-card-background, light-dark(#ffffff, #202020)); }
/* Only the innermost element under the pointer, or around the selection, shows its mark. */
.source .row-head:hover > .unset-mark, .source .row-element.hovered > .row-head > .unset-mark,
.source .nested-field:is(:hover, .hovered):not(:has(.nested-field:is(:hover, .hovered))) > .sheet-value > .nested-head > .unset-mark,
.source .unset-mark:is(.current, :focus-visible, [aria-expanded="true"]) { visibility: visible; }
.source .unset-mark:is(:hover, [aria-expanded="true"]) { color: var(--nx-viewer-foreground, CanvasText); }
.source .row-head > .unset-mark:is(:hover, [aria-expanded="true"]) > span { background: light-dark(#0000000f, #ffffff17); }
.source .unset-mark:focus-visible { outline: 2px solid var(--blue-soft); outline-offset: 1px; }
/* The inspector's fields, one to a line: the labels in a column as wide as the longest, up to 40%
   of the room, and the values beside them. */
.source .inspector-fields {
  display: grid;
  grid-template-columns: fit-content(40%) minmax(0, 1fr);
  gap: 2px 1.2ch;
  align-items: baseline;
}
.source .inspector .sheet-row.prop-field {
  display: grid;
  grid-template-columns: subgrid;
  grid-column: 1 / -1;
  align-items: baseline;
  min-width: 0;
  padding: 0;
  white-space: pre-wrap;
}
.source .inspector .sheet-row.prop-field > .field-lead { grid-column: 1; }
.source .inspector .sheet-row.prop-field > .sheet-value {
  grid-column: 2;
  min-width: 0;
  padding: 1px 6px;
  border: 1px solid transparent;
  border-radius: 4px;
  background: var(--nx-viewer-field-background, light-dark(#0000000a, #ffffff0d));
}
/* A value over several lines, as a list of elements, goes under its label, a step in. */
.source .inspector .sheet-row.prop-field.field-below > .sheet-value { padding: 0; border: 0; background: none; }
.source .inspector .sheet-row.prop-field.field-below > .sheet-below { grid-column: 1 / -1; padding-left: 2ch; }
.source .field-lead {
  opacity: 1;
  min-width: 0;
  overflow-wrap: break-word;
  user-select: none;
  color: var(--nx-viewer-quiet-color, light-dark(#6e7781, #8b949e));
  font-family: var(--nx-viewer-prose-font-family, inherit);
  font-size: 0.85em;
}
/* A spread has no label, so it starts where the labels do. */
.source .inspector .sheet-row.spread-field > .sheet-value { grid-column: 1 / -1; justify-self: start; }
.source .spread-row > .sheet-value { grid-column: 1 / -1; }
/* Inline content reads as prose: the line breaks and indent around it in source collapse. */
.source .content-field > .sheet-value, .source .content-field > .sheet-value * { white-space: normal; }
.source .field-lead.scrubbable { cursor: ew-resize; touch-action: pan-y; }
/* A property the element does not write: an empty value with a dashed outline. */
.source .inspector .sheet-row.prop-field.dimmed-row > .sheet-value {
  background: none;
  border: 1px dashed var(--nx-viewer-unset-border, light-dark(#d0d7de, #484f58));
}
.source .inspector .dimmed-row > .sheet-value { color: var(--nx-viewer-quiet-color, light-dark(#8c959f, #858585)); }
/* A boolean as a checkbox beside its label, with no box around it. */
.source .inspector .sheet-row.prop-field.boolean-field > .sheet-value { background: none; border-color: transparent; padding-left: 0; }
.source .inspector .boolean-field .sheet-boolean,
.source .inspector .boolean-field .more-value {
  display: inline-grid;
  place-items: center;
  width: 1.15em;
  height: 1.15em;
  min-width: 0;
  border: 1px solid currentColor;
  border-radius: 3px;
  font-size: 0.85em;
  line-height: 1;
  vertical-align: middle;
}
.source .inspector .boolean-field .sheet-boolean.false, .source .inspector .boolean-field .more-value { color: transparent; border-color: var(--nx-viewer-quiet-color, light-dark(#8c959f, #858585)); }
.source .inspector .boolean-field .more-value::before { content: none; }
.source .row-element > .sheet-held { padding-top: 0; }
/* An element value: on its property's line, its icon, kind and the value it is named by, its fold
   left of the label, unfolding into a nested group of its fields under the label, a step in. */
/* Open, it takes no room on its right, so its fields' boxes end where those around them do. */
.source .inspector .sheet-row.prop-field.nested-field.open > .sheet-value { padding-top: 0; padding-right: 0; padding-bottom: 0; border-right: 0; background: none; }
.source .field-lead > .value-fold { margin-right: 0; }
/* A case reads as a chosen value, its bare name, as a dropdown shows its choice; only a kind
   reads as a chip. On a property's row, the description its union's visualizer gives it follows it,
   quieter, cut short where the line ends; on a line or in a summary, no description reads. */
.source .case-chip > .case-name {
  color: var(--nx-viewer-foreground, CanvasText);
  font-family: var(--nx-viewer-prose-font-family, inherit);
  white-space: nowrap;
}
.source .case-description { display: none; }
.source .sheet-row.prop-field > .sheet-value:has(> .case-description:not(:empty)) {
  display: flex;
  align-items: baseline;
}
.source .sheet-row.prop-field > .sheet-value:has(> .case-description:not(:empty)) > :is(.value-tools, .row-anchor) { align-self: flex-start; }
.source .sheet-row.prop-field > .sheet-value > .case-description:not(:empty) {
  display: block;
  min-width: 0;
  /* Room for the case's chevron, which takes it while the row is selected, so the description
     stays put. */
  margin-left: 20px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--nx-viewer-fold-summary-color, light-dark(#6e7781, #9a9a9a));
  font-family: var(--nx-viewer-prose-font-family, inherit);
  font-size: 0.9em;
}
.source .sheet-row.prop-field > .sheet-value > .value-tools + .case-description:not(:empty) { margin-left: 4px; }
/* Open with no icon or kind to show, its head still holds its label's line above its fields. */
.source .nested-field.open > .sheet-value > .nested-head:not(:has(> .element-icon, > .nested-kind))::before { content: "\\200b"; display: block; }
/* A kind: a quiet chip, in words. */
.source .nested-kind.kind-chip {
  display: inline-block;
  padding: 0 0.6ch;
  border-radius: 4px;
  background: var(--nx-viewer-kind-chip-background, light-dark(#0000000d, #ffffff12));
  color: var(--nx-viewer-quiet-color, light-dark(#57606a, #9da5ae));
  font-family: var(--nx-viewer-prose-font-family, inherit);
  font-size: 0.85em;
  line-height: 1.5;
  white-space: nowrap;
}
.source .nested-head { display: block; min-width: 0; }
/* Folded, it shares its line with the row menu's anchor after it. */
.source .nested-field:not(.open) .nested-head { display: inline; }
.source .nested-head > .element-icon { margin-right: 0.5ch; }
.source .nested-kind { font-family: var(--nx-viewer-source-font-family, var(--mono)); }
.source .nested-head > .nested-value { display: inline-block; vertical-align: bottom; max-width: 100%; margin-left: 1ch; }
/* Right after the icon, a value sits as close to it as its inline properties do. */
.source .nested-head > .element-icon + .nested-value { margin-left: 0; }
/* A short element value reads its set properties on its field's line, each label beside its value,
   wrapping under the first where the line runs out. */
.source .nested-field:not(.open) .nested-head.inline-head { display: inline-flex; align-items: baseline; max-width: 100%; vertical-align: top; }
.source .nested-head.inline-head > .nested-kind { flex: none; margin-right: 1ch; }
.source .inline-props { display: inline-flex; flex-wrap: wrap; column-gap: 2ch; min-width: 0; }
.source .inline-prop { display: inline-flex; align-items: baseline; gap: 0.8ch; white-space: nowrap; }
.source .inline-prop > .field-lead.inline-label { font-size: inherit; }
/* What an element's type is for, one quiet line over its inspector's fields, cut where it runs out. */
.source .inspector > .inspector-doc {
  display: block;
  margin-bottom: 2px;
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
  color: var(--nx-viewer-quiet-color, light-dark(#6e7781, #8b949e));
  font-family: var(--nx-viewer-prose-font-family, inherit);
  font-size: 0.85em;
}
/* An id that names its element reads as the title does: plain, with no chip. */
.source .row-title.row-id > .id-value { background: none; padding: 0; color: inherit; font-family: var(--nx-viewer-source-font-family, var(--mono)); }
/* Its fields start under its label, a step in: the viewer measures how far left of the value
   column the label starts. */
.source .inspector.nested-inspector { margin: 2px 0 2px calc(var(--inspector-inset, 0px) + 2ch); padding: 0; }
/* An open element value keeps its menu on its label's line, at the end, where a closed one has it,
   not on a line of its own under its fields. */
.source .inspector .sheet-row.prop-field.nested-field > .sheet-value { position: relative; }
/* An element value's own buttons end its line inside the row's highlight, in one column however deep
   the value is, as the element measures; they stand over whatever reaches there. */
.source .nested-field > .sheet-value > .row-anchor { position: absolute; right: var(--value-end, 0px); top: 0; width: auto; display: inline-flex; align-items: center; }
.source .nested-field:not(.open) > .sheet-value > .row-anchor { top: 1px; }
.source .nested-field:not(.open) > .sheet-value > .nested-head > .unset-mark { top: 1px; }
.source .nested-field > .sheet-value > .row-anchor > :is(.row-menu, .named-values) { position: static; margin-left: 0; }
/* The named-values button changes the value, so it stands inside the value's box, not past it with the menu. */
.source .nested-field > .sheet-value > .row-anchor > .named-values { margin-right: 1.3ch; }
/* As its count does, the menu of a value around the one under the pointer stays out of sight. */
.source .nested-field:not(.selected):has(.nested-field:is(:hover, .hovered)) > .sheet-value > .row-anchor > :is(.row-menu, .named-values) { visibility: hidden; }
.source button.fold { border: 0; padding: 0; background: none; font: inherit; opacity: 1; flex-shrink: 0; }
.source .sheet-head, .source .sheet-held, .source .sheet-note { grid-column: 1 / -1; }
.source .sheet-row { display: grid; grid-column: 1 / -1; grid-template-columns: subgrid; padding-left: 2ch; }
.source .sheet-held, .source .sheet-note { padding-left: 2ch; }
.source .sheet-name { opacity: 0.75; }
.source .sheet-value { min-width: 0; white-space: pre-wrap; overflow-wrap: break-word; }
/* Inside a sheet, UI text wraps where its line does: the sheet already sets it in from the margin. */
.source .sheet .uitext-block { display: inline; max-width: none; }
.source .sheet-list, .source .sheet-held { display: block; }
.source .sheet-item { display: block; }
/* An element on one line: its name, then its properties, a name in the same quiet tone as a
   sheet's and its value after it. */
.source .line-name { opacity: 0.75; }
/* A one-line element's \`<\` and \`/>\`, quiet like its \`=\`. The \`>\` is drawn in close under the slash,
   nearly touching it, so the two read as one mark. */
.source .line-open, .source .line-close { color: var(--nx-viewer-tag-color, light-dark(#6e6e6e, #9a9a9a)); }
.source .line-close-slash { margin-right: -0.18em; }
/* Half a space before the \`/>\`: a whole one reads as a gap, since the slash leans away from what it
   follows. An id last in the tag keeps its own smaller gap. */
.source .line-close { margin-left: 0.3em; }
.source .id-end + .line-close { margin-left: 0; }
/* The color a string names, as a small square before it, kept with it where a line wraps. */
.source .colored, .source .line-property:has(> .colored) { white-space: nowrap; }
.source .swatch {
  display: inline-block;
  width: 0.75em;
  height: 0.75em;
  margin: 0 0.25em 0 0.1em;
  border-radius: 2px;
  border: 0;
  box-shadow: inset 0 0 0 1px light-dark(rgb(0 0 0 / 0.25), rgb(255 255 255 / 0.4));
  vertical-align: -0.05em;
}
/* A color outside sRGB: a small corner notch, since an sRGB screen draws it mapped. */
.source .swatch.outside-srgb {
  background-image: linear-gradient(225deg, light-dark(#000, #fff) 0 28%, transparent 28%);
}
/* A color in an inspector reads in its parts, as a design tool shows one: its swatch, its six-digit
   hex, and its opacity in percent, whose sign drags to change it. Elsewhere it reads as written. */
.source .color-opacity { display: none; }
.source .inspector .color-value > .color-alpha-digits { display: none; }
.source .inspector .color-value > .color-opacity { display: inline; margin-left: 1.5ch; }
.source .inspector .color-value.editable-value > .swatch { cursor: pointer; }
.source .opacity-unit { color: var(--nx-viewer-unit-color, light-dark(#6e6e6e, #9a9a9a)); }
.source .inspector .color-value.editable-value .opacity-unit { cursor: ew-resize; touch-action: pan-y; }
.source .field.field-color-opacity { display: inline-block; min-width: 3ch; }
/* The browser's color picker a swatch opens, kept out of sight at the swatch. */
.swatch-picker { position: absolute; padding: 0; border: 0; opacity: 0; pointer-events: none; }
.source .line-equals { color: var(--nx-viewer-equals-color, light-dark(#6e6e6e, #9a9a9a)); }
/* A boolean reads as a mark, a check for true and a cross for false, never as a box to click. */
.source .sheet-boolean { color: var(--nx-viewer-boolean-color, light-dark(#0451a5, #569cd6)); font-weight: 600; }
.source .sheet-boolean.false { color: var(--nx-viewer-boolean-false-color, light-dark(#8e8e8e, #808080)); }
/* A list or a nested sheet sits under its name, a step in, across both columns. */
.source .sheet-below { grid-column: 1 / -1; display: block; padding-left: 2ch; }
/* The icon an element on lines of its own starts with, as a design tool's layers list marks each
   layer: an outline the size of a letter, as quiet as the brackets, before the element's name. */
.source .element-icon {
  display: inline-block;
  width: 1em;
  height: 1em;
  margin-right: 0.6ch;
  vertical-align: -0.15em;
  color: var(--nx-viewer-icon-color, light-dark(#6e7781, #8b949e));
  user-select: none;
}
.source .element-icon > svg { display: block; width: 100%; height: 100%; stroke-width: 1.75; }
/* A group's header bolds its name only, not the attributes written after it. */
.source .sheet-head .line-property { font-weight: 400; }
/* An item written as it is over several lines starts where its group puts it, and its later lines
   keep their indentation from the source, measured from the item's own start. */
.source .sheet-item.as-written *, .source .line-element.alone * { text-indent: 0; }
/* After the reset above, so an item written as it is inside another keeps its own indents. A line
   too long for the pane wraps a little in from where the item starts, not at the far left. */
.source .sheet-item.as-written {
  margin-left: calc(var(--column, 0) * -1ch);
  text-indent: calc((var(--column, 0) + 4) * 1ch) hanging each-line;
}
.source .sheet-item.as-written > .as-written-lead { display: inline-block; width: calc(var(--column, 0) * 1ch); }
/* A row starts its icon where it starts in the source, as a root element's icon starts under the
   lets before it, its chevron hanging in the gutter to its left. A block written as it is among
   rows, as an \`if\` or a \`for\`, starts where the rows' icons do, and the rows it holds sit level
   with it, the block's first and last lines framing them. */
.source .sheet.row-element > .sheet-head.row-head { padding-left: 0; text-indent: 0; }
.source .row-element > .sheet-held > .sheet-item.as-written { margin-left: calc(-1ch * var(--column, 0)); }
/* An element on a line of its own wraps within itself, its later lines a step in from where it starts,
   wherever it sits; and so does one written as its tags on one line inside such an item, as the item's
   other lines wrap from the item's start. One written as its tags over several lines stays inline, its
   lines the item's own: a box of its own would set them in twice, by the box and by their indentation. */
.source .line-element.alone,
.source .sheet-item.as-written :is(.line-element, .tag-line:not(.over-lines)) {
  display: inline-block;
  vertical-align: top;
  /* The reading's width less the element's column: a percentage here would be of a box that is
     itself sized by its content. */
  max-width: calc(100cqw - (var(--line-column, 0) + 1) * 1ch);
  padding-left: 4ch;
  text-indent: -4ch;
  /* At its own spaces, so a wrapped line starts with a word, not inside a string. */
  white-space: pre-wrap;
  overflow-wrap: break-word;
}
/* A sheet's header wraps the same way, its later lines a step in from its icon. */
.source .sheet > .sheet-head { padding-left: 4ch; text-indent: -4ch; white-space: pre-wrap; overflow-wrap: break-word; }
.source .sheet > .sheet-head * { text-indent: 0; }
/* A little room between siblings where either is a sheet, so each group stands apart from the next:
   between the elements of a list or of what an element holds, between sheets that follow one
   another, and around a row whose value is a sheet under its name. Not between one-line elements or
   rows, which read as one list as a design tool's layers do, nor between a sheet's own rows. */
.source .sheet-item:has(> .sheet:not(.row-element)) + .sheet-item,
.source .sheet-item + .sheet-item:has(> .sheet:not(.row-element)),
.source .sheet:not(.row-element) ~ .sheet:not(.row-element),
.source .sheet-row:has(> .sheet-below > .sheet) + :is(.sheet-row, .sheet-held),
.source .sheet-row + .sheet-row:has(> .sheet-below > .sheet),
.source .sheet-item.after-blank {
  margin-top: var(--nx-viewer-group-gap, 0.25lh);
}
/* In a narrow pane every value moves under its name, so text never runs down a thin column. */
.source { container-type: inline-size; }
@container (width < 64ch) {
  .source .sheet-row:not(.prop-field) > .sheet-value { grid-column: 1 / -1; padding-left: 2ch; }
  /* An unwritten property with nothing to show takes no line of its own; a click on its name edits it. */
  .source .dimmed-row:not(.prop-field) > .sheet-value:has(> .more-value:empty:only-child) { display: none; }
}

/* A group's name is a step bolder than its rows, and a bracket runs down the group from under its
   name, turning right at its end, as a tree's connectors and an editor's bracket guides do, so each
   group visibly closes. */
.source .sheet-head { font-weight: 600; }
.source .sheet-head .id-value { font-weight: 400; }
.source .sheet { position: relative; }
.source .sheet::after {
  content: "";
  position: absolute;
  left: 0.5ch;
  top: var(--nx-viewer-source-line-height, 18px);
  bottom: 2px;
  width: 7px;
  border-left: 1px solid var(--nx-viewer-rule, light-dark(#0000002e, #ffffff2e));
  border-bottom: 1px solid var(--nx-viewer-rule, light-dark(#0000002e, #ffffff2e));
  border-bottom-left-radius: 3px;
  pointer-events: none;
}
/* A row with nothing under it, its inspector closed and nothing held, has no bracket. */
.source .row-element:not(:has(> .sheet-held, > .inspector))::after { display: none; }
/* A group that starts with an icon drops its bracket from under the icon's middle. */
.source .sheet:has(> .sheet-head > .element-icon)::after { left: calc(0.5em - 0.5px); }
/* A span in another font takes no line height of its own, so every line keeps the height the
   text's own font gives it, whichever fonts meet on it. */
.source .prose, .source .indent { line-height: 0; }
.source .prose {
  font-family: var(--nx-viewer-prose-font-family, inherit);
  font-variation-settings: var(--nx-viewer-prose-font-variation, inherit);
}
.source .indent {
  font-family: var(--nx-viewer-indent-font-family, var(--mono));
  font-variation-settings: var(--nx-viewer-indent-font-variation, normal);
}
.source .n.selected { outline: none; background: var(--nx-viewer-selection, light-dark(#0969da1f, #388bfd33)); }
/* A group's or a declaration's fold chevron hangs left of where it starts, so folding moves nothing.
   It shows while the pointer is over the reading, and always on what is folded, as an editor's
   folding controls do. */
.source .fold {
  display: inline-block;
  width: 1.2em;
  margin-left: -1.2em;
  text-align: center;
  cursor: pointer;
  opacity: 0;
  transition: opacity 0.1s;
  /* Quieter than the icons: a small, thin chevron in a dim gray, as a design tool's layers list
     draws it, that brightens under the pointer. */
  color: var(--nx-viewer-fold-color, light-dark(#8c959f, #7a7a7a));
  user-select: none;
}
/* The chevron is centered on the text's x-height, open or folded. */
.source .fold::before {
  content: "";
  display: inline-block;
  width: 0.28em;
  height: 0.28em;
  border-right: 1px solid currentColor;
  border-bottom: 1px solid currentColor;
  transform: translateY(-0.31em) rotate(45deg);
  transition: transform 0.15s ease;
}
.source .fold.folded::before { transform: translateY(-0.13em) rotate(-45deg); }
/* The chevron of what was just folded or opened starts where it was, and turns to where it is. */
.source .fold.was-folded::before, .source .fold.folded.was-folded::before { transform: translateY(-0.13em) rotate(-45deg); }
.source .fold.was-open::before, .source .fold.folded.was-open::before { transform: translateY(-0.31em) rotate(45deg); }
@media (prefers-reduced-motion: reduce) { .source .fold::before { transition: none; } }
.body:hover .source .fold, .source .fold.folded, .source .fold:focus-visible { opacity: 1; }
.source .fold:hover { color: var(--nx-viewer-foreground, CanvasText); }
/* What a folded unit hides, said quietly after it. */
.source .fold-summary { color: var(--nx-viewer-fold-summary-color, light-dark(#8c959f, #858585)); font-weight: 400; }
/* A folded group is its header on one line: what does not fit of its title is cut, not wrapped. */
.source .sheet.folded > .sheet-head { display: flex; align-items: baseline; white-space: pre; padding-left: 0; text-indent: 0; }
.source .sheet.folded > .sheet-head > * { flex: none; }
.source .sheet.folded > .sheet-head { column-gap: 0; }
.source .sheet.folded > .sheet-head > .element-icon { margin-right: 0.6ch; }
.source .sheet.folded > .sheet-head > .id-value { margin-left: 1ch; }
/* A row that shows all it sets on its line starts where it does open, and its properties read as
   they do on a field's line. */
.source .row-element.folded > .row-head { column-gap: 0.8ch; }
.source .row-element.after-let { margin-left: 2ch; }
.source .row-element > .row-head > .inline-props { flex: 0 1 auto; margin-left: 1.2ch; font-weight: 400; }
/* What a folded group hides stands a little apart from its header, as a property does on a line. */
.source .sheet.folded > .sheet-head > .fold-summary { margin-left: 2ch; }
/* A folded row's title is cut as an open one's is, before the row's buttons. */
.source .row-element.folded > .row-head > .row-title { flex: 0 1 auto; }
/* Where cutting the title is not enough, the id and the summary are cut, and then the name, so the
   menu stays inside: each shrinks so much more than the next that the next keeps its whole text. */
.source .sheet.folded:not(.row-element) > .sheet-head:has(> .item-menu.at-end) > :is(.sheet-kind, .id-value, .fold-summary) { flex: 0 1 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; }
.source .sheet.folded:not(.row-element) > .sheet-head:has(> .item-menu.at-end) > :is(.id-value, .fold-summary) { flex-shrink: 100000; }
.source .sheet.folded:not(.row-element) > .sheet-head:has(> .item-menu.at-end) > .fold-title { flex-shrink: 10000000000; }
/* Until it has its menu, a folded item keeps the menu's room, so what fits on its line is measured with it. */
.body.editable .source .sheet-item > .sheet.folded:not(.row-element) > .sheet-head:not(:has(> .item-menu))::after { content: ""; flex: none; width: 2ch; height: 1px; }
.source .sheet.folded > .sheet-head > .fold-title,
.source .fold-title {
  flex: 0 1 auto;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  vertical-align: bottom;
  text-indent: 0;
  font-family: var(--nx-viewer-prose-font-family, inherit);
}
.source .sheet.folded::after { display: none; }
/* A run of supporting declarations: a quiet line that says what it holds, which opens it. */
.source .fold-run-head { cursor: pointer; }
.source .fold-run-head > .fold-summary { font-family: var(--nx-viewer-prose-font-family, inherit); }
.source .fold-run-head:hover > .fold-summary { color: var(--nx-viewer-foreground, CanvasText); }
/* A folded declaration is quieter than what is open, so the eye lands on the document's content. */
.source .fold-declaration.folded { opacity: 0.75; }
/* A unit of the reading (a group, a group's row, an element on one line, a block written as it is) is
   drawn selected and hovered by the highlights behind it, as a list's rows are, not by its own box. */
.source :is(.sheet, .sheet-row, .line-element, .tag-line, .block-line, .sheet-held, .line-property).selected { background: none; }
.source :is(.sheet, .block-line, .line-element, .tag-line) { cursor: default; }
.body:has(> .highlights) { position: relative; isolation: isolate; }
.highlights { position: absolute; inset: 0; pointer-events: none; z-index: -1; }
.highlight { position: absolute; border-radius: 4px; }
.highlight.selected { background: var(--nx-viewer-selection, light-dark(#0969da1f, #388bfd33)); }
.highlight.selected-body {
  background: color-mix(in srgb, var(--nx-viewer-selection, light-dark(#0969da1f, #388bfd33)) 45%, transparent);
}
/* An open inspector: a raised neutral surface, in or out of focus. */
.highlight.selected-body.inspector-panel,
:host(:not(:focus-within)) .highlight.selected-body.inspector-panel {
  background: var(--nx-viewer-inspector-background, light-dark(#f6f8fa, #252526));
}
/* Out of focus, a selection stays, quieter, as a list's does. */
:host(:not(:focus-within)) .highlight.selected { background: var(--nx-viewer-selection-inactive, light-dark(#0000000f, #ffffff17)); }
:host(:not(:focus-within)) .highlight.selected-body {
  background: color-mix(in srgb, var(--nx-viewer-selection-inactive, light-dark(#0000000f, #ffffff17)) 45%, transparent);
}
.highlight.hovered { background: var(--nx-viewer-hover, light-dark(#0000000a, #ffffff0d)); }
/* Over a selection, the row under the pointer lightens it a little. */
.highlight.hovered.in-selection { background: var(--nx-viewer-hover-selected, light-dark(#0000000a, #ffffff12)); }
/* A selected sheet's bracket brightens, as an editor's guide for the block it is in does. */
.source .sheet.selected::after {
  border-color: var(--nx-viewer-selection-guide, light-dark(#0969da99, #4daafcb3));
}

/* The hover card: what a name or a value is, as code in the reading's code face, then its doc in
   its prose face, as an editor's hover shows them. It is placed against the frame, under or over
   what it describes. */
.card {
  position: absolute;
  z-index: 4;
  max-width: min(36rem, 100%);
  max-height: 20em;
  overflow: auto;
  padding: 6px 10px;
  border-radius: 6px;
  border: 1px solid var(--nx-viewer-card-border, light-dark(#d0d7de, #454545));
  background: var(--nx-viewer-card-background, light-dark(#ffffff, #202020));
  color: var(--nx-viewer-foreground, CanvasText);
  box-shadow: 0 4px 14px light-dark(rgb(0 0 0 / 0.12), rgb(0 0 0 / 0.5));
  font-family: var(--nx-viewer-prose-font-family, inherit);
  font-variation-settings: var(--nx-viewer-prose-font-variation, normal);
  font-size: 13px;
  line-height: 1.45;
  white-space: normal;
  overflow-wrap: break-word;
}
.card[hidden] { display: none; }
.card-signature {
  font-family: var(--nx-viewer-source-font-family, var(--mono));
  font-variation-settings: var(--nx-viewer-source-font-variation, normal);
  font-feature-settings: var(--nx-viewer-source-font-features, normal);
  font-size: var(--nx-viewer-source-font-size, 13px);
  white-space: pre-wrap;
}
/* An element's card is titled by its name, in prose, as the row names it. */
.card-title { display: flex; flex-wrap: wrap; align-items: center; column-gap: 6px; font-weight: 600; }
/* The kind of declaration, as a quiet chip before the name. */
.card-kind {
  padding: 0 6px;
  border-radius: 4px;
  font-size: 11px;
  font-weight: 500;
  line-height: 18px;
  /* Centered on the name's capitals rather than its line box, which sits a pixel lower. */
  position: relative;
  top: -1px;
  color: var(--nx-viewer-quiet-color, light-dark(#6e7781, #9d9d9d));
  background: light-dark(#0000000d, #ffffff14);
}
.card-detail { font-weight: 400; color: var(--nx-viewer-quiet-color, light-dark(#8c959f, #858585)); }
.card-doc {
  margin-top: 6px;
  padding-top: 6px;
  border-top: 1px solid var(--nx-viewer-rule, light-dark(#0000001f, #ffffff1f));
}
.card-doc > :first-child { margin-top: 0; }
.card-doc > :last-child { margin-bottom: 0; }
/* What a handle does, after what the item is, quieter. */
.card-hint { margin-top: 4px; color: var(--nx-viewer-quiet-color, light-dark(#8c959f, #858585)); font-family: var(--nx-viewer-prose-font-family, inherit); }
.card-doc :is(p, ul, ol, pre) { margin: 0 0 0.5em; }
.card-doc :is(ul, ol) { padding-left: 1.4em; }
.card-doc code {
  font-family: var(--nx-viewer-source-font-family, var(--mono));
  font-size: 0.92em;
  padding: 0 3px;
  border-radius: 3px;
  background: light-dark(#0000000d, #ffffff14);
}
.card-doc pre { padding: 4px 6px; border-radius: 4px; background: light-dark(#0000000a, #ffffff0f); overflow-x: auto; }
.card-doc pre code { padding: 0; background: none; white-space: pre; }
.card-doc a { color: var(--nx-viewer-link-color, light-dark(#0969da, #4daafc)); }

/* Editing, when the host allows it. A value that a click edits shows a faint mark and a text cursor
   under the pointer, or a hand for one that toggles or opens a popover, and a case a chevron, as a
   dropdown does; nothing else changes at rest. */
.body.editable .editable-value { cursor: text; }
.body.editable .editable-value:is(.edit-boolean, .edit-case, .edit-color) { cursor: pointer; }
.body.editable .editable-value:hover:not(.editing) {
  background: var(--nx-viewer-edit-hover, light-dark(#0000000f, #ffffff17));
  border-radius: 3px;
}
/* A boolean toggles on a second click, which would otherwise select the mark as a word. */
.body.editable .edit-boolean { user-select: none; }
/* An edit made and not yet in the host's tree reads muted, as a stale reading does. */
.source .pending { opacity: 0.55; }
/* A field takes its value's own place in the reading, in its font, and grows and wraps with its
   text. It reads as an input: an editor's background inside a focus ring drawn just outside the
   text, so nothing moves, and its own selection color, apart from the selected row's. */
.source .field {
  outline: none;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  border-radius: 2px;
  background: var(--nx-viewer-field-background, light-dark(#ffffff, #1e1e1e));
  box-shadow: 0 0 0 2px var(--nx-viewer-field-background, light-dark(#ffffff, #1e1e1e)),
    0 0 0 3px var(--nx-viewer-field-border, light-dark(#0090f1, #007fd4));
  caret-color: var(--nx-viewer-foreground, CanvasText);
  font-weight: 400;
}
/* A number's field never breaks inside the number. */
.source .field.field-number { white-space: nowrap; overflow-wrap: normal; }
/* The suffix a number keeps, just past its field, clear of the field's border. */
.source .number-unit { margin-left: 4px; color: var(--nx-viewer-unit-color, light-dark(#6e6e6e, #9a9a9a)); }
.source .number-unit[hidden] { display: none; }
/* Over several lines, a field is one box, as wide as its longest line. */
.source .field.field-lines { display: inline-block; vertical-align: top; }
.source .field::selection {
  background: var(--nx-viewer-field-selection, light-dark(#add6ff, #264f78));
}
.source .field.invalid {
  box-shadow: 0 0 0 2px var(--nx-viewer-field-background, light-dark(#ffffff, #1e1e1e)),
    0 0 0 3px var(--nx-viewer-invalid, light-dark(#cf222e, #f85149));
}
/* A popover opens over the reading, under its value, as the hover card does. */
.popover {
  position: absolute;
  z-index: 5;
  min-width: 12rem;
  max-width: min(28rem, 100%);
  padding: 4px;
  border-radius: 6px;
  border: 1px solid var(--nx-viewer-card-border, light-dark(#d0d7de, #454545));
  background: var(--nx-viewer-card-background, light-dark(#ffffff, #202020));
  color: var(--nx-viewer-foreground, CanvasText);
  box-shadow: 0 4px 14px light-dark(rgb(0 0 0 / 0.12), rgb(0 0 0 / 0.5));
  font-family: var(--nx-viewer-prose-font-family, inherit);
  font-variation-settings: var(--nx-viewer-prose-font-variation, normal);
  font-size: 13px;
  line-height: 1.45;
}
.popover input:not([type="color"]) {
  width: 100%;
  margin: 0;
  padding: 2px 6px;
  border: 0;
  border-radius: 4px;
  outline: none;
  font: inherit;
  color: inherit;
  background: light-dark(#0000000a, #ffffff0f);
}
.popover.colors { display: flex; gap: 6px; align-items: center; min-width: 0; }
/* After every rule that sets a popover's display, so a closed one never shows. */
.popover[hidden] { display: none; }
/* Why an editor cannot take its entry, under it, in the invalid ring's color. It only says; the
   pointer passes through it to what it covers. */
.edit-problem {
  position: absolute;
  z-index: 6;
  max-width: min(24rem, 100%);
  padding: 2px 6px;
  border-radius: 4px;
  border: 1px solid var(--nx-viewer-invalid, light-dark(#cf222e, #f85149));
  background: var(--nx-viewer-card-background, light-dark(#ffffff, #202020));
  color: var(--nx-viewer-foreground, CanvasText);
  font-family: var(--nx-viewer-prose-font-family, inherit);
  font-variation-settings: var(--nx-viewer-prose-font-variation, normal);
  font-size: 12px;
  line-height: 1.4;
  pointer-events: none;
}
.edit-problem[hidden] { display: none; }
.popover .popover-hex { font-family: var(--nx-viewer-source-font-family, var(--mono)); width: 10ch; }
.popover .popover-hex.invalid { box-shadow: inset 0 -1px 0 var(--nx-viewer-invalid, light-dark(#cf222e, #f85149)); }
/* A color row as design tools draw it: a square swatch, the hex, and the opacity in percent. */
.popover.colors { min-width: 0; }
.popover.colors > input.popover-hex { flex: 1 1 auto; width: 10ch; min-width: 0; }
.popover .popover-picker {
  flex: none;
  width: 22px;
  height: 22px;
  padding: 0;
  border: 0;
  background: none;
  cursor: pointer;
}
.popover .popover-picker::-webkit-color-swatch-wrapper { padding: 0; }
.popover .popover-picker::-webkit-color-swatch {
  border: 1px solid light-dark(#0000002e, #ffffff3d);
  border-radius: 4px;
}
.popover .popover-picker::-moz-color-swatch {
  border: 1px solid light-dark(#0000002e, #ffffff3d);
  border-radius: 4px;
}
.popover .popover-opacity {
  flex: none;
  display: inline-flex;
  align-items: baseline;
  padding: 2px 6px 2px 0;
  border-radius: 4px;
  background: light-dark(#0000000a, #ffffff0f);
  cursor: text;
}
.popover .popover-opacity > input.popover-alpha {
  width: 5ch;
  padding: 0 1px 0 6px;
  background: none;
  text-align: right;
  font-variant-numeric: tabular-nums;
  appearance: textfield;
  -moz-appearance: textfield;
}
.popover .popover-opacity > input.popover-alpha::-webkit-inner-spin-button,
.popover .popover-opacity > input.popover-alpha::-webkit-outer-spin-button { -webkit-appearance: none; margin: 0; }
.popover .popover-opacity:focus-within { box-shadow: inset 0 0 0 1px light-dark(#0969da, #007fd4); }
.popover .popover-alpha-unit { color: var(--nx-viewer-quiet-color, light-dark(#6e7781, #8b949e)); }
.popover .options { max-height: 16em; overflow: auto; margin-top: 4px; }
.popover .option {
  display: flex;
  flex-direction: column;
  padding: 2px 8px 2px 22px;
  border-radius: 4px;
  cursor: pointer;
  position: relative;
}
.popover .option[hidden] { display: none; }
.popover .option.active { background: var(--nx-viewer-selection, light-dark(#0969da1f, #388bfd33)); }
.popover .option.current::before { content: "\\2713"; position: absolute; left: 7px; }
/* A case's name reads in the prose font, as the value it is chosen for does. */
.popover .option-name {
  font-family: var(--nx-viewer-prose-font-family, inherit);
  font-size: var(--nx-viewer-source-font-size, 13px);
}
.popover .option-doc {
  color: var(--nx-viewer-fold-summary-color, light-dark(#6e7781, #9a9a9a));
  font-size: 12px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
/* A placeholder reads, quieter, in an empty field, and is never written. */
.source .field:empty::before {
  content: attr(data-placeholder);
  color: var(--nx-viewer-quiet-color, light-dark(#8c959f, #858585));
  pointer-events: none;
}
/* What an element does not write: an unset field in its inspector. */
.source .more { font-weight: 400; }
.source .dimmed-row { outline: none; }
.source .dimmed-row:focus-visible, .source .added-row:focus-visible { background: var(--nx-viewer-hover, light-dark(#0000000a, #ffffff0d)); border-radius: 3px; outline: none; }
.source .dimmed-row[hidden], .source .added-row[hidden] { display: none; }
/* An optional property with no default keeps a place for its value, as wide as a short entry, so the
   mark under the pointer and the field it opens are a size to click and type in; it reads the type
   the property takes, quieter. */
.source .more-value:empty, .source .more-value > .field:empty {
  display: inline-block;
  min-width: min(24ch, 100%);
  white-space: nowrap;
  min-height: 1lh;
  vertical-align: top;
}
/* A field opened in an unset property's place keeps the place's width as it fills. */
.source .more-value > .field { display: inline-block; min-width: min(24ch, 100%); vertical-align: top; }
/* An unset uitext property's field types in the prose font its value reads in once written. */
.source .more-value.more-prose > .field:not(:empty) {
  font-family: var(--nx-viewer-prose-font-family, inherit);
  font-variation-settings: var(--nx-viewer-prose-font-variation, inherit);
}
.source .more-value:empty::before {
  content: attr(data-placeholder);
  color: var(--nx-viewer-quiet-color, light-dark(#8c959f, #858585));
}
/* A placeholder that asks for text, as "Add description" does, reads in the prose font. */
.source .more-value.prose-placeholder:empty::before,
.source .more-value.prose-placeholder > .field:empty::before { font-family: var(--nx-viewer-prose-font-family, inherit); }
/* An empty field still reads as one, with room for the caret. */
.source .field:empty { display: inline-block; min-width: 1ch; min-height: 1lh; vertical-align: top; }
/* A written row's menu: a quiet mark at the end of the row's first line, inside its highlight, under
   the pointer and when selected. The row keeps room for it, so it moves nothing. */
.source .sheet-row[data-key] { position: relative; }
.source .row-menu {
  position: absolute;
  left: 100%;
  top: 0;
  margin-left: 0.5ch;
  padding: 0 0.4ch;
  border-radius: 3px;
  cursor: pointer;
  user-select: none;
  visibility: hidden;
  color: var(--nx-viewer-fold-color, light-dark(#8c959f, #7a7a7a));
  font-weight: 400;
}
.source .row-anchor { display: inline-block; width: 0; height: 1lh; vertical-align: top; }
.source .sheet-row:not(.nested-field) > :is(.sheet-value, .sheet-below) > .row-anchor > .row-menu,
.source .sheet-item > .line-element > .item-menu.row-end > .row-menu { left: auto; right: var(--row-end, 0px); top: 0; margin-left: 0; }
.source .sheet-row.prop-field:not(.nested-field, .field-below) > .sheet-value > .row-anchor > .row-menu { top: 2px; }
.body.editable .source .sheet-row[data-key]:not(.nested-field) > .sheet-value,
.source .sheet-item:has(> .line-element > .item-menu.row-end) { padding-right: 2.5ch; }
.body.editable .source .sheet-row[data-key]:not(.nested-field) > .sheet-value:has(> .row-anchor.with-named) { padding-right: 5.4ch; }
/* An inspector's boxes end before that column, all at one place, so no button stands on a value. */
.body.editable .source .inspector .sheet-row.prop-field:not(.field-below, .nested-field.open) > .sheet-value { margin-right: 2.6ch; padding-right: 6px; }
.body.editable .source .inspector .sheet-row.prop-field:not(.field-below, .nested-field.open) > .sheet-value:has(> .row-anchor.with-named) { padding-right: 3.2ch; }
.source .sheet-item:has(> .line-element > .item-menu.row-end) { position: relative; }
.source .line-element > .item-menu.row-end { position: static; }
/* A row narrower than its highlight stays under the pointer on the way to its menu, along its first
   line. Only then: from elsewhere the room beside the rows is that of what holds them. */
.body.editable .source .sheet-row[data-key]:not(.nested-field):hover::before,
.source .sheet-item:has(> .line-element > .item-menu.row-end):hover::before {
  content: "";
  position: absolute;
  left: 100%;
  top: 0;
  height: 1lh;
  width: max(0px, calc(-1 * var(--row-end, 0px)));
}
.body.editable .source .sheet-row.prop-field:not(.nested-field, .field-below):hover::before { height: calc(1lh + 4px); }
.source .sheet-row[data-key]:is(:hover, .hovered) > :is(.sheet-value, .sheet-below) > .row-anchor > .row-menu,
.source .sheet-row.selected > :is(.sheet-value, .sheet-below) > .row-anchor > .row-menu,
.source .sheet-item:is(:hover, :has(> .hovered)) > .line-element > .item-menu.row-end > .row-menu,
.source .row-menu.shared.selected { visibility: visible; }
/* The menu of a row around the one under the pointer stays out of sight. */
.source .sheet-row:not(.selected):has(:is(.sheet-row[data-key], .sheet-item, .sheet-head):hover, :is(.sheet-row[data-key], .sheet, .sheet-item > .line-element).hovered) > :is(.sheet-value, .sheet-below) > .row-anchor > .row-menu { visibility: hidden; }
/* While an item that shares the row's line is selected, the row shows the item's mark alone. */
.source .sheet-row:has(> .row-menu.shared.selected) > :is(.sheet-value, .sheet-below) > .row-anchor > .row-menu { visibility: hidden; }
/* An inline property's mark follows it while it is selected, taking room in the line. */
.source .property-menu { display: none; }
.source .property-menu:has(> .row-menu.selected) { display: inline-block; position: relative; width: 2.5ch; height: 1lh; vertical-align: top; }
.source .property-menu > .row-menu { left: 0; margin-left: 0.25ch; }
/* Where its room would wrap a line that only just fits, it hangs over the gap instead. */
.source .property-menu.over-gap:has(> .row-menu.selected) { width: 0; }
/* A line's own mark gives way to the one of a property or an item selected on it, at the same place. */
.source :has(> .item-menu > .row-menu.shared.selected) > .item-menu > .row-menu:not(.shared) { visibility: hidden; }
.source .row-menu:hover { color: var(--nx-viewer-foreground, CanvasText); background: var(--nx-viewer-edit-hover, light-dark(#0000000f, #ffffff17)); }
/* An item's menu hangs past the end of its first line from a point that takes no room. */
.source .item-menu { position: relative; display: inline-block; width: 0; height: 1lh; vertical-align: top; }
.source .item-menu > .row-menu { left: 0; }
/* A folded group's header lines its parts up by their text; the mark's anchor has none, so it takes
   the line's top instead of standing on the text and making the line taller. */
.source .sheet.folded > .sheet-head > .item-menu { align-self: flex-start; }
/* At the end of an item's header it keeps its room, so the header's text ends before it. */
.source .sheet-head:has(> .item-menu.at-end) { position: relative; }
.source .sheet:not(.folded, .row-element) > .sheet-head:has(> .item-menu.at-end) { padding-right: 2.5ch; }
/* A name or an id with no room for its longest word breaks inside it rather than run under the menu. */
.source .sheet:not(.folded, .row-element) > .sheet-head:has(> .item-menu.at-end) > :is(.sheet-kind, .id-value) { white-space: pre-wrap; overflow-wrap: anywhere; }
.source .sheet-head > .item-menu.at-end { position: absolute; right: 0; top: 0; width: 2ch; text-align: right; }
.source .sheet.folded > .sheet-head > .item-menu.at-end, .source .row-element > .row-head > .item-menu.at-end { position: static; flex: none; margin-left: auto; }
.source .row-element > .row-head > :is(.unset-mark, .row-pin) ~ .item-menu.at-end { margin-left: 0; }
.source .item-menu.at-end > .row-menu { position: static; margin-left: 0; }
.source .sheet.selected > .sheet-head > .item-menu > .row-menu:not(.shared),
.source .sheet-head:hover > .item-menu > .row-menu:not(.shared),
.source .sheet.hovered > .sheet-head > .item-menu > .row-menu:not(.shared),
.source .line-element.selected > .item-menu > .row-menu:not(.shared),
.source .line-element:hover > .item-menu > .row-menu:not(.shared) { visibility: visible; }
/* An item that moves is dragged by its icon and its name, which keep the usual pointer, as rows in
   a design tool's layers do, with no text selection or panning to compete with the drag. */
.body.editable .drag-handle { touch-action: none; user-select: none; -webkit-user-select: none; }
/* A touch on a handle's icon may be taken as one on the fold chevron beside it, which then must not
   pan either. */
.body.editable .sheet-head:has(> .drag-handle) > .fold { touch-action: none; }
/* A name is one word: as a box of its own it takes a touch-action, which an inline span does not. */
.body.editable :is(.sheet-kind, .line-kind).drag-handle { display: inline-block; text-indent: 0; }
.body.dragging, .body.dragging * { cursor: grabbing !important; }
/* While dragged, the item stays where it is, muted, and a copy of one line follows the pointer. */
.source .drag-source { opacity: 0.4; }
.drag-ghost {
  position: absolute;
  z-index: 6;
  display: flex;
  align-items: center;
  gap: 0.6ch;
  max-width: 24rem;
  padding: 2px 8px;
  border-radius: 4px;
  border: 1px solid var(--nx-viewer-card-border, light-dark(#d0d7de, #454545));
  background: var(--nx-viewer-card-background, light-dark(#ffffff, #202020));
  color: var(--nx-viewer-foreground, CanvasText);
  box-shadow: 0 4px 14px light-dark(rgb(0 0 0 / 0.12), rgb(0 0 0 / 0.5));
  font-family: var(--nx-viewer-source-font-family, var(--mono));
  font-size: var(--nx-viewer-source-font-size, 13px);
  font-weight: 600;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  pointer-events: none;
  opacity: 0.92;
}
.drag-ghost > .element-icon {
  display: inline-block;
  flex: none;
  width: 1em;
  height: 1em;
  color: var(--nx-viewer-icon-color, light-dark(#6e7781, #8b949e));
}
.drag-ghost > .element-icon > svg { display: block; width: 100%; height: 100%; stroke-width: 1.75; }
.drag-ghost > span:last-child { overflow: hidden; text-overflow: ellipsis; }
/* Where the dragged item would land: a line in the selection's color between two items. */
.drop-line {
  position: absolute;
  z-index: 2;
  height: 2px;
  border-radius: 1px;
  background: var(--nx-viewer-drop-line, var(--nx-viewer-selection-guide, light-dark(#0969da, #4daafc)));
  pointer-events: none;
}
.drop-line[hidden] { display: none; }
/* A row's menu opens over the reading, as a popover does. */
.menu {
  position: absolute;
  z-index: 5;
  min-width: 10rem;
  padding: 4px;
  border-radius: 6px;
  border: 1px solid var(--nx-viewer-card-border, light-dark(#d0d7de, #454545));
  background: var(--nx-viewer-card-background, light-dark(#ffffff, #202020));
  color: var(--nx-viewer-foreground, CanvasText);
  box-shadow: 0 4px 14px light-dark(rgb(0 0 0 / 0.12), rgb(0 0 0 / 0.5));
  font-family: var(--nx-viewer-prose-font-family, inherit);
  font-variation-settings: var(--nx-viewer-prose-font-variation, normal);
  font-size: 13px;
  line-height: 1.45;
}
.menu[hidden] { display: none; }
.menu-item {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 24px;
  padding: 2px 8px;
  border-radius: 4px;
  cursor: pointer;
  outline: none;
}
/* A default the item resets to, quieter, as the reading draws it. */
.menu-value {
  color: var(--nx-viewer-quiet-color, light-dark(#8c959f, #858585));
  font-family: var(--nx-viewer-source-font-family, var(--mono));
  font-size: var(--nx-viewer-source-font-size, 13px);
  white-space: nowrap;
}
.menu-value .swatch {
  display: inline-block;
  width: 0.75em;
  height: 0.75em;
  margin-right: 0.4em;
  border-radius: 2px;
  box-shadow: inset 0 0 0 1px light-dark(rgb(0 0 0 / 0.25), rgb(255 255 255 / 0.4));
  vertical-align: -0.05em;
}
.menu-item:hover, .menu-item:focus { background: var(--nx-viewer-selection, light-dark(#0969da1f, #388bfd33)); }
/* A few cases list with their filter out of sight, still taking the keys, until something is typed. */
.popover.short > .popover-filter:placeholder-shown { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); padding: 0; }
.popover.short > .popover-filter:placeholder-shown + .options { margin-top: 0; }
/* A choices list, Paper-style: each choice's label, then its value, quieter, in a second column; one
   column when no choice has a label. The default's row leads, set off by a rule. */
.popover.choices { min-width: 8rem; }
.popover .choices-list { margin-top: 0; display: grid; grid-template-columns: minmax(0, 1fr); }
.popover .choices-list.labeled { grid-template-columns: max-content minmax(0, 1fr); column-gap: 16px; }
.popover .option.choice {
  display: grid;
  grid-column: 1 / -1;
  grid-template-columns: subgrid;
  align-items: baseline;
  font-family: var(--nx-viewer-source-font-family, var(--mono));
  font-size: var(--nx-viewer-source-font-size, 13px);
}
.popover .option.choice[hidden] { display: none; }
.popover .choice-value { color: var(--nx-viewer-quiet-color, light-dark(#8c959f, #858585)); white-space: nowrap; }
.popover .choice-value.alone { color: inherit; }
/* With one column, the default's row keeps "Default" and the default on one line. */
.popover .choices-list:not(.labeled) .option.choice-default:not([hidden]) {
  display: flex;
  flex-direction: row;
  align-items: baseline;
  gap: 16px;
}
.popover .choice-default .choice-label { font-family: var(--nx-viewer-prose-font-family, inherit); font-size: 13px; }
.popover .choices-rule {
  grid-column: 1 / -1;
  height: 1px;
  margin: 3px 4px;
  background: var(--nx-viewer-rule, light-dark(#0000001f, #ffffff1f));
}
.popover .choices-rule[hidden] { display: none; }
/* A color's choices lead its popover, over its field and picker. */
.popover.colors.with-choices { flex-wrap: wrap; }
.popover.colors.with-choices > .popover-hex { flex: 1 1 auto; width: auto; min-width: 0; }
.popover.colors .choices-list { flex: 1 0 100%; margin: 0 0 4px; }
.popover .choices-list[hidden] { display: none; }
.popover .option .swatch {
  display: inline-block;
  width: 0.75em;
  height: 0.75em;
  margin-right: 0.4em;
  border-radius: 2px;
  box-shadow: inset 0 0 0 1px light-dark(rgb(0 0 0 / 0.25), rgb(255 255 255 / 0.4));
  vertical-align: -0.05em;
}
/* A field's choices chevron: drawn where it would stand in the line, just past the value, and taken
   out of it, so nothing moves. */
.source .value-tools {
  position: absolute;
  z-index: 2;
  display: inline-flex;
  align-items: stretch;
  gap: 2px;
  height: 1lh;
  /* Padding, not a margin: the gap is the tools', so a pointer crossing it keeps them. */
  padding-left: 4px;
  user-select: none;
  white-space: nowrap;
}
/* Taking room in the line, past an open field with more of its line after it. */
.source .value-tools.in-line { position: static; vertical-align: top; }
.source .value-tools .choices-toggle { display: none; }
.source .value-tools .choices-toggle::after {
  content: "";
  position: absolute;
  inset: 0;
  background: var(--nx-viewer-fold-color, light-dark(#8c959f, #7a7a7a));
  mask: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='black' stroke-width='2.5' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='m6 9 6 6 6-6'/%3E%3C/svg%3E") center / 10px no-repeat;
}
.source .value-tools .choices-toggle:hover::after {
  background: var(--nx-viewer-foreground, CanvasText);
}
.source .value-tools.with-choices .choices-toggle { display: inline-block; position: relative; width: 12px; cursor: pointer; }
.source .value-tools.open .choices-toggle::after { transform: rotate(180deg); }
.body.scrubbing, .body.scrubbing * { cursor: ew-resize !important; user-select: none; }
/* A property's named-values button: a quiet hexagon just past its value, before an inline one's menu, under the
   pointer, while selected or open, from a point that takes no room, so it moves nothing. */
.source .named-values {
  position: absolute;
  left: 0;
  top: 0;
  margin-left: 0.5ch;
  display: inline-flex;
  align-items: center;
  height: 1lh;
  padding: 0 0.3ch;
  border-radius: 3px;
  cursor: pointer;
  user-select: none;
  visibility: hidden;
  color: var(--nx-viewer-fold-color, light-dark(#8c959f, #7a7a7a));
}
.source .named-values > svg { width: 1em; height: 1em; }
/* A row's stands where its value ends; its menu is at the row's end. */
.source .sheet-row:not(.nested-field) > :is(.sheet-value, .sheet-below) > .row-anchor > .named-values { left: auto; top: auto; }
.source .property-menu.with-named:has(> .row-menu.selected) { width: 5.6ch; }
.source .property-menu.with-named > .row-menu { left: 3ch; }
.source .named-anchor { position: relative; display: inline-block; width: 0; height: 1lh; vertical-align: top; }
.source .sheet-row:is(:hover, .hovered) > :is(.sheet-value, .sheet-below) > .row-anchor > .named-values,
.source .sheet-row.selected > :is(.sheet-value, .sheet-below) > .row-anchor > .named-values,
.source .sheet-row:has(> .sheet-value .editing) > .sheet-value > .row-anchor > .named-values,
.source .sheet-row:focus-within > .sheet-value > .row-anchor > .named-values,
.source [data-role="declaration"]:hover > .named-anchor > .named-values,
.source [data-role="declaration"].selected > .named-anchor > .named-values,
.source [data-role="declaration"]:hover > .row-element > .row-head > .named-anchor > .named-values,
.source [data-role="declaration"].selected > .row-element > .row-head > .named-anchor > .named-values,
.source [data-role="declaration"]:has(> .row-element.selected) > .row-element > .row-head > .named-anchor > .named-values,
.source .property-menu:has(> .row-menu.selected) > .named-values,
.source .named-values.open { visibility: visible; }
.source .named-values:hover, .source .named-values.open {
  color: var(--nx-viewer-foreground, CanvasText);
  background: var(--nx-viewer-edit-hover, light-dark(#0000000f, #ffffff17));
}
.source .reference-token { cursor: pointer; }
/* While a token is replaced by a value, its braces and swatch give way to the value's editor. */
.source .sheet-value:has(> .replacing.editing) > :is(.value-brace, .swatch) { display: none; }
/* What an element does not set: each property's name and default, and under them what it is for. */
.popover.unset { width: max-content; min-width: 16rem; max-width: min(24rem, 100%); }
.popover.unset > .unset-heading { padding: 2px 8px 4px; font-size: 11px; color: var(--nx-viewer-quiet-color, light-dark(#6e7781, #8b949e)); }
.popover .unset-list { max-height: 22em; overflow: auto; overscroll-behavior: contain; }
.popover.unset:not(.short) .unset-list { margin-top: 4px; }
.popover .unset-row {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  column-gap: 16px;
  align-items: baseline;
  padding: 3px 8px;
  border-radius: 4px;
  cursor: pointer;
}
.popover.view-only .unset-row,
.popover .unset-row[aria-disabled="true"] { cursor: default; }
.popover:not(.view-only) .unset-row[aria-disabled="true"] > .unset-name { color: var(--nx-viewer-quiet-color, light-dark(#6e7781, #8b949e)); }
.popover .unset-row[hidden] { display: none; }
.popover .unset-row.active { background: var(--nx-viewer-selection, light-dark(#0969da1f, #388bfd33)); }
.popover .unset-value { max-width: 14rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--nx-viewer-quiet-color, light-dark(#6e7781, #8b949e)); }
.popover .unset-value .swatch { display: inline-block; width: 0.8em; height: 0.8em; margin-right: 0.4em; border-radius: 2px; box-shadow: inset 0 0 0 1px light-dark(rgb(0 0 0 / 0.25), rgb(255 255 255 / 0.4)); vertical-align: -0.05em; }
.popover .unset-doc { grid-column: 1 / -1; color: var(--nx-viewer-fold-summary-color, light-dark(#6e7781, #9a9a9a)); font-size: 12px; }
.popover .unset-type { font-family: var(--nx-viewer-source-font-family, var(--mono)); font-size: 12px; }
/* The named-values popover: a search field over the values by group, each with its preview. */
/* As wide as its widest row, within the room the window leaves; fixed once open. */
.popover.named { width: max-content; min-width: 22rem; max-width: min(36rem, 100%); padding: 0; display: flex; flex-direction: column; overflow: hidden; }
.popover.named[hidden] { display: none; }
.popover.named > .popover-filter { width: auto; margin: 6px 6px 0; }
/* No top padding: a sticky group heading sticks inside it, and rows would show above the heading. */
.popover .named-list { max-height: 18em; overflow: auto; overscroll-behavior: contain; padding: 0 0 4px; }
.popover .named-list > :first-child { margin-top: 2px; }
.popover .named-group {
  position: sticky;
  top: 0;
  z-index: 1;
  padding: 6px 10px 2px;
  background: var(--nx-viewer-card-background, light-dark(#ffffff, #202020));
  color: var(--nx-viewer-quiet-color, light-dark(#6e7781, #8b949e));
  font-size: 11px;
}
.popover .named-group[hidden], .popover .named-row[hidden], .popover .named-rule[hidden] { display: none; }
.popover .named-row {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  gap: 12px;
  align-items: baseline;
  padding: 1px 10px 1px 24px;
  margin: 0 4px;
  border-radius: 4px;
  cursor: pointer;
  position: relative;
}
.popover .named-row.active { background: var(--nx-viewer-selection, light-dark(#0969da1f, #388bfd33)); }
.popover .named-row.current::before { content: "\\2713"; position: absolute; left: 8px; }
.popover .named-name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-family: var(--nx-viewer-source-font-family, var(--mono));
  font-size: var(--nx-viewer-source-font-size, 13px);
}
.popover .named-quiet { color: var(--nx-viewer-quiet-color, light-dark(#8c959f, #858585)); }
.popover .named-default .named-name { font-family: inherit; font-size: 13px; }
.popover .named-preview {
  max-width: 9rem;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--nx-viewer-quiet-color, light-dark(#6e7781, #8b949e));
  font-family: var(--nx-viewer-source-font-family, var(--mono));
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}
.popover .named-preview .swatch {
  display: inline-block;
  width: 0.8em;
  height: 0.8em;
  margin-right: 0.4em;
  border-radius: 2px;
  box-shadow: inset 0 0 0 1px light-dark(rgb(0 0 0 / 0.25), rgb(255 255 255 / 0.4));
  vertical-align: -0.05em;
}
/* A color outside sRGB: its gamut before its nearest sRGB hex, so the column stays one format. */
.popover .named-preview .gamut-tag {
  margin-right: 0.4em;
  padding: 0 0.3em;
  border-radius: 3px;
  border: 1px solid currentColor;
  font-family: var(--sans, system-ui, sans-serif);
  font-size: 9px;
  font-weight: 600;
  /* A box of its own: an inline span's border doesn't count toward the line, so the preview's
     overflow clipped it, the top edge on some fonts. Centred on the row's middle, which sits 1px
     below the swatch and the hex, whatever font the tag itself is drawn in. */
  display: inline-block;
  line-height: 1.3;
  vertical-align: middle;
  position: relative;
  top: -1px;
  opacity: 0.8;
}
.popover .named-rule { height: 1px; margin: 3px 8px; background: var(--nx-viewer-rule, light-dark(#0000001f, #ffffff1f)); }
.popover .named-empty { padding: 8px 10px; color: var(--nx-viewer-quiet-color, light-dark(#6e7781, #8b949e)); }
.popover .named-empty:empty { padding: 0; }
/* Two lines, always kept, so the popover keeps its size: the doc, then the exact value, quieter. */
.popover .named-detail {
  padding: 4px 10px;
  border-top: 1px solid var(--nx-viewer-rule, light-dark(#0000001f, #ffffff1f));
  font-size: 11.5px;
}
.popover .named-detail[hidden], .popover .named-detail > [hidden], .popover .named-foot[hidden] { display: none; }
.popover .named-detail > div {
  min-height: 1lh;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.popover .named-detail .named-exact {
  font-family: var(--mono);
  color: var(--nx-viewer-quiet-color, light-dark(#6e7781, #8b949e));
}
.popover .named-foot {
  padding: 4px 10px;
  border-top: 1px solid var(--nx-viewer-rule, light-dark(#0000001f, #ffffff1f));
  color: var(--nx-viewer-quiet-color, light-dark(#8c959f, #858585));
  font-size: 11.5px;
}
`;
