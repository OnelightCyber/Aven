import { drawFlights, flights, landedAt } from "$shared/lib/gather";
import { NAME_PITCH, NAME_REACH } from "$shared/lib/halftone";

export type Box = { x: number; y: number; w: number; h: number };

/** The name's screen, in stage pixels: the same one the new tab draws. */
const PITCH = NAME_PITCH;
const REACH = NAME_REACH;
/** What the gathering is paced by: the last dot lands by then. */
const GATHER = 2500;
/** The name stands as a screen for a moment before it counts as formed. */
const HOLD = 220;

/**
 * The name drawn out of the sky's own halftone: dots rise from the screen
 * below the horizon, drift up on the air and settle on a screen of the
 * letters, and stay there: the name is made of the sky's dots, as on the
 * new tab. It runs once, a few seconds; then the loop ends and the last
 * frame stays drawn until the returned stop clears it.
 */
export function formName(
  canvas: HTMLCanvasElement,
  options: {
    stage: { width: number; height: number };
    /** Where the name stands, in stage pixels. */
    box: Box;
    /** The letters, as one path in the coordinates `place` maps from. */
    path: Path2D;
    place: (context: CanvasRenderingContext2D) => void;
    /** Device pixels per stage pixel. */
    density: number;
    color: string;
    onformed: () => void;
  },
): () => void {
  const { stage, box, density } = options;
  canvas.width = Math.round(stage.width * density);
  canvas.height = Math.round(stage.height * density);
  const context = canvas.getContext("2d");
  if (!context) {
    options.onformed();
    return () => {};
  }
  context.setTransform(density, 0, 0, density, 0, 0);

  const list = flights(screen(options), {
    box,
    floor: Math.min(stage.height, box.y + box.h + 60),
    bottom: stage.height,
    time: GATHER,
  });
  const landed = landedAt(list);
  let started = 0;
  let frame = 0;
  let stopped = false;

  function step(now: number) {
    if (stopped) return;
    if (!started) started = now;
    const age = now - started;
    context!.clearRect(0, 0, stage.width, stage.height);
    drawFlights(context!, list, age, options.color);

    if (age >= landed + HOLD) {
      // Every dot has landed: the last frame stays as the name, and nothing
      // keeps running.
      options.onformed();
      return;
    }
    frame = requestAnimationFrame(step);
  }

  function stop() {
    stopped = true;
    cancelAnimationFrame(frame);
    // An empty canvas gives its window-sized buffer back now; a removed one
    // keeps it until it is collected.
    canvas.width = 0;
    canvas.height = 0;
  }

  frame = requestAnimationFrame(step);
  return stop;
}

/** The letters as a halftone: a dot at the centre of every cell they touch,
 *  as large as the share of the cell they cover, in stage pixels. */
function screen(options: {
  box: Box;
  path: Path2D;
  place: (context: CanvasRenderingContext2D) => void;
}): [number, number, number][] {
  const { box } = options;
  // Drawn at four times the stage's pixels, so a cell's cover is measured
  // over enough samples to grade its dot smoothly.
  const fine = 4;
  const off = document.createElement("canvas");
  off.width = Math.ceil(box.w * fine);
  off.height = Math.ceil(box.h * fine);
  const context = off.getContext("2d", { willReadFrequently: true });
  if (!context) return [];
  context.scale(fine, fine);
  options.place(context);
  context.fill(options.path);
  const data = context.getImageData(0, 0, off.width, off.height).data;
  const dots: [number, number, number][] = [];
  const cell = PITCH * fine;
  for (let top = 0; top < off.height; top += cell)
    for (let left = 0; left < off.width; left += cell) {
      let covered = 0;
      let count = 0;
      for (let y = Math.floor(top); y < Math.min(off.height, top + cell); y += 2)
        for (let x = Math.floor(left); x < Math.min(off.width, left + cell); x += 2) {
          covered += data[(y * off.width + x) * 4 + 3]!;
          count++;
        }
      const share = covered / (count * 255);
      if (share < 0.08) continue;
      dots.push([
        box.x + (left + cell / 2) / fine,
        box.y + (top + cell / 2) / fine,
        PITCH * REACH * Math.sqrt(share),
      ]);
    }
  return dots;
}
