import { expect, test } from "vitest";
import { render } from "vitest-browser-svelte";
import "$styles/global.css";
import FavIcon from "../FavIcon.svelte";

const mark = new ImageData(32, 32);

test("a loading site steps back behind a turning ring, and comes forward after it", async () => {
  const screen = await render(FavIcon, { image: mark, loading: true });
  const icon = screen.container.querySelector<HTMLElement>("[data-favicon]")!;
  const ring = () => icon.querySelector<SVGElement>("[data-loading-ring]");
  const turning = ring()!
    .getAnimations()
    .map((animation) => animation.effect!.getTiming());
  expect(turning).toMatchObject([{ iterations: Infinity }]);
  expect(getComputedStyle(icon.firstElementChild!).scale).not.toBe("none");
  // Around the mark, not in its place.
  expect(ring()!.getBoundingClientRect().width).toBeGreaterThan(icon.offsetWidth);

  await screen.rerender({ loading: false });
  expect(ring()).toBeNull();
  await expect.poll(() => getComputedStyle(icon.firstElementChild!).scale).toBe("none");
});

test("the ring is stroked like an icon, with nothing the driver builds a program for", async () => {
  const screen = await render(FavIcon, { image: mark, loading: true });
  const icon = screen.container.querySelector<HTMLElement>("[data-favicon]")!;
  for (const element of [icon, ...icon.querySelectorAll(".favicon-ring, .favicon-ring *")])
    for (const part of [undefined, "::before", "::after"]) {
      const style = getComputedStyle(element, part);
      expect([style.backgroundImage, style.maskImage, style.filter]).toEqual([
        "none",
        "none",
        "none",
      ]);
    }
});
