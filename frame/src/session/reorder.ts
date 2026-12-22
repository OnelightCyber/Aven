import { duration, easing } from "$shared/lib/motion";

/**
 * Reordering a list in place. The rows it passes slide aside to open a slot
 * for the row being dragged, which waits in that slot as a placeholder while
 * a card of it follows the pointer; all by transform, so the list never lays
 * itself out while a finger is down. Nothing is committed
 * until the drop; then the transforms are held until the reordered list
 * arrives and hands its rows to the list's own motion, which lands each one
 * from wherever it is drawn.
 *
 * Folders are rows of the same list, their tabs the rows below them. A row
 * between two of a folder's tabs goes into it; at the folder's end, where the
 * slot could mean either, the half of the slot the pointer is in decides, and
 * the row steps in or out to show it. On the middle of a folder with nothing
 * shown below it, the row goes into that folder.
 */

const KEY = "data-motion-key";

/** How far a folder's rows stand in from the others. */
const NEST = "13px";
/** The part of a folder's row, either side of its middle, that means into it. */
const INTO = 0.28;
/** How far a row in its own place travels before that means another folder. */
const LEAVE = 0.25;

type Slot = {
  element: HTMLElement;
  rect: DOMRect;
  /** The folder this row is of, when it is a folder's own. */
  folder: string | null;
  /** The folder it is in. */
  parent: string | null;
};

type Landing = { changed: boolean; folder: string | null; before: string | null };

/** The tab of a row, or the first of a split's. */
function tabIn(row: HTMLElement): string | null {
  const tab = row.dataset.avenTabId ? row : row.querySelector<HTMLElement>("[data-aven-tab-id]");
  return tab?.dataset.avenTabId ?? null;
}

export class Reorder {
  #slots: Slot[];
  #from: number;
  #index: number;
  #startY: number;
  #step: number;
  #reach: number;
  #inside = false;
  /** The folder's row the drop would go into. */
  #into: Slot | null = null;
  /** The folder the slot the row waits in belongs to. */
  #folder: string | null;

  private constructor(slots: Slot[], from: number, startY: number, step: number, reach: number) {
    this.#slots = slots;
    this.#from = from;
    this.#index = from;
    this.#startY = startY;
    this.#step = step;
    this.#reach = reach;
    this.#folder = slots[from]!.parent;
  }

  /** Starts a reorder of the direct row `key` in `list`, or declines when
   *  the row is not one the list can reorder by itself. */
  static begin(
    list: HTMLElement | undefined,
    key: string,
    pointerY: number,
    region?: HTMLElement,
  ): Reorder | null {
    if (!list) return null;
    const slots = [...list.querySelectorAll<HTMLElement>(`:scope > [${KEY}]`)]
      .filter((element) => element.getClientRects().length > 0)
      .map((element) => ({
        element,
        rect: element.getBoundingClientRect(),
        folder: element.dataset.folderId ?? null,
        parent: element.dataset.parentFolder ?? null,
      }));
    const from = slots.findIndex((slot) => slot.element.getAttribute(KEY) === key);
    if (from < 0 || slots.length < 2) return null;
    const next = slots[from + 1] ?? slots[from - 1]!;
    const step =
      from + 1 < slots.length
        ? next.rect.top - slots[from]!.rect.top
        : slots[from]!.rect.top - next.rect.top;
    const motion = `transform ${duration("base")}ms ${easing("emphasized")}`;
    // The dragged row steps from slot to slot with the rest; only its dimming
    // eases in.
    const lift = ["opacity"]
      .map((property) => `${property} ${duration("fast")}ms ${easing("out")}`)
      .join(", ");
    for (const [index, slot] of slots.entries()) {
      slot.element.style.transition = index === from ? `${lift}, ${motion}` : motion;
    }
    const dragged = slots[from]!.element;
    dragged.dataset.lifted = "";
    // Past the last row the list's own space still means the end of it.
    const reach = Math.max(slots.at(-1)!.rect.bottom, region?.getBoundingClientRect().bottom ?? 0);
    return new Reorder(slots, from, pointerY, Math.abs(step), reach);
  }

  /** Follows the pointer. Returns whether it is over the list, where a drop
   *  reorders; elsewhere the list rests and the drop means something else. */
  update(x: number, y: number): boolean {
    const first = this.#slots[0]!.rect;
    const last = this.#slots.at(-1)!.rect;
    const inside =
      x >= first.left - 12 &&
      x <= first.right + 12 &&
      y >= first.top - this.#step / 2 &&
      y <= Math.max(last.bottom + this.#step / 2, this.#reach);
    const dragged = this.#slots[this.#from]!;
    if (!inside) {
      if (this.#inside) this.#rest();
      this.#inside = false;
      return false;
    }
    this.#inside = true;
    dragged.element.dataset.lifted = "";

    // Where the row would land if let go decides the slot; the row itself
    // waits there.
    const travel = Math.max(
      first.top - dragged.rect.top,
      Math.min(last.top - dragged.rect.top, y - this.#startY),
    );
    const centre = dragged.rect.top + dragged.rect.height / 2 + travel;
    let index = 0;
    for (const [at, slot] of this.#slots.entries()) {
      if (at === this.#from) continue;
      // A tie counts as passed: travel stops with the row's centre on the
      // last row's, and the end of the list must still be reachable.
      if (slot.rect.top + slot.rect.height / 2 <= centre) index += 1;
    }
    this.#aim(this.#holder(dragged.rect.top + dragged.rect.height / 2 + y - this.#startY));
    // The folder being entered stays put under the pointer.
    if (this.#into) {
      const at = this.#slots.indexOf(this.#into);
      index = this.#from < at ? at - 1 : at + 1;
    }
    this.#folder = this.#into ? dragged.parent : this.#nested(index, y);
    dragged.element.style.setProperty(
      "--nest-shift",
      (this.#folder === null) === (dragged.parent === null)
        ? "0px"
        : this.#folder === null
          ? `-${NEST}`
          : NEST,
    );
    dragged.element.style.transform =
      index === this.#from ? "" : `translateY(${(index - this.#from) * this.#step}px)`;
    this.#index = index;
    for (const [at, slot] of this.#slots.entries()) {
      if (at === this.#from) continue;
      const shift =
        at > this.#from && at <= index
          ? -this.#step
          : at < this.#from && at >= index
            ? this.#step
            : 0;
      slot.element.style.transform = shift === 0 ? "" : `translateY(${shift}px)`;
    }
    return true;
  }

  /** The slot the dragged row would take. */
  get slot() {
    return this.#index;
  }

  /** Where the drop lands: whether anything moved, the folder it goes into,
   *  and the row there it goes before. */
  target(): Landing {
    const nowhere = { changed: false, folder: null, before: null };
    const home = this.#slots[this.#from]!.parent;
    if (!this.#inside) return nowhere;
    if (this.#into) {
      const folder = this.#into.folder;
      return folder === home ? nowhere : { changed: true, folder, before: null };
    }
    const folder = this.#folder;
    if (this.#index === this.#from && folder === home) return nowhere;
    const next = this.#others()[this.#index];
    // A folder's last place has nothing of the folder's to stand before.
    if (next === undefined || (folder !== null && next.parent !== folder))
      return { changed: true, folder, before: null };
    return {
      changed: true,
      folder,
      before: next.folder ?? (folder === null ? next.parent : null) ?? tabIn(next.element),
    };
  }

  #others() {
    return this.#slots.filter((_, at) => at !== this.#from);
  }

  /** The folder whose row the dragged one is over the middle of. One whose
   *  tabs are shown is entered among them instead. */
  #holder(centre: number): Slot | null {
    const others = this.#others();
    const at = others.findIndex(
      ({ folder, rect }) =>
        folder !== null && Math.abs(rect.top + rect.height / 2 - centre) < rect.height * INTO,
    );
    const found = others[at];
    return found && others[at + 1]?.parent !== found.folder ? found : null;
  }

  #aim(folder: Slot | null) {
    if (folder === this.#into) return;
    delete this.#into?.element.dataset.dropInto;
    if (folder) folder.element.dataset.dropInto = "";
    this.#into = folder;
  }

  /** The folder a row in slot `index` would be in, with the pointer at `y`. */
  #nested(index: number, y: number): string | null {
    const others = this.#others();
    const above = others[index - 1];
    const next = others[index]?.parent ?? null;
    const home = this.#slots[this.#from]!.parent;
    // Below its own folder's row, the last tab of the folder is still in it.
    const last = above?.parent ?? (above?.folder === home ? home : null);
    if (next === last || (next !== null && above?.folder === next)) return next;
    const past = (y - this.#startY) / this.#step - (index - this.#from);
    if (index === this.#from && Math.abs(past) < LEAVE) return home;
    return past > 0 ? next : last;
  }

  /** No reorder after all: everything slides back to where it was. */
  release() {
    const dragged = this.#slots[this.#from]!.element;
    dragged.style.transition = `transform ${duration("base")}ms ${easing("emphasized")}`;
    this.#rest();
    const done = () => this.clear();
    setTimeout(done, duration("base"));
  }

  /** The reordered list has arrived: drop the transforms without animating,
   *  after its motion has measured where every row was drawn. */
  clear() {
    for (const { element } of this.#slots) {
      element.style.transition = "none";
      element.style.transform = "";
      element.style.removeProperty("--nest-shift");
      delete element.dataset.lifted;
    }
    this.#aim(null);
    requestAnimationFrame(() => {
      for (const { element } of this.#slots) element.style.transition = "";
    });
  }

  #rest() {
    for (const { element } of this.#slots) element.style.transform = "";
    const { element } = this.#slots[this.#from]!;
    element.style.removeProperty("--nest-shift");
    delete element.dataset.lifted;
    this.#aim(null);
  }
}
