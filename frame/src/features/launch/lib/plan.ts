import { NAME_PITCH } from "$shared/lib/halftone";
import { frameFor, type SkyFrame } from "$shared/sky/dither";
import { closeness, OPENING, STAGE } from "$shared/sky/opening";
import { PICTURE, placeSky, type Box } from "$shared/sky/place";

/** When each part of the launch happens, in milliseconds from the window
 *  showing. The page is held off the screen only until `doneAt`. */
export const LAUNCH = {
  /** What the dots' gathering is paced by; the last lands by nine tenths. */
  gather: 1400,
  /** A sky printed after the window showed comes up over this long. */
  dawn: 240,
  /** The name holds, whole, until the cover fades and the sidebar's own
   *  entrance runs: long enough to read it, short enough not to wait. */
  fadeAt: 1800,
  fade: 350,
  doneAt: 2150,
} as const;

/** The opening laid out for a window, in the window's pixels. */
export type Opening = {
  /** The page the view is close on, larger than the window and centred. */
  page: { width: number; height: number };
  /** A stage pixel in the window's. */
  unit: number;
  /** How the sky is printed over the page, and the size that print shows at. */
  sky: { frame: SkyFrame; width: number; height: number };
  /** The part of the page the dots cross, from its top left. */
  air: Box;
  /** The name, and the band its dots rise from, inside that part. */
  name: Box;
  pitch: number;
  floor: number;
};

/** Lays the opening out as the welcome does, at any window size. */
export function openingAt(width: number, height: number, density: number): Opening | null {
  if (!(width > 0) || !(height > 0) || !(density > 0)) return null;
  const { page, name, horizon } = OPENING;
  const zoom = closeness({ width, height });
  const unit = Math.min(width / STAGE.width, height / STAGE.height);
  // The page is printed for how close it is seen, as the welcome prints it.
  const close = density * zoom;
  const size = frameFor(page.width, page.height, close);
  const w = name.w * zoom;
  const h = name.h * zoom;
  // A dot sets off up to a quarter of the name to its side, and sways.
  const aside = w * 0.25 + 56 * unit;
  const above = 8 * unit;
  const top = name.y * zoom - above;
  const tall = (page.height * zoom + height) / 2 - top;
  return {
    page: { width: page.width * zoom, height: page.height * zoom },
    unit,
    sky: {
      frame: {
        ...size,
        density: close,
        sky: placeSky(page.width, horizon),
        horizon,
        pictureHorizon: PICTURE.horizon,
      },
      width: (size.columns * size.dot) / density,
      height: (size.rows * size.dot) / density,
    },
    air: { x: name.x * zoom - aside, y: top, w: w + 2 * aside, h: tall },
    name: { x: aside, y: above, w, h },
    pitch: NAME_PITCH * unit,
    floor: Math.min(tall, above + h + 60 * unit),
  };
}

/** Whether the launch plays: it is the person's choice, and it never plays
 *  when they asked for less motion or while a game is in front. */
export function launchWanted(choice: { enabled: boolean; reducedMotion: boolean; game: boolean }) {
  return choice.enabled && !choice.reducedMotion && !choice.game;
}
