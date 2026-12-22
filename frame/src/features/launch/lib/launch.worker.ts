// The opening, drawn off the main thread: the app starts behind it, and none of
// that work may hold one of its frames. The thread is ended with the launch,
// and gives back the picture, the print and both canvases with it.
import { drawFlights, flights, landedAt } from "$shared/lib/gather";
import { nameDots } from "$shared/lib/halftone";
import { INKS, pictureOf, printSky } from "$shared/sky/dither";
import type { Scene } from "$shared/sky/scenes";
import { LAUNCH, type Opening } from "./plan";

export type LaunchOrder =
  | {
      kind: "stage";
      opening: Opening;
      sky: OffscreenCanvas;
      air: OffscreenCanvas;
      /** Device pixels per window pixel the dots are drawn at. */
      density: number;
      ink: string;
    }
  | { kind: "picture"; scene: Scene; picture: ImageBitmap }
  | { kind: "play" };

type Stage = Extract<LaunchOrder, { kind: "stage" }>;

// Drawn on the processor: the driver is still busy with the window's own first
// frames, and a program it has to build here would be waited for.
const draws = (canvas: OffscreenCanvas) => canvas.getContext("2d", { willReadFrequently: true });

let stage: Stage | null = null;
let print: OffscreenCanvas | null = null;
let playing = false;
/** When a print that came after the window showed was ready. */
let late = 0;

function drawSky(share: number) {
  const context = stage && draws(stage.sky);
  if (!context || !print) return;
  context.clearRect(0, 0, print.width, print.height);
  context.globalAlpha = share;
  context.drawImage(print, 0, 0);
}

function develop({ scene, picture }: Extract<LaunchOrder, { kind: "picture" }>) {
  if (!stage) return;
  const { width, height } = picture;
  const { frame } = stage.opening.sky;
  const source = draws(new OffscreenCanvas(width, height));
  const sheet = new OffscreenCanvas(frame.columns, frame.rows);
  const target = draws(sheet);
  if (!source || !target) return;
  source.drawImage(picture, 0, 0);
  picture.close();
  const colours = pictureOf(source.getImageData(0, 0, width, height).data, width, height);
  const pixels = new ImageData(frame.columns, frame.rows);
  printSky(pixels.data, colours, INKS[scene], frame);
  target.putImageData(pixels, 0, 0);
  print = sheet;
  if (playing) late = performance.now();
  else drawSky(1);
}

function play({ opening, air, density, ink }: Stage) {
  const context = draws(air);
  if (!context) return;
  const { name, unit, pitch, floor } = opening;
  const list = flights(
    nameDots(name.w, name.h, pitch).map(([x, y, r]) => [name.x + x, name.y + y, r] as const),
    { box: name, floor, bottom: opening.air.h, time: LAUNCH.gather, unit },
  );
  const landed = landedAt(list);
  let started = 0;
  let shown = false;
  function step(now: number) {
    started ||= now;
    const age = now - started;
    if (print && !shown) {
      const share = late ? Math.min(1, Math.max(0, (now - late) / LAUNCH.dawn)) : 1;
      drawSky(share);
      shown = share === 1;
    }
    if (age <= landed + LAUNCH.dawn) {
      context!.setTransform(density, 0, 0, density, 0, 0);
      context!.clearRect(0, 0, opening.air.w, opening.air.h);
      drawFlights(context!, list, age, ink, unit);
    }
    // Once the name stands and the sky is up, nothing is left running.
    if ((age <= landed + LAUNCH.dawn || !shown) && age < LAUNCH.doneAt) requestAnimationFrame(step);
  }
  requestAnimationFrame(step);
}

addEventListener("message", ({ data }: MessageEvent<LaunchOrder>) => {
  if (data.kind === "stage") stage = data;
  else if (data.kind === "picture") develop(data);
  else if (stage && !playing) {
    playing = true;
    play(stage);
  }
});
