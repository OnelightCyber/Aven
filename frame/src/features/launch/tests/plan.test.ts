import { describe, expect, it } from "vitest";
import { LAUNCH, launchWanted, openingAt, type Opening } from "../lib/plan";
import { OPENING } from "$shared/sky/opening";

const at = (width: number, height: number, density = 1): Opening => {
  const opening = openingAt(width, height, density);
  if (!opening) throw new Error("no opening");
  return opening;
};

describe("launch opening", () => {
  it("covers the window with the page at every shape and density", () => {
    for (const [width, height] of [
      [1200, 801],
      [1920, 1040],
      [3440, 1400],
      [500, 900],
    ] as const)
      for (const density of [1, 1.25, 1.5, 2]) {
        const { page, sky } = at(width, height, density);
        expect(page.width).toBeGreaterThan(width);
        expect(page.height).toBeGreaterThan(height);
        // The print reaches past the window's edges on every side.
        expect(sky.width).toBeGreaterThanOrEqual((page.width + width) / 2);
        expect(sky.height).toBeGreaterThanOrEqual((page.height + height) / 2);
        expect(Number.isInteger(sky.frame.columns) && Number.isInteger(sky.frame.rows)).toBe(true);
      }
  });

  it("prints about as many dots in any window, so a large one costs no more", () => {
    const dots = ([width, height]: [number, number]) => {
      const { frame } = at(width, height).sky;
      return frame.columns * frame.rows;
    };
    expect(dots([3840, 2100])).toBeLessThan(dots([1200, 800]) * 1.3);
  });

  it("stands the name where the page holds it, whole and centred in the window", () => {
    for (const [width, height] of [
      [1200, 801],
      [1920, 1040],
    ] as const) {
      const { page, air, name } = at(width, height);
      const left = (width - page.width) / 2 + air.x + name.x;
      const top = (height - page.height) / 2 + air.y + name.y;
      expect(left + name.w / 2).toBeCloseTo(width / 2, 0);
      expect(top).toBeGreaterThan(0);
      expect(top + name.h).toBeLessThan(height / 2);
      expect(name.w / name.h).toBeCloseTo(OPENING.name.w / OPENING.name.h, 5);
    }
  });

  it("gives the dots room to rise, down to the foot of the window", () => {
    const { page, air, name, floor } = at(1200, 801);
    expect(floor).toBeGreaterThan(name.y + name.h);
    expect(floor).toBeLessThanOrEqual(air.h);
    expect((801 - page.height) / 2 + air.y + air.h).toBeCloseTo(801, 5);
  });

  it("lays out nothing for a window without a size", () => {
    expect(openingAt(0, 800, 1)).toBeNull();
    expect(openingAt(1200, 0, 1)).toBeNull();
    expect(openingAt(-1, -1, 1)).toBeNull();
    expect(openingAt(1200, 800, Number.NaN)).toBeNull();
  });

  it("lets the name stand whole before the cover fades, and never holds a page for long", () => {
    const landed = LAUNCH.gather * 0.9;
    expect(LAUNCH.fadeAt - landed).toBeGreaterThanOrEqual(400);
    expect(LAUNCH.fadeAt + LAUNCH.fade).toBeLessThanOrEqual(LAUNCH.doneAt);
    expect(LAUNCH.doneAt).toBeLessThanOrEqual(2200);
  });

  it("plays only when it is wanted, never with reduced motion or a game in front", () => {
    expect(launchWanted({ enabled: true, reducedMotion: false, game: false })).toBe(true);
    expect(launchWanted({ enabled: false, reducedMotion: false, game: false })).toBe(false);
    expect(launchWanted({ enabled: true, reducedMotion: true, game: false })).toBe(false);
    expect(launchWanted({ enabled: true, reducedMotion: false, game: true })).toBe(false);
  });
});
