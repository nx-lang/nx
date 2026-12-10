/**
 * A structural dump of a container for the DOM equivalence tests: every node on its own line, so
 * that what serialization hides shows. Elements carry their namespace, sorted attributes, and the
 * `value`, `checked` and `selected` properties of form elements; each text node and comment is its
 * own line with its data quoted, so adjacent and empty text nodes, and placeholders, are seen.
 */
export function structure(container: Node): string {
  const lines: string[] = [];
  const walk = (node: Node, depth: number): void => {
    const indent = "  ".repeat(depth);
    switch (node.nodeType) {
      case 1: {
        const el = node as Element;
        const attributes = [...el.attributes]
          .map((a) => `${a.namespaceURI === null ? "" : `{${a.namespaceURI}}`}${a.name}=${JSON.stringify(a.value)}`)
          .sort();
        const properties: string[] = [];
        const tag = el.namespaceURI === "http://www.w3.org/1999/xhtml" ? el.localName : "";
        if (tag === "input" || tag === "select" || tag === "textarea" || tag === "option") {
          const form = el as HTMLInputElement;
          properties.push(`.value=${JSON.stringify(form.value)}`);
          if (tag === "input") {
            properties.push(`.checked=${form.checked}`);
          }
          if (tag === "option") {
            properties.push(`.selected=${(el as HTMLOptionElement).selected}`);
          }
        }
        lines.push(`${indent}<{${el.namespaceURI}}${el.localName} ${[...attributes, ...properties].join(" ")}>`);
        break;
      }
      case 3:
        lines.push(`${indent}#text ${JSON.stringify((node as Text).data)}`);
        break;
      case 8:
        lines.push(`${indent}#comment ${JSON.stringify((node as Comment).data)}`);
        break;
      default:
        lines.push(`${indent}#node ${node.nodeType}`);
    }
    for (const child of node.childNodes) {
      walk(child, depth + 1);
    }
  };
  for (const child of container.childNodes) {
    walk(child, 0);
  }
  return lines.join("\n");
}
