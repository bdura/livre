// The page's element lookup, shared by its modules.

/** The element `id`, which the page must hold as a `kind`. */
export function $<T extends Element>(id: string, kind: abstract new () => T): T {
  const node = document.getElementById(id);
  if (!(node instanceof kind)) throw new Error(`#${id} is missing or not a ${kind.name}`);
  return node;
}
