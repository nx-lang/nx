/**
 * What `DomApplier` and the session entry's `DomSink` share: the external-component contract, the
 * setter table, the namespaces, and the capture-phase delegation of `listen`. Each side reads its
 * own value form down to an {@link AttrValue} and hands it to the same setters, so the two render
 * a field the same way by construction.
 */

import { ValueKind, type DispatchValue } from "@nx-lang/value-stream";

/** A field value as an external-component factory sees it. */
export type HostField =
  | null
  | boolean
  | bigint
  | number
  | string
  | Node
  | Handler
  | readonly HostField[]
  | { readonly [name: string]: HostField };

/** A handler field's value: the token to dispatch and the name of its action type. */
export interface Handler {
  readonly token: number;
  readonly action: string;
}

/** An action field's value as a factory passes it to `dispatch`. */
export type DispatchArg = boolean | bigint | number | string | readonly DispatchArg[] | DispatchValue;

/**
 * What `listen` calls with the event to build the action: the action's fields by name, or `null` to
 * send nothing for this event.
 */
export type ListenArgs = (event: Event) => Readonly<Record<string, DispatchArg>> | null;

/** What a factory receives. `fields` is always current. */
export interface ExternalContext {
  /** The external component's type name. */
  readonly type: string;
  /** The node's fields by name: nodes as their DOM nodes, cases as their names, `empty` as `[]`. */
  readonly fields: Readonly<Record<string, HostField>>;
  /**
   * Sends a dispatch for the handler in field `field`, with an action value built from `args` by
   * the action type's field names. Returns `false`, sending nothing, when the field holds no
   * handler, or when the node has been freed or the session reset.
   */
  dispatch(field: string, args?: Readonly<Record<string, DispatchArg>>): boolean;
  /**
   * Makes an event of `type` on `element` dispatch the handler in `field`, with the action built
   * from what `args(event)` gives, or with no fields when `args` is left out. It adds no listener
   * to the element: the container has one capture-phase listener per event type. A bubbling event
   * dispatches for the nearest listening element from its target up to the container, and one that
   * does not bubble only when its target itself listens. A later `listen` of the same element and
   * type replaces the earlier one. Once the node has been freed, the session reset or the mount
   * taken down, it does nothing.
   */
  listen(element: Element, type: string, field: string, args?: ListenArgs): void;
}

/** What a factory returns: its DOM node, and how it follows field changes. */
export interface ExternalView {
  readonly node: Node;
  /** Called once at the end of a batch that changed the node's fields. */
  update?(fields: Readonly<Record<string, HostField>>): void;
  /** Called when the node is freed or the session resets. */
  dispose?(): void;
}

export type ExternalFactory = (context: ExternalContext) => ExternalView | Node;

export const NAMESPACES = [
  "http://www.w3.org/1999/xhtml",
  "http://www.w3.org/2000/svg",
  "http://www.w3.org/1998/Math/MathML"
];
export const FORM_TAGS = new Set(["input", "select", "textarea", "option"]);
export const PROPERTY_FIELDS = new Set(["value", "checked", "selected"]);

/**
 * A field value as the setter table reads it: a bool as itself, an int, a float, a case or a
 * string as its text, and anything else (`absent`, `empty`, a list, a record, a node) as `null`.
 */
export type AttrValue = string | boolean | null;

export type Setter = (el: Element, value: AttrValue) => void;

/** Whether a field is a property on its element: `value`, `checked` and `selected` of a form element. */
export function isProperty(htmlTag: string, name: string): boolean {
  return PROPERTY_FIELDS.has(name) && FORM_TAGS.has(htmlTag);
}

/**
 * One field's setter, following the spec's setter table, or `null` for a field that is not
 * rendered. `htmlTag` is the element's tag in the HTML namespace and empty in the others.
 * `deferSelect` takes a `select`'s `value`, which is set once its options exist.
 */
export function makeSetter(
  htmlTag: string,
  name: string,
  valueKind: number,
  deferSelect: (el: Element, value: AttrValue) => void
): Setter | null {
  if (
    valueKind === ValueKind.node ||
    valueKind === ValueKind.record ||
    valueKind === ValueKind.handler ||
    valueKind === ValueKind.function
  ) {
    return null;
  }
  if (isProperty(htmlTag, name)) {
    if (name === "value") {
      if (htmlTag === "select") {
        return deferSelect;
      }
      return (el, value) => {
        (el as HTMLInputElement).value = propertyText(value);
      };
    }
    return (el, value) => {
      (el as unknown as Record<string, boolean>)[name] = value === true;
    };
  }
  if (name === "class" && htmlTag !== "") {
    // `className` is the `class` attribute of an HTML element, and quicker to set.
    return (el, value) => {
      if (typeof value === "string") {
        (el as HTMLElement).className = value;
      } else if (value === true) {
        el.setAttribute(name, "");
      } else {
        el.removeAttribute(name);
      }
    };
  }
  return (el, value) => {
    if (typeof value === "string") {
      el.setAttribute(name, value);
    } else if (value === true) {
      el.setAttribute(name, "");
    } else {
      // `false` and a value the table does not map remove the attribute, so the attribute never
      // shows a value the field no longer holds.
      el.removeAttribute(name);
    }
  };
}

/** The text a `value` property takes. */
export function propertyText(value: AttrValue): string {
  return typeof value === "string" ? value : "";
}

/** One listening element's entry: what an event of its type sends. */
type Fire = (event: Event) => void;

/**
 * The container's delegation of `listen`: one capture-phase listener per event type, and for each
 * listening element what an event of each type sends. Capture runs before the element's own
 * listeners, so a factory's `stopPropagation` does not stop a delegated dispatch, and events that
 * do not bubble (`focus`, `blur`, `mouseenter`) reach the container too.
 *
 * It sees only events that reach the container: a listened element that is not inside the
 * container when its event fires (a dialog appended to `document.body`) sends nothing. It walks the
 * event's composed path, so an element inside an open shadow root in the container is found; one
 * inside a closed shadow root is not, and an event that is not composed does not leave its shadow
 * tree.
 */
export class Delegation {
  private readonly types = new Set<string>();
  private listening = new WeakMap<EventTarget, Map<string, Fire>>();

  constructor(private readonly container: Element) {}

  /** The event types the container listens for. */
  get listenedTypes(): readonly string[] {
    return [...this.types];
  }

  listen(element: Element, type: string, fire: Fire): void {
    let byType = this.listening.get(element);
    if (byType === undefined) {
      byType = new Map();
      this.listening.set(element, byType);
    }
    byType.set(type, fire);
    if (!this.types.has(type)) {
      this.types.add(type);
      this.container.addEventListener(type, this.handle, true);
    }
  }

  /** Removes the container's listeners and forgets every listened element. */
  dispose(): void {
    for (const type of this.types) {
      this.container.removeEventListener(type, this.handle, true);
    }
    this.types.clear();
    this.listening = new WeakMap();
  }

  private readonly handle = (event: Event): void => {
    const type = event.type;
    // The composed path holds an open shadow tree's elements, where `target` is retargeted to the
    // shadow host.
    const path = event.composedPath();
    if (!event.bubbles) {
      // As a listener on the element would: a wrapper is not told of a descendant's focus.
      const target = path[0] ?? event.target;
      const fire = target === null ? undefined : this.listening.get(target)?.get(type);
      fire?.(event);
      return;
    }
    for (const at of path) {
      if (at === this.container) {
        return;
      }
      const fire = this.listening.get(at)?.get(type);
      if (fire !== undefined) {
        fire(event);
        return;
      }
    }
  };
}

/** The default error report: `reportError` where the platform defines it, `console.error` where not (Node 22). */
export function defaultReport(error: unknown): void {
  const report = (globalThis as { reportError?: (error: unknown) => void }).reportError;
  if (typeof report === "function") {
    report(error);
  } else {
    console.error(error);
  }
}

/**
 * Calls `report` with `error`. What `report` itself throws goes to {@link defaultReport}, so an
 * `onError` that throws cannot fail the reset or teardown it is told of.
 */
export function reportSafely(report: (error: unknown) => void, error: unknown): void {
  try {
    report(error);
  } catch (thrown) {
    defaultReport(thrown);
  }
}

/**
 * Calls `dispose` on each view, going on past one that throws, and returns the first error thrown,
 * or `undefined` with `failed` false when none threw.
 */
export function disposeAll(views: Iterable<ExternalView | undefined>): { failed: boolean; error: unknown } {
  let failed = false;
  let error: unknown;
  for (const view of views) {
    try {
      view?.dispose?.();
    } catch (thrown) {
      if (!failed) {
        failed = true;
        error = thrown;
      }
    }
  }
  return { failed, error };
}

/** The fields `args` gives for an event, or `null` when it says to send nothing. */
export function listenedArgs(
  args: ListenArgs | undefined,
  event: Event
): Readonly<Record<string, DispatchArg>> | null {
  return args === undefined ? {} : args(event);
}

/** A factory's argument as the dispatch value it stands for. */
export function dispatchValue(arg: DispatchArg): DispatchValue {
  switch (typeof arg) {
    case "boolean":
      return { kind: "bool", value: arg };
    case "bigint":
      return { kind: "int", value: arg };
    case "number":
      return { kind: "float", value: arg };
    case "string":
      return { kind: "string", value: arg };
  }
  if (Array.isArray(arg)) {
    return arg.length === 0 ? { kind: "empty" } : { kind: "list", items: (arg as DispatchArg[]).map(dispatchValue) };
  }
  return arg as DispatchValue;
}
