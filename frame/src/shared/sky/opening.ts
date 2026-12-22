/** The stage the welcome composes on, in its own pixels; the launch keeps the
 *  same proportions, so the name's dots are as large in both. */
export const STAGE = { width: 1240, height: 780 } as const;

/** The view Aven opens on: a new tab's page seen from so close that its sky
 *  is all there is, with the name low in it. In the page's own pixels. The
 *  welcome begins on it and every launch plays it again. */
export const OPENING = {
  page: { width: 624, height: 544 },
  horizon: 326,
  name: { x: 199.5, y: 223, w: 225, h: 32.31 },
} as const;

/** How large the page is drawn to cover a view edge to edge, with a little to
 *  spare so its corners never show. */
export const closeness = (view: { width: number; height: number }) =>
  Math.max(view.width / OPENING.page.width, view.height / OPENING.page.height) * 1.04;
