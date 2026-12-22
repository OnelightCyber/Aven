import { describe, expect, it } from "vitest";
import { between, inPicture, LEAST, middle, moved, sized } from "../lib/selection";

const within = { width: 400, height: 300 };

describe("the part of a picture chosen", () => {
  it("is the same whichever corner it was drawn from, and stays inside", () => {
    const box = { x: 10, y: 20, width: 90, height: 60 };
    expect(between({ x: 10, y: 20 }, { x: 100, y: 80 }, within)).toEqual(box);
    expect(between({ x: 100, y: 80 }, { x: 10, y: 20 }, within)).toEqual(box);
    expect(between({ x: 380, y: 290 }, { x: 900, y: 900 }, within)).toEqual({
      x: 380,
      y: 290,
      width: 20,
      height: 10,
    });
  });

  it("is none for a click", () => {
    expect(between({ x: 10, y: 20 }, { x: 11, y: 21 }, within)).toBeNull();
    expect(between({ x: 10, y: 20 }, { x: 90, y: 21 }, within)).toBeNull();
  });

  it("starts in the middle of what is in view and moves without leaving", () => {
    const box = middle({ x: 0, y: 100, width: 400, height: 200 });
    expect(box).toEqual({ x: 100, y: 150, width: 200, height: 100 });
    expect(moved(box, { x: 10, y: -10 }, within)).toMatchObject({ x: 110, y: 140 });
    expect(moved(box, { x: 999, y: 999 }, within)).toMatchObject({ x: 200, y: 200 });
    expect(moved(box, { x: -999, y: -999 }, within)).toMatchObject({ x: 0, y: 0 });
  });

  it("is sized from its far corner, never to nothing", () => {
    const box = { x: 100, y: 100, width: 50, height: 50 };
    expect(sized(box, { x: 10, y: 0 }, within)).toEqual({ ...box, width: 60 });
    expect(sized(box, { x: 999, y: 999 }, within)).toEqual({ ...box, width: 300, height: 200 });
    expect(sized(box, { x: -999, y: -999 }, within)).toEqual({
      ...box,
      width: LEAST,
      height: LEAST,
    });
  });

  it("covers every pixel of the picture it touches", () => {
    const picture = { width: 600, height: 450 };
    expect(inPicture({ x: 10.4, y: 20, width: 90, height: 60 }, within, picture)).toEqual({
      x: 15,
      y: 30,
      width: 136,
      height: 90,
    });
    expect(inPicture({ x: 0, y: 0, ...within }, within, picture)).toEqual({
      x: 0,
      y: 0,
      ...picture,
    });
    expect(inPicture({ x: 399.9, y: 299.9, width: 4, height: 4 }, within, picture)).toEqual({
      x: 599,
      y: 449,
      width: 1,
      height: 1,
    });
  });
});
