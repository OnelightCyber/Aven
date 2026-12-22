import type { ScreenshotPartV1 } from "$shared/ipc/bindings";

export type Point = { x: number; y: number };
export type Size = { width: number; height: number };
/** A rectangle over the picture shown, in the interface's pixels. */
export type Box = Point & Size;

/** The least a side measures: what is drawn smaller was a click. */
export const LEAST = 4;

const clamp = (value: number, least: number, most: number) =>
  Math.min(Math.max(least, most), Math.max(least, value));

/** The rectangle between two points, whichever way it was drawn; null for one
 *  too small to be meant. */
export function between(from: Point, to: Point, within: Size): Box | null {
  const ends = [from, to].map((point) => ({
    x: clamp(point.x, 0, within.width),
    y: clamp(point.y, 0, within.height),
  }));
  const [a, b] = ends as [Point, Point];
  const box = {
    x: Math.min(a.x, b.x),
    y: Math.min(a.y, b.y),
    width: Math.abs(a.x - b.x),
    height: Math.abs(a.y - b.y),
  };
  return box.width < LEAST || box.height < LEAST ? null : box;
}

/** Where the keyboard starts: the middle half of what is in view. */
export function middle(view: Box): Box {
  return {
    x: view.x + view.width / 4,
    y: view.y + view.height / 4,
    width: view.width / 2,
    height: view.height / 2,
  };
}

export function moved(box: Box, by: Point, within: Size): Box {
  return {
    ...box,
    x: clamp(box.x + by.x, 0, within.width - box.width),
    y: clamp(box.y + by.y, 0, within.height - box.height),
  };
}

/** The rectangle with its far corner moved. */
export function sized(box: Box, by: Point, within: Size): Box {
  return {
    ...box,
    width: clamp(box.width + by.x, LEAST, within.width - box.x),
    height: clamp(box.height + by.y, LEAST, within.height - box.y),
  };
}

/** The same rectangle in the picture's own pixels, with every pixel it
 *  touches. */
export function inPicture(box: Box, shown: Size, picture: Size): ScreenshotPartV1 {
  const side = (at: number, length: number, of: number, full: number) => {
    const scale = full / of;
    const start = clamp(Math.floor(at * scale), 0, full - 1);
    return [start, clamp(Math.ceil((at + length) * scale), start + 1, full) - start] as const;
  };
  const [x, width] = side(box.x, box.width, shown.width, picture.width);
  const [y, height] = side(box.y, box.height, shown.height, picture.height);
  return { x, y, width, height };
}
