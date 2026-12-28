/**
 * `<nx-viewer>`: an NX document's source tree as a reading view.
 *
 * <para>The element takes a `SourceTree`, as the language service's `sourceTree` query answers it,
 * and the text of the document it describes, and shows that text as it reads rather than as it is
 * typed: an element written over several lines reads as a group under its name, with a row to each
 * property and no tags; an element on one line reads as its name and properties; and the rest
 * reads as written, in the colors the host's editor gives it. Every piece carries its node's key.
 * It has no framework dependency and keeps its markup and styles in a shadow root.</para>
 */
import type { EditorRange, SourceEdit, SourceProperty, SourceRole, SourceTree } from "@nx-lang/language-protocol";

import { changeDetails, compositionOwner, detailsOpen, emptyDetails, isComposition, mapDetails, reconcileDetails, sameDetails, type NxDetailsState } from "./compact.js";
import { cardOf, propertyCardOf, type Card } from "./card.js";
import {
  editOf,
  editTargets,
  isHexColor,
  isRemovable,
  isRequired,
  editorOfType,
  implicitType,
  inUsualUnit,
  removalOf,
  runProblem,
  unitsInPlaceOf,
  unsetProperties,
  unwrittenProperties,
  writtenNumber,
  type EditTarget,
  type UnwrittenProperty
} from "./edit.js";
import {
  caseOptions,
  choiceMatches,
  choiceRows,
  choicesOf,
  defaultShown,
  defaultValue,
  offsetAtPoint,
  pickerColor,
  colorFromPart,
  expandHex,
  preserveHexAlpha,
  withOpacity,
  withSuffix,
  numberProblem,
  showValue,
  stepTarget,
  valueHost
} from "./editors.js";
import { renderMarkdown } from "./markdown.js";
import { ItemMap, itemListOf, mappedKey, needsOne, type ItemList } from "./move.js";
import { isBooleanType, presentationOf, derivedLabel } from "./labels.js";
import {
  attributePlace,
  filterWords,
  importAliases,
  letPlace,
  nameAt,
  cutName,
  nameParts,
  rowHolds,
  nameRoot,
  namedValues,
  previewText,
  suggestionNamed,
  unsetPlace,
  type NamedPlace
} from "./named.js";
import { foldPlan, type FoldPlan } from "./folds.js";
import { docSummary, defaultFolded, hexParts, readingRuns, renderSource, topLevelLet, uiTextType, type NxViewerColor, type NxViewerIcons, type ReadingRun } from "./source.js";
import { styles } from "./styles.js";
import { elementName, elementProperties, indexTree, isWholeValue, nodeOf, spreadLabel, spreadUnder, type TreeIndex } from "./tree.js";

export type { NxDetailsState } from "./compact.js";
export const NX_DETAILS_EVENT = "nx-details";
export interface NxDetailsDetail {
  readonly state: NxDetailsState;
  readonly selection: string | undefined;
}

export { nodeAtSpan } from "./tree.js";
export { keyAtRange, keyOfChange, rangeOfKey, spanOfChanges } from "./selection.js";
export { createEditQueue, type EditedDocument, type EditQueue, type VisualEdit } from "./edits.js";
export type { NxViewerColor, NxViewerIcons } from "./source.js";

/** The tag the element is defined under. */
export const NX_VIEWER_TAG = "nx-viewer";

/** The event fired when a reader selects a node. */
export const NX_SELECT_EVENT = "nx-select";

/** The event fired when a reader folds or unfolds a group or a declaration. */
export const NX_FOLD_EVENT = "nx-fold";

/** The event fired when a reader commits an edit, when the host has set `editable`. */
export const NX_EDIT_EVENT = "nx-edit";

/**
 * The event fired when a reader asks to open a value the reading cannot edit, as an expression, in
 * the host's source editor, when the host has set `editable`.
 */
export const NX_OPEN_EVENT = "nx-open";

/**
 * The event fired when the open editor comes to hold an entry that differs from its value, and when
 * it no longer does, as when it commits, cancels or closes, so a host can offer Undo for an edit not
 * yet committed.
 */
export const NX_DRAFT_EVENT = "nx-draft";

/** What the `nx-edit` event carries: the target node's key and the edit, for the `sourceEdit` query. */
export interface NxEditDetail {
  /** The key of the node the edit is aimed at: a literal, a case, a run of text or an attribute. */
  readonly key: string;
  readonly edit: SourceEdit;
  /**
   * Set on a value the reader is still changing, as scrubbing, the color picker or a pause in typing
   * gives it: shown at once, replaced by the next value, and ended by an edit without `live`, the
   * value committed or, when the change is cancelled, the value it began from.
   */
  readonly live?: true;
}

/** What the `nx-open` event carries: the node to open in the source. */
export interface NxOpenDetail {
  readonly key: string;
  readonly role: SourceRole;
  readonly range: EditorRange;
}

/** What the `nx-draft` event carries. */
export interface NxDraftDetail {
  /** Whether the open editor holds an entry that differs from its value. */
  readonly changed: boolean;
}

/** What the `nx-fold` event carries. */
export interface NxFoldDetail {
  /** The keys of every unit folded now. */
  readonly folded: readonly string[];
  /**
   * The selection after the fold: the folded unit that holds it when a fold hid it, or nothing
   * when the unit that hid it is a run, which is not a node.
   */
  readonly selection: string | undefined;
}

/** What the `nx-select` event carries. */
export interface NxSelectDetail {
  /** The selected node's key. */
  readonly key: string;
  /** Its role. */
  readonly role: SourceRole;
  /** The range it covers. */
  readonly range: EditorRange;
}

/** Renders a doc comment's Markdown as the host wants it read. */
export type NxViewerMarkdown = (markdown: string) => Node;

/** The element's properties, which a host may set before the element is defined. */
const PROPERTIES = ["tree", "text", "colors", "icons", "markdown", "folded", "selection", "stale", "editable", "detailsState"] as const;


/** How far the pointer moves sideways before a press on a number's lead scrubs it, in pixels. */
const SCRUB_SLOP = 4;

/** How far the pointer moves while pressed, in pixels, before the text it selects is a selection of text, not a click. */
const TEXT_SELECT_SLOP = 6;

/** How far the pointer moves sideways, in pixels, for a scrubbed number to step once. */
const SCRUB_STEP = 3;

/** The tooltip of a value's choices chevron. */
const CHOICES_TITLE = "Choices (Alt+\u2193)";

/** How far short of the pane's edge a row's highlight ends, and how far inside that an element value's buttons do. */
const HIGHLIGHT_INSET = 8;
const VALUE_END = 4;

/** The most properties the list of unset ones shows with its filter out of sight until something is typed. */
const MOST_UNSET_WITHOUT_FILTER = 8;

/** The most cases a case's popover lists with its filter out of sight until something is typed. */
const MOST_CASES_WITHOUT_FILTER = 5;

/** How long the pointer rests on a name or a value before its first card opens, in milliseconds. */
const CARD_DELAY = 1000;

/**
 * How long after a card was last shown the next opens at once, in milliseconds, as a design tool's
 * tooltips do while the pointer moves from one to the next.
 */
const CARD_WARM = 1500;

/** How long a card waits to open while the cards are warm, in milliseconds. */
const CARD_WARM_DELAY = 80;

/** How long a card stays once the pointer leaves it and what it describes, to reach it. */
const CARD_GRACE = 300;

/** The room between a card and what it describes, in pixels. */
const CARD_GAP = 4;
/** How far right of what a hover card describes it starts, so the labels below stay readable. */
const CARD_SHIFT = 8;
/** How far right of the pointer a card starts when what it describes is wider than this. */
const CARD_POINTER_SHIFT = 12;
const CARD_WIDE = 160;
/** How long typing pauses before an invalid entry says why, in milliseconds. */
const PROBLEM_DELAY = 400;

/**
 * How long, in milliseconds, a reading left with no tree keeps the height it had, for a host that
 * gives the next tree a little later.
 */
const EMPTY_HOLD = 1000;
/** How far beside its editor an invalid entry says why, in pixels. */
const PROBLEM_GAP = 8;

// A module imported where there is no DOM still loads; the element is only defined where
// `HTMLElement` exists.
const ElementBase = (typeof HTMLElement === "undefined" ? class {} : HTMLElement) as typeof HTMLElement;

/**
 * What a click selects, and what the pointer and the arrow keys move between: an element on lines
 * of its own (through its header), a row of a group, an element on one line, an element written as
 * its tags that starts a line, or a block written as it is, as an `if` or a `for`. A group's header
 * stands for its group.
 */
const UNITS = ".sheet-head, .sheet-row:not(.more), .line-element, .tag-line, .block-line";

/** The units as they are drawn selected: a group stands for itself, not through its header. */
const DRAWN_UNITS = ".sheet, .sheet-row:not(.more), .line-element, .tag-line, .block-line, .line-property";

/** What holds lines without being one: a point on it is between lines, or beside them. */
const LINE_HOLDERS =
  ".sheet, .sheet-item, .sheet-held, .sheet-list, .sheet-below, .inspector, .inspector-fields, .sheet-row.field-below, .nested-field.open, .nested-field.open > .sheet-value";

/** The most room between two lines, in pixels, that belongs to the lines and not to what holds them. */
const LINE_GAP = 8;

/** How far the pointer moves, in pixels, before a press on an item's handle becomes a drag. */
const DRAG_SLOP = 4;

/** How near the top or bottom of what scrolls the reading a drag scrolls it, in pixels. */
const DRAG_EDGE = 40;

/** How far a drag at the very edge scrolls the reading on each frame, in pixels. */
const DRAG_SPEED = 16;

/** How far above the first item or below the last a drag still lands in the list, in pixels. */
const DRAG_REACH = 24;

/**
 * What `element` reads as, word by word: its text, with an icon read by its label, for telling a
 * screen reader what is selected.
 */
function spoken(element: Element): string {
  const words: string[] = [];
  const walk = (node: Node) => {
    if (node.nodeType === 3) {
      words.push(node.textContent ?? "");
      return;
    }
    if (node.nodeType !== 1) {
      return;
    }
    const child = node as Element;
    if (child.matches(".row-menu, .unset-mark")) {
      // A mark is a button of its own, not part of what the row says.
      return;
    }
    // What is drawn hidden, as a case's written form, reads nothing, and a case's description
    // reads only where it shows, on a property's line.
    const description = child.classList.contains("case-description");
    if (child.hasAttribute("hidden") || (description && !child.matches(".prop-field > .sheet-value > .case-description"))) {
      return;
    }
    if (description && (child.textContent ?? "").trim() !== "") {
      // A description is read apart from the case it follows.
      words.push(", ");
    }
    const label = child.getAttribute("role") === "img" ? child.getAttribute("aria-label") : null;
    if (label !== null) {
      words.push(`${label} `);
      return;
    }
    child.childNodes.forEach(walk);
  };
  walk(element);
  return words.join("").replace(/\s+/g, " ").trim();
}

/** An editor open on one value: a field in the value's place, or a popover over the reading. */
interface EditSession {
  readonly target: EditTarget;
  /** The value's rendering. */
  readonly span: HTMLElement;
  /** Where the value's text sits, and what it held, put back when the edit is cancelled. */
  readonly host?: HTMLElement;
  readonly restore?: readonly Node[];
  /** A text, number or run field. */
  readonly field?: HTMLElement;
  /** A popover's field: a case's filter or a color's hex. */
  readonly input?: HTMLInputElement;
  /** A color's picker, and what listens to it and to the hex field. */
  readonly picker?: HTMLInputElement;
  readonly listening?: AbortController;
  /** A case popover's options, and the one Enter chooses. */
  readonly options?: readonly HTMLElement[];
  active?: HTMLElement | undefined;
  /** The rows of the choices listed with a field or a color, their list, and the one Enter picks. */
  choices?: HTMLElement[];
  choiceList?: HTMLElement;
  choiceActive?: HTMLElement | undefined;
  /** Whether a field's choices are listed under it; a color's always are. */
  choicesOpen?: boolean;
  /** For a color edited in its parts: which part its field holds, and the color it opened on. */
  colorPart?: "hex" | "opacity";
  colorFrom?: string;
  /** The suffix shown past a number's field, which an entry with none of its own takes. */
  readonly unit?: HTMLElement | undefined;
  closed: boolean;
}

/** The named-values popover open on a place. */
interface UnsetSession {
  readonly element: string;
  readonly mark: HTMLElement;
  readonly input: HTMLInputElement;
  readonly rows: readonly HTMLElement[];
  active: HTMLElement | undefined;
}

interface NamedSession {
  readonly place: NamedPlace;
  /** What opened it, which it is placed by and marks open. */
  readonly anchor: HTMLElement;
  readonly button: HTMLElement | undefined;
  readonly input: HTMLInputElement;
  /** Its rows, the default's first when there is one. */
  readonly rows: readonly HTMLElement[];
  active: HTMLElement | undefined;
}

/** Whether `event` is Ctrl+Space, or Alt+Escape (Option+Esc), which open a property's named values. */
function isNamedKey(event: KeyboardEvent): boolean {
  return (event.ctrlKey && !event.altKey && !event.metaKey && (event.key === " " || event.code === "Space")) || (event.altKey && !event.ctrlKey && !event.metaKey && event.key === "Escape");
}

/**
 * `oklch(…)` or `oklab(…)` text rounded to what a reader can tell apart: lightness and chroma (or a
 * and b) to 3 places, hue to 1. Other text is returned as it is.
 */
function roundedColor(text: string): string {
  const match = /^(oklch|oklab)\(([^)]*)\)$/.exec(text.trim());
  if (match === null) {
    return text;
  }
  const places = match[1] === "oklch" ? [3, 3, 1] : [3, 3, 3];
  const parts = match[2]!.trim().split(/\s+/);
  const rounded = parts.map((part, index) => {
    const number = Number(part);
    return index < places.length && part !== "" && Number.isFinite(number) ? String(Number(number.toFixed(places[index]))) : part;
  });
  return `${match[1]}(${rounded.join(" ")})`;
}

/** The hexagon the named-values button shows when the host draws no `named-values` icon. */
function hexagon(document: Document): SVGSVGElement {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", "0 0 16 16");
  svg.setAttribute("fill", "none");
  svg.setAttribute("stroke", "currentColor");
  svg.setAttribute("stroke-width", "1.25");
  // Figma's "Apply variable" mark: a hexagon with a small filled dot at its centre.
  svg.setAttribute("stroke-linejoin", "round");
  svg.setAttribute("aria-hidden", "true");
  const outline = document.createElementNS("http://www.w3.org/2000/svg", "path");
  outline.setAttribute("d", "M8 1.2 13.9 4.6v6.8L8 14.8 2.1 11.4V4.6z");
  const dot = document.createElementNS("http://www.w3.org/2000/svg", "circle");
  dot.setAttribute("cx", "8");
  dot.setAttribute("cy", "8");
  dot.setAttribute("r", "1.1");
  dot.setAttribute("fill", "currentColor");
  dot.setAttribute("stroke", "none");
  svg.append(outline, dot);
  return svg;
}

/** An editor open when the reading was drawn again, to open again on the same value. */
interface Reopen {
  readonly key: string;
  /** What the editor held. */
  readonly draft: string | undefined;
  /** Where the caret and selection were in it, in UTF-16 offsets. */
  readonly caret: Caret | undefined;
}

interface Caret {
  readonly start: number;
  readonly end: number;
}

/** A value going live while the reader changes it. */
interface Live {
  /** The value, as it was when the change began. */
  readonly target: EditTarget;
  /** The key its edits are aimed at. */
  readonly key: string;
  /** The value it began from. */
  readonly from: string;
  /** The last value fired live, if one was. */
  last: string | undefined;
  /** A value waiting for typing to pause. */
  timer: ReturnType<typeof setTimeout> | undefined;
}

/** How long typing pauses before its entry goes live, unless the host sets `liveTypingDelay`. */
const LIVE_TYPING_DELAY = 300;
/** The longest delay a timer takes; a longer one fires at once. */
const MAX_TIMER_DELAY = 2_147_483_647;
/** A number's lead pressed, and dragged sideways to scrub the number once the press became a drag. */
interface Scrub {
  target: EditTarget;
  readonly pointer: number;
  /** Where the press began, and, once it became a drag, where the drag began. */
  x: number;
  /** The number when the press began. */
  readonly from: string;
  /** The number now, once the press became a drag. */
  value: string | undefined;
  /** For a color's opacity scrubbed by its percent sign: its opacity when the press began. */
  readonly percent?: number;
}

/** An item of a list pressed on its handle, and dragged once the press became a drag. */
interface Drag {
  /** The item's key, in the tree shown. */
  readonly key: string;
  readonly list: ItemList;
  readonly handle: HTMLElement;
  readonly pointer: number;
  /** Where the press began. */
  readonly x: number;
  readonly y: number;
  /** Where the pointer is now. */
  clientX: number;
  clientY: number;
  /** Whether the press became a drag. */
  started: boolean;
  /** Ended by Escape or a new reading, before the pointer let go. */
  cancelled: boolean;
  /**
   * The line of each item of the list, the first line of the comments directly above it, which
   * move with it, or its own, and the item as it is drawn, in order.
   */
  rows: HTMLElement[];
  tops: HTMLElement[];
  items: HTMLElement[];
  ghost?: HTMLElement;
  line?: HTMLElement;
  /** The gap the item would land in, before the item at that position, or nothing. */
  gap: number | undefined;
  /** How far the reading scrolls each frame while the pointer is near its edge. */
  speed: number;
  frame: number | undefined;
  /**
   * Whether the top and the bottom edge scroll yet: not one the press began near, until the pointer
   * has left it, so an item drawn near an edge can be dragged without the reading jumping.
   */
  edges?: { top: boolean; bottom: boolean };
}

/**
 * Moves and deletes fired on one list and not yet seen in a tree from the host. Items are keyed by
 * their position, so until the host's newer tree comes, the reading keeps where each item has gone.
 */
interface Following {
  readonly list: string;
  readonly sequence: boolean;
  readonly holder: string | undefined;
  /** The text the first of them was fired against. */
  readonly text: string;
  readonly map: ItemMap;
  /** The key the reader last acted on, as the tree shown has it, and where that item is now. */
  anchor: string;
  /** Nothing once the item was the list's last one and was deleted. */
  position: number | undefined;
  /** What the live region says once the newer tree is read. */
  said: string;
}

/** What a message calls the row of the node at `at`: its property's name, a spread as written, or else `other`. */
function rowName(index: TreeIndex, at: number | undefined, other: string): string {
  const node = at === undefined ? undefined : index.tree.nodes[at];
  return node?.role === "spread" ? spreadLabel(index, at!) : node?.name ?? other;
}

function keyOf(element: Element): string | undefined {
  return (element as HTMLElement).dataset["key"];
}

/**
 * The `<nx-viewer>` element.
 *
 * <para>The attribute `stale` mirrors the property of the same name. Everything else is a property:
 * `tree`, `text`, `colors`, `icons`, `markdown`, `folded`, `selection`, `editable` and `liveTypingDelay`.</para>
 */
export class NxViewerElement extends ElementBase {
  static observedAttributes = ["stale"];

  #detailsState: NxDetailsState = emptyDetails();
  #lastIndex: TreeIndex | undefined;
  /** How the tree's elements fold to start with. */
  #plan: FoldPlan = { folded: [], short: new Set(), collapsed: new Set(), values: [], openRows: new Set() };
  /** The selected element of a collapsed kind the reader closed, until the selection moves. */
  #closedWhileSelected: string | undefined;
  /** The property being added to an element, whose empty field its inspector shows until it is written or left. */
  #adding: { readonly element: string; readonly name: string } | undefined;
  /** The open list of the properties an element does not set, if any. */
  #unset: UnsetSession | undefined;
  /** The element whose list a press on its own mark just closed, which the click leaves closed. */
  #unsetClosedOnPress: string | undefined;
  /** What the open menu is placed by. */
  #menuAnchor: HTMLElement | undefined;
  /** Whether a pointer is down, when nothing may move from under it. */
  #pressing = false;
  /** A button kept where it was pressed while the field before it closed. */
  #heldButton: HTMLElement | undefined;
  #addingTimer: ReturnType<typeof setTimeout> | undefined;
  #refreshingDetails = false;
  #tree: SourceTree | undefined;
  #text = "";
  #colors: readonly NxViewerColor[] = [];
  #icons: NxViewerIcons | undefined;
  #markdown: NxViewerMarkdown | undefined;
  /** What the host or the reader folded; nothing until either does, when the defaults apply. */
  #chosenFolded: Set<string> | undefined;
  /** What is folded now: the chosen keys, or the defaults for this tree. */
  #folded = new Set<string>();
  /** The fold just toggled and how it was, so its chevron can turn from there. */
  #turning: { key: string; wasFolded: boolean } | undefined;
  /** The runs of supporting declarations of the tree shown. */
  #runs: ReadingRun[] = [];
  #index: TreeIndex | undefined;
  #selection: string | undefined;
  /** Each key's rendering. */
  #rendered = new Map<string, HTMLElement>();
  /** The unit under the pointer, highlighted as a row. */
  #hoveredUnit: HTMLElement | undefined;
  /** The body's width the reading was last measured at, for what fits on a line. */
  #fitWidth = -1;
  /** The width of each group drawn when the rows' buttons were last lined up, and what sees one change. */
  readonly #groupWidths = new Map<HTMLElement, number>();
  #groupsObserver: ResizeObserver | undefined;
  /** The body's width the rows' buttons were last lined up at. */
  #titlesWidth = -1;
  /** The measure waiting for the pane's width to settle. */
  #remeasureTimer: ReturnType<typeof setTimeout> | undefined;
  /** Lets go of the height an empty reading holds, once no tree has come for a while. */
  #holdTimer: ReturnType<typeof setTimeout> | undefined;
  /**
   * The key of the name or value under the pointer, whose card opens once the pointer rests there.
   * A node marked on several spans, as a line's name and its `=`, is one target.
   */
  #pointedKey: string | undefined;
  /** Where the pointer last stood across the page, for placing a card against a wide anchor. */
  #pointerX: number | undefined;
  /** Where the pointer last moved to, to tell a pointer that moves from one the reading scrolls under. */
  #pointerAt: { readonly x: number; readonly y: number } | undefined;
  /** The key of the node the open card describes. */
  #cardKey: string | undefined;
  /** What scrolls the reading while a card is open, which closes the card when it scrolls. */
  #cardScroller: Element | undefined;
  /** Whether the open card was asked for from the keyboard, which the pointer does not close. */
  #cardByKeyboard = false;
  #cardOpenTimer: ReturnType<typeof setTimeout> | undefined;
  #cardCloseTimer: ReturnType<typeof setTimeout> | undefined;
  /** When the cards cool, so the next card waits its full delay again. */
  #cardWarmUntil = 0;
  /**
   * What the pointer was over when it pressed, scrolled or typed: it opens no card until the pointer
   * moves onto something else.
   */
  #cardQuietKey: string | undefined;
  /**
   * Where the pointer stood when the reading scrolled under it; until it moves from there, what
   * scrolls under it opens no card.
   */
  #cardStillAt: { readonly x: number; readonly y: number } | undefined;
  /** Whether the reader may edit values in place. */
  #editable = false;
  /** How long typing pauses before its entry goes live: `liveTypingDelay`. */
  #liveTypingDelay = LIVE_TYPING_DELAY;
  /** The values of the tree shown that the reading can edit, by key, while it may. */
  #targets = new Map<string, EditTarget>();
  /** The editor open, if any. */
  #session: EditSession | undefined;
  /** The editor to open again once the reading is drawn with a tree. */
  #reopen: Reopen | undefined;
  /** Where the last press in the reading fell, to tell a click from a drag that selects text. */
  #pressedAt: { x: number; y: number } | undefined;
  /**
   * A color popover kept open through a reading drawn again, its fields kept in the page: the
   * browser closes its picker when the input leaves the page, as one going live would draw anew.
   */
  #keptColor: { key: string; input: HTMLInputElement; picker: HTMLInputElement; listening: AbortController } | undefined;
  /** Each value edited since the host last set a tree, as the reader left it, shown until it does. */
  #pending = new Map<string, string>();
  #live: Live | undefined;
  /** The attributes removed since the host last set a tree, shown muted until it does. */
  #removed = new Set<string>();
  /** Set when a drag ends, so the click the press makes does not also select. */
  #ignoreClick = false;
  /** The value whose popover a press on it closed, which the click that follows leaves closed. */
  #closedOnPress: string | undefined;
  /** A number's lead pressed, and scrubbing it once the press became a drag. */
  #scrub: Scrub | undefined;
  /** Which part of a color shown in its parts the next editor opens on. */
  #colorPart: "hex" | "opacity" = "hex";
  /** The color picker a color's swatch opened, while it is open. */
  #swatchPicker: HTMLInputElement | undefined;
  /** The keys of the unwritten properties' values, which the reading edits as written ones. */
  #moreKeys: string[] = [];
  /** The cards of the unwritten properties' names, by the key their attribute would have. */
  #moreCards = new Map<string, Card>();
  /** The menu of a row's actions, when open: the row's key. */
  #menuKey: string | undefined;
  /** An item pressed on its handle, and dragged once the press became a drag. */
  #drag: Drag | undefined;
  /** Moves and deletes fired and not yet seen in a tree from the host. */
  #following: Following | undefined;

  readonly #badge: HTMLSpanElement;
  readonly #body: HTMLDivElement;
  /** The highlights of the selected and the hovered unit, drawn behind the text. */
  readonly #highlights: HTMLDivElement;
  /** Says what the arrow keys selected, for a screen reader, since focus stays on the body. */
  readonly #announcer: HTMLDivElement;
  readonly #frame: HTMLDivElement;
  /** The hover card: what a name or a value under the pointer is, and its doc. */
  readonly #card: HTMLDivElement;
  /** The popover a case or a color is chosen in, or a field's choices are listed in. */
  readonly #popover: HTMLDivElement;
  /** A field's choices chevron, drawn past the value it acts on. */
  readonly #tools: HTMLSpanElement;
  /** The menu of a row's actions. */
  readonly #menu: HTMLDivElement;
  /** The named-values popover open, if one is. */
  #named: NamedSession | undefined;
  /** The place whose named-values popover a press on its button just closed, which the click leaves closed. */
  #namedClosedOnPress: string | undefined;
  /** Each place drawn that offers named values, by its row's key. */
  #namedPlaces = new Map<string, NamedPlace>();
  /** The names chosen for places, by their keys, shown muted until the host's tree. */
  #pendingNames = new Map<string, string>();
  /** Whether the open editor holds an entry that differs from its value, as `nx-draft` last said. */
  #draftChanged = false;
  /** Why the open editor cannot take its entry, under it while it cannot. */
  readonly #problem: HTMLDivElement;
  #problemTimer: ReturnType<typeof setTimeout> | undefined;
  /** Closes the card when anything around the reading scrolls, or Escape is pressed anywhere. */
  readonly #onDocumentScroll = (): void => {
    this.#quietCards(true);
  };
  readonly #onDocumentKey = (event: KeyboardEvent): void => {
    if (event.key === "Escape") {
      this.#closeCard();
      if (this.#drag?.started === true && !this.#drag.cancelled) {
        event.preventDefault();
        this.#cancelDrag();
      }
    }
  };
  /** Cancels a popover when the pointer goes down anywhere outside it. */
  readonly #onDocumentPointerDown = (event: PointerEvent): void => {
    const session = this.#session;
    // A press that opens the browser's menu may never say it ended.
    this.#pressing = event.button === 0 && !event.ctrlKey;
    this.#releaseButton();
    // A press on the lead of the open field's own property scrubs into the field, which stays open.
    const onLead =
      session?.field !== undefined &&
      event.composedPath().some((node) => (node as Element).classList?.contains("field-lead") === true && (node as Element).parentElement?.contains(session.span) === true);
    // A press elsewhere settles an open field first. In the viewer, one holding an invalid entry keeps
    // the press from choosing anything, so the inspector holding it stays open; outside it, the press
    // goes on and the entry is dropped, as leaving the field does.
    const button = event.composedPath().find((node) => (node as Element).matches?.(".named-values, .row-menu") === true) as HTMLElement | undefined;
    const pressed = button?.getBoundingClientRect();
    if (session?.field !== undefined && !onLead && !event.composedPath().includes(session.field) && !event.composedPath().includes(this.#tools)) {
      if (!event.composedPath().includes(this)) {
        if (!session.closed) {
          this.#finishField(session, "blur");
        }
      } else if (!this.finishEditing()) {
        event.preventDefault();
        event.stopImmediatePropagation();
        return;
      }
    }
    // A field that closes can be wider than its value, and what stands past it moves: a button pressed
    // there stays under the pointer until its click has been taken.
    if (button !== undefined && pressed !== undefined && button.isConnected) {
      const now = button.getBoundingClientRect();
      if (now.left !== pressed.left || now.top !== pressed.top) {
        button.style.translate = `${pressed.left - now.left}px ${pressed.top - now.top}px`;
        this.#heldButton = button;
      }
    }
    this.#closedOnPress = undefined;
    // A value still going live with no field open is committed by a press anywhere but the tools, as
    // on the host's Undo, which then takes back the whole change.
    if (session === undefined && this.#live !== undefined && !event.composedPath().includes(this.#tools)) {
      this.#settleLive();
    }
    // A press on the open menu's own mark leaves it to the click that follows, which closes it.
    const onMark = event
      .composedPath()
      .some(
        (node) =>
          (node as Element).classList?.contains("row-menu") === true && (node as HTMLElement).dataset["menuKey"] === this.#menuKey
      );
    if (this.#menuKey !== undefined && !onMark && !event.composedPath().includes(this.#menu)) {
      this.#closeMenu(false);
    }
    const unset = this.#unset;
    this.#unsetClosedOnPress = undefined;
    if (unset !== undefined && !event.composedPath().includes(this.#popover)) {
      if (event.composedPath().includes(unset.mark)) {
        this.#unsetClosedOnPress = unset.element;
      }
      this.#closeUnset(false);
    }
    // A press outside the named-values popover closes it; one on its own button leaves the click
    // that follows to close it, not open it again.
    const named = this.#named;
    if (named !== undefined && !event.composedPath().includes(this.#popover)) {
      if (named.button !== undefined && event.composedPath().includes(named.button)) {
        this.#namedClosedOnPress = named.place.key;
      }
      this.#closeNamed(false);
    }
    // A press on the tools is theirs: a case's chevron closes its popover itself.
    const path = event.composedPath();
    if (session !== undefined && !session.closed && session.field === undefined && !path.includes(this.#popover) && !path.includes(this.#tools)) {
      this.#closeElsewhere(session);
      // A press on the value whose popover was open closes it, as a dropdown's does; the click
      // that follows does not open it again.
      if (event.composedPath().includes(session.span)) {
        this.#closedOnPress = session.target.key;
      }
    }
  };

  /** The press is over: what waited for it goes once its click has been taken. */
  readonly #onDocumentPointerEnd = (): void => {
    this.#pressing = false;
    this.#settleAddingSoon();
    setTimeout(() => {
      if (!this.#pressing) {
        this.#unsetClosedOnPress = undefined;
        this.#releaseButton();
      }
    }, 0);
  };

  /** A press a native control or another window ended says so only by the pointer moving with no button down. */
  readonly #onDocumentPointerMove = (event: PointerEvent): void => {
    if (this.#pressing && event.buttons === 0) {
      this.#onDocumentPointerEnd();
    }
  };

  #releaseButton(): void {
    if (this.#heldButton !== undefined) {
      this.#heldButton.style.translate = "";
      this.#heldButton = undefined;
    }
  }

  constructor() {
    super();
    const shadow = this.attachShadow({ mode: "open" });
    const document = this.ownerDocument;

    const style = document.createElement("style");
    style.textContent = styles;

    const frame = document.createElement("div");
    frame.className = "frame";
    this.#frame = frame;

    const toolbar = document.createElement("div");
    toolbar.className = "toolbar";
    this.#badge = document.createElement("span");
    this.#badge.className = "badge";
    this.#badge.textContent = "Out of date";
    this.#badge.hidden = true;
    toolbar.append(this.#badge);

    this.#body = document.createElement("div");
    this.#body.className = "body";
    // The body takes focus so the arrow keys can walk the selection.
    this.#body.tabIndex = 0;
    this.#body.setAttribute("role", "region");
    this.#body.setAttribute(
      "aria-label",
      "Reading view; the up and down arrows select the next row, left its group and right what it holds"
    );

    this.#highlights = document.createElement("div");
    this.#highlights.className = "highlights";
    this.#highlights.setAttribute("aria-hidden", "true");

    this.#announcer = document.createElement("div");
    this.#announcer.className = "announcer";
    this.#announcer.setAttribute("role", "status");
    this.#announcer.setAttribute("aria-live", "polite");

    this.#card = document.createElement("div");
    this.#card.className = "card";
    this.#card.setAttribute("role", "tooltip");
    this.#card.hidden = true;
    // The pointer may cross onto the card, to select its text or follow its links.
    this.#card.addEventListener("pointerenter", () => clearTimeout(this.#cardCloseTimer));
    this.#card.addEventListener("pointerleave", () => {
      if (!this.#cardByKeyboard) {
        this.#closeCardSoon();
      }
    });

    this.#popover = document.createElement("div");
    this.#popover.className = "popover";
    this.#popover.hidden = true;
    this.#popover.addEventListener("keydown", (event) => {
      if (this.#unset !== undefined) {
        this.#onUnsetKey(event);
      } else if (this.#named !== undefined) {
        this.#onNamedKey(event);
      } else {
        this.#onPopoverKey(event);
      }
    });
    this.#popover.addEventListener("pointermove", (event) => {
      const row = (event.target as Element).closest?.(".named-row") as HTMLElement | null;
      if (this.#named !== undefined && row !== null && row !== this.#named.active) {
        this.#setNamedActive(this.#named, row, false);
      }
      const unset = (event.target as Element).closest?.(".unset-row") as HTMLElement | null;
      if (this.#unset !== undefined && unset !== null && unset !== this.#unset.active) {
        this.#setUnsetActive(this.#unset, unset, false);
      }
    });
    // Choosing with the pointer keeps the focus in the popover's field.
    this.#popover.addEventListener("pointerdown", (event) => {
      if (!(event.target instanceof HTMLInputElement)) {
        event.preventDefault();
      }
    });
    this.#popover.addEventListener("click", (event) => {
      if (this.#unset !== undefined) {
        const row = (event.target as Element).closest?.(".unset-row") as HTMLElement | null;
        if (row !== null) {
          this.#chooseUnset(this.#unset, row);
        }
        return;
      }
      const named = this.#named;
      if (named !== undefined) {
        const row = (event.target as Element).closest?.(".named-row") as HTMLElement | null;
        if (row !== null) {
          this.#chooseNamed(named, row);
        }
        return;
      }
      const option = (event.target as Element).closest?.(".option") as HTMLElement | null;
      const session = this.#session;
      if (option === null || session === undefined) {
        return;
      }
      if (option.classList.contains("choice")) {
        this.#pickChoice(session, option);
      } else if (session.options !== undefined) {
        this.#choose(session, option.dataset["name"]!);
      }
    });
    this.#popover.addEventListener("focusout", (event) => {
      const next = event.relatedTarget as Node | null;
      if (this.#unset !== undefined) {
        if (next !== null && !this.#popover.contains(next)) {
          this.#closeUnset(false);
        }
        return;
      }
      if (this.#named !== undefined) {
        if (next !== null && !this.#popover.contains(next)) {
          this.#closeNamed(false);
        }
        return;
      }
      const session = this.#session;
      if (session !== undefined && session.field === undefined && next !== null && !this.#popover.contains(next)) {
        this.#closeElsewhere(session);
      }
    });

    // The tools are drawn in the reading, just past the value they act on, over the gap after it,
    // so nothing moves; they keep the pointer's presses to themselves.
    this.#tools = document.createElement("span");
    this.#tools.className = "value-tools";
    this.#tools.setAttribute("aria-hidden", "true");
    const toggle = document.createElement("span");
    toggle.className = "choices-toggle";
    toggle.title = CHOICES_TITLE;
    this.#tools.append(toggle);
    this.#tools.addEventListener("pointerdown", (event) => this.#onToolsPointerDown(event));
    for (const name of ["click", "dblclick", "mousedown"]) {
      this.#tools.addEventListener(name, (event) => {
        event.stopPropagation();
        event.preventDefault();
      });
    }

    this.#problem = document.createElement("div");
    this.#problem.className = "edit-problem";
    this.#problem.id = "edit-problem";
    this.#problem.hidden = true;

    this.#menu = document.createElement("div");
    this.#menu.className = "menu";
    this.#menu.setAttribute("role", "menu");
    this.#menu.hidden = true;
    this.#menu.addEventListener("keydown", (event) => this.#onMenuKey(event));
    this.#menu.addEventListener("pointerdown", (event) => event.preventDefault());
    this.#menu.addEventListener("click", (event) => {
      const item = (event.target as Element).closest?.(".menu-item") as HTMLElement | null;
      if (item !== null) {
        this.#chooseMenuItem(item);
      }
    });
    frame.append(toolbar, this.#body, this.#announcer, this.#card, this.#popover, this.#problem, this.#menu);
    shadow.append(style, frame);

    this.#body.addEventListener("click", (event) => this.#onClick(event));
    this.#body.addEventListener("dblclick", (event) => this.#onDoubleClick(event));
    this.#body.addEventListener("pointerdown", (event) => {
      this.#onLeadPointerDown(event);
      if (this.#scrub === undefined) {
        this.#onPointerDown(event);
      }
    });
    this.#body.addEventListener("pointermove", (event) => {
      this.#pointerX = event.clientX;
      this.#pointerMoved(event);
      // Between two lines the nearer one changes with no element entered.
      if (this.#drag?.started !== true && (event.target as Element).matches?.(LINE_HOLDERS) === true) {
        this.#setHoveredUnit(this.#unitUnder(event));
      }
      if (!this.#onScrubMove(event)) {
        this.#onPointerMove(event);
      }
    });
    this.#body.addEventListener("pointerup", (event) => {
      if (!this.#onScrubUp(event, true)) {
        this.#onPointerUp(event, true);
      }
    });
    this.#body.addEventListener("pointercancel", (event) => {
      if (!this.#onScrubUp(event, false)) {
        this.#onPointerUp(event, false);
      }
    });
    // A focus ring is for a reader on the keyboard; after a click, the selection says where they are.
    this.#body.addEventListener("pointerdown", () => {
      this.#body.classList.add("by-pointer");
      this.#quietCards();
    });
    // A wheel or a scroll moves the reading under the pointer: what passes under it is not hovered.
    this.#body.addEventListener("wheel", () => this.#quietCards(true), { passive: true });
    frame.addEventListener("keydown", () => this.#body.classList.remove("by-pointer"));
    frame.addEventListener("keydown", (event) => this.#onKeyDown(event));
    this.#body.addEventListener("pointerover", (event) => {
      // A drag holds the pointer: what it passes over is not hovered.
      if (this.#drag?.started === true) {
        return;
      }
      this.#pointerX = event.clientX;
      // A pointer that moves meets something new before it moves over it, so one met where the
      // pointer last moved to came to it: the reading scrolled, or redrew, under a still pointer.
      const at = this.#pointerAt;
      if (at === undefined) {
        this.#pointerAt = { x: event.clientX, y: event.clientY };
      } else if (at.x === event.clientX && at.y === event.clientY) {
        this.#cardStillAt = at;
      }
      this.#setHoveredUnit(this.#unitUnder(event));
      // A held button is a press or a drag on its way: what it passes over opens no card.
      this.#point(event.buttons > 0 ? undefined : this.#hoverTargetOf(event.target));
    });
    this.#body.addEventListener("pointerleave", () => {
      this.#setHoveredUnit(undefined);
      this.#point(undefined);
    });
    // The highlights follow the layout: a wider pane moves the right edge they run to.
    if (typeof ResizeObserver !== "undefined") {
      new ResizeObserver(() => {
        // The rows' buttons end where the highlights do, so they follow a divider as it is dragged.
        if (this.#body.clientWidth !== this.#titlesWidth) {
          this.#titlesWidth = this.#body.clientWidth;
          this.#fitTitles();
        }
        this.#paintHighlights();
        if (this.#body.clientWidth === this.#fitWidth) {
          return;
        }
        // What fits on a line changes with the pane's width. A reading first given a width is
        // measured at once; one already measured, once the width settles, so dragging a divider
        // does not draw it again on every frame.
        clearTimeout(this.#remeasureTimer);
        if (this.#fitWidth <= 0) {
          this.#remeasure();
        } else {
          this.#remeasureTimer = setTimeout(() => this.#body.clientWidth !== this.#fitWidth && this.#remeasure(), 120);
        }
      }).observe(this.#body);
    }

    // A property set before the element was defined hides the accessor; set it again through it.
    for (const name of PROPERTIES) {
      if (Object.prototype.hasOwnProperty.call(this, name)) {
        const value = (this as Record<string, unknown>)[name];
        delete (this as Record<string, unknown>)[name];
        (this as Record<string, unknown>)[name] = value;
      }
    }
  }

  connectedCallback(): void {
    this.ownerDocument.addEventListener("scroll", this.#onDocumentScroll, true);
    this.ownerDocument.addEventListener("keydown", this.#onDocumentKey);
    this.ownerDocument.addEventListener("pointerdown", this.#onDocumentPointerDown, true);
    this.ownerDocument.addEventListener("pointerup", this.#onDocumentPointerEnd, true);
    this.ownerDocument.addEventListener("pointercancel", this.#onDocumentPointerEnd, true);
    this.ownerDocument.addEventListener("pointermove", this.#onDocumentPointerMove, true);
    this.ownerDocument.defaultView?.addEventListener("blur", this.#onDocumentPointerEnd);
  }

  disconnectedCallback(): void {
    this.ownerDocument.removeEventListener("scroll", this.#onDocumentScroll, true);
    this.ownerDocument.removeEventListener("keydown", this.#onDocumentKey);
    this.ownerDocument.removeEventListener("pointerdown", this.#onDocumentPointerDown, true);
    this.ownerDocument.removeEventListener("pointerup", this.#onDocumentPointerEnd, true);
    this.ownerDocument.removeEventListener("pointercancel", this.#onDocumentPointerEnd, true);
    this.ownerDocument.removeEventListener("pointermove", this.#onDocumentPointerMove, true);
    this.ownerDocument.defaultView?.removeEventListener("blur", this.#onDocumentPointerEnd);
    this.#closeCard();
    // A value still going live is committed: the host has it as one change, and no timer outlives
    // the element.
    this.#settleLive();
    this.#closeUnset(false);
    this.#closeNamed(false);
    this.#closeMenu(false);
    this.#dropSession();
    this.#pressing = false;
    this.#unsetClosedOnPress = undefined;
    this.#releaseButton();
    clearTimeout(this.#addingTimer);
    this.#settleAdding();
  }

  get detailsState(): NxDetailsState {
    return { pinned: [...this.#detailsState.pinned], suppressed: this.#detailsState.suppressed };
  }
  set detailsState(value: NxDetailsState | undefined) {
    const next = mapDetails(value ?? emptyDetails(), (key) => key);
    if (!sameDetails(next, this.#detailsState)) {
      this.#detailsState = next;
      this.#render();
    }
  }

  /** Settle an editor before a host hides Visual; false keeps an invalid draft visible. */
  finishEditing(): boolean {
    const session = this.#session;
    if (session?.field !== undefined) {
      return this.#finishField(session, "key");
    }
    if (session !== undefined) {
      if (session.target.kind === "color" && this.#problemOf(session.target, this.#draftOf(session) ?? "") !== undefined) {
        this.#validate(session, true);
        return false;
      }
      this.#closeElsewhere(session);
    }
    this.#settleLive();
    return true;
  }

  /**
   * What is open where `selection` is selected: inspectors, and elements of a collapsed kind. A row can
   * be both, its inspector pinned and its children closed, so the two are told apart.
   */
  #openKeys(selection: string | undefined): Set<string> {
    return new Set([
      ...[...this.#openDetailsKeys(selection)].map((key) => `inspector ${key}`),
      ...this.#openWhileSelected(selection).map((key) => `element ${key}`)
    ]);
  }

  #reportDetails(): void {
    const detail: NxDetailsDetail = { state: this.detailsState, selection: this.#selection };
    this.dispatchEvent(new CustomEvent(NX_DETAILS_EVENT, { detail, bubbles: true, composed: true }));
  }

  #openDetailsKeys(selection: string | undefined = this.#selection): Set<string> {
    const index = this.#index;
    const result = new Set<string>();
    if (index !== undefined) {
      const owner = compositionOwner(index, selection);
      for (const node of index.tree.nodes) {
        const open = this.#plan.openRows.has(node.key) ? !this.#folded.has(node.key) : detailsOpen(this.#detailsState, node.key, owner);
        if (open) { result.add(node.key); }
      }
    }
    return result;
  }

  /**
   * Closes or reopens the inspector of the element with `key`, or pins or unpins it, keeping its
   * row where it was on screen. An inspector holding an invalid entry stays open.
   */
  #toggleDetails(key: string, action: "toggle" | "pin"): void {
    if (this.#plan.openRows.has(key)) {
      const folded = this.#folded.has(key);
      this.#toggleFold(key, false);
      if (this.#folded.has(key) !== folded) {
        const name = this.#rendered.get(key)?.querySelector(".sheet-kind")?.textContent ?? "element";
        this.#announcer.textContent = `${name} properties ${folded ? "shown" : "hidden"}`;
      }
      return;
    }
    if (!this.finishEditing()) { return; }
    const owner = this.#index === undefined ? undefined : compositionOwner(this.#index, this.#selection);
    const wasOpen = detailsOpen(this.#detailsState, key, owner);
    const focusedInside = this.#rendered.get(key)?.querySelector(":scope > .inspector")?.contains(this.shadowRoot?.activeElement ?? null) === true;
    this.#detailsState = changeDetails(this.#detailsState, key, action, owner);
    const isOpen = detailsOpen(this.#detailsState, key, owner);
    this.#keepRow(key, () => this.#render());
    const drawn = this.#rendered.get(key);
    if (action === "pin") {
      drawn?.querySelector<HTMLElement>(":scope > .sheet-head .row-pin")?.focus({ preventScroll: true });
    } else if (focusedInside && !isOpen) {
      this.#body.focus({ preventScroll: true });
    }
    const name = drawn?.querySelector(".sheet-kind")?.textContent ?? "element";
    const pinned = this.#detailsState.pinned.includes(key);
    this.#announcer.textContent =
      action === "pin" ? `${name} ${pinned ? "pinned" : "unpinned"}` : wasOpen === isOpen ? "" : `${name} properties ${isOpen ? "shown" : "hidden"}`;
    this.#reportDetails();
  }

  /** Runs `change`, which draws the reading again, keeping the row of `key` where it was on screen. */
  #keepRow(key: string | undefined, change: () => void): void {
    const headOf = (drawn: HTMLElement | undefined): HTMLElement | undefined =>
      drawn?.matches(".sheet") === true ? (drawn.querySelector<HTMLElement>(":scope > .sheet-head") ?? drawn) : drawn;
    const top = key === undefined ? undefined : headOf(this.#rendered.get(key))?.getBoundingClientRect().top;
    change();
    const after = key === undefined ? undefined : headOf(this.#rendered.get(key))?.getBoundingClientRect().top;
    if (top !== undefined && after !== undefined && after !== top) {
      this.#scroller()?.scrollBy?.({ top: after - top });
    }
  }

  /** The source tree to show, as the language service's `sourceTree` query answers it. */
  get tree(): SourceTree | undefined {
    return this.#tree;
  }

  set tree(tree: SourceTree | undefined) {
    // Items moved or deleted since the last tree are where the host's newer tree puts them: the
    // selection and the folds on that list follow them. A tree of the same text, as after a
    // refusal, moved nothing.
    const following = tree === undefined ? undefined : this.#following;
    if (tree !== undefined) {
      this.#following = undefined;
    }
    const follows = following !== undefined && following.text !== this.#text;
    let selected: string | undefined;
    let foldsMoved = false;
    if (follows) {
      const chosen = this.#chosenFolded;
      if (chosen !== undefined) {
        const folded = new Set(
          [...chosen].flatMap((key) => {
            const mapped = mappedKey(key, following.list, following.map, following.sequence);
            return mapped === undefined ? [] : [mapped];
          })
        );
        foldsMoved = folded.size !== chosen.size || [...folded].some((key) => !chosen.has(key));
        this.#chosenFolded = folded;
      }
      selected =
        following.position === undefined
          ? following.holder
          : following.sequence && following.map.count === 1
            ? following.list
            : `${following.list}[${following.position}]`;
      this.#selection = undefined;
    }
    const beforeDetails = this.#detailsState;
    if (tree !== undefined) {
      const next = indexTree(tree, this.#text);
      if (follows) {
        this.#detailsState = mapDetails(this.#detailsState, (key) => mappedKey(key, following.list, following.map, following.sequence));
      } else if (this.#lastIndex !== undefined) {
        this.#detailsState = reconcileDetails(this.#lastIndex, next, this.#detailsState);
      }
      this.#detailsState = mapDetails(this.#detailsState, (key) => {
        const at = next.byKey.get(key);
        return at !== undefined && isComposition(next, at) ? key : undefined;
      });
      // An element the last tree did not have starts as its kind does, whatever else is folded.
      if (this.#chosenFolded !== undefined && this.#lastIndex !== undefined) {
        const last = [...this.#lastIndex.byKey.keys()];
        const known = new Set(follows ? last.map((key) => mappedKey(key, following.list, following.map, following.sequence)) : last);
        const added = foldPlan(next).folded.filter((key) => !known.has(key) && !this.#chosenFolded!.has(key));
        if (added.length > 0) {
          this.#chosenFolded = new Set([...this.#chosenFolded, ...added]);
          foldsMoved = true;
        }
      }
      this.#lastIndex = next;
    }
    this.#tree = tree;
    // A new tree says what each edit made of the source, or that it made nothing.
    this.#pending.clear();
    this.#removed.clear();
    this.#pendingNames.clear();
    // A property whose edit the host took, or refused, is no longer being added.
    if (tree !== undefined && !this.#addingHeld()) {
      this.#adding = undefined;
    }
    this.#render();
    if (!sameDetails(beforeDetails, this.#detailsState)) {
      this.#reportDetails();
    }
    if (follows) {
      this.#select(selected, true);
      this.#announcer.textContent = following.said;
    }
    if (foldsMoved) {
      const detail: NxFoldDetail = { folded: [...this.#folded], selection: this.#selection };
      this.dispatchEvent(new CustomEvent(NX_FOLD_EVENT, { detail, bubbles: true, composed: true }));
    }
  }

  /** The text of the document the tree describes. */
  get text(): string {
    return this.#text;
  }

  set text(text: string) {
    this.#text = text ?? "";
    this.#render();
  }

  /**
   * The colors of the text, as ranges over `text` in UTF-16 offsets, in text order. A host supplies
   * them from the highlighter and themes it colors its editor with, so the two agree. Without them
   * the text reads in the element's foreground color.
   */
  get colors(): readonly NxViewerColor[] {
    return this.#colors;
  }

  set colors(colors: readonly NxViewerColor[]) {
    this.#colors = colors ?? [];
    this.#render();
  }

  /**
   * Draws icons by their Lucide names, for each element on lines of its own to start with one: the
   * icon its visualizer names, or one for its kind. The host chooses how icons are drawn and loaded;
   * without it, no element has an icon.
   */
  get icons(): NxViewerIcons | undefined {
    return this.#icons;
  }

  set icons(icons: NxViewerIcons | undefined) {
    this.#icons = typeof icons === "function" ? icons : undefined;
    this.#render();
  }

  /**
   * Renders a doc comment's Markdown for the hover cards, as the host's other views render it. The
   * host answers for what it returns. Without it, a built-in renderer reads paragraphs, code,
   * emphasis, lists and links to the web, and anything else, raw HTML included, as text.
   */
  get markdown(): NxViewerMarkdown | undefined {
    return this.#markdown;
  }

  set markdown(markdown: NxViewerMarkdown | undefined) {
    this.#markdown = typeof markdown === "function" ? markdown : undefined;
    this.#closeCard();
  }

  /**
   * The keys of what is shown folded: a group as its header alone, a declaration as its first line,
   * and a run of the declarations that support the document (its imports, types, visualizers,
   * components with no body of their own and functions) as one line saying what it holds. Until the
   * host or the reader folds anything, those runs and their declarations are folded and the rest is
   * open, so the document's own content comes first. A host keeps the keys to show a document as the
   * reader left it, and sets `undefined` to go back to the defaults.
   */
  get folded(): readonly string[] {
    return [...this.#folded];
  }

  set folded(keys: readonly string[] | undefined) {
    // A host handing back what the reader just folded changes nothing, and redraws nothing.
    const chosen = this.#chosenFolded;
    const same =
      keys === undefined || chosen === undefined
        ? keys === chosen
        : keys.length === chosen.size && keys.every((key) => chosen.has(key));
    if (same) {
      return;
    }
    this.#chosenFolded = keys === undefined ? undefined : new Set(keys);
    this.#closedWhileSelected = undefined;
    this.#render();
  }

  /** Folds everything that can fold. */
  collapseAll(): void {
    if (this.#tree === undefined || !this.finishEditing()) {
      return;
    }
    // What can fold inside a folded unit is not drawn, so it is found with everything unfolded.
    this.#chosenFolded = new Set();
    this.#render();
    this.#setFolded(new Set([...this.#foldKeys(), ...this.#undrawnValues()]));
  }

  /** Unfolds everything but the values whose line shows all they set. */
  expandAll(): void {
    if (this.#tree === undefined || !this.finishEditing()) {
      return;
    }
    this.#closedWhileSelected = undefined;
    this.#setFolded(new Set(this.#plan.short));
  }

  /** Whether the tree is out of date: the reading is muted and badged, and still works. */
  get stale(): boolean {
    return this.hasAttribute("stale");
  }

  set stale(stale: boolean) {
    this.toggleAttribute("stale", stale);
    // Set during an upgrade, the attribute arrives without `attributeChangedCallback`.
    this.#badge.hidden = !stale;
  }

  /**
   * How long, in milliseconds, typing in a field pauses before its entry goes live; 300 by default. 0 fires each
   * keystroke's entry live at once, for a host that shows a change quickly. `undefined` or `null` puts back the
   * default; a value that is not a number from 0 to 2,147,483,647 (the longest timer) is refused.
   */
  get liveTypingDelay(): number {
    return this.#liveTypingDelay;
  }

  set liveTypingDelay(delay: number | null | undefined) {
    const next = delay ?? LIVE_TYPING_DELAY;
    if (typeof next !== "number" || !Number.isFinite(next) || next < 0 || next > MAX_TIMER_DELAY) {
      throw new RangeError(`liveTypingDelay must be a number from 0 to ${MAX_TIMER_DELAY}, not ${String(delay)}`);
    }
    this.#liveTypingDelay = next;
  }

  /**
   * Whether the reader may edit values where they read: a string, a number, a boolean, a union's
   * case, a color or a line of text. Each edit fires `nx-edit` for the host to make in its source,
   * and a value the reading cannot edit, opened with Enter or a double-click, fires `nx-open`. The
   * element never changes the text or the tree itself. Off by default, when the reading reads as it
   * does without it.
   */
  get editable(): boolean {
    return this.#editable;
  }

  set editable(editable: boolean) {
    const next = editable === true;
    if (next !== this.#editable) {
      this.#editable = next;
      if (!next) {
        this.#adding = undefined;
      }
      this.#render();
    }
  }

  /**
   * The selected node's key. Setting it selects that node and scrolls it into view, without firing
   * `nx-select`; a key the tree does not hold clears it.
   */
  get selection(): string | undefined {
    return this.#selection;
  }

  set selection(key: string | undefined) {
    this.#select(key, false);
  }

  /**
   * The first node drawn at or below the top of what scrolls the reading, and how far below that
   * top it is, in pixels: what a host keeps in view when it shows the document another way, as in
   * an editor beside the reading. Nothing when no node starts in view.
   */
  keyAtTop(): { key: string; top: number } | undefined {
    const port = this.#scrollPort();
    for (const element of this.#body.querySelectorAll<HTMLElement>("[data-key]")) {
      // An unwritten property's value is not in the tree.
      if (element.getClientRects().length === 0 || element.closest(".more") !== null) {
        continue;
      }
      const top = element.getBoundingClientRect().top - port.top;
      if (top >= -0.5) {
        return top < port.height ? { key: element.dataset["key"]!, top } : undefined;
      }
    }
    return undefined;
  }

  /**
   * How far below the top of what scrolls the reading the node with `key` is drawn, in pixels,
   * negative above it: the node itself, or the nearest node holding it that is drawn, as a folded
   * group. Nothing when neither is drawn.
   */
  topOf(key: string): number | undefined {
    const element = this.#drawnFor(key);
    return element === undefined ? undefined : element.getBoundingClientRect().top - this.#scrollPort().top;
  }

  /**
   * Scrolls the reading so the node with `key`, or the nearest node holding it that is drawn, is
   * `top` pixels below the top of what scrolls it, as far as the reading can scroll.
   */
  scrollToKey(key: string, top = 0): void {
    const now = this.topOf(key);
    if (now !== undefined) {
      this.#scrollPort().element.scrollBy({ top: now - top, behavior: "instant" as ScrollBehavior });
    }
  }

  /** What draws the node with `key`: its own rendering, or the nearest drawn node holding it. */
  #drawnFor(key: string): HTMLElement | undefined {
    const index = this.#index;
    let at = index?.byKey.get(key);
    while (index !== undefined && at !== undefined) {
      const drawn = this.#rendered.get(index.tree.nodes[at]!.key);
      if (drawn !== undefined && drawn.getClientRects().length > 0) {
        return drawn;
      }
      at = index.tree.nodes[at]!.parent;
    }
    return undefined;
  }

  /**
   * What scrolls the reading, whether or not it has anything to scroll now, and the top and height
   * of what it shows: the nearest ancestor that scrolls, or the page.
   */
  #scrollPort(): { element: Element; top: number; height: number } {
    for (let at: Element | null = this.parentElement; at !== null; at = at.parentElement) {
      const overflow = getComputedStyle(at).overflowY;
      if (overflow === "auto" || overflow === "scroll") {
        return { element: at, top: at.getBoundingClientRect().top + at.clientTop, height: at.clientHeight };
      }
    }
    const page = this.ownerDocument.scrollingElement ?? this.ownerDocument.documentElement;
    return { element: page, top: 0, height: this.ownerDocument.defaultView?.innerHeight ?? page.clientHeight };
  }

  attributeChangedCallback(name: string): void {
    if (name === "stale") {
      this.#badge.hidden = !this.stale;
    }
  }

  #render(): void {
    const tree = this.#tree;
    // What the card described may be gone, and so may what the pointer was over. An editor open is
    // opened again on its value, as the reader left it, when the value is still there. A drag ends,
    // since what it was dragging over is drawn anew.
    this.#closeCard();
    this.#cancelDrag();
    // A host that clears the tree before it sets the next one gets the editor back with that one.
    const session = this.#session;
    if (session !== undefined && !session.closed) {
      this.#reopen = { key: session.target.key, draft: this.#draftOf(session), caret: this.#caretOf(session) };
      if (session.picker !== undefined && session.input !== undefined && session.listening !== undefined) {
        this.#keptColor = { key: session.target.key, input: session.input, picker: session.picker, listening: session.listening };
      }
    }
    this.#dropSession();
    this.#pointedKey = undefined;
    this.#rendered.clear();
    this.#groupsObserver?.disconnect();
    this.#groupWidths.clear();
    this.#hoveredUnit = undefined;
    // The reading keeps the height it had while it is drawn again, so the shorter drafts the fitting
    // below measures, or no tree between two, do not pull up what scrolls it: after an edit near
    // the bottom, the reader stays where they were.
    clearTimeout(this.#holdTimer);
    if (this.#body.style.minHeight === "" && this.#body.childElementCount > 0) {
      this.#body.style.minHeight = `${this.#body.offsetHeight}px`;
    }
    this.#body.replaceChildren();
    this.#body.classList.toggle("editable", this.#editable);
    this.#index = undefined;
    this.#targets = new Map();
    this.#moreKeys = [];
    this.#moreCards.clear();
    this.#namedPlaces.clear();
    this.#closeMenu(false);
    this.#closeNamed(false);
    this.#closeUnset(false);
    if (tree === undefined) {
      // A host that gives the next tree soon, at once or once it has it, keeps the height; one that
      // leaves the reading empty lets it go.
      this.#holdTimer = setTimeout(() => {
        if (this.#tree === undefined) {
          this.#body.style.minHeight = "";
        }
      }, EMPTY_HOLD);
      return;
    }
    const index = indexTree(tree, this.#text);
    this.#index = index;
    this.#runs = readingRuns(index);
    this.#plan = foldPlan(index);
    this.#folded = this.#chosenFolded ?? new Set(defaultFolded(index, this.#plan, this.#runs));
    const targets = editTargets(index);
    const draw = (wrapped?: ReadonlySet<string>): void => {
      this.#body.replaceChildren(
        renderSource(this.ownerDocument, index, this.#colors, { wrapped, icons: this.#icons, folded: this.#foldedNow(), turning: this.#turning, details: this.#openDetailsKeys(), pinned: this.#detailsState.pinned, openRows: this.#plan.openRows, adding: this.#adding })
      );
    };
    try {
      draw();
      // Each element whose properties do not fit on one line gives each a row, drawn again until
      // all left on lines fit. Hidden or unattached, nothing is measured, and the size the reading
      // takes when shown draws it again.
      this.#fitWidth = this.#body.clientWidth;
      this.#titlesWidth = this.#fitWidth;
      const wrapped = new Set<string>();
      // A property's element value on a line or a header that does not fit is measured once that
      // one has its rows, so each pass settles one level of values, and values nested deeper than
      // this keep their innermost lines.
      for (let pass = 0; pass < 6 && this.#fitWidth > 0; pass++) {
        const found = this.#wrapped();
        if (found.length === 0) {
          break;
        }
        found.forEach((key) => wrapped.add(key));
        draw(wrapped);
      }
    } finally {
      this.#body.style.minHeight = "";
    }
    for (const element of this.#body.querySelectorAll<HTMLElement>("[data-key]")) {
      this.#rendered.set(element.dataset["key"]!, element);
    }
    if (this.#editable) {
      this.#targets = targets;
      this.#markEditable();
    }
    this.#fillUnwritten(index);
    this.#showPendingNames();
    this.#markScrubbable();
    this.#fitTitles();
    // Keep the selection across a new tree when the node is still there. A fold asked for since,
    // by the reader or the host, is kept: when it hides the selection, the selection moves to the
    // folded unit that hides it, as a tree's does, or is cleared when no drawn unit holds it.
    const selection = this.#selection;
    this.#selection = undefined;
    if (selection !== undefined && index.byKey.has(selection)) {
      if (this.#rendered.has(selection)) {
        this.#select(selection, false, false);
      } else {
        const holder = [...this.#foldedNow()]
          .filter((folded) => this.#rendered.has(folded) && this.#isInside(selection, folded))
          .sort((a, b) => (this.#isInside(a, b) ? -1 : this.#isInside(b, a) ? 1 : 0))[0];
        // A selection on its way unfolds what hides it once this is drawn.
        if (holder !== undefined && !this.#refreshingDetails) {
          this.#select(holder, true, false);
        }
      }
    }
    // With nothing selected, as after the selected item is deleted, no item is one closed by hand.
    if (this.#selection === undefined && !this.#refreshingDetails) {
      this.#closedWhileSelected = undefined;
    }
    this.#body.append(this.#highlights);
    this.#paintHighlights();
    this.#turnChevron();
    const reopen = this.#reopen;
    this.#reopen = undefined;
    if (reopen !== undefined && this.#targets.has(reopen.key) && this.#rendered.has(reopen.key)) {
      // Where the caret was cannot always be read; then it goes after what the reader typed, which a
      // reopened editor never selects, so the next key does not replace it.
      const end = reopen.draft?.length ?? 0;
      this.#openEditor(reopen.key, reopen.draft, reopen.caret ?? { start: end, end });
    }
    // A color popover whose value is gone closes.
    const kept = this.#keptColor;
    this.#keptColor = undefined;
    if (kept !== undefined) {
      kept.listening.abort();
      this.#closePopover();
    }
    // A number being scrubbed goes on with the next tree, showing the number it has reached.
    const scrub = this.#scrub;
    if (scrub !== undefined) {
      scrub.target = this.#targets.get(scrub.target.key) ?? scrub.target;
      if (scrub.value !== undefined) {
        this.#showStepped(scrub.target, scrub.value);
      }
    }
    this.#settleAddingSoon();
    if (!this.#tools.isConnected) {
      this.#restTools();
    }
    // Fonts that arrive later change where the rows fall, and what fits on a line.
    const remeasure = this.ownerDocument.fonts !== undefined && this.ownerDocument.fonts.status !== "loaded";
    void this.ownerDocument.fonts?.ready.then(() => (remeasure ? this.#remeasure() : this.#paintHighlights()));
  }

  /** Draws the reading again, measured anew, keeping the node at the top where it was. */
  #remeasure(): void {
    clearTimeout(this.#remeasureTimer);
    const top = this.keyAtTop();
    this.#render();
    if (top !== undefined) {
      this.scrollToKey(top.key, top.top);
    }
  }

  /**
   * The keys of the elements measured whose line, or whose group's header, takes more than one line,
   * or, for a folded group, whose header runs past its line, since it is cut rather than wrapped;
   * of those, the outermost only.
   */
  #wrapped(): string[] {
    const source = this.#body.querySelector<HTMLElement>(".source");
    if (source === null) {
      return [];
    }
    const lineHeight = parseFloat(getComputedStyle(source).lineHeight) || 18;
    // Each element found, and what of it was measured: its line, or its group's header.
    const found: { element: HTMLElement; target: HTMLElement }[] = [];
    for (const element of this.#body.querySelectorAll<HTMLElement>(".fit-check")) {
      const target = element.classList.contains("sheet") ? element.querySelector<HTMLElement>(":scope > .sheet-head") : element;
      if (target === null) {
        continue;
      }
      if (element.classList.contains("folded")) {
        if (target.scrollWidth > target.clientWidth + 1) {
          found.push({ element, target });
        }
        continue;
      }
      // An inline line has a box to each line it falls on; a block has one, as tall as its lines.
      const rects = [...target.getClientRects()];
      const lines = rects.length > 1 ? new Set(rects.map((rect) => Math.round(rect.top))).size : (rects[0]?.height ?? 0) / lineHeight;
      if (lines > 1.5) {
        found.push({ element, target });
      }
    }
    // An element on the line or the header of one that does not fit is not where it will be once
    // that one has its rows, as a property's value moved to a row: it is measured again on the next
    // pass. What a group holds under its header is where it will be, and counts now.
    return found
      .filter(({ element }) => !found.some((outer) => outer.element !== element && outer.target.contains(element)))
      .map(({ element }) => element.dataset["key"]!);
  }

  /**
   * The unit under the pointer: the one its target is in, or, in the little room between two lines,
   * the nearer line's, so a pointer that crosses them goes from one to the next.
   */
  #unitUnder(event: MouseEvent): HTMLElement | undefined {
    const target = event.target as Element;
    const { clientX, clientY } = event;
    const on = this.#lineAt(target, clientY);
    const shadow = this.shadowRoot!;
    // jsdom has no hit test.
    if (on !== undefined || target.matches?.(LINE_HOLDERS) !== true || typeof shadow.elementFromPoint !== "function") {
      return on ?? this.#unitOf(target);
    }
    const lineNear = (y: number): HTMLElement | undefined => {
      const found = shadow.elementFromPoint(clientX, y);
      return found !== null && this.#body.contains(found) ? this.#lineAt(found, y) : undefined;
    };
    // A line is taller than the room, so these two find the lines on either side of it, or, in the
    // empty room beside lines, that there are none, with no more to look for.
    const above = lineNear(clientY - LINE_GAP);
    const below = lineNear(clientY + LINE_GAP);
    if (above === undefined || below === undefined || above === below) {
      return above ?? below ?? this.#unitOf(target);
    }
    for (let away = 1; away < LINE_GAP; away++) {
      const nearer = lineNear(clientY - away) ?? lineNear(clientY + away);
      if (nearer !== undefined) {
        return nearer;
      }
    }
    return above;
  }

  /** The unit whose line `target` is on at `y`; nothing between lines or beside them. */
  #lineAt(target: Element, y: number): HTMLElement | undefined {
    if (target.matches?.(LINE_HOLDERS) !== true) {
      return this.#unitOf(target);
    }
    // An item on one line has all of that line, past its text too, up to its menu.
    const item = target.matches(".sheet-item") ? target.querySelector<HTMLElement>(":scope > .line-element") : null;
    if (item !== null) {
      return item;
    }
    // A field that holds lines has its label's line for its own.
    const field = target.closest<HTMLElement>(".sheet-row.field-below, .nested-field.open");
    const lead = field !== null && (target === field || target.parentElement === field) ? field.querySelector(":scope > .field-lead") : null;
    const line = lead?.getBoundingClientRect();
    return line !== undefined && y >= line.top && y <= line.bottom ? field! : undefined;
  }

  /** The unit `target` is in, or the group it falls in between rows, or nothing. */
  #unitOf(target: Element | null | undefined): HTMLElement | undefined {
    // The rows of an element's unwritten properties are the element's, wherever they are drawn.
    const more = target?.closest?.(".more") as HTMLElement | null | undefined;
    if (more !== null && more !== undefined && this.#body.contains(more)) {
      return this.#rendered.get(more.dataset["moreOf"] ?? "");
    }
    const found = target?.closest?.(UNITS) as HTMLElement | null | undefined;
    if (found !== null && found !== undefined && this.#body.contains(found)) {
      return found.classList.contains("sheet-head") ? (found.parentElement as HTMLElement) : found;
    }
    // Room between a group's rows, or beside them, belongs to the group.
    const group = target?.closest?.(".sheet") as HTMLElement | null | undefined;
    return group !== null && group !== undefined && this.#body.contains(group) ? group : undefined;
  }

  /**
   * Turns the chevron of the fold just toggled, which the reading draws where it was, to where it is,
   * on the next frame.
   */
  #turnChevron(): void {
    this.#turning = undefined;
    const toggles = [...this.#body.querySelectorAll<HTMLElement>(".fold.was-folded, .fold.was-open")];
    if (toggles.length === 0 || typeof requestAnimationFrame === "undefined") {
      toggles.forEach((toggle) => toggle.classList.remove("was-folded", "was-open"));
      return;
    }
    requestAnimationFrame(() => requestAnimationFrame(() => toggles.forEach((toggle) => toggle.classList.remove("was-folded", "was-open"))));
  }

  /** The folded elements of a collapsed kind that the selection `key` is in, which open while it is. */
  #openWhileSelected(key: string | undefined): string[] {
    const open: string[] = [];
    for (let at = key === undefined ? undefined : this.#index?.byKey.get(key); at !== undefined; at = this.#index!.tree.nodes[at]!.parent) {
      const held = this.#index!.tree.nodes[at]!.key;
      if (this.#plan.collapsed.has(held) && this.#folded.has(held) && held !== this.#closedWhileSelected) {
        open.push(held);
      }
    }
    return open;
  }

  /** What is drawn folded where `selection` is selected: what is folded, less what it opens. */
  #foldedNow(selection: string | undefined = this.#selection): ReadonlySet<string> {
    const open = this.#openWhileSelected(selection);
    return open.length === 0 ? this.#folded : new Set([...this.#folded].filter((key) => !open.includes(key)));
  }

  /** The elements a closed inspector holds, which fold though no control of theirs is drawn. */
  #undrawnValues(): string[] {
    return this.#plan.values.filter((key) => !this.#rendered.has(key));
  }

  /** The keys of every fold control drawn, in reading order. */
  #foldKeys(within: Element = this.#body): string[] {
    return [...within.querySelectorAll<HTMLElement>(".fold")].map((toggle) => toggle.dataset["foldKey"]!);
  }

  /** Folds what `folded` names and nothing else, redraws, and tells the host. */
  #setFolded(folded: Set<string>): void {
    this.#chosenFolded = folded;
    this.#render();
    const detail: NxFoldDetail = { folded: [...folded], selection: this.#selection };
    this.dispatchEvent(new CustomEvent(NX_FOLD_EVENT, { detail, bubbles: true, composed: true }));
  }

  /** Whether something the reading drew has the focus, which drawing it again takes away. */
  #focusedInside(): boolean {
    const focused = this.shadowRoot?.activeElement ?? null;
    return focused !== null && focused !== this.#body && this.#body.contains(focused);
  }

  /** Closes the selected element of a collapsed kind, or opens it again, leaving its fold as it is. */
  #toggleOpenWhileSelected(key: string): void {
    if (!this.finishEditing()) { return; }
    this.#closedWhileSelected = this.#closedWhileSelected === key ? undefined : key;
    const focused = this.#focusedInside();
    this.#keepRow(key, () => this.#render());
    if (focused) { this.#body.focus({ preventScroll: true }); }
  }

  /**
   * Folds or unfolds the unit with `key`. With `deep`, everything inside it goes the same way, as an
   * Alt+click does in a design tool's layers.
   */
  #toggleFold(key: string, deep: boolean): void {
    if (!this.finishEditing()) { return; }
    const folded = new Set(this.#folded);
    const folding = !this.#foldedNow().has(key);
    if (this.#plan.collapsed.has(key)) {
      // Closed while the selection is in it, it stays closed until the selection moves.
      if (folding && this.#selection !== undefined && (this.#selection === key || this.#isInside(this.#selection, key))) {
        this.#closedWhileSelected = key;
      } else if (this.#closedWhileSelected === key) {
        this.#closedWhileSelected = undefined;
      }
    }
    this.#turning = { key, wasFolded: !folding };
    // The unit stays where it is on the screen: what folds or opens is below it, and the reading
    // is scrolled back by however far its line moved.
    const toggleOf = (): HTMLElement | undefined =>
      [...this.#body.querySelectorAll<HTMLElement>(".fold")].find((toggle) => toggle.dataset["foldKey"] === key);
    const focused = this.#focusedInside();
    const hadFocus = focused && this.shadowRoot?.activeElement === toggleOf();
    const before = toggleOf()?.getBoundingClientRect().top;
    if (folding && deep) {
      // What can fold inside a folded unit is not drawn, so it is found with the unit opened all
      // the way down, as `collapseAll` finds everything.
      const open = new Set([...folded].filter((other) => other !== key && !this.#isInside(other, key)));
      this.#chosenFolded = open;
      this.#render();
      const unit = toggleOf()?.closest<HTMLElement>(".nested-field, .sheet, .fold-declaration, .fold-run");
      for (const inner of unit !== null && unit !== undefined ? this.#foldKeys(unit) : [key]) {
        folded.add(inner);
      }
      this.#undrawnValues().filter((inner) => this.#isInside(inner, key)).forEach((inner) => folded.add(inner));
    } else if (folding) {
      folded.add(key);
    } else {
      folded.delete(key);
      if (deep) {
        for (const other of [...folded]) {
          if (this.#isInside(other, key)) {
            folded.delete(other);
          }
        }
      }
    }
    if (folding && !deep && this.#folded.has(key)) {
      // Open for the selection alone, it was folded all along, so no fold changes.
      this.#render();
    } else {
      this.#setFolded(folded);
    }
    if (hadFocus) {
      toggleOf()?.focus({ preventScroll: true });
    } else if (focused) {
      this.#body.focus({ preventScroll: true });
    }
    const after = toggleOf()?.getBoundingClientRect().top;
    if (before !== undefined && after !== undefined && after !== before) {
      this.#scroller()?.scrollBy({ top: after - before, behavior: "instant" as ScrollBehavior });
    }
  }

  /** What scrolls the reading: the nearest ancestor of the element that scrolls, or the page. */
  #scroller(): Element | undefined {
    for (let at: Element | null = this.parentElement; at !== null; at = at.parentElement) {
      const overflow = getComputedStyle(at).overflowY;
      if ((overflow === "auto" || overflow === "scroll") && at.scrollHeight > at.clientHeight) {
        return at;
      }
    }
    return this.ownerDocument.scrollingElement ?? undefined;
  }

  /** Whether the node with `key` lies inside the node with `outer`. */
  #isInside(key: string, outer: string): boolean {
    const index = this.#index;
    const run = this.#runs.find((candidate) => candidate.key === outer);
    if (run !== undefined) {
      return run.nodes.some((top) => top === index?.byKey.get(key) || this.#isInside(key, index!.tree.nodes[top]!.key));
    }
    const target = index?.byKey.get(outer);
    let at = index?.byKey.get(key);
    while (index !== undefined && at !== undefined) {
      at = index.tree.nodes[at]?.parent;
      if (at === target) {
        return true;
      }
    }
    return false;
  }

  #setHoveredUnit(unit: HTMLElement | undefined): void {
    if (unit !== this.#hoveredUnit) {
      // It shows its buttons as well as its highlight while the pointer is only beside it.
      this.#hoveredUnit?.classList.remove("hovered");
      unit?.classList.add("hovered");
      this.#hoveredUnit = unit;
      this.#paintHighlights();
    }
  }

  /**
   * Draws the selected unit and the one under the pointer as rows behind the text, from just before
   * the unit's start to near the reading's right edge, as a list's rows are, or, for an element
   * inside a line, to just past its end. A selected group's first line is drawn stronger than the
   * rest of it, and the row under the pointer, lighter over a selection.
   */
  #paintHighlights(): void {
    const layer = this.#highlights;
    layer.replaceChildren();
    if (!this.#body.contains(layer)) {
      return;
    }
    const frame = this.#body.getBoundingClientRect();
    if (frame.width === 0) {
      return;
    }
    const draw = (from: HTMLElement, rows: DOMRect, className: string, reach = 0): void => {
      const start = (from.matches(".sheet-row") ? from.querySelector<HTMLElement>(":scope > .sheet-name") : from) ?? from;
      // A block's later lines start further left, at its source indentation; it starts where its
      // first line does.
      const first = from.matches(".block-line") ? from.getClientRects()[0] : undefined;
      // An element inside a line, as a property's value, or a property on a line, ends where it
      // does, unless it wraps, and is drawn tighter, so it stays clear of the text beside it.
      const inline = from.matches(".line-element:not(.alone), .line-property") && from.parentElement?.classList.contains("sheet-item") !== true ? from.getClientRects() : undefined;
      const onOneLine = inline !== undefined && inline.length > 0 && Array.from(inline).every((rect) => Math.abs(rect.top - inline[0]!.top) < 2);
      const tight = onOneLine ? from.getBoundingClientRect() : undefined;
      const pad = tight === undefined ? 4 : 1;
      const left = (first ?? start.getBoundingClientRect()).left - frame.left - pad + this.#body.scrollLeft;
      const box = this.ownerDocument.createElement("div");
      box.className = `highlight ${className}`;
      box.style.left = `${left}px`;
      box.style.top = `${rows.top - frame.top + this.#body.scrollTop}px`;
      // Rows drawn under a line element reach as far as the widest of them.
      const right =
        tight === undefined ? frame.width - HIGHLIGHT_INSET : Math.max(tight.right, reach) - frame.left + pad + this.#body.scrollLeft;
      box.style.width = `${Math.max(0, right - left)}px`;
      box.style.height = `${rows.height}px`;
      layer.append(box);
    };
    // A group's first line: a sheet's header, or a block's first line.
    const firstLine = (group: HTMLElement): DOMRect | undefined =>
      group.matches(".sheet")
        ? group.querySelector<HTMLElement>(":scope > .sheet-head")?.getBoundingClientRect()
        : group.matches(".block-line")
          ? group.getClientRects()[0]
          : undefined;
    const selected = this.#selection === undefined ? undefined : this.#rendered.get(this.#selection);
    // An element value stands on its property's row.
    const unit = selected?.matches(".nested-head") === true
      ? (selected.closest<HTMLElement>(".nested-field") ?? undefined)
      : selected?.matches(DRAWN_UNITS) === true ? selected : undefined;
    if (unit !== undefined) {
      const head = firstLine(unit);
      if (head !== undefined) {
        // An element's open inspector is a panel of its own; the selection colours only its row.
        draw(unit, unit.getBoundingClientRect(), unit.matches(".row-element") ? "selected-body inspector-panel" : "selected-body");
        draw(unit, head, "selected");
      } else {
        draw(unit, unit.getBoundingClientRect(), "selected");
      }
    }
    const hovered = this.#hoveredUnit;
    if (hovered !== undefined && this.#body.contains(hovered)) {
      const within = unit !== undefined && unit.contains(hovered);
      draw(hovered, firstLine(hovered) ?? hovered.getBoundingClientRect(), within ? "hovered in-selection" : "hovered");
    }
  }

  /** Every unit, in reading order. */
  #units(): HTMLElement[] {
    const units: HTMLElement[] = [];
    for (const found of this.#body.querySelectorAll<HTMLElement>(UNITS)) {
      // The arrows walk rows; a row's inspector is reached with Tab.
      if (found.closest(".inspector") !== null) {
        continue;
      }
      const unit = this.#unitOf(found);
      if (unit !== undefined && !units.includes(unit)) {
        units.push(unit);
      }
    }
    return units;
  }

  /**
   * The element next to the one the selection is in, in a list of an inspector that holds a
   * collapsed kind: the arrows go through such a list an item at a time, opening each. Rows are walked as
   * any others are.
   */
  #besideCollapsed(move: "next" | "previous"): string | undefined {
    const index = this.#index;
    for (let at = this.#selection === undefined ? undefined : index?.byKey.get(this.#selection); at !== undefined; at = index!.tree.nodes[at]!.parent) {
      if (isComposition(index!, at)) {
        return undefined;
      }
      const { nodes } = index!.tree;
      const { parent, role } = nodes[at]!;
      const list = role !== "element" || parent === undefined ? [] : index!.children[parent]!.filter((item) => nodes[item]!.role === "element");
      if (list.some((item) => this.#plan.collapsed.has(nodes[item]!.key))) {
        const beside = list[list.indexOf(at) + (move === "next" ? 1 : -1)];
        return beside === undefined ? undefined : nodes[beside]!.key;
      }
    }
    return undefined;
  }

  /**
   * Selects the next or previous unit, or the one that holds the selected one, or the first it holds.
   * A selection that is not a unit, as a node the host selects inside a row, moves from the unit that
   * holds it, or from where it stands when no unit holds it.
   */
  #stepUnit(move: "next" | "previous" | "out" | "in"): void {
    // A group folds and unfolds before the arrows move past it, as a tree's nodes do.
    const drawn = this.#selection === undefined ? undefined : this.#rendered.get(this.#selection);
    const selected = drawn?.matches(".nested-head") === true ? drawn.closest<HTMLElement>(".nested-field") : drawn;
    const toggle = selected?.matches(".sheet, .nested-field") === true ? selected.querySelector<HTMLElement>(":scope > :is(.sheet-head, .field-lead) > .fold") : null;
    if (toggle !== null && toggle !== undefined) {
      const key = toggle.dataset["foldKey"]!;
      if ((move === "in" && this.#foldedNow().has(key)) || (move === "out" && !this.#foldedNow().has(key))) {
        this.#toggleFold(key, false);
        return;
      }
    }
    if (move === "next" || move === "previous") {
      const beside = this.#besideCollapsed(move);
      if (beside !== undefined) {
        this.#select(beside, true);
        this.#rendered.get(beside)?.scrollIntoView?.({ block: "nearest" });
        return;
      }
    }
    const units = this.#units();
    if (units.length === 0) {
      return;
    }
    const current = this.#selection === undefined ? undefined : this.#rendered.get(this.#selection);
    const holder = current === undefined || units.includes(current) ? current : this.#unitOf(current);
    const at = holder === undefined ? -1 : units.indexOf(holder);
    let next: HTMLElement | undefined;
    if (current === undefined) {
      next = move === "previous" ? units[units.length - 1] : units[0];
    } else if (move === "in") {
      next = units.find((unit) => unit !== current && current.contains(unit));
    } else if (move === "out") {
      next = holder !== current ? holder : units.slice(0, at).reverse().find((unit) => unit.contains(current));
    } else if (at >= 0) {
      next = units[Math.max(0, Math.min(units.length - 1, at + (move === "next" ? 1 : -1)))];
    } else if (move === "next") {
      // Outside every unit, as a type's field: the first unit after it.
      next = units.find((unit) => (current.compareDocumentPosition(unit) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0);
    } else {
      next = [...units].reverse().find((unit) => (current.compareDocumentPosition(unit) & Node.DOCUMENT_POSITION_PRECEDING) !== 0);
    }
    if (next !== undefined) {
      this.#select(keyOf(next), true);
      const current = keyOf(next);
      if (current !== undefined) { this.#rendered.get(current)?.scrollIntoView?.({ block: "nearest" }); }
    }
  }

  /**
   * Selects the node with `key`. With `reveal`, as when the reader or the host chooses it, what
   * folds it away is unfolded and it is scrolled into view; without, as when the reading is drawn
   * again, the folds stay as they are.
   */
  #select(key: string | undefined, fire: boolean, reveal = true): void {
    // The reader moving on commits a value still going live.
    if (fire && this.#live !== undefined) {
      this.#settleLive();
    }
    if (this.#menuKey !== undefined && this.#menuKey !== key) {
      this.#closeMenu(false);
    }
    const closed = this.#closedWhileSelected;
    // What is open now, before the selection moves and an item it closed can open again.
    const before = this.#openKeys(this.#selection);
    // An item closed by hand stays closed until the selection leaves it, or goes to what it hides.
    if (
      closed !== undefined &&
      key !== closed &&
      (key === undefined || !this.#isInside(key, closed) || (reveal && key !== this.#selection && !this.#rendered.has(key)))
    ) {
      this.#closedWhileSelected = undefined;
    }
    let detailsChanged = false;
    if (reveal && !this.#refreshingDetails && this.#index !== undefined) {
      const oldOwner = compositionOwner(this.#index, this.#selection);
      const owner = compositionOwner(this.#index, key);
      const priorState = this.#detailsState;
      if (oldOwner !== owner || (key !== this.#selection && key !== owner && key !== undefined && !this.#rendered.has(key))) {
        this.#detailsState = { ...this.#detailsState, suppressed: undefined };
      }
      const after = this.#openKeys(key);
      if (before.size !== after.size || [...before].some((value) => !after.has(value))) {
        if (!this.finishEditing()) {
          this.#detailsState = priorState;
          this.#closedWhileSelected = closed;
          // A host's selection the viewer refuses is answered with the one it keeps, so the two agree.
          if (!fire) {
            this.#announceSelection();
          }
          return;
        }
        const drawn = key === undefined ? undefined : this.#rendered.get(key);
        const anchor = drawn?.matches(".sheet") ? drawn.querySelector<HTMLElement>(":scope > .sheet-head") : drawn;
        const top = anchor?.getBoundingClientRect().top;
        this.#selection = key;
        this.#refreshingDetails = true;
        try { this.#render(); } finally { this.#refreshingDetails = false; }
        const nextDrawn = key === undefined ? undefined : this.#rendered.get(key);
        const nextAnchor = nextDrawn?.matches(".sheet") ? nextDrawn.querySelector<HTMLElement>(":scope > .sheet-head") : nextDrawn;
        const nextTop = nextAnchor?.getBoundingClientRect().top;
        if (top !== undefined && nextTop !== undefined) { this.#scroller()?.scrollBy?.({ top: nextTop - top }); }
      }
      detailsChanged = !sameDetails(priorState, this.#detailsState);
    }
    this.#selectNode(key, fire, reveal);
    if (detailsChanged) { this.#reportDetails(); }
    this.#fitPropertyMark();
    // A selected property shows its value's tools, and only it.
    this.#restTools();
  }

  /**
   * Lets a selected inline property's mark take room after it only where that wraps no line; on a
   * line that only just fits, it hangs over the gap from a point that takes no room, as a row's does.
   */
  #fitPropertyMark(): void {
    const anchor = [...this.#body.querySelectorAll<HTMLElement>(".property-menu")].find(
      (candidate) => candidate.querySelector(".row-menu.selected") !== null
    );
    const line = anchor?.closest<HTMLElement>(".line-element, .sheet-head, .tag-line, .sheet-value");
    if (anchor === undefined || line === null || line === undefined) {
      return;
    }
    anchor.classList.add("over-gap");
    const height = line.getBoundingClientRect().height;
    anchor.classList.remove("over-gap");
    if (line.getBoundingClientRect().height > height + 1) {
      anchor.classList.add("over-gap");
    }
  }

  #selectNode(key: string | undefined, fire: boolean, reveal: boolean): void {
    // A card asked for from the keyboard is the selected unit's.
    if (this.#cardByKeyboard) {
      this.#closeCard();
    }
    for (const element of this.#body.querySelectorAll(".selected")) {
      element.classList.remove("selected");
      element.removeAttribute("aria-current");
      if (element.matches(".row-element")) {
        element.setAttribute("aria-selected", "false");
      }
    }
    // Only the selected row's pin is a stop for Tab, so the rows are not a long run of them.
    for (const pin of this.#body.querySelectorAll<HTMLElement>(".row-pin, .unset-mark")) {
      pin.tabIndex = -1;
      pin.classList.remove("current");
    }
    queueMicrotask(() => this.#paintHighlights());
    const index = this.#index;
    const at = key === undefined ? undefined : index?.byKey.get(key);
    if (index === undefined || key === undefined || at === undefined) {
      this.#selection = undefined;
      return;
    }
    // A node folded away is unfolded to, so what is selected can be seen.
    // A row's own fold hides its properties only where they fold with what it holds.
    const owner = compositionOwner(index, key);
    const hiding = reveal && !this.#rendered.has(key)
      ? [...this.#foldedNow(key)].filter((folded) => folded !== key && this.#isInside(key, folded) && (folded !== owner || this.#plan.openRows.has(folded)))
      : [];
    if (hiding.length > 0) {
      this.#selection = key;
      const folded = new Set(this.#folded);
      hiding.forEach((folded_) => folded.delete(folded_));
      this.#setFolded(folded);
      return;
    }
    this.#selection = key;
    const original = this.#rendered.get(key);
    original?.classList.add("selected");
    original?.setAttribute("aria-current", "true");
    if (original?.matches(".row-element") === true) {
      original.setAttribute("aria-selected", "true");
    }
    // The pin of the row the selection is in, the row itself or a field of its inspector, is a stop.
    const row = original?.closest<HTMLElement>(".row-element");
    for (const pin of row?.querySelectorAll<HTMLElement>(":scope > .row-head > :is(.row-pin, .unset-mark)") ?? []) {
      pin.tabIndex = 0;
    }
    this.#unsetMarkOf(key)?.classList.add("current");
    // The menu mark of an item sharing its line stands apart from it, at the end of its row.
    for (const mark of this.#body.querySelectorAll<HTMLElement>(".row-menu.shared")) {
      if (mark.dataset["menuKey"] === key) {
        mark.classList.add("selected");
      }
    }
    if (fire) {
      if (original !== undefined) {
        const words = spoken(original);
        this.#announcer.textContent = `Selected ${words.length > 140 ? `${words.slice(0, 139)}…` : words}`;
      }
      const node = nodeOf(index, at);
      const detail: NxSelectDetail = { key, role: node.role, range: node.range };
      this.dispatchEvent(new CustomEvent(NX_SELECT_EVENT, { detail, bubbles: true, composed: true }));
    } else if (reveal) {
      original?.scrollIntoView?.({ block: "nearest" });
    }
  }

  /** Fires `nx-select` for what is selected now. */
  #announceSelection(): void {
    const key = this.#selection;
    const at = key === undefined ? undefined : this.#index?.byKey.get(key);
    if (key === undefined || at === undefined) {
      return;
    }
    const node = nodeOf(this.#index!, at);
    const detail: NxSelectDetail = { key, role: node.role, range: node.range };
    this.dispatchEvent(new CustomEvent(NX_SELECT_EVENT, { detail, bubbles: true, composed: true }));
  }

  // ---- Editing ----------------------------------------------------------------------------

  /** Marks each value the reading can edit; then shows the values edited since the host last set a tree. */
  #markEditable(): void {
    const index = this.#index!;
    for (const element of this.#body.querySelectorAll<HTMLElement>("[data-key]")) {
      const target = this.#targets.get(element.dataset["key"]!);
      if (target === undefined) {
        continue;
      }
      element.classList.add("editable-value", `edit-${target.kind}`);
    }
    for (const [key, value] of this.#pending) {
      const target = this.#targets.get(key);
      const span = this.#rendered.get(key);
      if (target !== undefined && span !== undefined) {
        showValue(span, target, this.#writtenOf(target), value);
      }
    }
    for (const key of this.#removed) {
      this.#rendered.get(key)?.classList.add("pending");
    }
    // Each written row has a menu of what can be done with it, opened from a quiet mark at the end of
    // its first line, inside its highlight, in one column with every other row's.
    for (const row of this.#body.querySelectorAll<HTMLElement>(".sheet-row[data-key]")) {
      const mark = this.ownerDocument.createElement("span");
      mark.className = "row-menu";
      mark.textContent = "\u22EF";
      mark.setAttribute("role", "button");
      mark.setAttribute("aria-haspopup", "menu");
      mark.setAttribute("aria-label", `Actions for ${rowName(index, index.byKey.get(row.dataset["key"]!), "the row")}`);
      mark.dataset["menuKey"] = row.dataset["key"]!;
      // An inspector's field keeps it beside its label, even where its value goes under the label.
      const holder = row.classList.contains("prop-field")
        ? row.querySelector<HTMLElement>(":scope > .sheet-value")
        : row.querySelector<HTMLElement>(":scope > .sheet-below") ?? row.querySelector<HTMLElement>(":scope > .sheet-value");
      if (holder === null) {
        row.append(mark);
        continue;
      }
      const anchor = this.ownerDocument.createElement("span");
      anchor.className = "row-anchor";
      anchor.append(mark);
      // A property that offers named values has their button first, before its menu.
      const place = this.#offeredPlace(row.dataset["key"]!);
      if (place !== undefined && row.classList.contains("prop-field")) {
        anchor.prepend(this.#namedButton(place, index.tree.nodes[index.byKey.get(place.key)!]?.name ?? "the property"));
        anchor.classList.add("with-named");
      }
      holder.append(anchor);
    }
    // A `let` whose type offers named values has their button just past its value.
    for (const node of index.tree.nodes) {
      if (node.role !== "declaration" || node.parent !== undefined) {
        continue;
      }
      const place = this.#offeredPlace(node.key);
      const drawn = place === undefined ? undefined : this.#rendered.get(`${node.key}.value`);
      if (place === undefined || drawn === undefined || !this.#body.contains(drawn) || drawn.closest(".sheet-row") !== null) {
        continue;
      }
      const anchor = this.ownerDocument.createElement("span");
      anchor.className = "named-anchor";
      anchor.append(this.#namedButton(place, node.name ?? "the value"));
      // An element value drawn as a row has its button just past the row's kind or title, inside
      // its head, not past the row, which runs to the pane's edge.
      const head = drawn.matches(".row-element") ? drawn.querySelector<HTMLElement>(":scope > .row-head") : null;
      if (head !== null) {
        const end = head.querySelector(":scope > :is(.unset-mark, .row-pin)");
        head.insertBefore(anchor, end);
        continue;
      }
      // After the brace that closes a braced value, so the button follows all of it.
      const after = drawn.nextElementSibling?.matches(".value-brace") === true ? drawn.nextElementSibling : drawn;
      after.after(anchor);
    }
    // A property read on its field's line or in a folded element value's head offers its named
    // values from Ctrl+Space and a click on its token, with no button there to crowd the line.
    for (const property of this.#body.querySelectorAll<HTMLElement>(".inline-prop[data-key], .row-title[data-field]")) {
      this.#offeredPlace(property.dataset["key"] ?? property.dataset["field"]!);
    }
    // A property written on a line has the same menu, right after it while it is selected, taking
    // room there, so it shows where the reader clicked.
    for (const property of this.#body.querySelectorAll<HTMLElement>(".line-property[data-key]")) {
      const at = index.byKey.get(property.dataset["key"]!);
      if (at === undefined || !["attribute", "spread"].includes(index.tree.nodes[at]!.role)) {
        continue;
      }
      const mark = this.ownerDocument.createElement("span");
      mark.className = "row-menu shared";
      mark.textContent = "\u22EF";
      mark.setAttribute("role", "button");
      mark.setAttribute("aria-haspopup", "menu");
      mark.setAttribute("aria-label", `Actions for ${rowName(index, at, "the property")}`);
      mark.dataset["menuKey"] = property.dataset["key"]!;
      const anchor = this.ownerDocument.createElement("span");
      anchor.className = "property-menu";
      anchor.append(mark);
      // Its named values have their button first, as a row's have, shown while it is selected.
      const place = this.#offeredPlace(property.dataset["key"]!);
      if (place !== undefined) {
        anchor.prepend(this.#namedButton(place, index.tree.nodes[at]!.name ?? "the property"));
        anchor.classList.add("with-named");
      }
      property.after(anchor);
    }
    this.#markItems(index);
  }

  /**
   * What ends the line `drawn`, drawn on one line with others, stands on: the written row it is the
   * value of, or else the outermost element drawn on that line around it, or else the list keyed
   * `list` that holds it, as a `let`'s sequence. Nothing when none is found.
   */
  #lineEnd(drawn: HTMLElement, list: string): HTMLElement | undefined {
    let outer: HTMLElement | undefined;
    for (let at = drawn.parentElement; at !== null && at !== this.#body; at = at.parentElement) {
      if (at.matches(".sheet-row[data-key]")) {
        return at;
      }
      if (at.matches(".sheet-item, .sheet-head, .sheet, .source")) {
        break;
      }
      if (at.matches(".line-element")) {
        outer = at;
      }
    }
    if (outer !== undefined) {
      return outer;
    }
    const holder = this.#rendered.get(list);
    return holder !== undefined && holder !== drawn && holder.contains(drawn) ? holder : undefined;
  }

  /**
   * Gives each item of a list that moves or can be deleted the menu a written row has, at the end of
   * its first line, and, where the reading draws its list an item to a line and it moves, a handle
   * to drag it by: its icon and its name.
   */
  #markItems(index: TreeIndex): void {
    for (const [key, drawn] of this.#rendered) {
      const at = index.byKey.get(key);
      if (at === undefined || index.tree.nodes[at]!.role !== "element" || !drawn.matches(".sheet, .line-element")) {
        continue;
      }
      const list = itemListOf(index, at);
      if (list === undefined) {
        continue;
      }
      const moves = list.items.length >= 2;
      if (!moves && needsOne(index, list)) {
        continue;
      }
      const line = drawn.matches(".sheet") ? drawn.querySelector<HTMLElement>(":scope > .sheet-head") : drawn;
      if (line === null) {
        continue;
      }
      const listed = drawn.parentElement?.classList.contains("sheet-item") === true;
      // A row has a header line of its own wherever it is written, as in a `let`'s braces.
      const ownLine = listed || drawn.matches(".row-element");
      const mark = this.ownerDocument.createElement("span");
      mark.className = "row-menu";
      mark.textContent = "\u22EF";
      mark.setAttribute("role", "button");
      mark.setAttribute("aria-haspopup", "menu");
      mark.setAttribute("aria-label", `Actions for ${elementName(index.tree, index.tree.nodes[at]!) ?? "the item"}`);
      mark.dataset["menuKey"] = key;
      // An item that shares its line with others hangs its mark past the end of that line, shown
      // while it is selected, where it covers none of them.
      const end = ownLine ? undefined : this.#lineEnd(drawn, list.key);
      if (!ownLine) {
        mark.classList.add("shared");
      }
      // One of several on a line has it right after it, as a property there has, so it says which it is of.
      if (!ownLine && drawn.matches(".line-element")) {
        const anchor = this.ownerDocument.createElement("span");
        anchor.className = "property-menu";
        anchor.append(mark);
        drawn.after(anchor);
        continue;
      }
      if (end?.matches(".sheet-row") === true) {
        end.append(mark);
      } else {
        // The mark hangs past the line's end from a point that takes no room, so nothing moves.
        const anchor = this.ownerDocument.createElement("span");
        anchor.className = "item-menu";
        // An item with a header of its own has its mark at the header's end, where its row's others are.
        if (ownLine) {
          anchor.classList.add(line.matches(".sheet-head") ? "at-end" : "row-end");
        }
        anchor.append(mark);
        (end ?? line).append(anchor);
      }
      if (moves && listed) {
        for (const part of line.querySelectorAll<HTMLElement>(":scope > .element-icon, :scope > .sheet-kind, :scope > .line-kind")) {
          part.classList.add("drag-handle");
          part.dataset["dragKey"] = key;
        }
      }
    }
  }

  /** The selected unit, as it is drawn, when the selection is one. */
  #selectedUnit(): HTMLElement | undefined {
    const drawn = this.#selection === undefined ? undefined : this.#rendered.get(this.#selection);
    return drawn?.matches(DRAWN_UNITS) === true ? drawn : undefined;
  }

  /** The editable values `unit` shows as its own, not those of a unit inside it, in reading order. */
  #unitValues(unit: HTMLElement): HTMLElement[] {
    const found: HTMLElement[] = [];
    for (const value of unit.querySelectorAll<HTMLElement>(".editable-value")) {
      // An unwritten property's value is the list's, not the unit's own.
      if (this.#unitOf(value) === unit && value.closest(".more") === null && !found.some((other) => keyOf(other) === keyOf(value))) {
        found.push(value);
      }
    }
    return found;
  }

  /** The text of the value `target` names as the tree writes it; nothing for a property not written. */
  #writtenOf(target: EditTarget): string {
    return target.adding === true ? "" : (this.#index?.tree.nodes[target.at]?.value ?? "");
  }

  /**
   * The value `target` reads as now: as the reader left it, or as the tree gives it, or, while it
   * goes live, the value its change began from, since a live value is not yet committed.
   */
  #currentOf(target: EditTarget): string {
    const live = this.#live;
    if (live !== undefined && live.target.key === target.key) {
      return live.from;
    }
    return this.#pending.get(target.key) ?? target.value;
  }

  /** The value `target` shows now: the last value it went live with, or its current one. */
  #shownOf(target: EditTarget): string {
    const live = this.#live;
    return live !== undefined && live.target.key === target.key ? (live.last ?? live.from) : this.#currentOf(target);
  }

  #fire(name: string, detail: NxEditDetail | NxOpenDetail): void {
    // Another edit ends a value still going live first, so the host has it as one change.
    if (name === NX_EDIT_EVENT && (detail as NxEditDetail).live !== true && this.#live !== undefined && this.#live.key !== detail.key) {
      this.#settleLive();
    }
    this.dispatchEvent(new CustomEvent(name, { detail, bubbles: true, composed: true }));
  }

  /**
   * Fires `target`'s entry `value` live, after `delay` or at once, when the editor can take it and it
   * differs from the last value fired. A property the element does not write is added only when
   * committed, and a case or a boolean has no entry to go live with.
   */
  #goLive(target: EditTarget, value: string, delay: number): void {
    if (!this.#editable || target.adding === true || target.detach === true || (target.kind !== "number" && target.kind !== "text" && target.kind !== "run" && target.kind !== "color")) {
      return;
    }
    let live = this.#live;
    if (live !== undefined && live.target.key !== target.key) {
      this.#settleLive();
      live = undefined;
    }
    if (live !== undefined) {
      clearTimeout(live.timer);
      live.timer = undefined;
    }
    if (this.#problemOf(target, value) !== undefined) {
      return;
    }
    if (live === undefined) {
      if (value === this.#currentOf(target)) {
        return;
      }
      live = { target, key: this.#editKeyOf(target), from: this.#currentOf(target), last: undefined, timer: undefined };
      this.#live = live;
    }
    const going = live;
    const send = (): void => {
      going.timer = undefined;
      if (this.#live !== going || value === (going.last ?? going.from)) {
        return;
      }
      going.last = value;
      this.dispatchEvent(
        new CustomEvent<NxEditDetail>(NX_EDIT_EVENT, {
          detail: { key: going.key, edit: editOf(going.target, value), live: true },
          bubbles: true,
          composed: true,
        })
      );
    };
    if (delay <= 0) {
      send();
    } else {
      going.timer = setTimeout(send, delay);
    }
  }

  /** Ends the value going live, if `key`'s, with nothing to commit: what it began from is fired back. */
  #revertLive(key: string): void {
    const live = this.#live;
    if (live === undefined || live.target.key !== key) {
      return;
    }
    this.#live = undefined;
    clearTimeout(live.timer);
    if (live.last !== undefined) {
      // A plain number that opened in its unit goes back to what the source wrote.
      const from = live.from === live.target.value ? (live.target.plain ?? live.from) : live.from;
      this.#fire(NX_EDIT_EVENT, { key: live.key, edit: editOf(live.target, from) });
    }
  }

  /** Commits the value going live with the last value it showed, as when the reader moves on. */
  #settleLive(): void {
    const live = this.#live;
    if (live === undefined) {
      return;
    }
    clearTimeout(live.timer);
    if (live.last === undefined) {
      this.#live = undefined;
      return;
    }
    this.#commitValue(live.target, live.last);
  }

  /**
   * Opens the editor of the value with `key`, holding `draft` with `caret` when they are given, as
   * when a reading drawn again opens an editor the reader had open; a boolean toggles instead.
   */
  #openEditor(key: string, draft?: string, caret?: Caret, select = true): void {
    // Another value's change ends first; so does this value's stepping, its field opened on the value
    // the clicks left. A reading drawn again reopens its editor with a caret, and keeps its change.
    if (this.#live !== undefined && (this.#live.target.key !== key || caret === undefined)) {
      this.#settleLive();
    }
    const target = this.#targets.get(key);
    let span = this.#rendered.get(key);
    if (target === undefined || span === undefined) {
      return;
    }
    this.#closeUnset(false);
    this.#closeNamed(false);
    if (this.#session !== undefined) {
      this.#cancel(this.#session, false);
    }
    // The value's property is selected as its editor opens, from a click, Tab or a chevron, so its
    // tools and its menu stay once the editor closes. A reading drawn again keeps the selection, as
    // Enter on a selected unit does.
    const property = this.#propertyOf(key);
    if (select && caret === undefined && property !== undefined && property !== this.#selection) {
      this.#select(property, true);
      span = this.#rendered.get(key);
      if (span === undefined) {
        return;
      }
    }
    this.#closeCard();
    this.#closeMenu(false);
    const current = this.#currentOf(target);
    switch (target.kind) {
      case "boolean":
        this.#commitValue(target, current === "true" ? "false" : "true");
        return;
      case "case":
        this.#openCases(target, span, draft ?? "", caret);
        break;
      case "color": {
        // A color literal in an inspector reads in its parts, and its hex or its opacity edits in place.
        const part = span.querySelector<HTMLElement>(
          this.#colorPart === "opacity" ? ":scope > .color-opacity > .opacity-value" : ":scope > .color-hex"
        );
        if (part !== null && span.closest(".inspector") !== null && isHexColor((draft ?? current).trim())) {
          this.#openColorPart(target, part, this.#colorPart, (draft ?? current).trim(), current, caret);
          break;
        }
        this.#openColor(target, span, draft ?? current, caret);
        break;
      }
      default:
        this.#openField(target, span, draft ?? current, caret);
    }
    const session = this.#session;
    if (session !== undefined && session.target === target) {
      this.#listChoices(session);
      this.#showTools(session.span, target);
    }
  }

  /** Where the caret and selection are in the open editor, or nothing when it has no focus. */
  #caretOf(session: EditSession): Caret | undefined {
    const input = session.input;
    if (input !== undefined) {
      return input.selectionStart === null ? undefined : { start: input.selectionStart, end: input.selectionEnd ?? input.selectionStart };
    }
    const field = session.field;
    const selection = this.#domSelection();
    if (field === undefined || selection === null || selection === undefined) {
      return undefined;
    }
    // Where the browser keeps no selection apart for a shadow root, its composed ranges reach inside.
    // An engine that takes them in another form throws, and the selection's own range is read.
    let composed: StaticRange | undefined;
    try {
      composed = (
        selection as Selection & { getComposedRanges?(options: { shadowRoots: ShadowRoot[] }): StaticRange[] }
      ).getComposedRanges?.({ shadowRoots: this.shadowRoot === null ? [] : [this.shadowRoot] })[0];
    } catch {
      composed = undefined;
    }
    const range = composed ?? (selection.rangeCount === 0 ? undefined : selection.getRangeAt(0));
    if (range === undefined || !field.contains(range.startContainer) || !field.contains(range.endContainer)) {
      return undefined;
    }
    const offset = (node: Node, at: number): number => {
      const before = this.ownerDocument.createRange();
      before.selectNodeContents(field);
      before.setEnd(node, at);
      return before.toString().length;
    };
    return { start: offset(range.startContainer, range.startOffset), end: offset(range.endContainer, range.endOffset) };
  }

  /** Puts the caret and selection back in `field`, as `caret` says, within what it holds. */
  #placeCaret(field: HTMLElement, caret: Caret): void {
    const text = field.firstChild;
    const length = text?.textContent?.length ?? 0;
    const selection = this.#domSelection();
    try {
      const range = this.ownerDocument.createRange();
      if (text === null) {
        range.setStart(field, 0);
        range.collapse(true);
      } else {
        range.setStart(text, Math.min(caret.start, length));
        range.setEnd(text, Math.min(Math.max(caret.end, caret.start), length));
      }
      selection?.removeAllRanges();
      selection?.addRange(range);
    } catch {
      // A selection the DOM cannot make leaves the caret where it is.
    }
  }

  /** The selection of the reading's shadow root, where the browser keeps one apart, or the document's. */
  #domSelection(): Selection | null | undefined {
    const root = this.shadowRoot as (ShadowRoot & { getSelection?(): Selection | null }) | null;
    return root?.getSelection?.() ?? this.ownerDocument.getSelection?.();
  }

  /**
   * What an open editor holds now, to open it again with. A color literal's hex field holds its
   * color alone and its opacity field the rest, so the two together are the entry.
   */
  #draftOf(session: EditSession): string | undefined {
    if (session.field !== undefined) {
      const entry = fieldText(session.field);
      if (session.unit !== undefined) {
        return withSuffix(entry, session.unit.textContent ?? "");
      }
      return session.colorPart === undefined ? entry : colorFromPart(session.colorPart, entry, session.colorFrom!);
    }
    const raw = session.input?.value;
    const alpha = session.target.colorLiteral === true ? this.#popover.querySelector<HTMLInputElement>(".popover-alpha") : null;
    if (raw === undefined || alpha === null) {
      return raw;
    }
    // Left as they opened, the two read the color as written, not as a percent rounds its alpha.
    if (raw === alpha.dataset["color"] && alpha.value === alpha.dataset["percent"]) {
      return alpha.dataset["written"];
    }
    return withOpacity(raw, Number(alpha.value));
  }

  /**
   * Opens a field in place on one part of a color shown in its parts, `part`: its hex, which keeps
   * the color's opacity, or its opacity in percent, which keeps its color. `entry` is the color to
   * show, and `from` the color the field changes.
   */
  #openColorPart(target: EditTarget, part: HTMLElement, which: "hex" | "opacity", entry: string, from: string, caret?: Caret): void {
    const parts = hexParts(entry);
    this.#openField(target, part, which === "hex" ? parts.rgb : String(parts.percent), caret);
    const session = this.#session;
    if (session !== undefined && session.target === target) {
      session.colorPart = which;
      session.colorFrom = from;
      session.field?.classList.add(which === "hex" ? "field-color-hex" : "field-color-opacity");
      session.field?.setAttribute("aria-label", `${this.#labelOf(target)}: ${which === "hex" ? "hex color" : "opacity, percent"}`);
      this.#validate(session);
    }
  }

  /**
   * Opens the color picker on a color shown in its parts, from its swatch: the color goes live as it
   * is picked and is committed once when the picker closes on it, keeping its opacity.
   */
  #pickSwatch(key: string, swatch: HTMLElement): void {
    const target = this.#targets.get(key);
    if (target === undefined || !this.finishEditing()) {
      return;
    }
    const property = this.#propertyOf(key);
    if (property !== undefined && property !== this.#selection) {
      this.#select(property, true);
      swatch = this.#rendered.get(key)?.querySelector<HTMLElement>(".swatch") ?? swatch;
    }
    this.#swatchPicker?.remove();
    const from = this.#currentOf(target);
    const picker = this.ownerDocument.createElement("input");
    picker.type = "color";
    picker.className = "swatch-picker";
    picker.tabIndex = -1;
    picker.setAttribute("aria-label", `${this.#labelOf(target)}: pick a color`);
    picker.value = pickerColor(from, swatch);
    // Over the swatch, so the browser opens its picker there.
    const box = swatch.getBoundingClientRect();
    const frame = this.#frame.getBoundingClientRect();
    picker.style.left = `${box.left - frame.left}px`;
    picker.style.top = `${box.top - frame.top}px`;
    picker.style.width = `${box.width}px`;
    picker.style.height = `${box.height}px`;
    this.#frame.append(picker);
    // Laid out before it opens: Chromium anchors the picker to the input's box, and an input not yet
    // laid out has none, so the picker would open in the page's top left corner.
    picker.getBoundingClientRect();
    this.#swatchPicker = picker;
    const color = (): string => colorFromPart("hex", picker.value, from);
    picker.addEventListener("input", () => this.#showStepped(target, color()));
    picker.addEventListener("change", () => {
      picker.remove();
      if (this.#swatchPicker === picker) {
        this.#swatchPicker = undefined;
      }
      this.#endNumberDrag(target, from, color(), true);
    });
    try {
      (picker as HTMLInputElement & { showPicker?(): void }).showPicker?.() ?? picker.click();
    } catch {
      picker.click();
    }
  }

  /** A field in the value's own place, holding `text`, that grows with it and wraps in the reading. */
  #openField(target: EditTarget, span: HTMLElement, text: string, caret?: Caret): void {
    const { host, lead, trail, keep } = valueHost(span, this.#writtenOf(target));
    const restore = [...host.childNodes];
    const field = this.ownerDocument.createElement("span");
    field.className = `field field-${target.kind}`;
    field.setAttribute("contenteditable", "plaintext-only");
    field.setAttribute("role", "textbox");
    field.setAttribute("aria-label", this.#labelOf(target));
    field.spellcheck = target.kind === "run";
    // A number's suffix stays beside its field: the entry's own, or, for an entry with none, as one half
    // typed, the current value's, or where there is no value yet, the one its place needs.
    const current = this.#currentOf(target).trim();
    const suffix =
      target.kind === "number"
        ? writtenNumber(text.trim())?.suffix || (current === "" ? target.usual : writtenNumber(current)?.suffix)
        : undefined;
    const unit = suffix === undefined || suffix === "" ? undefined : document.createElement("span");
    if (unit !== undefined) {
      unit.className = "number-unit";
      unit.textContent = suffix!;
      field.setAttribute("aria-label", `${this.#labelOf(target)} (${suffix})`);
    }
    field.textContent = withEndOfLines(text);
    // A placeholder reads, quieter, while the field is empty, and is never written.
    // An unset property's field keeps reading the type its place showed until something is typed.
    const placeholder =
      (target.kind === "text" ? target.hints?.placeholder : undefined) ?? (target.adding === true ? span.dataset["placeholder"] : undefined);
    if (placeholder !== undefined && placeholder !== "") {
      field.dataset["placeholder"] = placeholder;
      field.setAttribute("aria-placeholder", placeholder);
    }
    if (target.kind === "text" && target.hints?.multiline === true) {
      field.classList.add("field-multiline");
      field.setAttribute("aria-multiline", "true");
    }
    // Text over several lines is edited in one box, not a box to each line.
    const lines = (): void => {
      field.classList.toggle("field-lines", field.classList.contains("field-multiline") || (field.textContent ?? "").includes("\n"));
    };
    lines();
    host.replaceChildren(...keep, ...(lead === undefined ? [] : [lead]), field, ...(unit === undefined ? [] : [unit]), ...(trail === undefined ? [] : [trail]));
    span.classList.add("editing");
    const session: EditSession = { target, span, host, restore, field, unit, closed: false };
    if (unit !== undefined) {
      this.#showEntry(session, text);
    }
    this.#session = session;
    field.addEventListener("keydown", (event) => this.#onFieldKey(event, session));
    field.addEventListener("input", (event) => {
      lines();
      this.#markUnit(session);
      // An entry being composed, as with an input method or a dead key, goes live once it is composed:
      // drawing the field again mid-composition would end it.
      this.#validate(session, false, (event as InputEvent).isComposing ? null : this.#liveTypingDelay);
      // Typing lists the choices that hold what is typed.
      this.#filterChoices(session, field.textContent ?? "", true);
      // On a line, a growing field moves what follows, so the line's highlight is redrawn to fit.
      if (field.closest(".line-element, .sheet-head, .tag-line") !== null) {
        this.#paintHighlights();
      }
    });
    // A value waiting to go live waits for the composition too, as the field is not drawn again in it.
    field.addEventListener("compositionstart", () => {
      const live = this.#live;
      if (live !== undefined && live.target.key === session.target.key) {
        clearTimeout(live.timer);
        live.timer = undefined;
      }
    });
    field.addEventListener("compositionend", () => {
      if (!session.closed) {
        this.#validate(session);
      }
    });
    field.addEventListener("blur", (event) => {
      if (!session.closed) {
        // Focus moving out of the viewer drops an entry it cannot take; focus moving within it, or
        // leaving the window, keeps that entry open with its note.
        const to = event.relatedTarget as Node | null;
        const outside = to !== null && to !== this && !this.contains(to) && !this.#body.contains(to);
        this.#finishField(session, outside ? "blur" : "key");
      }
    });
    // Opening a field changes nothing, so its entry does not go live: a color's part is set only once
    // the field is open, and one opened again goes on with a value already going live.
    this.#validate(session, false, null);
    this.#paintHighlights();
    field.focus({ preventScroll: true });
    // A field opened afresh is selected whole, so typing replaces it; one opened again keeps the caret.
    if (caret === undefined) {
      this.#selectAll(field);
    } else {
      this.#placeCaret(field, caret);
    }
  }

  /** Puts `value` in `session`'s field, less the suffix shown beside it. */
  #showEntry(session: EditSession, value: string): void {
    const suffix = session.unit?.textContent ?? "";
    const written = writtenNumber(value.trim());
    session.field!.textContent = written !== undefined && written.suffix === suffix ? written.number : value;
    this.#markUnit(session);
  }

  /** Shows the suffix beside `session`'s field unless the entry has a suffix of its own. */
  #markUnit(session: EditSession): void {
    if (session.unit !== undefined) {
      session.unit.hidden = (writtenNumber(fieldText(session.field!).trim())?.suffix ?? "") !== "";
    }
  }

  /** Selects all `field` holds, so typing replaces it. */
  #selectAll(field: HTMLElement): void {
    const selection = this.#domSelection();
    try {
      selection?.selectAllChildren(field);
    } catch {
      // A selection the DOM cannot make leaves the caret where it is.
    }
  }

  /** What the value is called for a reader who cannot see it: its property's name, or its kind. */
  #labelOf(target: EditTarget): string {
    if (target.property !== undefined) {
      return target.property.name;
    }
    const index = this.#index!;
    const owner = index.tree.nodes[target.at]!.parent;
    const name = owner === undefined ? undefined : index.tree.nodes[owner]!.name;
    return name ?? (target.kind === "run" ? "Text" : "Value");
  }

  /** Why the field's entry cannot be taken, or nothing when it can. */
  #problemOf(target: EditTarget, value: string): string | undefined {
    switch (target.kind) {
      case "number":
        return numberProblem(target, value.trim());
      case "run":
        return runProblem(value);
      case "color":
        return isHexColor(value.trim()) ? undefined : "Not a hex color";
      default:
        return undefined;
    }
  }

  /**
   * Marks the editor's entry as invalid while the editor cannot take it, and says why under it: once
   * typing pauses, so a number half typed, as `-`, does not flash a message, or at once, `now`, as
   * when Enter is pressed on it. The entry goes live after `liveDelay`, or not at all when it is `null`.
   */
  #validate(session: EditSession, now = false, liveDelay: number | null = this.#liveTypingDelay): void {
    const input = session.field ?? session.input;
    if (input === undefined || session.target.kind === "case") {
      return;
    }
    this.#reportDraft(this.#draftOf(session) !== this.#currentOf(session.target));
    const problem = this.#problemOf(session.target, this.#draftOf(session) ?? "");
    // What the editor holds goes live: a number or a color as it is committed, trimmed.
    const draft = this.#draftOf(session) ?? "";
    const entry = session.target.kind === "number" || session.target.kind === "color" ? draft.trim() : draft;
    if (liveDelay !== null) {
      this.#goLive(session.target, entry, liveDelay);
    }
    input.classList.toggle("invalid", problem !== undefined);
    input.setAttribute("aria-invalid", String(problem !== undefined));
    clearTimeout(this.#problemTimer);
    if (problem === undefined) {
      this.#hideProblem();
      input.removeAttribute("aria-describedby");
      return;
    }
    input.setAttribute("aria-describedby", this.#problem.id);
    if (now || !this.#problem.hidden) {
      this.#showProblem(session, problem);
    } else {
      this.#problemTimer = setTimeout(() => this.#showProblem(session, problem), PROBLEM_DELAY);
    }
  }

  /** Shows why `session`'s entry is invalid, under its field, or under its popover. */
  #showProblem(session: EditSession, problem: string): void {
    if (session.closed) {
      return;
    }
    this.#problem.textContent = problem;
    this.#problem.hidden = false;
    // Beside its field or popover where the reading has room, so it covers nothing it would explain;
    // otherwise under it, as a card.
    const anchor = session.field ?? this.#popover;
    const frame = this.#frame.getBoundingClientRect();
    const target = anchor.getBoundingClientRect();
    const size = this.#problem.getBoundingClientRect();
    const x = target.right + PROBLEM_GAP;
    if (x + size.width <= this.getBoundingClientRect().right) {
      this.#problem.style.left = `${x - frame.left}px`;
      this.#problem.style.top = `${target.top + (target.height - size.height) / 2 - frame.top}px`;
    } else {
      this.#placeCard(session.field === undefined ? this.#popover : session.span, this.#problem);
    }
  }

  /** Fires `nx-draft` when whether the open editor holds a changed entry changes. */
  #reportDraft(changed: boolean): void {
    if (changed === this.#draftChanged) {
      return;
    }
    this.#draftChanged = changed;
    this.dispatchEvent(new CustomEvent<NxDraftDetail>(NX_DRAFT_EVENT, { detail: { changed }, bubbles: true, composed: true }));
  }

  #hideProblem(): void {
    clearTimeout(this.#problemTimer);
    this.#problem.hidden = true;
    this.#problem.textContent = "";
  }

  #onFieldKey(event: KeyboardEvent, session: EditSession): void {
    // A field's keys are its own, Ctrl+Z and Ctrl+Y included, not the reading's or the host's.
    event.stopPropagation();
    const field = session.field!;
    const target = session.target;
    // Ctrl+Space or Alt+Escape trades the field for its property's named values.
    if (isNamedKey(event)) {
      const key = this.#placeKeyOf(target);
      if (key !== undefined && this.#namedPlaces.has(key)) {
        event.preventDefault();
        this.#cancel(session, false);
        this.#openNamed(key);
      }
      return;
    }
    // The choices listed with the field: Alt+Down lists them and Alt+Up hides them; listed, the
    // arrows walk them, and otherwise a number's arrows step it.
    if ((event.key === "ArrowDown" || event.key === "ArrowUp") && (session.choices?.length ?? 0) > 0) {
      if (event.altKey) {
        event.preventDefault();
        this.#toggleChoices(session, event.key === "ArrowDown");
        return;
      }
      if (session.choicesOpen === true) {
        event.preventDefault();
        this.#stepChoice(session, event.key === "ArrowDown" ? 1 : -1);
        return;
      }
    }
    switch (event.key) {
      case "Enter":
        event.preventDefault();
        if (session.choicesOpen === true && session.choiceActive !== undefined) {
          this.#pickChoice(session, session.choiceActive);
          return;
        }
        // Shift+Enter breaks a string's line; in a field hinted for several lines, Enter does, and
        // Ctrl or Cmd+Enter commits.
        if (target.kind === "text" && (event.shiftKey || (target.hints?.multiline === true && !event.ctrlKey && !event.metaKey))) {
          this.#insertLineBreak(session);
          return;
        }
        this.#finishField(session, "key");
        return;
      case "Escape":
        event.preventDefault();
        // Escape hides the choices first, then cancels.
        if (session.choicesOpen === true) {
          this.#toggleChoices(session, false);
          return;
        }
        this.#cancel(session, true);
        return;
      case "Tab":
        event.preventDefault();
        if (this.#finishField(session, "key")) {
          this.#openNext(session.target.key, event.shiftKey ? -1 : 1);
        }
        return;
      case "ArrowUp":
      case "ArrowDown": {
        if (session.target.kind !== "number") {
          return;
        }
        event.preventDefault();
        const steps = (event.key === "ArrowUp" ? 1 : -1) * (event.shiftKey ? 10 : 1);
        const stepped = stepTarget(target, this.#draftOf(session) ?? "", steps);
        if (stepped !== undefined) {
          this.#showEntry(session, stepped);
          this.#validate(session, false, 0);
          this.#selectAll(field);
        }
        return;
      }
    }
  }

  /**
   * Commits the field's entry, or, when it cannot be taken, keeps the field open and marked; leaving
   * the field with such an entry drops it. Answers whether the field closed.
   */
  #finishField(session: EditSession, how: "key" | "blur"): boolean {
    const target = session.target;
    let value = this.#draftOf(session) ?? "";
    if (target.kind === "number" || session.colorPart !== undefined) {
      value = value.trim();
    }
    if (value === this.#currentOf(target) && target.detach !== true) {
      // The session ends before the value it began from is fired back, so a host that draws the
      // reading again as it handles that edit does not open the editor again.
      this.#endSession(session, how === "key");
      this.#revertLive(target.key);
      session.host!.replaceChildren(...session.restore!);
      return true;
    }
    if (this.#problemOf(target, value) !== undefined) {
      if (how === "blur") {
        this.#cancel(session, false);
        return true;
      }
      this.#validate(session, true);
      return false;
    }
    this.#endSession(session, how === "key");
    if (value === this.#currentOf(target) && target.detach !== true) {
      session.host!.replaceChildren(...session.restore!);
    } else {
      this.#commitValue(target, value);
    }
    return true;
  }

  /**
   * Closes a popover the reader left for something else: a color holding an entry it can take
   * commits it, as leaving a field does; anything else is cancelled.
   */
  #closeElsewhere(session: EditSession): void {
    const value = session.target.kind === "color" ? (this.#draftOf(session) ?? "").trim() : undefined;
    if (value !== undefined && (value !== this.#currentOf(session.target) || session.target.detach === true) && this.#problemOf(session.target, value) === undefined) {
      this.#endSession(session, false);
      this.#commitValue(session.target, value);
      return;
    }
    this.#cancel(session, false);
  }

  /** Closes `session` without an edit, putting back what its value showed. */
  #cancel(session: EditSession, refocus: boolean): void {
    // Ended first, as in `#finishField`, so a host drawing again on the reverting edit leaves it closed.
    this.#endSession(session, refocus);
    this.#revertLive(session.target.key);
    session.host?.replaceChildren(...session.restore!);
  }

  /** Closes `session`: its popover goes, and with `refocus`, the reading takes the keys again. */
  #endSession(session: EditSession, refocus: boolean): void {
    session.closed = true;
    if (this.#session === session) {
      this.#session = undefined;
    }
    session.span.classList.remove("editing");
    this.#hideProblem();
    this.#reportDraft(false);
    // A field's popover lists its choices; a popover editor is the popover itself.
    this.#closePopover();
    this.#hideTools();
    this.#restTools();
    this.#settleAddingSoon();
    if (refocus) {
      this.#body.focus({ preventScroll: true });
    }
    this.#paintHighlights();
  }

  /** Forgets the open editor, as when the reading is drawn again. */
  #dropSession(): void {
    const session = this.#session;
    if (session !== undefined) {
      session.closed = true;
      this.#session = undefined;
    }
    this.#hideProblem();
    this.#reportDraft(false);
    this.#closePopover();
    this.#hideTools();
  }

  /** Hides the popover and drops its contents and its kind, so nothing of it stays on screen. */
  #closePopover(): void {
    if (this.#keptColor !== undefined) {
      return;
    }
    this.#popover.hidden = true;
    this.#popover.className = "popover";
    this.#popover.replaceChildren();
  }

  /** Sets `target` to `value`: fires `nx-edit` and shows the value, muted, until the host's tree. */
  #commitValue(target: EditTarget, value: string): void {
    const live = this.#live !== undefined && this.#live.target.key === target.key ? this.#live : undefined;
    if (live !== undefined) {
      // The change that went live ends here: committed, or, back where it began, taken back.
      if (value === live.from) {
        this.#revertLive(target.key);
        return;
      }
      this.#live = undefined;
      clearTimeout(live.timer);
      this.#pending.set(target.key, value);
      const span = this.#rendered.get(target.key);
      if (span !== undefined) {
        showValue(span, target, this.#writtenOf(target), value);
      }
      this.#fire(NX_EDIT_EVENT, { key: live.key, edit: editOf(live.target, value) });
      return;
    }
    if (value === this.#currentOf(target) && target.detach !== true) {
      return;
    }
    this.#pending.set(target.key, value);
    const span = this.#rendered.get(target.key);
    if (span !== undefined) {
      showValue(span, target, this.#writtenOf(target), value);
      this.#markAdded(target, span);
    }
    this.#fire(NX_EDIT_EVENT, { key: this.#editKeyOf(target), edit: editOf(target, value) });
  }

  /** The key an edit of `target` is aimed at: its node's, or, for a property it adds, its element's. */
  #editKeyOf(target: EditTarget): string {
    return target.adding === true && target.property !== undefined ? target.property.element : target.key;
  }

  /** An unwritten property just set reads as written, where it stands, until the host's tree. */
  #markAdded(target: EditTarget, span: HTMLElement): void {
    if (target.adding !== true) {
      return;
    }
    const row = span.closest(".dimmed-row");
    row?.classList.replace("dimmed-row", "added-row");
  }

  /**
   * Opens the editor of the editable value after or before the one with `key`, in reading order,
   * selecting its property. A boolean, which has no editor, is passed over.
   */
  #openNext(key: string, direction: 1 | -1): void {
    const values: HTMLElement[] = [];
    for (const value of this.#body.querySelectorAll<HTMLElement>(".editable-value")) {
      if (!values.some((other) => keyOf(other) === keyOf(value))) {
        values.push(value);
      }
    }
    const from = values.findIndex((value) => keyOf(value) === key);
    let at = from + direction;
    while (at >= 0 && at < values.length && this.#targets.get(keyOf(values[at]!)!)?.kind === "boolean") {
      at += direction;
    }
    const next = from < 0 ? undefined : values[at];
    if (next === undefined) {
      return;
    }
    this.#openEditor(keyOf(next)!);
  }

  /**
   * Opens the selected unit's first editable value; or, with `open`, fires `nx-open` for a selected
   * value the reading cannot edit, as a row's expression, and with `source` for any row's value, as
   * its menu's Show in Source does. Answers whether either happened.
   */
  #openSelected(open: boolean, source = false): boolean {
    const unit = this.#selectedUnit();
    const selected = this.#selection === undefined ? undefined : this.#rendered.get(this.#selection);
    const first = source ? undefined : unit !== undefined ? this.#unitValues(unit)[0] : selected?.matches(".editable-value") === true ? selected : undefined;
    if (first !== undefined) {
      this.#openEditor(keyOf(first)!, undefined, undefined, false);
      return true;
    }
    const index = this.#index;
    const at = this.#selection === undefined ? undefined : index?.byKey.get(this.#selection);
    if (!open || index === undefined || at === undefined) {
      return false;
    }
    const node = index.tree.nodes[at]!;
    // A row opens its value; a unit that is not a value, as a group, opens nothing.
    const value =
      node.role === "attribute"
        ? (index.children[at] ?? []).find((child) => !["comment", "docComment"].includes(index.tree.nodes[child]!.role))
        : unit === undefined
          ? this.#valueAt(at)
          : undefined;
    if (value === undefined) {
      return false;
    }
    this.#fireOpen(value);
    return true;
  }

  /**
   * The value the node at `at` is part of: the nearest node, from it outwards, that is a whole value,
   * and not past an element or a name. Nothing when there is none, as for an element's name.
   */
  #valueAt(at: number): number | undefined {
    const index = this.#index!;
    for (let node: number | undefined = at; node !== undefined; node = index.tree.nodes[node]!.parent) {
      const role = index.tree.nodes[node]!.role;
      if (role === "element" || role === "attribute" || role === "declaration" || role === "sequence") {
        return undefined;
      }
      if (isWholeValue(index, node)) {
        return node;
      }
    }
    return undefined;
  }

  #fireOpen(at: number): void {
    const node = nodeOf(this.#index!, at);
    this.#fire(NX_OPEN_EVENT, { key: node.key, role: node.role, range: node.range });
  }

  /**
   * A double-click on an editable value opens its editor, as a click does; on a value the reading
   * cannot edit, it asks the host to open it in the source.
   */
  #onDoubleClick(event: MouseEvent): void {
    if (!this.#editable) {
      return;
    }
    const target = event.target as Element;
    if (this.#session?.field?.contains(target) === true || target.closest?.(".fold") != null) {
      return;
    }
    const opens = target.closest?.(".dimmed-row[data-opens]") as HTMLElement | null | undefined;
    if (opens !== null && opens !== undefined && this.#body.contains(opens)) {
      this.#openMoreInSource(opens);
      return;
    }
    if (target.closest?.(".more") != null) {
      if (target.closest?.(".editable-value") == null) {
        return;
      }
    }
    const value = target.closest?.(".editable-value") as HTMLElement | null | undefined;
    if (value !== null && value !== undefined && this.#body.contains(value)) {
      const key = keyOf(value)!;
      // A boolean toggled on the double-click's second click; an editor open is already open.
      if (this.#targets.get(key)?.kind === "boolean" || this.#session?.target.key === key) {
        return;
      }
      this.#openEditor(key);
      return;
    }
    const node = target.closest?.("[data-key]") as HTMLElement | null | undefined;
    const at = node === null || node === undefined || !this.#body.contains(node) ? undefined : this.#index?.byKey.get(keyOf(node)!);
    const whole = at === undefined ? undefined : this.#valueAt(at);
    if (whole !== undefined) {
      this.#fireOpen(whole);
    }
  }

  /**
   * Leaves out the selected row's property, when it has a default or is optional, and selects the
   * element it was on. Answers whether it did.
   */
  #removeSelected(): boolean {
    if (this.#removeItem(this.#selection)) {
      return true;
    }
    const index = this.#index;
    const key = this.#selection;
    const at = key === undefined ? undefined : index?.byKey.get(key);
    const row = key === undefined ? undefined : this.#rendered.get(key);
    if (!this.#editable || index === undefined || at === undefined || row?.matches(".sheet-row, .line-property") !== true || this.#removed.has(key!)) {
      return false;
    }
    if (!isRemovable(index, at)) {
      return false;
    }
    this.#removed.add(key!);
    row.classList.add("pending");
    this.#fire(NX_EDIT_EVENT, { key: key!, edit: { kind: "remove" } });
    const element = index.tree.nodes[at]!.parent;
    this.#select(element === undefined ? undefined : index.tree.nodes[element]!.key, true);
    return true;
  }

  // ---- Moving and deleting items ------------------------------------------------------------

  /**
   * The item with `key`, as the tree shown has it, where it is now and how many items its list holds
   * now: past the moves and deletes fired and not yet seen in a tree from the host. Nothing for a
   * node that is no item, one of another list while those are pending, or the one item left of a
   * sequence.
   */
  #itemAction(key: string | undefined): { list: ItemList; position: number; count: number } | undefined {
    const index = this.#index;
    const at = key === undefined ? undefined : index?.byKey.get(key);
    if (!this.#editable || index === undefined || at === undefined) {
      return undefined;
    }
    const list = itemListOf(index, at);
    if (list === undefined) {
      return undefined;
    }
    const following = this.#following;
    if (following === undefined) {
      return { list, position: list.position, count: list.items.length };
    }
    // A sequence left with one item reads as that item, no longer an item of a list.
    if (following.list !== list.key || (following.sequence && following.map.count < 2)) {
      return undefined;
    }
    const position = key === following.anchor ? following.position : following.map.positionOf(list.position);
    return position === undefined ? undefined : { list, position, count: following.map.count };
  }

  /** Notes a move or a delete about to fire, so the host's newer tree is read with it. */
  #follow(
    action: { list: ItemList; position: number; count: number },
    key: string,
    step: (map: ItemMap) => void,
    position: number | undefined,
    said: string
  ): void {
    let following = this.#following;
    if (following === undefined) {
      const { list } = action;
      following = {
        list: list.key,
        sequence: list.sequence,
        holder: list.holder,
        text: this.#text,
        map: new ItemMap(list.items.length),
        anchor: key,
        position: action.position,
        said
      };
      this.#following = following;
    }
    step(following.map);
    following.anchor = key;
    following.position = position;
    following.said = said;
  }

  /**
   * Moves the item with `key` to the position `to` in its list, and answers whether it fired a move:
   * not to where it is, nor past the list's ends.
   */
  #moveItem(key: string, to: number): boolean {
    const action = this.#itemAction(key);
    if (action === undefined || action.count < 2 || to < 0 || to >= action.count || to === action.position) {
      return false;
    }
    const { list, position, count } = action;
    this.#follow(action, key, (map) => map.move(position, to), to, `Moved to ${to + 1} of ${count}`);
    this.#fire(NX_EDIT_EVENT, { key: `${list.key}[${position}]`, edit: { kind: "move", to } });
    return true;
  }

  /**
   * Deletes the item with `key`, unless it is the only item of a list whose type needs one, and
   * answers whether it did. The item the host's newer tree puts in its place is selected then.
   */
  #removeItem(key: string | undefined): boolean {
    const action = this.#itemAction(key);
    const index = this.#index;
    if (action === undefined || index === undefined || (action.count === 1 && needsOne(index, action.list))) {
      return false;
    }
    const { list, position, count } = action;
    const first = this.#following === undefined;
    const next = position < count - 1 ? position : position > 0 ? position - 1 : undefined;
    this.#follow(action, key!, (map) => map.delete(position), next, "Deleted");
    if (first) {
      // Shown muted until the newer tree comes, as a removed row is.
      this.#removed.add(key!);
      this.#rendered.get(key!)?.classList.add("pending");
    }
    this.#fire(NX_EDIT_EVENT, { key: `${list.key}[${position}]`, edit: { kind: "remove" } });
    return true;
  }

  /** Starts the drag `drag`, once its press has moved far enough; answers whether it could. */
  #startDrag(drag: Drag): boolean {
    const index = this.#index;
    if (index === undefined || this.#following !== undefined) {
      return false;
    }
    const items = drag.list.items.map((at) => this.#rendered.get(index.tree.nodes[at]!.key));
    const rows = items.map((item) => item?.closest<HTMLElement>(".sheet-item") ?? undefined);
    const parent = rows[0]?.parentElement;
    if (items.some((item) => item === undefined) || rows.some((row) => row === undefined || row.parentElement !== parent)) {
      return false;
    }
    drag.items = items as HTMLElement[];
    drag.rows = rows as HTMLElement[];
    // The comments directly above an item, with no blank line between, go with it: a drop before
    // the item lands above them. Above the first item of what an element holds, they are the
    // element's, drawn just before.
    drag.tops = drag.rows.map((row, position) => {
      let top = row;
      let line = index.tree.nodes[drag.list.items[position]!]!.range.start.line;
      for (;;) {
        const above = (top.previousElementSibling ??
          (top.parentElement?.matches(".sheet-held") === true ? top.parentElement.previousElementSibling : null)) as HTMLElement | null;
        const note = above?.querySelector<HTMLElement>(':scope > [data-role="comment"], :scope > [data-role="docComment"]');
        const comment = note === null || note === undefined ? undefined : index.byKey.get(note.dataset["key"] ?? "");
        const range = comment === undefined ? undefined : index.tree.nodes[comment]!.range;
        if (above === null || drag.rows.includes(above) || range === undefined || range.end.line !== line - 1) {
          return top;
        }
        top = above;
        line = range.start.line;
      }
    });
    drag.started = true;
    try {
      drag.handle.setPointerCapture?.(drag.pointer);
    } catch {
      // A pointer the DOM no longer knows ends with its next event.
    }
    this.#closeCard();
    this.#hideTools();
    this.#setHoveredUnit(undefined);
    this.#body.classList.add("dragging");
    const item = drag.items[drag.list.position]!;
    item.classList.add("drag-source");
    // A copy of one line, its icon and its name and title, follows the pointer.
    const ghost = this.ownerDocument.createElement("div");
    ghost.className = "drag-ghost";
    ghost.setAttribute("aria-hidden", "true");
    const line = item.matches(".sheet") ? item.querySelector(":scope > .sheet-head") : item;
    const icon = line?.querySelector(":scope > .element-icon");
    if (icon !== null && icon !== undefined) {
      ghost.append(icon.cloneNode(true));
    }
    const words = this.ownerDocument.createElement("span");
    words.textContent = this.#itemTitle(drag.list.items[drag.list.position]!);
    ghost.append(words);
    this.#frame.append(ghost);
    drag.ghost = ghost;
    const marker = this.ownerDocument.createElement("div");
    marker.className = "drop-line";
    marker.hidden = true;
    marker.setAttribute("aria-hidden", "true");
    this.#body.append(marker);
    drag.line = marker;
    return true;
  }

  /** What a dragged item's copy says: its name, and its title's value when its visualizer names one. */
  #itemTitle(at: number): string {
    const index = this.#index!;
    const node = index.tree.nodes[at]!;
    const title = node.declaration === undefined ? undefined : index.tree.declarations[node.declaration]?.visualizer?.title;
    const attribute = (index.children[at] ?? []).find((child) => index.tree.nodes[child]!.role === "attribute" && index.tree.nodes[child]!.name === title);
    const value = attribute === undefined ? undefined : (index.children[attribute] ?? []).map((child) => index.tree.nodes[child]!)[0];
    const written = value?.role === "literal" ? (value.value ?? "") : "";
    const shown = written.startsWith('"') && written.length >= 2 ? written.slice(1, -1) : "";
    const name = elementName(index.tree, node) ?? "";
    return shown === "" ? name : `${name}  ${shown}`;
  }

  /**
   * Follows the pointer in a drag: the copy goes with it, and the line marks the gap nearest it
   * between the items of the list, when it is over the list and the gap would move the item.
   */
  #dragTo(drag: Drag): void {
    const frame = this.#frame.getBoundingClientRect();
    if (drag.ghost !== undefined) {
      drag.ghost.style.left = `${drag.clientX - frame.left + 12}px`;
      drag.ghost.style.top = `${drag.clientY - frame.top + 10}px`;
    }
    const bottoms = drag.rows.map((row) => row.getBoundingClientRect().bottom);
    const tops = drag.tops.map((row) => row.getBoundingClientRect().top);
    const body = this.#body.getBoundingClientRect();
    const first = tops[0]!;
    const last = bottoms[bottoms.length - 1]!;
    const over =
      drag.clientX >= body.left && drag.clientX <= body.right && drag.clientY >= first - DRAG_REACH && drag.clientY <= last + DRAG_REACH;
    let gap: number | undefined;
    let gapY = 0;
    if (over) {
      let nearest = Infinity;
      for (let at = 0; at <= bottoms.length; at++) {
        const y = at === 0 ? first : at === bottoms.length ? last : (bottoms[at - 1]! + tops[at]!) / 2;
        if (Math.abs(drag.clientY - y) < nearest) {
          nearest = Math.abs(drag.clientY - y);
          gap = at;
          gapY = y;
        }
      }
      // The two gaps beside the item leave it where it is.
      if (gap === drag.list.position || gap === drag.list.position + 1) {
        gap = undefined;
      }
    }
    drag.gap = gap;
    const marker = drag.line;
    if (marker !== undefined) {
      marker.hidden = gap === undefined;
      if (gap !== undefined) {
        const beside = drag.items[Math.min(gap, drag.items.length - 1)]!;
        const left = (beside.getClientRects()[0]?.left ?? body.left) - body.left + this.#body.scrollLeft;
        marker.style.left = `${left}px`;
        marker.style.top = `${gapY - body.top + this.#body.scrollTop - 1}px`;
        marker.style.width = `${Math.max(0, body.width - 8 - left)}px`;
      }
    }
    // Near the top or the bottom of what scrolls the reading, it scrolls, faster nearer the edge.
    const port = this.#scrollPort();
    const edge = Math.min(DRAG_EDGE, port.height / 4);
    const near = (y: number): { top: boolean; bottom: boolean } => ({
      top: y < port.top + edge,
      bottom: y > port.top + port.height - edge
    });
    const began = near(drag.y);
    const now = near(drag.clientY);
    drag.edges ??= { top: !began.top, bottom: !began.bottom };
    drag.edges.top ||= !now.top;
    drag.edges.bottom ||= !now.bottom;
    const above = drag.edges.top ? port.top + edge - drag.clientY : 0;
    const below = drag.edges.bottom ? drag.clientY - (port.top + port.height - edge) : 0;
    drag.speed =
      above > 0 ? -Math.ceil(Math.min(1, above / edge) * DRAG_SPEED) : below > 0 ? Math.ceil(Math.min(1, below / edge) * DRAG_SPEED) : 0;
    if (drag.speed !== 0 && drag.frame === undefined && typeof requestAnimationFrame !== "undefined") {
      drag.frame = requestAnimationFrame(() => {
        drag.frame = undefined;
        if (this.#drag === drag && drag.started && !drag.cancelled && drag.speed !== 0) {
          this.#scrollPort().element.scrollBy({ top: drag.speed, behavior: "instant" as ScrollBehavior });
          this.#dragTo(drag);
        }
      });
    }
  }

  /** Takes away what a drag drew, and lets the pointer go. */
  #clearDrag(drag: Drag): void {
    if (drag.frame !== undefined && typeof cancelAnimationFrame !== "undefined") {
      cancelAnimationFrame(drag.frame);
    }
    drag.frame = undefined;
    drag.ghost?.remove();
    drag.line?.remove();
    drag.items[drag.list.position]?.classList.remove("drag-source");
    this.#body.classList.remove("dragging");
    try {
      drag.handle.releasePointerCapture?.(drag.pointer);
    } catch {
      // Already let go.
    }
  }

  /**
   * Ends a drag under way with nothing moved, as Escape does; the pointer letting go later is still
   * the drag's, so its click selects nothing.
   */
  #cancelDrag(): void {
    const drag = this.#drag;
    if (drag === undefined) {
      return;
    }
    if (!drag.started) {
      this.#drag = undefined;
      return;
    }
    if (!drag.cancelled) {
      drag.cancelled = true;
      this.#clearDrag(drag);
    }
  }

  // ---- Popovers ---------------------------------------------------------------------------

  /** The union's cases with no properties, to choose from, the current one marked, `filter` typed. */
  #openCases(target: EditTarget, span: HTMLElement, filter: string, caret?: Caret): void {
    const document = this.ownerDocument;
    const input = document.createElement("input");
    input.className = "popover-filter";
    input.placeholder = "Filter";
    input.value = filter;
    input.spellcheck = false;
    input.setAttribute("role", "combobox");
    input.setAttribute("aria-label", `${this.#labelOf(target)}: filter cases`);
    input.setAttribute("aria-expanded", "true");
    input.setAttribute("aria-controls", "nx-viewer-options");
    const list = document.createElement("div");
    list.className = "options";
    list.id = "nx-viewer-options";
    list.setAttribute("role", "listbox");
    const current = this.#currentOf(target);
    const options = caseOptions(document, target.cases ?? [], current, target.caseDescriptions);
    options.forEach((option, position) => (option.id = `nx-viewer-option-${position}`));
    list.append(...options);
    // A few cases list without a filter in sight; it still takes what is typed, and shows it.
    this.#popover.className = options.length <= MOST_CASES_WITHOUT_FILTER ? "popover cases short" : "popover cases";
    this.#popover.replaceChildren(input, list);
    this.#popover.hidden = false;
    span.classList.add("editing");
    const session: EditSession = { target, span, input, options, active: undefined, closed: false };
    this.#session = session;
    input.addEventListener("input", () => this.#filterCases(session));
    this.#filterCases(session, options.find((option) => option.dataset["name"] === current));
    input.focus({ preventScroll: true });
    if (caret !== undefined) {
      input.setSelectionRange(caret.start, caret.end);
    }
  }

  /** Shows the cases whose names hold what the filter holds, and keeps one of them active. */
  #filterCases(session: EditSession, prefer?: HTMLElement): void {
    const query = (session.input?.value ?? "").trim().toLowerCase();
    for (const option of session.options ?? []) {
      option.hidden = query !== "" && !option.dataset["name"]!.toLowerCase().includes(query);
    }
    const shown = (session.options ?? []).filter((option) => !option.hidden);
    const keep = prefer ?? session.active;
    // Placed before an option is brought into view, which then scrolls the list alone.
    this.#placeCard(session.span, this.#popover);
    this.#setActive(session, keep !== undefined && shown.includes(keep) ? keep : shown[0]);
  }

  #setActive(session: EditSession, option: HTMLElement | undefined): void {
    session.active = option;
    for (const candidate of session.options ?? []) {
      candidate.classList.toggle("active", candidate === option);
    }
    if (option === undefined) {
      session.input?.removeAttribute("aria-activedescendant");
    } else {
      session.input?.setAttribute("aria-activedescendant", option.id);
      // Only the list scrolls: `scrollIntoView` would scroll the reading too, and the page.
      const list = option.parentElement;
      if (list !== null) {
        const shown = option.getBoundingClientRect();
        const port = list.getBoundingClientRect();
        if (shown.top < port.top) {
          list.scrollTop -= port.top - shown.top;
        } else if (shown.bottom > port.bottom) {
          list.scrollTop += shown.bottom - port.bottom;
        }
      }
    }
  }

  /** A hex field and the browser's color picker, for a string its visualizer formats as a color. */
  #openColor(target: EditTarget, span: HTMLElement, text: string, caret?: Caret): void {
    const document = this.ownerDocument;
    // Reopened on a reading drawn again, the popover keeps its fields, and the browser its picker.
    const kept = this.#keptColor?.key === target.key ? this.#keptColor : undefined;
    this.#keptColor = undefined;
    kept?.listening.abort();
    // The page's own, as its elements take only its signals.
    const listening = new (document.defaultView?.AbortController ?? AbortController)();
    const { signal } = listening;
    let input: HTMLInputElement;
    let picker: HTMLInputElement;
    if (kept !== undefined) {
      ({ input, picker } = kept);
      // Its choices are listed again, for the value as the new tree reads it.
      this.#popover.querySelector(".choices-list")?.remove();
      this.#popover.classList.remove("with-choices");
    } else {
      input = document.createElement("input");
      input.className = "popover-hex";
      input.value = text;
      input.spellcheck = false;
      input.setAttribute("aria-label", `${this.#labelOf(target)}: hex color`);
      picker = document.createElement("input");
      picker.type = "color";
      picker.className = "popover-picker";
      picker.value = pickerColor(text, span.querySelector(".swatch") ?? undefined);
      picker.setAttribute("aria-label", `${this.#labelOf(target)}: pick a color`);
      this.#popover.className = "popover colors";
      // The swatch leads, as a design tool's color row does, then the hex it shows.
      this.#popover.replaceChildren(picker, input);
    }
    this.#popover.querySelector(".popover-opacity")?.remove();
    this.#popover.hidden = false;
    span.classList.add("editing");
    const session: EditSession = { target, span, input, picker, listening, closed: false };
    if (target.colorLiteral === true) {
      const alpha = document.createElement("input");
      alpha.className = "popover-alpha";
      alpha.type = "number";
      // Opacity reads as a whole percent, as design tools show it, not as the raw fraction of 255.
      alpha.min = "0";
      alpha.max = "100";
      alpha.step = "1";
      alpha.setAttribute("aria-label", `${this.#labelOf(target)}: opacity, percent`);
      const hex = preserveHexAlpha("#000000", text);
      alpha.value = String(Math.round((hex.length === 9 ? parseInt(hex.slice(7), 16) / 255 : 1) * 100));
      // The hex field shows the color alone, as design tools do; its opacity is the field beside it.
      if (isHexColor(input.value.trim())) {
        const written = input.value;
        input.value = preserveHexAlpha(expandHex(input.value.trim()), "#000000");
        alpha.dataset["written"] = written;
        alpha.dataset["color"] = input.value;
        alpha.dataset["percent"] = alpha.value;
      }
      // The field and its unit read as one box, the unit quiet inside it at the end.
      const unit = document.createElement("span");
      unit.className = "popover-alpha-unit";
      unit.textContent = "%";
      const opacity = document.createElement("label");
      opacity.className = "popover-opacity";
      opacity.append(alpha, unit);
      this.#popover.append(opacity);
      alpha.addEventListener("change", () => {
        const value = Number(alpha.value);
        if (!Number.isFinite(value) || value < 0 || value > 100 || alpha.value.trim() === "") return;
        this.#choose(session, withOpacity(input.value.trim(), value));
      }, { signal });
    }
    this.#session = session;
    input.addEventListener(
      "input",
      () => {
        this.#validate(session);
        this.#filterChoices(session, input.value, true);
      },
      { signal }
    );
    picker.addEventListener(
      "input",
      () => {
        input.value = preserveHexAlpha(picker.value, input.value);
        this.#validate(session, false, 0);
      },
      { signal }
    );
    picker.addEventListener("change", () => {
      input.value = preserveHexAlpha(picker.value, input.value);
      this.#choose(session, this.#draftOf(session) ?? input.value);
    }, { signal });
    this.#validate(session);
    this.#placeCard(span, this.#popover);
    if (kept !== undefined) {
      return;
    }
    input.focus({ preventScroll: true });
    if (caret === undefined) {
      input.select();
    } else {
      input.setSelectionRange(caret.start, caret.end);
    }
  }

  #onPopoverKey(event: KeyboardEvent): void {
    // The popover's keys are its own, not the reading's or the host's.
    event.stopPropagation();
    const session = this.#session;
    if (session === undefined || session.field !== undefined) {
      return;
    }
    if (event.key === "Escape") {
      event.preventDefault();
      this.#cancel(session, true);
      return;
    }
    if (session.options !== undefined) {
      const shown = session.options.filter((option) => !option.hidden);
      const at = session.active === undefined ? -1 : shown.indexOf(session.active);
      const steps: Record<string, number> = { ArrowDown: 1, ArrowUp: -1 };
      if (steps[event.key] !== undefined) {
        event.preventDefault();
        const next = shown[Math.max(0, Math.min(shown.length - 1, at + steps[event.key]!))];
        this.#setActive(session, next);
      } else if (event.key === "Enter" || event.key === "Tab") {
        event.preventDefault();
        if (session.active !== undefined) {
          this.#choose(session, session.active.dataset["name"]!);
        }
        if (event.key === "Tab") {
          this.#openNext(session.target.key, event.shiftKey ? -1 : 1);
        }
      }
      return;
    }
    const target = session.target;
    // A color's choices are listed over its field, and the arrows walk them.
    if ((event.key === "ArrowDown" || event.key === "ArrowUp") && (session.choices?.length ?? 0) > 0) {
      event.preventDefault();
      this.#stepChoice(session, event.key === "ArrowDown" ? 1 : -1);
      return;
    }
    if (event.key === "Enter" || event.key === "Tab") {
      event.preventDefault();
      if (event.key === "Enter" && session.choiceActive !== undefined) {
        this.#pickChoice(session, session.choiceActive);
        return;
      }
      const raw = this.#draftOf(session) ?? "";
      const value = raw.trim();
      // A popover left as it was leaves the value as it is.
      if (value === this.#currentOf(target) && target.detach !== true) {
        this.#cancel(session, true);
      } else if (this.#problemOf(target, value) !== undefined) {
        this.#validate(session, true);
        return;
      } else {
        this.#choose(session, value);
      }
      if (event.key === "Tab") {
        this.#openNext(target.key, event.shiftKey ? -1 : 1);
      }
    }
  }

  /** Closes a popover with `value` chosen. */
  #choose(session: EditSession, value: string): void {
    this.#endSession(session, true);
    this.#commitValue(session.target, value);
  }

  // ---- Choices ------------------------------------------------------------------------------

  /**
   * Lists the choices `session`'s value offers, when its hints give any it takes: under a field, once
   * the reader asks for them or types, and over a color's field at once. The default's row leads
   * them when the property has a default, and the value's own row is marked.
   */
  #listChoices(session: EditSession): void {
    const target = session.target;
    if (target.kind !== "number" && target.kind !== "text" && target.kind !== "color") {
      return;
    }
    const choices = choicesOf(target.hints, target.kind, target.units, writtenNumber(this.#currentOf(target))?.suffix || target.usual);
    if (choices.length === 0) {
      return;
    }
    const document = this.ownerDocument;
    // A property not written reads as its default until the reader sets it.
    const current = target.adding === true && !this.#pending.has(target.key) ? undefined : this.#currentOf(target);
    const rows = choiceRows(document, target, choices, current, this.#defaultOf(target));
    rows.forEach((row, position) => (row.id = `nx-viewer-choice-${position}`));
    const list = document.createElement("div");
    list.className = choices.some((choice) => choice.label !== undefined) ? "options choices-list labeled" : "options choices-list";
    list.id = "nx-viewer-choices";
    list.setAttribute("role", "listbox");
    list.setAttribute("aria-label", `${this.#labelOf(target)}: choices`);
    list.append(...rows);
    if (rows[0]?.dataset["default"] === "true") {
      const rule = document.createElement("div");
      rule.className = "choices-rule";
      rule.setAttribute("role", "none");
      rule.setAttribute("aria-hidden", "true");
      rows[0].after(rule);
    }
    session.choices = rows;
    session.choiceList = list;
    const input = session.field ?? session.input;
    input?.setAttribute("aria-haspopup", "listbox");
    if (session.field !== undefined) {
      // A field with choices is a combobox; it names the list only while the list is drawn.
      session.field.setAttribute("role", "combobox");
      session.field.setAttribute("aria-autocomplete", "list");
      session.field.setAttribute("aria-expanded", "false");
      return;
    }
    input?.setAttribute("aria-controls", list.id);
    // A color's popover is open already: its choices lead it.
    this.#popover.prepend(list);
    this.#popover.classList.add("with-choices");
    session.choicesOpen = true;
    this.#placeCard(session.span, this.#popover);
  }

  /**
   * The default of `target`'s property as its choices list reads it, the literal its editor holds or
   * the default as written; nothing for a property with no default, or a value of no property.
   */
  #defaultOf(target: EditTarget): string | undefined {
    const index = this.#index;
    const property = target.property;
    const at = property === undefined ? undefined : index?.byKey.get(property.element);
    const element = at === undefined ? undefined : index!.tree.nodes[at];
    const declared = element === undefined ? undefined : elementProperties(index!.tree, element)?.find((candidate) => candidate.name === property!.name);
    const written = declared?.default?.trim();
    if (written === undefined || (target.kind !== "number" && target.kind !== "text" && target.kind !== "color")) {
      return undefined;
    }
    const literal = defaultValue(written, { kind: target.kind });
    return literal !== "" || written === '""' ? literal : written;
  }

  /** Lists `session`'s choices under its field, all of them, or hides them. */
  #toggleChoices(session: EditSession, open: boolean): void {
    if (open) {
      for (const row of session.choices ?? []) {
        row.hidden = false;
      }
      session.choiceList?.querySelector<HTMLElement>(".choices-rule")?.removeAttribute("hidden");
    }
    this.#setChoicesOpen(session, open);
  }

  #setChoicesOpen(session: EditSession, open: boolean): void {
    const list = session.choiceList;
    if (session.field === undefined || list === undefined) {
      return;
    }
    session.choicesOpen = open;
    session.field.setAttribute("aria-expanded", String(open));
    if (open) {
      session.field.setAttribute("aria-controls", list.id);
    } else {
      session.field.removeAttribute("aria-controls");
    }
    this.#tools.classList.toggle("open", open);
    if (!open) {
      this.#setChoiceActive(session, undefined);
      this.#closePopover();
      return;
    }
    if (this.#popover.hidden || !this.#popover.contains(list)) {
      this.#popover.className = "popover choices";
      this.#popover.replaceChildren(list);
      this.#popover.hidden = false;
    }
    this.#placeCard(session.span, this.#popover);
    if (session.choiceActive === undefined) {
      // The value's own row is in view.
      const marked = session.choices?.find((row) => row.classList.contains("current") && !row.hidden);
      if (marked !== undefined) {
        this.#scrollToChoice(marked);
      }
    }
  }

  /**
   * Shows the choices whose label or value holds `typed`; a field's list opens with `open`, as the
   * reader types, and closes when none match.
   */
  #filterChoices(session: EditSession, typed: string, open: boolean): void {
    const rows = session.choices;
    if (rows === undefined) {
      return;
    }
    for (const row of rows) {
      row.hidden = !choiceMatches(row, typed);
    }
    const rule = session.choiceList?.querySelector<HTMLElement>(".choices-rule");
    rule?.toggleAttribute("hidden", rows[0]?.hidden !== false || rows.slice(1).every((row) => row.hidden));
    if (session.choiceActive?.hidden === true) {
      this.#setChoiceActive(session, undefined);
    }
    const none = rows.every((row) => row.hidden);
    if (session.field === undefined) {
      session.choiceList?.toggleAttribute("hidden", none);
      this.#placeCard(session.span, this.#popover);
      return;
    }
    if (none) {
      this.#setChoicesOpen(session, false);
    } else if (open || session.choicesOpen === true) {
      this.#setChoicesOpen(session, true);
    }
  }

  /**
   * Moves the active choice one up or down among those shown, from the current value's row when none
   * is active yet, as a select list does; past either end, none is active.
   */
  #stepChoice(session: EditSession, direction: 1 | -1): void {
    const shown = (session.choices ?? []).filter((row) => !row.hidden);
    if (shown.length === 0) {
      return;
    }
    const from = session.choiceActive ?? shown.find((row) => row.classList.contains("current"));
    const at = from === undefined ? -1 : shown.indexOf(from);
    const next = at < 0 ? (direction === 1 ? 0 : shown.length - 1) : at + direction;
    this.#setChoiceActive(session, next < 0 || next >= shown.length ? undefined : shown[next]);
  }

  #setChoiceActive(session: EditSession, row: HTMLElement | undefined): void {
    session.choiceActive = row;
    for (const candidate of session.choices ?? []) {
      candidate.classList.toggle("active", candidate === row);
    }
    const input = session.field ?? session.input;
    if (row === undefined) {
      input?.removeAttribute("aria-activedescendant");
    } else {
      input?.setAttribute("aria-activedescendant", row.id);
      this.#scrollToChoice(row);
    }
  }

  /** Scrolls `row`'s list, and nothing else, so the row is in view. */
  #scrollToChoice(row: HTMLElement): void {
    const list = row.parentElement;
    if (list === null) {
      return;
    }
    const shown = row.getBoundingClientRect();
    const port = list.getBoundingClientRect();
    if (shown.top < port.top) {
      list.scrollTop -= port.top - shown.top;
    } else if (shown.bottom > port.bottom) {
      list.scrollTop += shown.bottom - port.bottom;
    }
  }

  /**
   * Closes `session` with the choice `row` picked: its value written as a literal, or, for the
   * default's row, the property reset as the row menu's Reset does. On a property not written, the
   * default's row adds nothing.
   */
  #pickChoice(session: EditSession, row: HTMLElement): void {
    const target = session.target;
    const value = row.dataset["value"]!;
    // A choice the field would refuse stays in it, with the note, as a typed entry does.
    if (row.dataset["default"] !== "true" && this.#problemOf(target, value) !== undefined) {
      if (session.field !== undefined) {
        this.#setChoicesOpen(session, false);
        this.#showEntry(session, value);
        this.#selectAll(session.field);
      } else if (session.input !== undefined) {
        session.input.value = value;
      }
      this.#validate(session, true);
      return;
    }
    this.#endSession(session, true);
    session.host?.replaceChildren(...session.restore!);
    if (row.dataset["default"] === "true") {
      this.#resetValue(target);
      return;
    }
    this.#commitValue(target, value);
  }

  /** Leaves out `target`'s attribute, so its property reads its default, as Reset does. */
  #resetValue(target: EditTarget): void {
    const index = this.#index;
    const attribute = index?.tree.nodes[target.at]?.parent;
    if (target.adding === true || index === undefined || attribute === undefined || removalOf(index, attribute) !== "reset") {
      return;
    }
    const key = index.tree.nodes[attribute]!.key;
    if (this.#removed.has(key)) {
      return;
    }
    this.#removed.add(key);
    (this.#rendered.get(key) ?? this.#rendered.get(target.key))?.classList.add("pending");
    this.#fire(NX_EDIT_EVENT, { key, edit: { kind: "remove" } });
  }

  // ---- A value's tools ------------------------------------------------------------------------

  /**
   * Draws the tools past the value `span` draws for `target`: a chevron past a case, past a selected
   * property's value with choices, or past an open field with choices. Nothing for a value with none.
   */
  #showTools(span: HTMLElement, target: EditTarget): void {
    const session = this.#session?.target.key === target.key ? this.#session : undefined;
    const isCase = target.kind === "case";
    // The chevron says a list is there: past a case, past an open field with choices, and past a
    // selected property's value with choices.
    const chevron =
      isCase || (session === undefined ? this.#hasChoices(target) : session.field !== undefined && (session.choices?.length ?? 0) > 0);
    if (!chevron) {
      this.#hideTools();
      return;
    }
    this.#tools.classList.toggle("with-choices", chevron);
    // A case's popover open is its list open.
    this.#tools.classList.toggle("open", session?.choicesOpen === true || (isCase && session !== undefined));
    this.#tools.querySelector<HTMLElement>(".choices-toggle")!.title = isCase ? "Cases" : CHOICES_TITLE;
    // With more of the line after it, even just its closing `/>`, the tools take room in the line, as
    // a field does as it grows, rather than cover what follows.
    // Where taking room would wrap a line that just fits, moving all that reads below it, they cover
    // the gap instead, as in a sheet's row.
    const wasInLine = this.#tools.isConnected && this.#tools.classList.contains("in-line");
    this.#tools.remove();
    let inLine = this.#followedOnItsLine(span);
    const line = inLine ? span.closest<HTMLElement>(".line-element, .sheet-head, .tag-line, .sheet-value") : null;
    const height = line?.getBoundingClientRect().height ?? 0;
    this.#tools.classList.toggle("in-line", inLine);
    this.#tools.dataset["toolsFor"] = target.key;
    span.after(this.#tools);
    if (line !== null && line.getBoundingClientRect().height > height + 1) {
      inLine = false;
      this.#tools.classList.remove("in-line");
    }
    this.#fitRowMark();
    if (inLine || wasInLine) {
      // The line grew or shrank, so its highlight is redrawn to fit it.
      queueMicrotask(() => this.#paintHighlights());
    }
  }

  /**
   * Moves a value's named-values button, or an inline property's menu, past the tools drawn over the
   * gap after the value, where they would cover it, and every other one back to just past its value.
   */
  #fitRowMark(): void {
    for (const mark of this.#body.querySelectorAll<HTMLElement>(".row-anchor > .named-values, .property-menu")) {
      mark.style.transform = "";
    }
    if (!this.#tools.isConnected || this.#tools.classList.contains("in-line")) {
      return;
    }
    // An inline property's menu follows the property; a row's is at the row's end, clear of the tools.
    const after = this.#tools.closest(".line-property")?.nextElementSibling;
    const anchor = after?.matches(".property-menu") === true
      ? (after as HTMLElement)
      : this.#tools.closest(".sheet-row")?.querySelector<HTMLElement>(":scope > :is(.sheet-value, .sheet-below) > .row-anchor > .named-values");
    if (anchor === null || anchor === undefined) {
      return;
    }
    const tools = this.#tools.getBoundingClientRect();
    const at = anchor.getBoundingClientRect();
    // Moved by a transform, which takes no room, so the move wraps no line the tools left alone.
    if (tools.width > 0 && at.left < tools.right && Math.abs(at.top - tools.top) < tools.height) {
      anchor.style.transform = `translateX(${Math.ceil(tools.right - at.left)}px)`;
    }
  }

  /** The key of the property whose value has `key`, when it is one an element writes. */
  #propertyOf(key: string): string | undefined {
    const target = this.#targets.get(key);
    const index = this.#index;
    if (target === undefined || target.adding === true || index === undefined) {
      return undefined;
    }
    const parent = index.tree.nodes[target.at]!.parent;
    return parent !== undefined && index.tree.nodes[parent]!.role === "attribute" ? index.tree.nodes[parent]!.key : undefined;
  }

  /** Whether `target`'s value has tools to show: a case's or its choices' chevron. */
  #offersTools(target: EditTarget): boolean {
    return target.kind === "case" || this.#hasChoices(target);
  }

  /**
   * The selected value, or the value of the selected property or declaration, as it is drawn, when
   * it has tools to show.
   */
  #selectedToolsValue(): { span: HTMLElement; target: EditTarget } | undefined {
    const index = this.#index;
    const at = this.#selection === undefined ? undefined : index?.byKey.get(this.#selection);
    if (!this.#editable || index === undefined || at === undefined) {
      return undefined;
    }
    const found = (key: string): { span: HTMLElement; target: EditTarget } | undefined => {
      const target = this.#targets.get(key);
      const span = this.#rendered.get(key);
      return target !== undefined && span !== undefined && span.isConnected && this.#offersTools(target) ? { span, target } : undefined;
    };
    const own = found(index.tree.nodes[at]!.key);
    if (own !== undefined || index.tree.nodes[at]!.role === "element") {
      return own;
    }
    for (const child of index.children[at] ?? []) {
      const value = found(index.tree.nodes[child]!.key);
      if (value !== undefined) {
        return value;
      }
    }
    return undefined;
  }

  /**
   * Shows the tools where they rest with no editor open: past the selected property's value, or
   * nowhere. An editor open keeps the tools it has.
   */
  #restTools(): void {
    if (this.#session !== undefined || this.#scrub !== undefined) {
      return;
    }
    const selected = this.#selectedToolsValue();
    if (selected === undefined) {
      if (this.#tools.isConnected) {
        this.#hideTools();
      }
      return;
    }
    if (this.#tools.isConnected && this.#tools.dataset["toolsFor"] === selected.target.key) {
      return;
    }
    this.#showTools(selected.span, selected.target);
  }

  /** Whether `target` offers choices its editor lists. */
  #hasChoices(target: EditTarget): boolean {
    return (target.kind === "number" || target.kind === "text") && choicesOf(target.hints, target.kind, target.units, target.usual).length > 0;
  }

  /**
   * Whether more of its line follows the value `span` draws, within its one-line element: another
   * property or item, or the element's closing `/>`.
   */
  #followedOnItsLine(span: HTMLElement): boolean {
    for (let at: Element | null = span; at !== null && !at.matches(".line-element, .sheet-head, .sheet-value, .source"); at = at.parentElement) {
      for (let next = at.nextSibling; next !== null; next = next.nextSibling) {
        if (next.nodeType === 3) {
          const text = next.textContent ?? "";
          if (text.includes("\n")) {
            return false;
          }
          if (text.trim() !== "") {
            return true;
          }
        } else if (next.nodeType === 1 && !(next as Element).matches(".value-tools, .row-anchor, .property-menu, .case-description:empty")) {
          return true;
        }
      }
    }
    return false;
  }

  #hideTools(): void {
    const wasInLine = this.#tools.isConnected && this.#tools.classList.contains("in-line");
    this.#tools.remove();
    this.#tools.classList.remove("open", "in-line");
    if (wasInLine) {
      queueMicrotask(() => this.#paintHighlights());
    }
    delete this.#tools.dataset["toolsFor"];
    this.#fitRowMark();
  }

  #onToolsPointerDown(event: PointerEvent): void {
    event.stopPropagation();
    // The open field keeps the focus, and nothing is selected as text.
    event.preventDefault();
    const part = (event.target as Element).closest?.(".choices-toggle") as HTMLElement | null;
    const key = this.#tools.dataset["toolsFor"];
    const target = key === undefined ? undefined : this.#targets.get(key);
    if (part === null || target === undefined || event.button !== 0) {
      return;
    }
    const session = this.#session?.target.key === key ? this.#session : undefined;
    if (part.classList.contains("choices-toggle")) {
      if (target.kind === "case") {
        // A case's chevron opens its popover, and closes it as a dropdown's does, staying under the
        // pointer for the next press.
        if (session !== undefined) {
          this.#cancel(session, true);
          const span = this.#rendered.get(key!);
          if (span !== undefined) {
            this.#showTools(span, target);
          }
        } else {
          this.#openEditor(key!);
        }
        return;
      }
      if (session !== undefined) {
        this.#toggleChoices(session, session.choicesOpen !== true);
        return;
      }
      // From the pointer's rest: the value's field opens with its list.
      this.#openEditor(key!);
      const opened = this.#session;
      if (opened !== undefined && opened.target.key === key) {
        this.#toggleChoices(opened, true);
      }
      return;
    }
  }

  /**
   * Begins a press on a number field's lead, its icon or label: dragged sideways, it
   * scrubs the number; let go before it moves, it focuses the field.
   */
  #onLeadPointerDown(event: PointerEvent): void {
    if (!this.#editable || event.button !== 0 || this.#scrub !== undefined) {
      return;
    }
    // A color's percent sign, in an inspector, scrubs its opacity as a number's lead scrubs it.
    const sign = (event.target as Element).closest?.(".inspector .color-value.editable-value > .color-opacity > .opacity-unit") as HTMLElement | null;
    if (sign !== null && sign !== undefined && this.#body.contains(sign)) {
      const colorTarget = this.#targets.get(keyOf(sign.closest<HTMLElement>(".color-value")!)!);
      if (colorTarget?.kind !== "color" || !this.finishEditing()) {
        return;
      }
      event.preventDefault();
      event.stopPropagation();
      const from = this.#shownOf(colorTarget);
      this.#scrub = { target: colorTarget, pointer: event.pointerId, x: event.clientX, from, value: undefined, percent: hexParts(from).percent };
      try {
        this.#body.setPointerCapture?.(event.pointerId);
      } catch {
        // A pointer the element cannot capture still scrubs while it stays over the reading.
      }
      return;
    }
    const lead = (event.target as Element).closest?.(".field-lead") as HTMLElement | null;
    const field = lead?.closest<HTMLElement>(".prop-field");
    if (lead === null || lead === undefined || field === null || field === undefined || !this.#body.contains(field)) {
      return;
    }
    const value = field.querySelector<HTMLElement>(":scope > .sheet-value > .editable-value, :scope > .sheet-value > .more-value.editable-value");
    const target = value === null ? undefined : this.#targets.get(keyOf(value)!);
    if (target?.kind !== "number") {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    const session = this.#session?.target.key === target.key && this.#session.field !== undefined ? this.#session : undefined;
    const from = session !== undefined ? (this.#draftOf(session) ?? "").trim() : this.#shownOf(target);
    this.#scrub = { target, pointer: event.pointerId, x: event.clientX, from, value: undefined };
    try {
      this.#body.setPointerCapture?.(event.pointerId);
    } catch {
      // A pointer the element cannot capture still scrubs while it stays over the reading.
    }
  }

  /** Scrubs the number pressed: one step for every few pixels sideways, ten with Shift, a tenth with Alt. */
  #onScrubMove(event: PointerEvent): boolean {
    const scrub = this.#scrub;
    if (scrub === undefined || event.pointerId !== scrub.pointer) {
      return false;
    }
    event.preventDefault();
    if (scrub.value === undefined) {
      if (Math.abs(event.clientX - scrub.x) < SCRUB_SLOP) {
        return true;
      }
      this.#body.classList.add("scrubbing");
    }
    const target = scrub.target;
    // Steps count from the press, so a drag of 30 pixels is ten steps.
    const steps = Math.trunc((event.clientX - scrub.x) / SCRUB_STEP) * (event.shiftKey ? 10 : 1);
    if (scrub.percent !== undefined) {
      // An opacity steps a percent at a time, ten with Shift, between none and full.
      const percent = Math.max(0, Math.min(100, scrub.percent + steps));
      const color = colorFromPart("opacity", String(percent), scrub.from);
      if (color !== scrub.value) {
        scrub.value = color;
        this.#showStepped(target, color);
      }
      return true;
    }
    // Alt steps a tenth as far.
    const value = steps === 0 ? scrub.from : stepTarget(target, scrub.from, steps, event.altKey) ?? scrub.from;
    if (value !== scrub.value) {
      scrub.value = value;
      this.#showStepped(target, value);
    }
    return true;
  }

  /**
   * Ends a press on a number's lead: a drag commits the number it reached once, or puts it back when
   * cancelled; a press that never moved focuses the field.
   */
  #onScrubUp(event: PointerEvent, commit: boolean): boolean {
    const scrub = this.#scrub;
    if (scrub === undefined || event.pointerId !== scrub.pointer) {
      return false;
    }
    this.#scrub = undefined;
    this.#body.classList.remove("scrubbing");
    try {
      this.#body.releasePointerCapture?.(event.pointerId);
    } catch {
      // Already released.
    }
    const target = scrub.target;
    if (scrub.value === undefined) {
      if (commit && this.#session?.target.key !== target.key) {
        // A press on a color's percent sign that never moved edits its opacity.
        this.#colorPart = scrub.percent !== undefined ? "opacity" : "hex";
        this.#openEditor(target.key);
        this.#colorPart = "hex";
      }
      this.#ignoreClick = true;
      setTimeout(() => (this.#ignoreClick = false), 0);
      return true;
    }
    this.#ignoreClick = true;
    setTimeout(() => (this.#ignoreClick = false), 0);
    const session = this.#session?.target.key === target.key && this.#session.field !== undefined ? this.#session : undefined;
    if (session !== undefined) {
      this.#showStepped(target, commit ? scrub.value : scrub.from);
      return true;
    }
    this.#endNumberDrag(target, scrub.from, commit ? scrub.value : scrub.from, commit);
    return true;
  }

  /**
   * Ends a drag that has moved `target`'s number from `from` to `value`, its field closed: committed
   * once, unless it was cancelled or is back where it began; then shown as before.
   */
  #endNumberDrag(target: EditTarget, from: string, value: string, commit: boolean): void {
    if (commit && value !== from && this.#problemOf(target, value) === undefined) {
      this.#commitValue(target, value);
      return;
    }
    // Back where it began, or cancelled: what went live is taken back.
    this.#revertLive(target.key);
    const span = this.#rendered.get(target.key);
    if (span === undefined) {
      return;
    }
    if (this.#pending.has(target.key)) {
      showValue(span, target, this.#writtenOf(target), from);
    } else {
      this.#render();
    }
  }

  /** Shows `value` as `target`'s number while it steps: in its open field, or in its place, muted. */
  #showStepped(target: EditTarget, value: string): void {
    const session = this.#session;
    if (session?.target.key === target.key && session.field !== undefined) {
      this.#showEntry(session, value);
      this.#validate(session, false, 0);
      return;
    }
    const span = this.#rendered.get(target.key);
    if (span !== undefined) {
      showValue(span, target, this.#writtenOf(target), value);
    }
    this.#goLive(target, value, 0);
  }

  // ---- Line breaks --------------------------------------------------------------------------

  /** Breaks the line where the caret is in `session`'s field, replacing what is selected. */
  #insertLineBreak(session: EditSession): void {
    const field = session.field!;
    const before = field.textContent ?? "";
    // The browser's own insertion keeps its undo; where it inserts nothing, the text is spliced.
    let inserted = false;
    try {
      inserted = this.ownerDocument.execCommand?.("insertText", false, "\n") === true && field.textContent !== before;
    } catch {
      inserted = false;
    }
    if (!inserted) {
      const held = fieldText(field);
      const caret = this.#caretOf(session) ?? { start: held.length, end: held.length };
      field.textContent = withEndOfLines(`${held.slice(0, caret.start)}\n${held.slice(caret.end)}`);
      this.#placeCaret(field, { start: caret.start + 1, end: caret.start + 1 });
    }
    this.#validate(session);
  }

  // ---- Properties an element does not write -------------------------------------------------

  /**
   * Fills the empty field of each property an open inspector's element does not write: its
   * default, quieter, or a placeholder (for text, "Add" and its label; else the type it takes), and, while the reading is editable, the
   * editor that writes it.
   */
  #fillUnwritten(index: TreeIndex): void {
    const fields = [...this.#body.querySelectorAll<HTMLElement>(".dimmed-row[data-more-of]")];
    const byElement = new Map<string, HTMLElement[]>();
    for (const field of fields) {
      const key = field.dataset["moreOf"]!;
      byElement.set(key, [...(byElement.get(key) ?? []), field]);
    }
    for (const [key, drawn] of byElement) {
      const at = index.byKey.get(key);
      if (at === undefined) {
        continue;
      }
      const entries = new Map(unwrittenProperties(index, at).map((entry) => [entry.property.name, entry]));
      for (const field of drawn) {
        const entry = entries.get(field.dataset["name"]!);
        if (entry !== undefined) {
          this.#fillDimmed(index, at, key, field, entry);
        }
      }
    }
    for (const value of this.#moreKeys) {
      const span = this.#rendered.get(value);
      const pending = this.#pending.get(value);
      if (span !== undefined && pending !== undefined) {
        showValue(span, this.#targets.get(value)!, "", pending);
        this.#markAdded(this.#targets.get(value)!, span);
      }
    }
  }

  /** Fills the empty field of a property the element at `at`, with `key`, does not write. */
  #fillDimmed(index: TreeIndex, at: number, key: string, field: HTMLElement, entry: UnwrittenProperty): void {
    const document = this.ownerDocument;
    const { property, editor, hints, units, usual } = entry;
    const attributeKey = `${key}.${property.name}`;
    const valueKey = `${attributeKey}.value`;
    field.tabIndex = -1;
    field.dataset["moreFocus"] = `row:${property.name}`;
    field.querySelector<HTMLElement>(".sheet-name")?.setAttribute("data-hover", attributeKey);
    this.#moreCards.set(attributeKey, propertyCardOf(property));
    const cell = field.querySelector<HTMLElement>(":scope > .sheet-value")!;
    const value = document.createElement("span");
    value.className = "more-value";
    // Text shown to people is typed in the prose font it reads in once written.
    if (editor?.kind === "text" && uiTextType(index.tree)(property.type)) {
      value.classList.add("more-prose");
    }
    // With no default to show, the value's place reads the type it takes, quieter.
    // Text asks for itself by its label, as a form's empty field does.
    if (property.default === undefined) {
      const label = field.querySelector(".lead-caption")?.textContent || derivedLabel(property.name);
      value.dataset["placeholder"] = hints?.placeholder ?? (editor?.kind === "text" ? `Add ${label.toLowerCase()}` : property.type);
      if (hints?.placeholder !== undefined || editor?.kind === "text") {
        value.classList.add("prose-placeholder");
      }
    }
    const start = editor?.kind === "number" ? inUsualUnit(defaultValue(property.default, editor), units, usual) : defaultValue(property.default, editor);
    value.append(...defaultShown(document, property.default, editor, entry.format));
    cell.append(value);
    if (editor !== undefined && this.#editable && entry.addable) {
      const target: EditTarget = {
        at,
        key: valueKey,
        kind: editor.kind,
        value: start,
        ...(editor.cases === undefined ? {} : { cases: editor.cases }),
        ...(editor.caseDescriptions === undefined ? {} : { caseDescriptions: editor.caseDescriptions }),
        signed: true,
        ...(hints === undefined ? {} : { hints }),
        ...(units === undefined ? {} : { units }),
        ...(usual === undefined ? {} : { usual }),
        property: { element: key, name: property.name },
        adding: true
      };
      value.dataset["key"] = valueKey;
      value.classList.add("editable-value", `edit-${editor.kind}`);
      this.#targets.set(valueKey, target);
      this.#rendered.set(valueKey, value);
      this.#moreKeys.push(valueKey);
    } else if (this.#editable) {
      // No editor takes its type, as a record's: Enter or a double-click opens the element in Source.
      field.dataset["opens"] = "true";
    }
    // A property left out that offers named values has their button past its value's place.
    const place = this.#editable && entry.addable ? unsetPlace(index, at, property) : undefined;
    if (place !== undefined && namedValues(index.tree, place).length > 0) {
      this.#namedPlaces.set(place.key, place);
      field.dataset["namedKey"] = place.key;
      const anchor = document.createElement("span");
      anchor.className = "row-anchor with-named";
      anchor.append(this.#namedButton(place, property.name));
      cell.append(anchor);
    }
    field.setAttribute("aria-label", `${property.name}, not written${property.default === undefined ? "" : `, default ${property.default}`}`);
  }

  /** Marks the lead of each editable number's field, which scrubs the number when dragged sideways. */
  #markScrubbable(): void {
    if (!this.#editable) {
      return;
    }
    for (const lead of this.#body.querySelectorAll<HTMLElement>(".prop-field > .field-lead")) {
      const value = lead.parentElement!.querySelector<HTMLElement>(":scope > .sheet-value > .editable-value");
      if (value !== null && this.#targets.get(keyOf(value)!)?.kind === "number") {
        lead.classList.add("scrubbable");
      }
    }
  }

  /**
   * Sets each open inspector, an unfolded element value's included, in so its labels start under its
   * element's kind, wherever the icon sits; ends every row's buttons in one column; and fades each
   * row's value where its line cuts it.
   */
  #fitTitles(): void {
    const end = this.#body.getBoundingClientRect().right - HIGHLIGHT_INSET - VALUE_END;
    // A row in another runs to where the outer one ends, wherever its line starts it. Until it is
    // measured it is narrower than that, so it is measured on the line it stands on.
    const inner = [...this.#body.querySelectorAll<HTMLElement>(".row-element > .sheet-held .row-element:not(.inspector *)")];
    for (const row of inner) {
      row.style.width = "";
    }
    const starts = inner.map((row) => (row.getClientRects().length > 0 ? row.getBoundingClientRect().left : end));
    inner.forEach((row, position) => {
      if (end > starts[position]!) {
        row.style.width = `${end - starts[position]!}px`;
      }
    });
    for (const inspector of this.#body.querySelectorAll<HTMLElement>(".row-element > .inspector")) {
      const row = inspector.parentElement!;
      const kind = row.querySelector<HTMLElement>(":scope > .row-head > .sheet-kind");
      if (kind === null) {
        continue;
      }
      const inset = kind.getBoundingClientRect().left - row.getBoundingClientRect().left;
      if (inset > 0) {
        inspector.style.setProperty("--inspector-inset", `${Math.round(inset)}px`);
      }
    }
    // An unfolded element value's fields start under its property's label, which is left of the
    // value column the value's head is in.
    for (const inspector of this.#body.querySelectorAll<HTMLElement>(".nested-head > .nested-inspector")) {
      const head = inspector.parentElement!;
      const lead = head.closest(".nested-field")?.querySelector<HTMLElement>(":scope > .field-lead");
      if (lead == null) {
        continue;
      }
      const inset = lead.getBoundingClientRect().left - head.getBoundingClientRect().left;
      inspector.style.setProperty("--inspector-inset", `${Math.round(inset)}px`);
    }
    // Each row's and element value's buttons end in one column, a little inside the highlight's end,
    // however deep the insets above set them.
    const heads = [...this.#body.querySelectorAll<HTMLElement>(".sheet-head:is(.row-head, :has(> .item-menu.at-end))")];
    for (const head of heads) {
      head.style.width = "";
      head.style.marginRight = "";
      // Measured as wide as its own text, not as its group, so it holds no group open that could narrow.
      head.style.justifySelf = "start";
    }
    // All are measured before any is set, since a header's width can change its neighbors'. Its margin
    // gives back what its width adds, so the columns under it stay as wide as they were.
    const boxes = heads.map((head) => head.getBoundingClientRect());
    heads.forEach((head, position) => {
      head.style.justifySelf = "";
      const { left, right, width } = boxes[position]!;
      if (width > 0 && end > left) {
        head.style.width = `${end - left}px`;
        head.style.marginRight = `${right - end}px`;
      }
    });
    // An element value's buttons are placed from inside its border.
    const cells = [...this.#body.querySelectorAll<HTMLElement>(".nested-field > .sheet-value")];
    const insides = cells.map((cell) => cell.getBoundingClientRect().right - (parseFloat(getComputedStyle(cell).borderRightWidth) || 0));
    cells.forEach((cell, position) => cell.style.setProperty("--value-end", `${insides[position]! - end}px`));
    // So do the menus of written rows, and of items on lines of their own.
    const rows = [...this.#body.querySelectorAll<HTMLElement>(".sheet-row[data-key]:not(.nested-field), .sheet-item:has(> .line-element > .item-menu.row-end)")];
    const rights = rows.map((row) => row.getBoundingClientRect().right);
    rows.forEach((row, position) => row.style.setProperty("--row-end", `${rights[position]! - end}px`));
    // A group is as wide as its widest line, which an open field or a named value just chosen changes.
    if (typeof ResizeObserver !== "undefined") {
      this.#groupWidths.clear();
      this.#groupsObserver ??= new ResizeObserver(() => {
        if ([...this.#groupWidths].some(([group, width]) => group.isConnected && group.offsetWidth !== width)) {
          this.#fitTitles();
          this.#paintHighlights();
        }
      });
      this.#groupsObserver.disconnect();
      for (const group of this.#body.querySelectorAll<HTMLElement>(".sheet:not(.row-element)")) {
        this.#groupWidths.set(group, group.offsetWidth);
        this.#groupsObserver.observe(group);
      }
    }
    for (const title of this.#body.querySelectorAll<HTMLElement>(".row-title")) {
      title.classList.toggle("clipped", title.scrollWidth > title.clientWidth + 1);
    }
  }

  /** The keys of an unwritten property's field, where focus is on it. */
  #onMoreKey(event: KeyboardEvent, target: HTMLElement): void {
    const holder = target.closest<HTMLElement>(".dimmed-row, .added-row");
    if (event.key === "Escape") {
      event.preventDefault();
      this.#body.focus({ preventScroll: true });
      return;
    }
    if (holder === null) {
      return;
    }
    const value = holder.querySelector<HTMLElement>(".editable-value");
    if (event.key === "Enter" || event.key === "F2" || (event.key === " " && value !== null && this.#targets.get(keyOf(value)!)?.kind === "boolean")) {
      event.preventDefault();
      if (value !== null) {
        this.#openEditor(keyOf(value)!);
      } else if (event.key === "Enter") {
        this.#openMoreInSource(holder);
      }
    }
  }

  /** Fires `nx-open` for the element a dimmed row with no editor is on, to set it in Source. */
  #openMoreInSource(row: HTMLElement): void {
    const at = this.#index?.byKey.get(row.dataset["moreOf"] ?? "");
    if (at !== undefined) {
      this.#fireOpen(at);
    }
  }

  // ---- The list of what an element does not set ---------------------------------------------

  /** The mark of the element the node with `key` is, holds as its value, or else is in. */
  #unsetMarkOf(key: string | undefined): HTMLElement | undefined {
    const index = this.#index;
    let at = key === undefined ? undefined : index?.byKey.get(key);
    if (index === undefined || at === undefined) {
      return undefined;
    }
    const marks = new Map([...this.#body.querySelectorAll<HTMLElement>(".unset-mark")].map((mark) => [mark.dataset["unsetKey"]!, mark]));
    const nodes = index.tree.nodes;
    const value = nodes[at]!.role === "attribute" ? (index.children[at] ?? []).find((child) => nodes[child]!.role === "element") : undefined;
    // An element drawn with no header of its own, as in a list, has no mark to answer for it.
    for (at = value !== undefined && marks.has(nodes[value]!.key) ? value : at; at !== undefined; at = nodes[at]!.parent) {
      const mark = marks.get(nodes[at]!.key);
      if (mark !== undefined || nodes[at]!.role === "element") {
        return mark;
      }
    }
    return undefined;
  }

  /** Lists the properties the element of `mark` does not set, each to add when the reader may edit. */
  #openUnset(mark: HTMLElement): void {
    const index = this.#index;
    const element = mark.dataset["unsetKey"]!;
    const at = index?.byKey.get(element);
    if (index === undefined || at === undefined || !this.finishEditing()) {
      return;
    }
    this.#closeMenu(false);
    this.#closeCard();
    this.#closeNamed(false);
    this.#closeUnset(false);
    const document = this.ownerDocument;
    const node = index.tree.nodes[at]!;
    const visualizer = node.declaration === undefined ? undefined : index.tree.declarations[node.declaration]?.visualizer;
    const part = (className: string, ...content: (Node | string)[]): HTMLElement => {
      const span = document.createElement("span");
      span.className = className;
      span.append(...content);
      return span;
    };
    const rows = unsetProperties(index, at).map((entry, position) => {
      const { property, editor, hints } = entry;
      const row = document.createElement("div");
      row.className = "unset-row";
      row.id = `nx-viewer-unset-${position}`;
      row.setAttribute("role", "option");
      row.setAttribute("aria-selected", "false");
      if (!this.#editable || !entry.addable) {
        row.setAttribute("aria-disabled", "true");
      }
      row.dataset["name"] = property.name;
      const { label } = presentationOf(visualizer, property.name, isBooleanType(index.tree, property.type));
      const choices = (
        editor?.kind === "case"
          ? (editor.cases ?? []).map((candidate) => candidate.name)
          : choicesOf(hints, editor?.kind ?? "text", entry.units, entry.usual).map((choice) => choice.label ?? choice.value)
      ).join(" \u00b7 ");
      // Beside the name, what applies when it is left out, or else what it takes.
      const fallback = defaultShown(document, property.default, editor, entry.format);
      const from = entry.from === undefined ? undefined : `from ${entry.from}`;
      const maybe = entry.maybeFrom?.join(" or ");
      const beside = from !== undefined ? part("unset-value", from) : maybe !== undefined && fallback.length === 0 ? part("unset-value", `maybe from ${maybe}`) : fallback.length > 0 ? part("unset-value", ...fallback) : choices !== "" ? part("unset-value", choices) : part("unset-value unset-type", property.type.replace(/\?$/, ""));
      if (maybe !== undefined && (from !== undefined || fallback.length > 0)) {
        beside.append(` or from ${maybe}`);
      }
      row.append(part("unset-name", label), beside);
      const doc = docSummary(property.doc);
      if (doc !== undefined) {
        row.append(part("unset-doc", doc));
      }
      if (choices !== "" && (fallback.length > 0 || from !== undefined || maybe !== undefined)) {
        row.append(part("unset-doc", choices));
      }
      if (from === undefined && isRequired(property)) {
        row.append(part("unset-doc", "Required"));
      }
      if (this.#editable && !entry.addable) {
        row.append(part("unset-doc", this.#whyNotNext(index, at, property)));
      }
      row.dataset["search"] = `${label} ${property.name} ${doc ?? ""}`.toLowerCase();
      return row;
    });
    const input = document.createElement("input");
    input.className = "popover-filter";
    input.placeholder = "Filter";
    input.spellcheck = false;
    input.autocomplete = "off";
    input.setAttribute("role", "combobox");
    input.setAttribute("aria-label", mark.getAttribute("aria-label")!);
    input.setAttribute("aria-expanded", "true");
    input.setAttribute("aria-autocomplete", "list");
    input.setAttribute("aria-controls", "nx-viewer-unset");
    const heading = document.createElement("div");
    heading.className = "unset-heading";
    heading.id = "nx-viewer-unset-heading";
    heading.textContent = this.#editable ? "More you can set" : "Not set";
    const list = document.createElement("div");
    list.className = "unset-list";
    list.id = "nx-viewer-unset";
    list.setAttribute("role", "listbox");
    list.setAttribute("aria-labelledby", heading.id);
    list.append(...rows);
    this.#popover.className = `popover unset${rows.length <= MOST_UNSET_WITHOUT_FILTER ? " short" : ""}${this.#editable ? "" : " view-only"}`;
    this.#popover.replaceChildren(heading, input, list);
    this.#popover.hidden = false;
    mark.setAttribute("aria-expanded", "true");
    const session: UnsetSession = { element, mark, input, rows, active: undefined };
    this.#unset = session;
    input.addEventListener("input", () => {
      const query = input.value.trim().toLowerCase();
      for (const row of rows) {
        row.hidden = !row.dataset["search"]!.includes(query);
      }
      this.#placeCard(mark, this.#popover);
      this.#setUnsetActive(session, rows.find((row) => !row.hidden), true);
    });
    this.#placeCard(mark, this.#popover);
    input.focus({ preventScroll: true });
  }

  /**
   * Why the construction by position at `at` does not take `property` now: a base's has no position,
   * and any other comes after the one before it.
   */
  #whyNotNext(index: TreeIndex, at: number, property: SourceProperty): string {
    const node = index.tree.nodes[at]!;
    const before = (elementProperties(index.tree, node) ?? []).find((candidate) => candidate.position === (property.position ?? 0) - 1);
    if (property.position === undefined || before === undefined) {
      return "Needs names, as in a tag";
    }
    const visualizer = node.declaration === undefined ? undefined : index.tree.declarations[node.declaration]?.visualizer;
    return `Comes after ${presentationOf(visualizer, before.name, isBooleanType(index.tree, before.type)).label}`;
  }

  #setUnsetActive(session: UnsetSession, row: HTMLElement | undefined, reveal: boolean): void {
    session.active = row;
    for (const candidate of session.rows) {
      candidate.classList.toggle("active", candidate === row);
      candidate.setAttribute("aria-selected", String(this.#editable && candidate === row));
    }
    if (row === undefined) {
      session.input.removeAttribute("aria-activedescendant");
      return;
    }
    session.input.setAttribute("aria-activedescendant", row.id);
    const list = row.parentElement;
    if (reveal && list !== null) {
      // Only the list scrolls: `scrollIntoView` would scroll the reading too, and the page.
      const shown = row.getBoundingClientRect();
      const port = list.getBoundingClientRect();
      if (shown.top < port.top) {
        list.scrollTop -= port.top - shown.top;
      } else if (shown.bottom > port.bottom) {
        list.scrollTop += shown.bottom - port.bottom;
      }
    }
  }

  #onUnsetKey(event: KeyboardEvent): void {
    // The popover's keys are its own, not the reading's or the host's.
    event.stopPropagation();
    const session = this.#unset!;
    const shown = session.rows.filter((row) => !row.hidden);
    const at = session.active === undefined ? -1 : shown.indexOf(session.active);
    if (event.key === "Escape" || event.key === "Tab") {
      event.preventDefault();
      this.#closeUnset(true);
    } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const next = event.key === "ArrowDown" ? at + 1 : at < 0 ? shown.length - 1 : at - 1;
      this.#setUnsetActive(session, shown[Math.max(0, Math.min(shown.length - 1, next))], true);
    } else if (event.key === "Enter") {
      event.preventDefault();
      if (session.active !== undefined) {
        this.#chooseUnset(session, session.active);
      }
    }
  }

  /** Closes the list; with `refocus`, the reading takes the keys again. */
  #closeUnset(refocus: boolean): void {
    const session = this.#unset;
    if (session === undefined) {
      return;
    }
    this.#unset = undefined;
    session.mark.setAttribute("aria-expanded", "false");
    this.#closePopover();
    if (refocus) {
      this.#body.focus({ preventScroll: true });
    }
  }

  /**
   * Adds the property of `row`: its empty field shows in its element's inspector, which opens, and
   * its editor opens there. A type no editor takes, as a record's, opens the element in Source.
   */
  #chooseUnset(session: UnsetSession, row: HTMLElement): void {
    const index = this.#index;
    const { element } = session;
    const at = index?.byKey.get(element);
    if (!this.#editable || index === undefined || at === undefined) {
      return;
    }
    const name = row.dataset["name"]!;
    const entry = unsetProperties(index, at).find(({ property }) => property.name === name);
    if (entry?.addable === false) {
      return;
    }
    this.#closeUnset(true);
    if (entry === undefined) {
      return;
    }
    const place = unsetPlace(index, at, entry.property);
    const named = place !== undefined && namedValues(index.tree, place).length > 0;
    if (entry.editor === undefined && !named) {
      this.#fireOpen(at);
      return;
    }
    this.#adding = { element, name };
    if (isComposition(index, at)) {
      if (!this.#openDetailsKeys().has(element)) {
        this.#select(element, true);
      }
      if (!this.#openDetailsKeys().has(element)) {
        this.#toggleDetails(element, "toggle");
      }
    } else {
      this.#openNested(element);
    }
    this.#keepRow(compositionOwner(index, element), () => this.#render());
    const attributeKey = `${element}.${name}`;
    this.#dimmedFieldOf(attributeKey)?.scrollIntoView?.({ block: "nearest" });
    if (entry.editor !== undefined) {
      this.#openEditor(`${attributeKey}.value`);
    } else {
      this.#openNamed(attributeKey);
    }
  }

  /** The empty field drawn for the unwritten property with `key`. */
  #dimmedFieldOf(key: string): HTMLElement | undefined {
    return [...this.#body.querySelectorAll<HTMLElement>(".more[data-more-of]")].find((field) => `${field.dataset["moreOf"]}.${field.dataset["name"]}` === key);
  }

  /** Whether the property being added is still being edited, or waits for the host's tree. */
  #addingHeld(): boolean {
    const adding = this.#adding;
    if (adding === undefined) {
      return false;
    }
    const key = `${adding.element}.${adding.name}`;
    const valueKey = `${key}.value`;
    return (
      this.#session?.target.key === valueKey ||
      this.#reopen?.key === valueKey ||
      this.#live?.target.key === valueKey ||
      this.#pending.has(valueKey) ||
      this.#named?.place.key === key ||
      this.#pendingNames.has(key)
    );
  }

  #settleAddingSoon(): void {
    if (this.#adding !== undefined) {
      clearTimeout(this.#addingTimer);
      this.#addingTimer = setTimeout(() => this.#settleAdding(), 0);
    }
  }

  /**
   * Takes away the empty field of the property being added once it was left with nothing written. It
   * leaves the page alone, rather than drawing the reading again, and never while a pointer is down,
   * so the click that left it lands where it was aimed.
   */
  #settleAdding(): void {
    const adding = this.#adding;
    const index = this.#index;
    // Between two trees there is nothing to settle against; the next one does.
    if (adding === undefined || index === undefined || this.#pressing) {
      return;
    }
    if (this.#addingHeld()) {
      return;
    }
    const key = `${adding.element}.${adding.name}`;
    const valueKey = `${key}.value`;
    this.#adding = undefined;
    const field = this.#dimmedFieldOf(key);
    if (field === undefined) {
      return;
    }
    const inspector = field.closest<HTMLElement>(".inspector");
    if (field.contains(this.shadowRoot?.activeElement ?? null)) {
      this.#body.focus({ preventScroll: true });
    }
    field.remove();
    this.#targets.delete(valueKey);
    this.#rendered.delete(valueKey);
    this.#namedPlaces.delete(key);
    this.#moreCards.delete(key);
    this.#moreKeys = this.#moreKeys.filter((other) => other !== valueKey);
    if (inspector?.querySelector(":scope > .inspector-fields > *") === null) {
      inspector.remove();
    }
    // What is left can move: the insets are measured again, and what is open follows its anchor.
    this.#fitTitles();
    this.#paintHighlights();
    const anchor = this.#unset?.mark ?? this.#named?.anchor ?? this.#session?.span;
    if (anchor !== undefined && !this.#popover.hidden) {
      this.#placeCard(anchor, this.#popover);
    }
    if (this.#menuAnchor !== undefined && !this.#menu.hidden) {
      this.#placeCard(this.#menuAnchor, this.#menu);
    }
    if (this.#session !== undefined && !this.#problem.hidden) {
      this.#placeCard(this.#session.field === undefined ? this.#popover : this.#session.span, this.#problem);
    }
  }

  // ---- A row's menu -------------------------------------------------------------------------

  /** Opens the menu of the written row with `key`, against `anchor`, selecting the row. */
  #openMenu(key: string, anchor: HTMLElement): void {
    const index = this.#index;
    const at = index?.byKey.get(key);
    if (!this.#editable || index === undefined || at === undefined) {
      return;
    }
    if (this.#session !== undefined) {
      this.#cancel(this.#session, false);
    }
    this.#closeCard();
    this.#closeUnset(false);
    this.#closeNamed(false);
    if (this.#selection !== key) {
      this.#select(key, true, false);
    }
    const document = this.ownerDocument;
    const items: HTMLElement[] = [];
    const item = (action: string, words: string, value: Node[] = []): void => {
      const button = document.createElement("div");
      button.className = "menu-item";
      button.tabIndex = -1;
      button.dataset["action"] = action;
      button.setAttribute("role", "menuitem");
      const label = document.createElement("span");
      label.className = "menu-label";
      label.textContent = words;
      button.append(label);
      if (value.length > 0) {
        // What the item leads to, quieter, past its words, as a choice's value is.
        const shown = document.createElement("span");
        shown.className = "menu-value";
        shown.append(...value);
        button.append(shown);
        button.setAttribute("aria-label", `${words}, ${shown.textContent?.trim() ?? ""}`);
      }
      items.push(button);
    };
    const shortcut = (words: string): Node[] => [document.createTextNode(words)];
    const action = this.#itemAction(key);
    if (action !== undefined) {
      // An item of a list: moved within it, or deleted.
      if (action.count >= 2 && action.position > 0) {
        item("up", "Move up", shortcut("Alt+\u2191"));
      }
      if (action.count >= 2 && action.position < action.count - 1) {
        item("down", "Move down", shortcut("Alt+\u2193"));
      }
      if (action.count > 1 || !needsOne(index, action.list)) {
        item("delete", "Delete", shortcut("Del"));
      }
      item("open", "Show in Source");
    } else {
      const goal = this.#referenceGoal(at);
      if (goal !== undefined) {
        item("goto", `Go to ${goal.name}`);
      }
      const replacement = this.#replacementOf(key);
      if (replacement !== undefined) {
        item("replace", "Replace with value", [document.createTextNode(replacement.value)]);
      }
      const removal = this.#removed.has(key) ? undefined : removalOf(index, at);
      if (removal === "spread") {
        item("remove", `Reset to ${spreadLabel(index, spreadUnder(index, at)!)}`);
      } else if (removal === "reset") {
        item("remove", "Reset to default", this.#defaultShownFor(at));
      } else if (removal === "remove") {
        item("remove", "Remove");
      }
      item("source", "Show in Source");
    }
    this.#menu.replaceChildren(...items);
    this.#menu.setAttribute("aria-label", `Actions for ${rowName(index, at, "the row")}`);
    this.#menu.hidden = false;
    this.#menuKey = key;
    this.#menuAnchor = anchor;
    this.#placeCard(anchor, this.#menu);
    items[0]!.focus({ preventScroll: true });
  }

  /**
   * The default of the property the attribute at `at` sets, drawn as the reading draws its value, or
   * nothing when it is not a short literal, such as an element or a record.
   */
  #defaultShownFor(at: number): Node[] {
    const index = this.#index!;
    const attribute = index.tree.nodes[at]!;
    const element = attribute.parent === undefined ? undefined : index.tree.nodes[attribute.parent];
    const declared = element === undefined ? undefined : elementProperties(index.tree, element)?.find((candidate) => candidate.name === attribute.name);
    const written = declared?.default?.trim();
    if (written === undefined || written.length > 24 || /^[<{]/.test(written)) {
      return [];
    }
    const target = this.#targets.get(`${attribute.key}.value`);
    const editor = target === undefined || target.kind === "run" ? undefined : { kind: target.kind };
    return defaultShown(this.ownerDocument, written, editor, target?.kind === "color" ? "color" : undefined);
  }

  /** Closes the row's menu; with `refocus`, the reading takes the keys again. */
  #closeMenu(refocus: boolean): void {
    if (this.#menuKey === undefined) {
      return;
    }
    this.#menuKey = undefined;
    this.#menuAnchor = undefined;
    this.#menu.hidden = true;
    this.#menu.replaceChildren();
    if (refocus) {
      this.#body.focus({ preventScroll: true });
    }
  }

  #onMenuKey(event: KeyboardEvent): void {
    event.stopPropagation();
    const items = [...this.#menu.querySelectorAll<HTMLElement>(".menu-item")];
    const at = items.indexOf(event.target as HTMLElement);
    switch (event.key) {
      case "Escape":
      case "Tab":
        event.preventDefault();
        this.#closeMenu(true);
        return;
      case "ArrowDown":
      case "ArrowUp": {
        event.preventDefault();
        const next = (at + (event.key === "ArrowDown" ? 1 : -1) + items.length) % items.length;
        items[next]?.focus({ preventScroll: true });
        return;
      }
      case "Home":
      case "End":
        event.preventDefault();
        items[event.key === "Home" ? 0 : items.length - 1]?.focus({ preventScroll: true });
        return;
      case "Enter":
      case " ":
        event.preventDefault();
        if (at >= 0) {
          this.#chooseMenuItem(items[at]!);
        }
    }
  }

  /**
   * Where a property whose value is a reference to a top-level `let` leads: the `let`'s key, its
   * value's where the reading draws that, and its name; nothing for any other value, nor for a
   * reference to a local that shares a `let`'s name.
   */
  #referenceGoal(at: number): { readonly key: string; readonly name: string } | undefined {
    const tree = this.#index!.tree;
    const attribute = tree.nodes[at]!;
    if (attribute.role !== "attribute") {
      return undefined;
    }
    const values = this.#index!.children[at] ?? [];
    const valueAt = values.length === 1 ? values[0]! : undefined;
    const name = valueAt === undefined ? undefined : nameAt(this.#index!, valueAt);
    const rootAt = name === undefined ? undefined : nameRoot(this.#index!, valueAt!);
    const value = rootAt === undefined ? undefined : tree.nodes[rootAt]!;
    if (value?.role !== "reference" || name === undefined) {
      return undefined;
    }
    const declaration = tree.nodes[topLevelLet(tree, value)];
    if (declaration === undefined) {
      return undefined;
    }
    const drawn = (key: string): boolean => this.#drawnAt(key) !== undefined;
    const key = drawn(`${declaration.key}.value`) ? `${declaration.key}.value` : declaration.key;
    return drawn(key) ? { key, name } : undefined;
  }

  /** The element the reading draws the node with `key` as, if it draws it. */
  #drawnAt(key: string): HTMLElement | undefined {
    return [...this.#body.querySelectorAll<HTMLElement>("[data-key]")].find((element) => element.dataset["key"] === key);
  }

  /** Does what the menu's `item` says to its row, and closes the menu. */
  #chooseMenuItem(item: HTMLElement): void {
    const key = this.#menuKey;
    this.#closeMenu(true);
    if (key === undefined) {
      return;
    }
    if (this.#selection !== key) {
      this.#select(key, true, false);
    }
    const position = this.#itemAction(key)?.position;
    switch (item.dataset["action"]) {
      case "remove":
        this.#removeSelected();
        break;
      case "up":
      case "down":
        if (position !== undefined) {
          this.#moveItem(key, position + (item.dataset["action"] === "down" ? 1 : -1));
        }
        break;
      case "delete":
        this.#removeItem(key);
        break;
      case "goto": {
        const at = this.#index?.byKey.get(key);
        const goal = at === undefined ? undefined : this.#referenceGoal(at);
        if (goal !== undefined) {
          this.#select(goal.key, true);
          this.#drawnAt(goal.key)?.scrollIntoView?.({ block: "nearest" });
        }
        break;
      }
      case "open": {
        const at = this.#index?.byKey.get(key);
        if (at !== undefined) {
          this.#fireOpen(at);
        }
        break;
      }
      case "replace":
        this.#replaceWithValue(key);
        break;
      default:
        this.#openSelected(true, true);
    }
  }

  // ---- Named values ---------------------------------------------------------------------------

  /**
   * The place the node with `key` is, an attribute or a `let`, when it offers named values; it is
   * remembered for the button, the keys and a click on its token.
   */
  #offeredPlace(key: string): NamedPlace | undefined {
    const index = this.#index;
    const at = index?.byKey.get(key);
    if (!this.#editable || index === undefined || at === undefined) {
      return undefined;
    }
    const node = index.tree.nodes[at]!;
    const place = node.role === "attribute" ? attributePlace(index, at) : node.role === "declaration" ? letPlace(index, at) : undefined;
    if (place === undefined || namedValues(index.tree, place).length === 0) {
      return undefined;
    }
    this.#namedPlaces.set(place.key, place);
    return place;
  }

  /** The quiet button that opens `place`'s named values, named for the property `label`. */
  #namedButton(place: NamedPlace, label: string): HTMLElement {
    const document = this.ownerDocument;
    const button = document.createElement("span");
    button.className = "named-values";
    button.setAttribute("role", "button");
    button.setAttribute("aria-haspopup", "dialog");
    button.setAttribute("aria-expanded", "false");
    button.setAttribute("aria-label", `Named values for ${label}`);
    button.title = "Named values";
    button.dataset["namedKey"] = place.key;
    const icon = this.#icons?.("named-values");
    button.append(icon === undefined ? hexagon(document) : icon.cloneNode(true));
    return button;
  }

  /** The key of the place whose value `target` edits: its attribute's, its `let`'s, or a property left out. */
  #placeKeyOf(target: EditTarget): string | undefined {
    if (target.adding === true) {
      return target.property === undefined ? undefined : `${target.property.element}.${target.property.name}`;
    }
    const tree = this.#index?.tree;
    const parent = tree?.nodes[target.at]?.parent;
    const owner = parent === undefined ? undefined : tree!.nodes[parent];
    return owner?.role === "attribute" || owner?.role === "declaration" ? owner.key : undefined;
  }

  /**
   * The key of the place whose token a plain click at `target` is on: an inspector row whose value
   * is a name, or a name written whole as a line property's or a `let`'s value.
   */
  #tokenPlaceOf(target: Element, event: MouseEvent): string | undefined {
    const index = this.#index;
    if (
      !this.#editable ||
      index === undefined ||
      event.ctrlKey ||
      event.metaKey ||
      event.altKey ||
      event.shiftKey ||
      target.closest?.(".row-anchor, .property-menu, .named-anchor") != null
    ) {
      return undefined;
    }
    const token = target.closest?.(".reference-token") as HTMLElement | null | undefined;
    const tokenRow = token?.closest<HTMLElement>(".inline-prop[data-key], .sheet-row[data-key]");
    if (tokenRow !== null && tokenRow !== undefined && this.#body.contains(tokenRow) && this.#namedPlaces.has(tokenRow.dataset["key"]!)) {
      return tokenRow.dataset["key"]!;
    }
    // A name a folded element value reads by.
    const titled = target.closest?.(".nested-head .row-title[data-field]") as HTMLElement | null | undefined;
    if (titled !== null && titled !== undefined && this.#body.contains(titled)) {
      const field = titled.dataset["field"]!;
      return this.#offeredPlace(field)?.current === undefined ? undefined : field;
    }
    // Up from the drawn node clicked, through the names a member chain is made of.
    for (let drawn = target.closest?.("[data-key]") as HTMLElement | null | undefined; drawn !== null && drawn !== undefined && this.#body.contains(drawn); drawn = drawn.parentElement?.closest<HTMLElement>("[data-key]")) {
      const at = index.byKey.get(drawn.dataset["key"]!);
      if (at === undefined || nameAt(index, at) === undefined) {
        return undefined;
      }
      const parent = index.tree.nodes[at]!.parent;
      const owner = parent === undefined ? undefined : index.tree.nodes[parent]!;
      const place = owner === undefined ? undefined : this.#namedPlaces.get(owner.key);
      if (place !== undefined && place.value === at) {
        return owner!.key;
      }
    }
    return undefined;
  }

  /** The named-values button drawn for the place with `key`, if one is. */
  #namedButtonOf(key: string): HTMLElement | undefined {
    return [...this.#body.querySelectorAll<HTMLElement>(".named-values")].find((button) => button.dataset["namedKey"] === key);
  }

  /** Opens the named-values popover of the place with `key`, placed by its value, its current name marked. */
  #openNamed(key: string): void {
    const index = this.#index;
    const place = this.#namedPlaces.get(key);
    if (!this.#editable || index === undefined || place === undefined) {
      return;
    }
    if (this.#session !== undefined) {
      this.#cancel(this.#session, false);
    }
    this.#closeMenu(false);
    this.#closeCard();
    this.#closeNamed(false);
    this.#closeUnset(false);
    if (!place.adding && this.#selection !== key) {
      this.#select(key, true);
    }
    const button = this.#namedButtonOf(key);
    const valueKey = place.value === undefined ? undefined : index.tree.nodes[place.value]!.key;
    const anchor =
      button?.closest<HTMLElement>(".sheet-value") ??
      (valueKey === undefined ? undefined : this.#rendered.get(valueKey)) ??
      button ??
      this.#rendered.get(key);
    if (anchor === undefined) {
      return;
    }
    const document = this.ownerDocument;
    const label = place.property?.name ?? index.tree.nodes[index.byKey.get(key) ?? -1]?.name ?? "value";
    const input = document.createElement("input");
    input.className = "popover-filter";
    // A `let`'s popover replaces its whole value, so it says which type and which `let`.
    const wholeType = place.property === undefined ? place.type?.replace(/\s+where\s[\s\S]*$/, "").replace(/[?+*]$/, "").trim() : undefined;
    input.placeholder = wholeType !== undefined && wholeType !== "" ? `Named ${wholeType} values for ${label}` : "Search named values";
    input.spellcheck = false;
    input.autocomplete = "off";
    input.setAttribute("role", "combobox");
    input.setAttribute("aria-label", `${derivedLabel(label)}: named values`);
    input.setAttribute("aria-expanded", "true");
    input.setAttribute("aria-autocomplete", "list");
    input.setAttribute("aria-controls", "nx-viewer-named");
    const list = document.createElement("div");
    list.className = "named-list";
    list.id = "nx-viewer-named";
    list.setAttribute("role", "listbox");
    list.setAttribute("aria-label", "Named values");
    const current = this.#pendingNames.get(key) ?? place.current;
    const rows: HTMLElement[] = [];
    const row = (classes: string, name: Node[], preview: Node[], selected: boolean): HTMLElement => {
      const option = document.createElement("div");
      option.className = `named-row ${classes}`.trim();
      option.id = `nx-viewer-named-${rows.length}`;
      option.setAttribute("role", "option");
      option.setAttribute("aria-selected", String(selected));
      option.classList.toggle("current", selected);
      const named = document.createElement("span");
      named.className = "named-name";
      named.append(...name);
      const shown = document.createElement("span");
      shown.className = "named-preview";
      shown.append(...preview);
      option.append(named, shown);
      rows.push(option);
      return option;
    };
    if (place.default !== undefined) {
      const written = place.default.trim();
      const swatch = isHexColor(written) ? [this.#swatchOf(written, false)] : [];
      const option = row("named-default", [document.createTextNode("Default")], [...swatch, document.createTextNode(written)], current === undefined && place.adding);
      option.dataset["default"] = "true";
      const rule = document.createElement("div");
      rule.className = "named-rule";
      rule.setAttribute("role", "presentation");
      list.append(option, rule);
    }
    const aliases = importAliases(index.tree);
    const suggestions = namedValues(index.tree, place);
    const groupId = (suggestion: (typeof suggestions)[number]): string => `${suggestion.group.kind}\u0000${suggestion.group.label}`;
    // A group whose every name is spelled through one import alias, or `env.`, drops it from each
    // row, since the heading already says where the values come from.
    const shared = new Map<string, string>();
    for (const suggestion of suggestions) {
      const id = groupId(suggestion);
      const quiet = nameParts(suggestion.name, aliases).quiet;
      const before = shared.get(id);
      shared.set(id, before === undefined || before === quiet ? quiet : "");
    }
    let group: HTMLElement | undefined;
    let groupOf = "";
    for (const suggestion of suggestions) {
      const id = groupId(suggestion);
      if (group === undefined || id !== groupOf) {
        groupOf = id;
        group = document.createElement("div");
        group.className = "named-section";
        group.setAttribute("role", "group");
        group.setAttribute("aria-label", suggestion.group.label);
        const heading = document.createElement("div");
        heading.className = "named-group";
        heading.setAttribute("aria-hidden", "true");
        heading.textContent = suggestion.group.label;
        group.append(heading);
        list.append(group);
      }
      // Under a heading, a row drops the `env.` or alias its whole group shares, and reads the rest.
      const prefix = shared.get(id) ?? "";
      const parts = prefix !== "" && suggestion.name.startsWith(prefix) ? { quiet: "", rest: suggestion.name.slice(prefix.length) } : nameParts(suggestion.name, aliases);
      const name: Node[] = [];
      if (parts.quiet !== "") {
        const quiet = document.createElement("span");
        quiet.className = "named-quiet";
        quiet.textContent = parts.quiet;
        name.push(quiet);
      }
      name.push(document.createTextNode(parts.rest));
      const preview: Node[] = [];
      const value = suggestion.preview === undefined ? undefined : previewText(suggestion.preview);
      // A color outside sRGB reads, like the rest, by a hex: its nearest sRGB color's, after a tag
      // naming its gamut, and its exact value goes in the line under the list.
      let exact: string | undefined;
      if (suggestion.preview !== undefined && value !== undefined) {
        const shown = suggestion.preview;
        // The tag leads, so every hex ends the row at the same place.
        const wide = shown.kind === "color" && shown.outsideSrgb === true;
        if (wide) {
          exact = value;
          const tag = document.createElement("span");
          tag.className = "gamut-tag";
          tag.textContent = shown.outsideP3 === true ? "wide" : "P3";
          preview.push(tag);
        }
        if (shown.kind === "color") {
          const swatch = this.#swatchOf(shown.value, false);
          // A swatch split into the color and its sRGB version was tried: at swatch size, even on a
          // wide-gamut screen, the halves looked the same, so the tag carries the difference.
          preview.push(swatch);
        }
        preview.push(document.createTextNode(wide ? (shown.nearestHex ?? "") : value));
      }
      const option = row("", name, preview, suggestion.name === current);
      option.dataset["name"] = suggestion.name;
      // The lines under the list give the active row's doc, then a wide color's exact value. Every
      // row fits the same property, so the type would only repeat. A doc that only restates the
      // value, as a scale step's `/// 12` does, adds nothing.
      const doc = suggestion.doc?.trim() === value ? undefined : suggestion.doc?.trim();
      if (doc !== undefined && doc !== "") {
        option.dataset["doc"] = doc;
      }
      // Search reads the doc shown too, by the starts of its words, so "ring" finds the focus color
      // and "on" does not keep every row that says "one".
      option.dataset["search"] = suggestion.name;
      if (doc !== undefined && doc !== "") {
        option.dataset["searchDoc"] = doc;
      }
      if (exact !== undefined) {
        const outside = suggestion.preview?.outsideP3 === true ? "outside sRGB and Display P3" : "outside sRGB";
        option.dataset["exact"] = `${roundedColor(exact)} \u00b7 ${outside}`;
      }
      group.append(option);
    }
    // Outside the listbox, which holds options alone; always there, so a screen reader announces
    // the text it gains, and empty while rows show.
    const empty = document.createElement("div");
    empty.className = "named-empty";
    empty.setAttribute("role", "status");
    empty.setAttribute("aria-live", "polite");
    // The active row's doc, then its exact value, for the pointer and the keyboard alike: two lines,
    // always there, so the popover keeps its size as the active row changes.
    const detail = document.createElement("div");
    detail.className = "named-detail";
    detail.id = "nx-viewer-named-detail";
    const detailDoc = document.createElement("div");
    detailDoc.className = "named-doc";
    const detailExact = document.createElement("div");
    detailExact.className = "named-exact";
    detail.append(detailDoc, detailExact);
    input.setAttribute("aria-describedby", detail.id);
    // An environment value's preview is its default, which a provide or the host may override, and
    // a parameter's or state field's is its default, which a caller replaces; the note shows when
    // the list previews either.
    const foot = document.createElement("div");
    foot.className = "named-foot";
    foot.textContent = "Values shown are defaults, before any override";
    foot.hidden = !suggestions.some(
      (suggestion) => suggestion.group.kind === "environment" || (suggestion.group.kind === "declaration" && suggestion.preview !== undefined)
    );
    this.#popover.className = "popover named";
    this.#popover.replaceChildren(input, list, empty, detail, foot);
    this.#popover.hidden = false;
    this.#fitNamed(list);
    // A line no row fills is left out for the whole popover, so its size still holds as rows change.
    detailDoc.hidden = !rows.some((option) => option.dataset["doc"] !== undefined);
    detailExact.hidden = !rows.some((option) => option.dataset["exact"] !== undefined);
    detail.hidden = detailDoc.hidden && detailExact.hidden;
    const session: NamedSession = { place, anchor, button, input, rows, active: undefined };
    this.#named = session;
    button?.classList.add("open");
    button?.setAttribute("aria-expanded", "true");
    input.addEventListener("input", () => this.#filterNamed(session));
    const marked = rows.find((option) => option.classList.contains("current"));
    this.#filterNamed(session, marked);
    // The current value opens in the middle of the list, so the rows around it show too.
    if (marked !== undefined) {
      const port = list.getBoundingClientRect();
      const shown = marked.getBoundingClientRect();
      list.scrollTop += shown.top + shown.height / 2 - (port.top + port.height / 2);
    }
    input.focus({ preventScroll: true });
  }

  /**
   * Sizes the named-values popover to its widest row, within the room the stylesheet allows, and
   * keeps that width while typing filters rows out. A name that still does not fit loses whole
   * middle parts first (`color.….muted`), keeping its first part and as many last parts as fit,
   * and only then characters from its middle, so its end, the part that tells rows apart, stays.
   * The lines under the list and the row's accessible name then give the whole name.
   */
  #fitNamed(list: HTMLElement): void {
    const popover = this.#popover;
    popover.style.width = "";
    const width = popover.getBoundingClientRect().width;
    if (width <= 0) {
      return;
    }
    popover.style.width = `${Math.ceil(width)}px`;
    for (const name of list.querySelectorAll<HTMLElement>(".named-row:not(.named-default) .named-name")) {
      const text = name.lastChild;
      if (!(text instanceof Text) || name.scrollWidth <= name.clientWidth) {
        continue;
      }
      text.data = cutName(text.data, (tried) => {
        text.data = tried;
        return name.scrollWidth <= name.clientWidth;
      });
      const option = name.closest<HTMLElement>(".named-row");
      const whole = option?.dataset["name"];
      if (option !== null && whole !== undefined) {
        option.setAttribute("aria-label", `${whole} ${option.querySelector(".named-preview")?.textContent ?? ""}`.trim());
        option.dataset["doc"] = option.dataset["doc"] === undefined ? whole : `${whole} \u2014 ${option.dataset["doc"]}`;
      }
    }
  }

  /** A small square of the color `css`, marked when it lies outside sRGB. */
  #swatchOf(css: string, outsideSrgb: boolean): HTMLElement {
    const square = this.ownerDocument.createElement("span");
    square.className = "swatch";
    square.style.backgroundColor = css;
    square.setAttribute("aria-hidden", "true");
    if (outsideSrgb) {
      square.classList.add("outside-srgb");
      square.title = "Outside sRGB: shows differently on sRGB screens";
    }
    return square;
  }

  /**
   * Shows the rows whose names hold every word typed, `.` read as a space, and the groups that still
   * hold rows; the default's row only while nothing is typed. One row stays active.
   */
  #filterNamed(session: NamedSession, prefer?: HTMLElement): void {
    const words = filterWords(session.input.value);
    for (const row of session.rows) {
      row.hidden = row.dataset["default"] === "true" ? words.length > 0 : !rowHolds(row.dataset["search"] ?? row.dataset["name"] ?? "", row.dataset["searchDoc"], words);
    }
    for (const group of this.#popover.querySelectorAll<HTMLElement>(".named-section")) {
      group.hidden = ![...group.querySelectorAll<HTMLElement>(".named-row")].some((row) => !row.hidden);
    }
    const shown = session.rows.filter((row) => !row.hidden);
    const rule = this.#popover.querySelector<HTMLElement>(".named-rule");
    if (rule !== null) {
      rule.hidden = words.length > 0;
    }
    const empty = this.#popover.querySelector<HTMLElement>(".named-empty");
    if (empty !== null) {
      empty.textContent = shown.length > 0 ? "" : "No named values match";
    }
    this.#placeCard(session.anchor, this.#popover);
    // Nothing is active until the reader moves, types or points, unless a row is marked, so Enter
    // straight away changes nothing; typing makes the first match active.
    const keep = prefer ?? session.active;
    this.#setNamedActive(session, keep !== undefined && shown.includes(keep) ? keep : words.length > 0 ? shown[0] : undefined, true);
  }

  /** Makes `row` the row Enter chooses, announced, and with `reveal`, scrolls the list alone to it. */
  #setNamedActive(session: NamedSession, row: HTMLElement | undefined, reveal: boolean): void {
    session.active = row;
    for (const candidate of session.rows) {
      candidate.classList.toggle("active", candidate === row);
    }
    const doc = this.#popover.querySelector<HTMLElement>(".named-detail .named-doc");
    const exact = this.#popover.querySelector<HTMLElement>(".named-detail .named-exact");
    if (doc !== null && exact !== null) {
      // A line clipped by its width keeps its full text in its title.
      for (const [line, text] of [[doc, row?.dataset["doc"] ?? ""], [exact, row?.dataset["exact"] ?? ""]] as const) {
        line.textContent = text;
        line.title = text;
      }
    }
    if (row === undefined) {
      session.input.removeAttribute("aria-activedescendant");
      return;
    }
    session.input.setAttribute("aria-activedescendant", row.id);
    const list = row.closest<HTMLElement>(".named-list");
    if (!reveal || list === null) {
      return;
    }
    // Only the list scrolls, below the label that stays at its top.
    const heading = row.closest(".named-section")?.querySelector<HTMLElement>(".named-group");
    const shown = row.getBoundingClientRect();
    const port = list.getBoundingClientRect();
    const top = port.top + (heading?.getBoundingClientRect().height ?? 0);
    if (shown.top < top) {
      list.scrollTop -= top - shown.top;
    } else if (shown.bottom > port.bottom) {
      list.scrollTop += shown.bottom - port.bottom;
    }
  }

  #onNamedKey(event: KeyboardEvent): void {
    // The popover's keys are its own, not the reading's or the host's.
    event.stopPropagation();
    const session = this.#named;
    if (session === undefined) {
      return;
    }
    const shown = session.rows.filter((row) => !row.hidden);
    const at = session.active === undefined ? -1 : shown.indexOf(session.active);
    switch (event.key) {
      case "Escape":
      case "Tab":
        event.preventDefault();
        this.#closeNamed(true);
        return;
      case "ArrowDown":
      case "ArrowUp": {
        event.preventDefault();
        const step = event.key === "ArrowDown" ? 1 : -1;
        const next = shown[Math.max(0, Math.min(shown.length - 1, at + step))];
        this.#setNamedActive(session, next, true);
        return;
      }
      case "Enter":
        event.preventDefault();
        if (session.active !== undefined) {
          this.#chooseNamed(session, session.active);
        }
        return;
      default:
        if (isNamedKey(event)) {
          event.preventDefault();
          this.#closeNamed(true);
        }
    }
  }

  /**
   * Chooses `row`: writes its name over the place's value, or adds the property with it; the
   * default's row leaves the property out; the current value's row changes nothing.
   */
  #chooseNamed(session: NamedSession, row: HTMLElement): void {
    const index = this.#index;
    const place = session.place;
    this.#closeNamed(true);
    if (index === undefined) {
      return;
    }
    if (row.dataset["default"] === "true") {
      const at = index.byKey.get(place.key);
      if (!place.adding && at !== undefined && removalOf(index, at) !== undefined && !this.#removed.has(place.key)) {
        this.#removed.add(place.key);
        this.#pendingNames.delete(place.key);
        this.#rendered.get(place.key)?.classList.add("pending");
        this.#fire(NX_EDIT_EVENT, { key: place.key, edit: { kind: "remove" } });
      }
      return;
    }
    const name = row.dataset["name"]!;
    if (name === (this.#pendingNames.get(place.key) ?? place.current)) {
      return;
    }
    const value = { kind: "name", name } as const;
    if (place.adding && place.property !== undefined) {
      this.#fire(NX_EDIT_EVENT, { key: place.property.element, edit: { kind: "addProperty", name: place.property.name, value } });
    } else if (place.value !== undefined) {
      this.#fire(NX_EDIT_EVENT, { key: index.tree.nodes[place.value]!.key, edit: { kind: "setValue", value } });
    } else {
      return;
    }
    this.#pendingNames.set(place.key, name);
    this.#showPendingNames();
  }

  /** Closes the named-values popover; with `refocus`, the reading takes the keys again. */
  #closeNamed(refocus: boolean): void {
    const session = this.#named;
    if (session === undefined) {
      return;
    }
    this.#named = undefined;
    this.#settleAddingSoon();
    session.button?.classList.remove("open");
    session.button?.setAttribute("aria-expanded", "false");
    this.#popover.hidden = true;
    this.#popover.className = "popover";
    this.#popover.style.width = "";
    this.#popover.replaceChildren();
    if (refocus) {
      this.#body.focus({ preventScroll: true });
    }
  }

  /** Draws each name chosen as its place's value, a token, muted, until the host's tree. */
  #showPendingNames(): void {
    const index = this.#index;
    if (index === undefined) {
      return;
    }
    const document = this.ownerDocument;
    const token = (name: string, place: NamedPlace): Node[] => {
      const brace = (text: string): HTMLElement => {
        const mark = document.createElement("span");
        mark.className = "t block-brace value-brace";
        mark.textContent = text;
        return mark;
      };
      const written = document.createElement("span");
      written.className = "pending-name";
      written.textContent = name;
      const preview = suggestionNamed(index.tree, name, place.within, place.suggestionKey)?.preview;
      const swatch = preview?.kind === "color" ? [this.#swatchOf(preview.value, preview.outsideSrgb === true)] : [];
      return [...swatch, brace("{"), written, brace("}")];
    };
    for (const [key, name] of this.#pendingNames) {
      const place = this.#namedPlaces.get(key);
      if (place === undefined) {
        continue;
      }
      if (place.adding) {
        const row = [...this.#body.querySelectorAll<HTMLElement>("[data-named-key]")].find((candidate) => candidate.dataset["namedKey"] === key && candidate.matches(".sheet-row"));
        const value = row?.querySelector<HTMLElement>(":scope > .sheet-value > .more-value");
        if (row === undefined || value === null || value === undefined) {
          continue;
        }
        row.classList.replace("dimmed-row", "added-row");
        value.replaceChildren(...token(name, place));
        value.classList.remove("editable-value");
        value.classList.add("pending", "reference-token");
        continue;
      }
      const drawn = this.#rendered.get(key);
      const cell = drawn?.matches(".sheet-row") === true ? drawn.querySelector<HTMLElement>(":scope > .sheet-value") : null;
      if (cell !== null && cell !== undefined) {
        const anchor = cell.querySelector<HTMLElement>(":scope > .row-anchor");
        const shown = document.createElement("span");
        shown.className = "pending";
        shown.append(...token(name, place));
        cell.replaceChildren(shown, ...(anchor === null ? [] : [anchor]));
        cell.classList.add("reference-token");
        continue;
      }
      const value = place.value === undefined ? undefined : this.#rendered.get(index.tree.nodes[place.value]!.key);
      if (value !== undefined) {
        const braced = index.tree.nodes[place.value!]!.flags?.includes("braced") === true;
        value.textContent = braced ? name : `{${name}}`;
        value.classList.remove("editable-value");
        value.classList.add("pending");
      }
    }
  }

  /**
   * What Replace with value opens for the place with `key`, whose value is a name: an editor of its
   * property's kind holding the name's preview. Nothing when the name has no preview its property's
   * editor takes, as a color outside sRGB, which would be written as the sRGB hex it maps to.
   */
  #replacementOf(key: string): { readonly target: EditTarget; readonly value: string } | undefined {
    const index = this.#index;
    const place = this.#namedPlaces.get(key);
    if (!this.#editable || index === undefined || place === undefined || place.current === undefined || place.value === undefined || this.#pendingNames.has(key)) {
      return undefined;
    }
    const preview = suggestionNamed(index.tree, place.current, place.within, place.suggestionKey)?.preview;
    if (preview === undefined) {
      return undefined;
    }
    const base = {
      at: place.value,
      key: index.tree.nodes[place.value]!.key,
      signed: true,
      detach: true,
      ...(place.property === undefined ? {} : { property: place.property })
    };
    // At a union with an implicit case, a plain value can only fill that case's field, so the preview
    // says which editor it takes. None can where the field's own type is such a union, and a case of the
    // field's type can't either: its bare name would be a case of the union.
    const field = implicitType(index, place.type, place.from);
    if (preview.kind !== "case" && field !== undefined && implicitType(index, field.type, field.from) !== undefined) {
      return undefined;
    }
    const fillsField = namedValues(index.tree, place).some((value) => value.name === place.current && value.implicit === true);
    if (preview.kind === "color") {
      const hex = preview.hex;
      return hex !== undefined && preview.outsideSrgb !== true
        ? { target: { ...base, kind: "color", value: hex, colorLiteral: true }, value: hex }
        : undefined;
    }
    const editor = editorOfType(index, place.type, undefined);
    switch (preview.kind) {
      case "number": {
        if (field === undefined && editor?.kind !== "number") {
          return undefined;
        }
        const taken = unitsInPlaceOf(index, place.value, place.type, place.from);
        const value = inUsualUnit(preview.value, taken.units, taken.usual);
        return { target: { ...base, ...taken, kind: "number", value }, value };
      }
      case "string":
        return field !== undefined || editor?.kind === "text" ? { target: { ...base, kind: "text", value: preview.value }, value: JSON.stringify(preview.value) } : undefined;
      case "boolean":
        return field !== undefined || editor?.kind === "boolean" ? { target: { ...base, kind: "boolean", value: preview.value }, value: preview.value } : undefined;
      case "case":
        return !fillsField && editor?.kind === "case" && editor.cases?.some((candidate) => candidate.name === preview.value) === true
          ? { target: { ...base, kind: "case", value: preview.value, cases: editor.cases, caseDescriptions: editor.caseDescriptions ?? [] }, value: preview.value }
          : undefined;
      default:
        return undefined;
    }
  }

  /**
   * Opens the editor of the place with `key`'s property holding its name's preview, as if the value
   * were written so; committing writes that value over the name. A boolean is written at once.
   */
  #replaceWithValue(key: string): void {
    const replacement = this.#replacementOf(key);
    if (replacement === undefined) {
      return;
    }
    const { target } = replacement;
    if (target.kind === "boolean") {
      // A boolean's editor is a toggle, so its preview is written as it is.
      this.#commitValue(target, replacement.value);
      return;
    }
    const span = this.#rendered.get(target.key);
    if (span === undefined) {
      return;
    }
    this.#targets.set(target.key, target);
    span.classList.add("replacing");
    this.#openEditor(target.key, target.kind === "color" ? undefined : target.value);
  }

  // ---- Pressing in the reading ------------------------------------------------------------

  #onPointerDown(event: PointerEvent): void {
    this.#pressedAt = { x: event.clientX, y: event.clientY };
    if ((event.target as Element).closest("button") !== null || !this.#editable || event.button !== 0) {
      return;
    }
    // A press on an item's handle drags the item once it moves; a click there selects it. A touch
    // the browser gives the fold chevron beside a handle, though it fell on the handle, is the
    // handle's.
    let handle = (event.target as Element).closest?.(".drag-handle") as HTMLElement | null | undefined;
    if ((handle === null || handle === undefined) && event.pointerType === "touch") {
      const line = (event.target as Element).closest?.(".fold")?.parentElement;
      handle = [...(line?.querySelectorAll<HTMLElement>(":scope > .drag-handle") ?? [])].find((candidate) => {
        const box = candidate.getBoundingClientRect();
        return event.clientX >= box.left && event.clientX <= box.right && event.clientY >= box.top && event.clientY <= box.bottom;
      });
    }
    const handled = handle === null || handle === undefined ? undefined : this.#index?.byKey.get(handle.dataset["dragKey"] ?? "");
    const list = handled === undefined ? undefined : itemListOf(this.#index!, handled);
    if (handle !== null && handle !== undefined && list !== undefined && this.#body.contains(handle)) {
      this.#drag = {
        key: handle.dataset["dragKey"]!,
        list,
        handle,
        pointer: event.pointerId,
        x: event.clientX,
        y: event.clientY,
        clientX: event.clientX,
        clientY: event.clientY,
        started: false,
        cancelled: false,
        rows: [],
        tops: [],
        items: [],
        gap: undefined,
        speed: 0,
        frame: undefined
      };
      return;
    }
  }

  #onPointerMove(event: PointerEvent): void {
    const drag = this.#drag;
    if (drag !== undefined && event.pointerId === drag.pointer) {
      if (drag.cancelled) {
        return;
      }
      if (!drag.started) {
        if (Math.hypot(event.clientX - drag.x, event.clientY - drag.y) < DRAG_SLOP) {
          return;
        }
        if (!this.#startDrag(drag)) {
          this.#drag = undefined;
          return;
        }
      }
      event.preventDefault();
      drag.clientX = event.clientX;
      drag.clientY = event.clientY;
      this.#dragTo(drag);
    }
  }

  /** Ends an item's drag: it moves where it was let go, unless the drag was cancelled. */
  #onPointerUp(event: PointerEvent, commit: boolean): void {
    const drag = this.#drag;
    if (drag !== undefined && event.pointerId === drag.pointer) {
      this.#drag = undefined;
      if (!drag.started) {
        return;
      }
      // The click the press makes ends the drag, and selects nothing.
      this.#ignoreClick = true;
      setTimeout(() => (this.#ignoreClick = false), 0);
      if (drag.cancelled) {
        return;
      }
      const gap = commit ? drag.gap : undefined;
      this.#clearDrag(drag);
      if (gap !== undefined) {
        this.#moveItem(drag.key, gap > drag.list.position ? gap - 1 : gap);
      }
    }
  }

  #onClick(event: MouseEvent): void {
    const target = event.target as Element;
    const details = target.closest<HTMLElement>("[data-details-action]");
    if (details !== null) {
      this.#toggleDetails(details.dataset["detailsKey"]!, details.dataset["detailsAction"] as "toggle" | "pin");
      return;
    }
    const mark = target.closest<HTMLElement>(".unset-mark");
    if (mark !== null) {
      const closed = this.#unsetClosedOnPress === mark.dataset["unsetKey"];
      this.#unsetClosedOnPress = undefined;
      if (closed) {
        return;
      }
      if (this.#unset?.element === mark.dataset["unsetKey"]) {
        this.#closeUnset(true);
      } else {
        this.#openUnset(mark);
      }
      return;
    }
    const toggle = (target.closest?.(".fold-run-head")?.querySelector(".fold") ?? target.closest?.(".fold")) as
      | HTMLElement
      | null
      | undefined;
    if (toggle !== null && toggle !== undefined && this.#body.contains(toggle)) {
      this.#toggleFold(toggle.dataset["foldKey"]!, event.altKey);
      return;
    }
    // The press that ended an item's drag, or a click inside an open field, is not a choice of
    // node.
    if (this.#ignoreClick) {
      this.#ignoreClick = false;
      return;
    }
    if (this.#session?.field?.contains(target) === true) {
      return;
    }
    // A property's named values open from their button, and a click on it while open closes them.
    const namedButton = target.closest?.(".named-values") as HTMLElement | null | undefined;
    if (namedButton !== null && namedButton !== undefined && this.#body.contains(namedButton)) {
      const key = namedButton.dataset["namedKey"]!;
      const closed = this.#namedClosedOnPress === key;
      this.#namedClosedOnPress = undefined;
      if (closed) {
        return;
      }
      if (this.#named?.place.key === key) {
        this.#closeNamed(true);
      } else {
        this.#openNamed(key);
      }
      return;
    }
    this.#namedClosedOnPress = undefined;
    // A click on a token opens the named values of its property, when it offers them.
    const tokenPlace = this.#tokenPlaceOf(target, event);
    if (tokenPlace !== undefined) {
      // A token in a folded element value opens that value first, then its property's popover.
      const nested = target.closest?.(".row-title[data-field]") == null ? undefined : target.closest?.(".nested-head[data-key]");
      const nestedKey = nested === null || nested === undefined ? undefined : keyOf(nested as HTMLElement);
      if (nestedKey !== undefined) {
        this.#openNested(nestedKey);
      }
      if (this.#offeredPlace(tokenPlace) !== undefined) {
        this.#openNamed(tokenPlace);
      }
      return;
    }
    // A row's menu opens from the mark at its end.
    const menuMark = target.closest?.(".row-menu") as HTMLElement | null | undefined;
    if (menuMark !== null && menuMark !== undefined && this.#body.contains(menuMark)) {
      const key = menuMark.dataset["menuKey"]!;
      if (this.#menuKey === key) {
        this.#closeMenu(true);
      } else {
        this.#openMenu(key, menuMark);
      }
      return;
    }
    // An unwritten property's field is no choice of node: a click on it edits its value.
    const more = target.closest?.(".more") as HTMLElement | null | undefined;
    if (more !== null && more !== undefined && this.#body.contains(more)) {
      if (target.closest?.(".editable-value") == null) {
        // A click anywhere on a dimmed row edits its value, which may be empty, as an optional one is.
        const row = target.closest?.(".dimmed-row, .added-row") as HTMLElement | null | undefined;
        const value = row?.querySelector<HTMLElement>(".editable-value");
        if (value !== null && value !== undefined) {
          if (this.#session?.target.key !== keyOf(value)) {
            this.#openEditor(keyOf(value)!);
          }
        } else if (!target.matches?.("input")) {
          (more.closest<HTMLElement>("[data-more-focus]") ?? more).focus({ preventScroll: true });
        }
        return;
      }
    }
    // A drag that selected text is a text selection, not a choice of node.
    // Chromium reports a selection inside a shadow root only through the root itself.
    const root = this.shadowRoot as (ShadowRoot & { getSelection?(): Selection | null }) | null;
    const textSelection = root?.getSelection?.() ?? this.ownerDocument.getSelection?.();
    if (textSelection !== null && textSelection !== undefined && !textSelection.isCollapsed) {
      // A hand that trembles while it clicks selects a letter or two: still a click.
      // A double- or triple-click's word or line is a selection the reader made on purpose.
      const pressed = this.#pressedAt;
      if (event.detail > 1 || pressed === undefined || Math.hypot(event.clientX - pressed.x, event.clientY - pressed.y) >= TEXT_SELECT_SLOP) {
        return;
      }
      textSelection.removeAllRanges();
    }
    // A click on an editable value edits it, as a form's field does: a field opens with the caret
    // where the click fell, a boolean toggles, and a case or a color opens its popover. Its property
    // is selected too, as any editor opened selects its property, so its tools and its menu stay
    // once the editor closes. A click anywhere else
    // in a unit, as on a property's name, selects the unit.
    const value = this.#editable ? (target.closest?.(".editable-value") as HTMLElement | null | undefined) : undefined;
    if (value !== null && value !== undefined && this.#body.contains(value)) {
      const key = keyOf(value)!;
      // The second click of a double-click would toggle a boolean back, or open an editor again.
      const closed = this.#closedOnPress === key;
      this.#closedOnPress = undefined;
      if (closed || (event.detail > 1 && this.#targets.get(key)?.kind === "boolean") || this.#session?.target.key === key) {
        return;
      }
      // A color shown in its parts: its swatch opens the picker, its opacity edits its percent.
      const colorParts = value.matches(".color-value") && value.closest(".inspector") !== null;
      if (colorParts && target.closest?.(".swatch") != null) {
        this.#pickSwatch(key, target.closest(".swatch") as HTMLElement);
        return;
      }
      this.#colorPart = colorParts && target.closest?.(".color-opacity") != null ? "opacity" : "hex";
      this.#openEditor(key);
      this.#colorPart = "hex";
      const field = this.#session?.target.key === key ? this.#session.field : undefined;
      if (field !== undefined) {
        const at = offsetAtPoint(field, event.clientX, event.clientY);
        this.#placeCaret(field, { start: at, end: at });
      }
      return;
    }
    // A click on the name of a property written on a line chooses the property, as a click on a
    // sheet's row does, for its menu.
    const name = this.#editable ? target.closest?.(".line-name, .line-equals") : undefined;
    const property = name?.closest?.(".line-property[data-key]") as HTMLElement | null | undefined;
    if (property !== null && property !== undefined && this.#body.contains(property)) {
      this.#select(keyOf(property), true);
      return;
    }
    // A click on the value a row or a folded element value is named by edits that property in its
    // inspector, opening the inspector first.
    const named = this.#editable ? (target.closest?.(".row-title[data-field]") as HTMLElement | null | undefined) : undefined;
    if (named !== null && named !== undefined && this.#body.contains(named)) {
      this.#editNamed(named);
      return;
    }
    // A click chooses the unit it falls in: the element, row or line, not a word in it. Outside
    // every unit, as in a function's body, it chooses the smallest node there.
    // An element value of a collapsed kind is chosen by its header, which opens it.
    const nested = target.closest?.(".nested-head[data-key], .nested-inspector") as HTMLElement | null | undefined;
    const collapsed = nested?.matches(".nested-head") === true && this.#plan.collapsed.has(keyOf(nested)!) ? nested : undefined;
    const chosen = collapsed ?? this.#unitUnder(event) ?? (target.closest?.("[data-key]") as HTMLElement | null | undefined);
    if (chosen !== null && chosen !== undefined && this.#body.contains(chosen)) {
      // A click on the selected row closes its inspector, and the next opens it again.
      const key = keyOf(chosen);
      if (key !== undefined && key === this.#selection && chosen.matches(".row-element") && target.closest?.(".row-head")?.parentElement === chosen) {
        this.#toggleDetails(key, "toggle");
        return;
      }
      // So does a click on the header of the selected element of a collapsed kind.
      if (key !== undefined && key === this.#selection && this.#plan.collapsed.has(key) && this.#folded.has(key) && target.closest?.(".sheet-head, .nested-head")?.closest("[data-key]") === chosen) {
        this.#toggleOpenWhileSelected(key);
        return;
      }
      this.#select(key, true);
    }
  }

  /** Opens the folded element value at `key`: one of a collapsed kind only while the selection is in it. */
  #openNested(key: string): void {
    if (this.#foldedNow().has(key) && this.#plan.collapsed.has(key) && this.#selection !== key) {
      this.#select(key, true);
    }
    if (this.#foldedNow().has(key)) {
      if (this.#plan.collapsed.has(key)) {
        this.#toggleOpenWhileSelected(key);
      } else {
        this.#toggleFold(key, false);
      }
    }
  }

  /**
   * Edits the property whose value `named` shows on a row or a folded element value: opens the
   * inspector it is in, then the property's value, or selects the property when it cannot be edited
   * in place.
   */
  #editNamed(named: HTMLElement): void {
    const field = named.dataset["field"]!;
    const nested = named.closest<HTMLElement>(".nested-head[data-key]");
    const row = named.closest<HTMLElement>(".row-element[data-key]");
    if (nested !== null) {
      this.#openNested(keyOf(nested)!);
    } else if (row !== null) {
      const key = keyOf(row)!;
      if (this.#selection !== key) {
        this.#select(key, true);
      }
      if (this.#rendered.get(key)?.querySelector(":scope > .inspector") == null) {
        this.#toggleDetails(key, "toggle");
      }
    }
    const drawn = this.#rendered.get(field);
    const value = drawn?.closest(".inspector") == null ? undefined : drawn.querySelector<HTMLElement>(".editable-value[data-key]");
    if (value !== null && value !== undefined) {
      // The caret starts at the beginning, so typing adds to the value rather than replacing it.
      const key = keyOf(value)!;
      this.#openEditor(key);
      const opened = this.#session?.target.key === key ? this.#session.field : undefined;
      if (opened !== undefined) {
        this.#placeCaret(opened, { start: 0, end: 0 });
      }
    } else if (drawn !== undefined) {
      this.#select(field, true);
    }
  }

  /** Goes into `inspector`: opens the first value it can edit, or else selects its first field. */
  #enterInspector(inspector: HTMLElement): boolean {
    const value = this.#editable ? inspector.querySelector<HTMLElement>(".editable-value[data-key]") : null;
    const first = inspector.querySelector<HTMLElement>(".sheet-row[data-key]");
    if (value !== null) {
      this.#openEditor(keyOf(value)!);
      return true;
    }
    if (first !== null) {
      this.#select(keyOf(first), true);
      this.#body.focus({ preventScroll: true });
      return true;
    }
    return false;
  }

  #onKeyDown(event: KeyboardEvent): void {
    const target = event.target as Element;
    if (!this.#body.contains(target)) {
      return;
    }
    const button = target.closest("button");
    if (button !== null) {
      // Up and Down on a focused button walk the rows, as they do from the reading.
      if ((event.key === "ArrowUp" || event.key === "ArrowDown") && !event.altKey && !event.ctrlKey && !event.metaKey) {
        event.preventDefault();
        this.#body.focus({ preventScroll: true });
        this.#stepUnit(event.key === "ArrowDown" ? "next" : "previous");
        return;
      }
      // Tab from a header's last button goes into its open inspector.
      if (event.key === "Tab" && !event.shiftKey && !event.ctrlKey && !event.metaKey && !event.altKey && (button.matches(".row-pin") || (button.matches(".row-head > .unset-mark") && button.parentElement!.querySelector(":scope > .row-pin") === null))) {
        const row = button.closest<HTMLElement>(".row-element");
        const inspector = row?.querySelector<HTMLElement>(":scope > .inspector") ?? null;
        if (inspector !== null && this.#enterInspector(inspector)) {
          event.preventDefault();
        }
      }
      return;
    }
    // The host's undo and redo, pressed in the reading, see a value still going live committed.
    if (this.#session === undefined && this.#live !== undefined && (event.ctrlKey || event.metaKey) && /^[zy]$/i.test(event.key)) {
      this.#settleLive();
    }
    // Ctrl+Space, or Alt+Escape where the system takes Ctrl+Space, opens the selected property's
    // named values, or those of the unset property whose row has the focus.
    if (this.#editable && isNamedKey(event)) {
      const row = target.closest?.(".dimmed-row[data-named-key], .added-row[data-named-key]") as HTMLElement | null | undefined;
      const key = row?.dataset["namedKey"] ?? this.#selection;
      if (key !== undefined && this.#namedPlaces.has(key)) {
        event.preventDefault();
        this.#openNamed(key);
      }
      return;
    }
    const more = target.closest?.(".more") as HTMLElement | null | undefined;
    if (more !== null && more !== undefined) {
      this.#onMoreKey(event, target as HTMLElement);
      return;
    }
    // The context menu key, or Shift+F10, opens the selected row's or item's menu.
    if (this.#editable && (event.key === "ContextMenu" || (event.key === "F10" && event.shiftKey))) {
      const mark = [...this.#body.querySelectorAll<HTMLElement>(".row-menu")].find(
        (candidate) => this.#selection !== undefined && candidate.dataset["menuKey"] === this.#selection
      );
      if (mark !== undefined) {
        event.preventDefault();
        this.#openMenu(this.#selection!, mark);
      }
      return;
    }
    if (event.key === "Escape" && this.#drag?.started === true && !this.#drag.cancelled) {
      event.preventDefault();
      this.#cancelDrag();
      return;
    }
    // Alt+Up and Alt+Down move the selected item of a list within it.
    if (this.#editable && event.altKey && !event.ctrlKey && !event.metaKey && (event.key === "ArrowUp" || event.key === "ArrowDown")) {
      const action = this.#itemAction(this.#selection);
      if (action !== undefined && action.count >= 2) {
        event.preventDefault();
        this.#moveItem(this.#selection!, action.position + (event.key === "ArrowDown" ? 1 : -1));
        return;
      }
    }
    // The units read as a tree: up and down walk its rows, left goes to the unit that holds this one,
    // and right into the first one it holds.
    const moves = { ArrowDown: "next", ArrowUp: "previous", ArrowLeft: "out", ArrowRight: "in" } as const;
    const move = moves[event.key as keyof typeof moves];
    if (move !== undefined) {
      event.preventDefault();
      this.#stepUnit(move);
      return;
    }
    if (event.key === "Escape") {
      this.#closeCard();
      return;
    }
    // Cmd+Backspace leaves out the selected row's property, as Delete does: a Mac laptop's delete
    // key is Backspace.
    if (this.#editable && event.key === "Backspace" && event.metaKey && !event.ctrlKey && !event.altKey) {
      if (this.#removeSelected()) {
        event.preventDefault();
      }
      return;
    }
    // Tab from a selected row goes to its mark of what it does not set, then its pin, and from there
    // into its open inspector; a row without either goes straight into the inspector.
    if (event.key === "Tab" && !event.shiftKey && !event.ctrlKey && !event.metaKey && !event.altKey && target === this.#body && this.#selection !== undefined) {
      const row = this.#rendered.get(this.#selection);
      if (row?.matches(".row-element") === true) {
        const pin = row.querySelector<HTMLElement>(":scope > .row-head > :is(.unset-mark, .row-pin)");
        const inspector = row.querySelector<HTMLElement>(":scope > .inspector");
        if (pin !== null) {
          event.preventDefault();
          pin.focus();
          return;
        }
        if (inspector !== null && this.#enterInspector(inspector)) {
          event.preventDefault();
          return;
        }
      }
    }
    // Enter on a selected row closes its inspector, and opens it again.
    if (event.key === "Enter" && !event.ctrlKey && !event.metaKey && !event.altKey && this.#selection !== undefined && this.#rendered.get(this.#selection)?.matches(".row-element") === true) {
      event.preventDefault();
      this.#toggleDetails(this.#selection, "toggle");
      return;
    }
    // Enter or F2 opens the selected unit's first value, Space toggles its boolean, and Delete leaves
    // out its property. Ctrl or Cmd with Z or Y are the host's, for its undo.
    if (this.#editable && !event.ctrlKey && !event.metaKey && !event.altKey) {
      if (event.key === "Enter" || event.key === "F2") {
        if (this.#openSelected(event.key === "Enter")) {
          event.preventDefault();
        }
        return;
      }
      if (event.key === " ") {
        const unit = this.#selectedUnit();
        const toggle = unit === undefined ? undefined : this.#unitValues(unit).find((value) => this.#targets.get(keyOf(value)!)?.kind === "boolean");
        if (toggle !== undefined) {
          event.preventDefault();
          // As Enter on the selected unit does, Space keeps the selection.
          this.#openEditor(keyOf(toggle)!, undefined, undefined, false);
        }
        return;
      }
      // Not Backspace, which a reader who meant to change the text would press.
      if (event.key === "Delete") {
        if (this.#removeSelected()) {
          event.preventDefault();
        }
        return;
      }
    }
    // `+` lists what the element the selection is in does not set.
    if (event.key === "+" && !event.ctrlKey && !event.metaKey && !event.altKey) {
      const mark = this.#unsetMarkOf(this.#selection);
      if (mark !== undefined) {
        event.preventDefault();
        this.#openUnset(mark);
      }
      return;
    }
    // `i` shows the selected unit's card, and tells a screen reader what it says.
    if (event.key === "i" && !event.ctrlKey && !event.metaKey && !event.altKey && this.#selection !== undefined) {
      const drawn = this.#rendered.get(this.#selection);
      const anchor = drawn?.matches(".sheet") === true ? (drawn.querySelector<HTMLElement>(":scope > .sheet-head") ?? drawn) : drawn;
      if (anchor !== undefined) {
        event.preventDefault();
        const said = this.#openCard(this.#selection, anchor, true);
        if (said === undefined) {
          // A card for anything else would seem to answer for this.
          this.#closeCard();
        }
        this.#announcer.textContent = said ?? "No information";
      }
    }
  }

  /** The name or value `target` is in, which the reading marks with the key of what it describes. */
  #hoverTargetOf(target: EventTarget | null): HTMLElement | undefined {
    const found = (target as Element | null)?.closest?.("[data-hover]") as HTMLElement | null | undefined;
    return found !== null && found !== undefined && this.#body.contains(found) ? found : undefined;
  }

  /**
   * Notes that the pointer is over `target`, or over nothing that has a card: the card opens once it
   * has rested there, and an open card for anything else closes after a moment's grace.
   */
  #point(target: HTMLElement | undefined): void {
    if (this.#drag?.started === true) {
      return;
    }
    const key = target?.dataset["hover"];
    if (key === this.#pointedKey) {
      return;
    }
    this.#pointedKey = key;
    clearTimeout(this.#cardOpenTimer);
    if (key !== this.#cardQuietKey) {
      this.#cardQuietKey = undefined;
    }
    if (this.#session !== undefined || this.#cardQuietKey !== undefined || this.#cardStillAt !== undefined) {
      if (!this.#card.hidden && !this.#cardByKeyboard && key !== this.#cardKey) {
        this.#closeCardSoon();
      }
      return;
    }
    if (key !== undefined && key === this.#cardKey) {
      clearTimeout(this.#cardCloseTimer);
      return;
    }
    if (!this.#card.hidden && !this.#cardByKeyboard) {
      this.#closeCardSoon();
    }
    if (target !== undefined && key !== undefined) {
      const warm = !this.#card.hidden || Date.now() < this.#cardWarmUntil;
      this.#cardOpenTimer = setTimeout(() => this.#openCard(key, target, false), warm ? CARD_WARM_DELAY : CARD_DELAY);
    }
  }

  /**
   * Closes the card, and keeps one from opening for what the pointer is over until it moves onto
   * something else: a press or a scroll means the reader is doing something, not asking what it is.
   */
  #quietCards(scrolled = false): void {
    this.#closeCard();
    this.#cardQuietKey = this.#pointedKey;
    this.#cardWarmUntil = 0;
    if (scrolled && this.#pointerAt !== undefined) {
      this.#cardStillAt = this.#pointerAt;
    }
  }

  /**
   * Notes where the pointer is, and once it moves from where it stood when the reading scrolled,
   * lets what it is over open a card again, as if it had just arrived there.
   */
  #pointerMoved(event: PointerEvent): void {
    this.#pointerAt = { x: event.clientX, y: event.clientY };
    const still = this.#cardStillAt;
    if (still === undefined || (still.x === event.clientX && still.y === event.clientY)) {
      return;
    }
    this.#cardStillAt = undefined;
    this.#pointedKey = undefined;
    this.#point(event.buttons > 0 ? undefined : this.#hoverTargetOf(event.target));
  }

  /**
   * Opens the card of the node with `key` against `anchor`, which draws it, and answers what the card
   * says, as words. Nothing opens, and nothing is answered, when the tree says nothing about it.
   */
  #openCard(key: string, anchor: HTMLElement, byKeyboard: boolean): string | undefined {
    const index = this.#index;
    const at = index?.byKey.get(key);
    const card = index === undefined || at === undefined ? this.#moreCards.get(key) : cardOf(index, at);
    if (card === undefined || !this.#body.contains(anchor)) {
      return undefined;
    }
    clearTimeout(this.#cardCloseTimer);
    this.#fillCard(card);
    // A handle or a scrubbed label says what dragging it does, quietly, after what it is.
    const hinted = anchor.classList.contains("drag-handle")
      ? "Drag to reorder"
      : anchor.classList.contains("scrubbable")
        ? "Drag sideways to change; Shift for 10 steps, Alt for a tenth"
        : undefined;
    if (hinted !== undefined) {
      const hint = this.ownerDocument.createElement("div");
      hint.className = "card-hint";
      hint.textContent = hinted;
      this.#card.append(hint);
    }
    this.#cardKey = key;
    this.#cardByKeyboard = byKeyboard;
    this.#card.hidden = false;
    this.#placeCard(anchor);
    // A scroller inside a host's shadow root does not tell the document it scrolled.
    const scroller = this.#scrollPort().element;
    if (scroller !== this.#cardScroller) {
      this.#cardScroller?.removeEventListener("scroll", this.#onDocumentScroll);
      this.#cardScroller = scroller;
      scroller.addEventListener("scroll", this.#onDocumentScroll);
    }
    const doc = (this.#card.querySelector(".card-doc")?.textContent ?? "").trim();
    const titled = card.kind === undefined ? card.signature : `${card.kind} ${card.signature}`;
    const named = card.detail === undefined ? titled : `${titled}, ${card.detail}`;
    return `${named}${doc === "" ? "" : `. ${doc}`}`.replace(/\s+/g, " ");
  }

  /** Puts `card`'s signature, or its title, and its doc in the hover card. */
  #fillCard(card: Card): void {
    const document = this.ownerDocument;
    const signature = document.createElement("div");
    signature.className = card.title === true ? "card-title" : "card-signature";
    signature.textContent = card.signature;
    if (card.kind !== undefined) {
      const chip = document.createElement("span");
      chip.className = "card-kind";
      chip.textContent = card.kind;
      signature.prepend(chip, " ");
    }
    if (card.detail !== undefined) {
      const detail = document.createElement("span");
      detail.className = "card-detail";
      detail.textContent = card.detail;
      signature.append(" ", detail);
    }
    this.#card.replaceChildren(signature);
    if (card.doc !== undefined) {
      const doc = document.createElement("div");
      doc.className = "card-doc";
      doc.append(this.#renderDoc(card.doc));
      this.#card.append(doc);
    }
  }

  /** A doc's Markdown as the host renders it, or as the built-in renderer does. */
  #renderDoc(markdown: string): Node {
    if (this.#markdown !== undefined) {
      try {
        const rendered = this.#markdown(markdown) as Node | null | undefined;
        if (rendered !== null && rendered !== undefined && typeof rendered.nodeType === "number") {
          return rendered;
        }
      } catch {
        // A host renderer that fails leaves the doc to the built-in one.
      }
    }
    return renderMarkdown(this.ownerDocument, markdown);
  }

  /**
   * Places the card, or a popover, below `anchor`, or above it where there is no room below, inside
   * the element's box and what of it is in view.
   */
  #placeCard(anchor: HTMLElement, card: HTMLElement = this.#card): void {
    // Measured from the frame's corner, so its width is not cut by where it last stood.
    card.style.left = "0px";
    card.style.top = "0px";
    const frame = this.#frame.getBoundingClientRect();
    const box = this.getBoundingClientRect();
    const port = this.#scrollPort();
    const top = Math.max(box.top, port.top);
    // A popover may run past the reading's end, over the room below it, as a menu does.
    const bottom = card === this.#card ? Math.min(box.bottom, port.top + port.height) : port.top + port.height;
    const target = anchor.getBoundingClientRect();
    const size = card.getBoundingClientRect();
    let y = target.bottom + CARD_GAP;
    if (y + size.height > bottom && target.top - CARD_GAP - size.height >= top) {
      y = target.top - CARD_GAP - size.height;
    }
    y = Math.max(top, Math.min(y, bottom - size.height));
    // An anchor wrapped over two lines starts where its first line does, not at the line's start.
    const first = anchor.getClientRects()[0] ?? target;
    let start = first.left;
    if (card === this.#card) {
      // A hover card starts just past what it describes, so it covers the line below it only from
      // there on and the labels down the left stay readable while the reader scans. Past a wide
      // anchor, such as a doc line, it starts just past the pointer instead (a card opened from the
      // keyboard has no pointer, so it starts past the anchor and is kept inside the box).
      const pointer = this.#cardByKeyboard ? undefined : this.#pointerX;
      start =
        first.width > CARD_WIDE && pointer !== undefined && pointer >= first.left && pointer <= first.right
          ? pointer + CARD_POINTER_SHIFT
          : first.right + CARD_SHIFT;
    }
    const x = Math.max(box.left, Math.min(start, box.right - size.width));
    card.style.left = `${x - frame.left}px`;
    card.style.top = `${y - frame.top}px`;
  }

  /**
   * Hides the card after a moment, unless the pointer reaches it or what it describes first. A card
   * waiting to open for what the pointer moved onto still opens.
   */
  #closeCardSoon(): void {
    clearTimeout(this.#cardCloseTimer);
    this.#cardCloseTimer = setTimeout(() => this.#hideCard(), CARD_GRACE);
  }

  /** Closes the card, and any card waiting to open: on Escape, a scroll, a click or a new reading. */
  #closeCard(): void {
    clearTimeout(this.#cardOpenTimer);
    this.#hideCard();
  }

  #hideCard(): void {
    clearTimeout(this.#cardCloseTimer);
    if (this.#card !== undefined && !this.#card.hidden) {
      this.#cardWarmUntil = Date.now() + CARD_WARM;
    }
    this.#cardScroller?.removeEventListener("scroll", this.#onDocumentScroll);
    this.#cardScroller = undefined;
    this.#cardKey = undefined;
    this.#cardByKeyboard = false;
    if (this.#card !== undefined && !this.#card.hidden) {
      this.#card.hidden = true;
      this.#card.replaceChildren();
    }
  }
}

/**
 * Defines `<nx-viewer>` in `registry`, the page's by default. Importing this module already does
 * it where there is a DOM; calling it again is harmless.
 */
export function defineNxViewerElement(
  registry: CustomElementRegistry | undefined = globalThis.customElements
): void {
  if (registry !== undefined && registry.get(NX_VIEWER_TAG) === undefined) {
    registry.define(NX_VIEWER_TAG, NxViewerElement);
  }
}

defineNxViewerElement();

declare global {
  interface HTMLElementTagNameMap {
    "nx-viewer": NxViewerElement;
  }
}

/**
 * The text a field holds. A browser keeps a line break after a field's last line break so the empty
 * line it starts can hold the caret, so a field's text ending in a line break has one more than the
 * value: that one is not part of it.
 */
function fieldText(field: HTMLElement): string {
  const text = field.textContent ?? "";
  return text.endsWith("\n") ? text.slice(0, -1) : text;
}

/** `text` as a field holds it: with the line break a browser keeps after a last line break. */
function withEndOfLines(text: string): string {
  return text.endsWith("\n") ? `${text}\n` : text;
}
