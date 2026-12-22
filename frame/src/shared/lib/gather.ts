import type { NameDot } from "./halftone";

type Box = { x: number; y: number; w: number; h: number };

/** One dot of the name on its way: where it sets off, where it lands, how
 *  large it is there, and when it travels. */
export type Flight = {
  sx: number;
  sy: number;
  tx: number;
  ty: number;
  r: number;
  delay: number;
  span: number;
  sway: number;
  phase: number;
};

/**
 * Sends each dot of the name from the band under it, from roughly below where
 * it lands, so the sky's screen seems to give the letters up rather than fling
 * dots across the sky. `time` is what the whole gathering is paced by: each
 * dot waits up to a quarter of it and travels for about half. `unit` is a
 * stage pixel in the pixels the dots are given in.
 */
export function flights(
  dots: readonly NameDot[],
  {
    box,
    floor,
    bottom,
    time,
    unit = 1,
    random = Math.random,
  }: {
    /** Where the name stands. */
    box: Box;
    /** The band the dots set off from. */
    floor: number;
    bottom: number;
    time: number;
    unit?: number;
    random?: () => number;
  },
): Flight[] {
  return dots.map(([tx, ty, r]) => ({
    sx: tx + (random() - 0.5) * box.w * 0.5,
    sy: floor + random() * (bottom - floor + 40 * unit),
    tx,
    ty,
    r,
    // A wave from the middle of the name outwards, loosened by chance.
    delay: time * (Math.abs((tx - box.x) / box.w - 0.5) * 0.2 + random() * 0.16),
    span: time * (0.5 + random() * 0.14),
    sway: (14 + random() * 40) * unit,
    phase: random() * Math.PI * 2,
  }));
}

/** When the last dot is in its place. */
export const landedAt = (list: readonly Flight[]) =>
  list.reduce((end, dot) => Math.max(end, dot.delay + dot.span), 0);

/** A dot `age` milliseconds into the gathering, or null before it shows. */
export function dotAt(dot: Flight, age: number, unit = 1) {
  const t = Math.min(1, Math.max(0, (age - dot.delay) / dot.span));
  if (t <= 0) return null;
  const e = t * t * t * (t * (t * 6 - 15) + 10);
  const small = 0.55 * unit;
  return {
    x: dot.sx + (dot.tx - dot.sx) * e + Math.sin(dot.phase + t * 4.2) * dot.sway * (1 - e),
    y: dot.sy + (dot.ty - dot.sy) * e,
    r: small + (dot.r - small) * e * e,
    // Faint while it travels, whole once it lands.
    shade: Math.min(1, t * 3) * (0.45 + 0.55 * e),
  };
}

const SHADES = [0.25, 0.5, 0.75, 1];

/** Draws every dot as it stands at `age`, in a few shades, one path each. */
export function drawFlights(
  context: CanvasRenderingContext2D | OffscreenCanvasRenderingContext2D,
  list: readonly Flight[],
  age: number,
  color: string,
  unit = 1,
) {
  const paths = SHADES.map(() => new Path2D());
  for (const dot of list) {
    const at = dotAt(dot, age, unit);
    if (!at || at.shade <= 0.02 || at.r <= 0.1) continue;
    const path = paths[Math.min(SHADES.length - 1, Math.floor(at.shade * SHADES.length))]!;
    path.moveTo(at.x + at.r, at.y);
    path.arc(at.x, at.y, at.r, 0, Math.PI * 2);
  }
  context.fillStyle = color;
  for (const [index, path] of paths.entries()) {
    context.globalAlpha = SHADES[index]!;
    context.fill(path);
  }
  context.globalAlpha = 1;
}
