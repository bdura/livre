// A menu under a button: opening, closing and moving through its entries, by pointer and
// by keyboard. The document control's menu, and the phone bar's "⋯" menu. What an entry
// does is the caller's.

/** The menu as the page drives it once mounted. */
export interface DocumentMenu {
  /** Open the menu and focus its current entry, as a click on the control does. */
  open(): void;
  /** Close the menu; focus returns to the control if it was in the menu. */
  close(): void;
}

/**
 * Mount the menu `popup` under the control `button`, both inside `root`. A click on the
 * control, or Enter or Space, toggles the menu; ArrowDown opens it. Opening focuses the
 * current entry (the checked radio, or the first). In the menu, the arrow keys, Home and End
 * move between the entries of its `role="menu"` element, skipping hidden ones; Escape closes
 * it and focuses the control. A click outside `root` closes it, focusing the control unless
 * the click focused another control; focus leaving `root`, as Tab past the link field, also
 * closes it. Picking an entry closes the menu, focuses the control, then calls `onPick` with
 * it; an entry marked `data-keep-open`, a toggle say, leaves the menu open and keeps the
 * focus.
 */
export function mountDocumentMenu(
  root: HTMLElement,
  button: HTMLButtonElement,
  popup: HTMLElement,
  onPick: (entry: HTMLElement) => void,
): DocumentMenu {
  const list = popup.querySelector<HTMLElement>('[role="menu"]');
  if (list === null) throw new Error("the document menu has no role=menu element");

  const entries = () =>
    [...list.querySelectorAll<HTMLElement>('[role^="menuitem"]')].filter(
      (entry) => entry.closest("[hidden]") === null,
    );
  const isOpen = () => !popup.hidden;

  function open(): void {
    popup.hidden = false;
    button.setAttribute("aria-expanded", "true");
    const all = entries();
    const current =
      all.find((entry) => entry.matches('[role="menuitemradio"][aria-checked="true"]')) ?? all[0];
    current?.focus();
  }

  function hide(): void {
    popup.hidden = true;
    button.setAttribute("aria-expanded", "false");
  }

  function close(): void {
    if (!isOpen()) return;
    const focused = popup.contains(document.activeElement);
    hide();
    if (focused) button.focus();
  }

  button.addEventListener("click", () => (isOpen() ? close() : open()));
  button.addEventListener("keydown", (event) => {
    // Enter and Space reach `click` on their own.
    if (event.key !== "ArrowDown") return;
    event.preventDefault();
    open();
  });

  list.addEventListener("click", (event) => {
    const entry =
      event.target instanceof Element ? event.target.closest('[role^="menuitem"]') : null;
    if (!(entry instanceof HTMLElement)) return;
    if (entry.hasAttribute("data-keep-open")) return onPick(entry);
    hide();
    button.focus();
    onPick(entry);
  });

  list.addEventListener("keydown", (event) => {
    const all = entries();
    const at = all.indexOf(document.activeElement as HTMLElement);
    let next: HTMLElement | undefined;
    if (event.key === "ArrowDown") next = all[(at + 1) % all.length];
    else if (event.key === "ArrowUp") next = all[(at - 1 + all.length) % all.length];
    else if (event.key === "Home") next = all[0];
    else if (event.key === "End") next = all.at(-1);
    else return;
    event.preventDefault();
    next?.focus();
  });

  root.addEventListener("keydown", (event) => {
    if (event.key !== "Escape" || !isOpen()) return;
    // Not also the page's own Escape, which releases a pinned group.
    event.stopPropagation();
    hide();
    button.focus();
  });

  root.addEventListener("focusout", (event) => {
    // Null when the window loses focus or a click lands on nothing focusable: the click
    // handler below decides then.
    if (event.relatedTarget instanceof Node && !root.contains(event.relatedTarget)) close();
  });

  document.addEventListener("click", (event) => {
    if (!isOpen() || (event.target instanceof Node && root.contains(event.target))) return;
    const focused = document.activeElement;
    hide();
    // A click on another control keeps the focus it gave that control.
    if (focused === null || focused === document.body || root.contains(focused)) button.focus();
  });

  return { open, close };
}
