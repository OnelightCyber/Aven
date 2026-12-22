import { describe, expect, it } from "vitest";
import { dotAt, flights, landedAt } from "../gather";
import type { NameDot } from "../halftone";

const box = { x: 100, y: 50, w: 400, h: 60 };
const dots: NameDot[] = Array.from({ length: 41 }, (_, i) => [100 + i * 10, 80, 1.9] as const);
const plan = (random: () => number, unit = 1) =>
  flights(dots, { box, floor: 170, bottom: 400, time: 1000, unit, random });

describe("the name gathering", () => {
  it("lands every dot exactly in its place, at its own size, by nine tenths of the time", () => {
    for (const random of [() => 0, () => 0.5, () => 0.999]) {
      const list = plan(random);
      const landed = landedAt(list);
      expect(landed).toBeLessThanOrEqual(900);
      for (const [index, dot] of list.entries()) {
        const end = dotAt(dot, landed)!;
        expect([end.x, end.y, end.r]).toEqual([...dots[index]!]);
        expect(end.shade).toBe(1);
      }
    }
  });

  it("raises them from under the name, faint until they land", () => {
    for (const dot of plan(() => 0.5)) {
      expect(dot.sy).toBeGreaterThanOrEqual(170);
      const early = dotAt(dot, dot.delay + dot.span * 0.2)!;
      expect(early.y).toBeGreaterThan(box.y + box.h);
      expect(early.shade).toBeLessThan(0.5);
      expect(early.r).toBeLessThan(dot.r);
    }
  });

  it("shows no dot before it sets off", () => {
    for (const dot of plan(() => 0.5)) {
      expect(dotAt(dot, 0)).toBeNull();
      expect(dotAt(dot, dot.delay)).toBeNull();
    }
  });

  it("starts from the middle of the name outwards", () => {
    const list = plan(() => 0);
    expect(list[20]!.delay).toBeLessThan(list[0]!.delay);
    expect(list[20]!.delay).toBeLessThan(list[40]!.delay);
  });

  it("sways as far as the view is close", () => {
    expect(plan(() => 0.5, 2)[0]!.sway).toBe(plan(() => 0.5)[0]!.sway * 2);
  });
});
