// Renders the installers' art from the new tab's own sky and wordmark: the
// macOS disk image's background, and the Windows installer's sidebar and
// header. Drawn at exact pixel sizes, so the art is the product's own vector
// and picture, not a hand-made copy: the name and the sky are read from the
// files the interface uses. Run `pnpm run installer-art` after changing the
// sky or the wordmark, and look at the three pictures: no text search finds
// a wrong name in them. It draws with the Edge or Chrome already installed
// (`BROWSER_CHANNEL=chrome` for Chrome) and needs nothing else.
import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";

const at = (path) => fileURLToPath(new URL(path, import.meta.url));
const out = (name) => at(`../../desktop/installer/${name}`);

/** The first capture of `pattern` in a source file; a moved constant stops
 *  the run instead of drawing something else. */
function read(source, pattern) {
  const found = pattern.exec(source);
  if (!found) throw new Error(`nothing matches ${pattern}`);
  return found[1];
}

const wordmark = readFileSync(at("../src/shared/lib/wordmark.ts"), "utf8");
const number = (key) => Number(read(wordmark, new RegExp(`${key}: ([\\d.]+)`)));
const WORDMARK = {
  x: number("x"),
  y: number("y"),
  width: number("width"),
  height: number("height"),
  scaleX: number("scaleX"),
  scaleY: number("scaleY"),
  d: read(wordmark, /d: "([^"]+)"/),
};

/** The baked sky's size and horizon, from the interface's own placement. */
const place = readFileSync(at("../src/shared/sky/place.ts"), "utf8");
const [, WIDE, TALL, HORIZON] = /width: (\d+), height: (\d+), horizon: ([\d.]+)/
  .exec(place)
  .map(Number);
function placeSky(width, horizon) {
  const scale = Math.max(width / WIDE, horizon / (HORIZON * TALL));
  const w = WIDE * scale;
  const h = TALL * scale;
  return { x: (width - w) / 2, y: horizon - HORIZON * h, w, h };
}

/** A sky as the page can load it, and the paper it dissolves into. */
function sky(name, paper) {
  const bytes = readFileSync(at(`../src/shared/sky/assets/sky-${name}.avif`));
  return { url: `data:image/avif;base64,${bytes.toString("base64")}`, paper };
}
const NIGHT = sky("night", "#0b0d12");

/** A page as large as the art: the sky laid on its paper, with whatever
 *  stands on it. */
function page({ url, paper }, width, height, horizon, body) {
  const box = placeSky(width, horizon);
  return `<!doctype html><meta charset="utf-8"><style>
    html, body { margin: 0; width: ${width}px; height: ${height}px; overflow: hidden; background: ${paper}; }
    .sky { position: absolute; left: ${box.x}px; top: ${box.y}px; width: ${box.w}px; height: ${box.h}px; }
    svg { position: absolute; overflow: visible; }
  </style><img class="sky" src="${url}" alt="">${body}`;
}

/** The wordmark in white, `width` wide, centred, its top at `top`. */
function name(frame, width, top) {
  const height = (width * WORDMARK.height) / WORDMARK.width;
  return `<svg style="left:${(frame - width) / 2}px;top:${top}px;width:${width}px;height:${height}px;
      filter:drop-shadow(0 1px 8px rgb(4 8 18 / 40%))"
    viewBox="${WORDMARK.x} ${WORDMARK.y} ${WORDMARK.width} ${WORDMARK.height}">
    <path d="${WORDMARK.d}" fill="rgb(255 255 255 / 96%)"
      transform="scale(${WORDMARK.scaleX} ${WORDMARK.scaleY})"/></svg>`;
}

/** The disk image's window: the app and Applications side by side in the
 *  sky, a quiet arrow between them, and the sky dissolving below. The icons'
 *  centres are `bundle.macOS.dmg` positions in `tauri.macos.conf.json`. */
const DMG = { width: 660, height: 400, icons: 156, app: 205, folder: 455 };
const dmg = page(
  NIGHT,
  DMG.width,
  DMG.height,
  300,
  `${name(DMG.width, 170, 30)}
  <svg style="left:0;top:0;width:${DMG.width}px;height:${DMG.height}px;
      filter:drop-shadow(0 1px 8px rgb(4 8 18 / 40%))"
    viewBox="0 0 ${DMG.width} ${DMG.height}" fill="none" stroke="rgb(255 255 255 / 88%)"
    stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round">
    <path d="M${DMG.app + 84} ${DMG.icons} H${DMG.folder - 84}"/>
    <path d="M${DMG.folder - 92} ${DMG.icons - 8} L${DMG.folder - 84} ${DMG.icons} L${DMG.folder - 92} ${DMG.icons + 8}"/>
  </svg>`,
);

/** The Windows installer's first and last pages carry the sky down their
 *  left edge, the name across its top. */
const sidebar = page(NIGHT, 164, 314, 250, name(164, 116, 46));
/** Its inner pages carry a strip of it at the top right. */
const header = page(NIGHT, 150, 57, 74, name(150, 92, 22));

/** A 24-bit bitmap, the only kind NSIS reads, from RGBA pixels: rows from
 *  the bottom up, blue first, each row padded to four bytes. */
function bitmap(width, height, rgba) {
  const row = Math.ceil((width * 3) / 4) * 4;
  const file = Buffer.alloc(54 + row * height);
  file.write("BM", 0, "latin1");
  file.writeUInt32LE(file.length, 2);
  file.writeUInt32LE(54, 10);
  file.writeUInt32LE(40, 14);
  file.writeInt32LE(width, 18);
  file.writeInt32LE(height, 22);
  file.writeUInt16LE(1, 26);
  file.writeUInt16LE(24, 28);
  file.writeUInt32LE(row * height, 34);
  for (let y = 0; y < height; y += 1) {
    for (let x = 0; x < width; x += 1) {
      const from = (y * width + x) * 4;
      const to = 54 + (height - 1 - y) * row + x * 3;
      file[to] = rgba[from + 2];
      file[to + 1] = rgba[from + 1];
      file[to + 2] = rgba[from];
    }
  }
  return file;
}

/** Marks a JPEG 144 dpi in its JFIF header, so Finder shows it at the
 *  window's size and sharp on a Retina display. */
function at144(jpeg) {
  if (jpeg.toString("latin1", 6, 10) !== "JFIF") throw new Error("no JFIF header to mark");
  jpeg[13] = 1;
  jpeg.writeUInt16BE(144, 14);
  jpeg.writeUInt16BE(144, 16);
  return jpeg;
}

const browser = await chromium.launch({ channel: process.env.BROWSER_CHANNEL ?? "msedge" });
async function render(html, width, height, scale, shot) {
  const context = await browser.newContext({
    viewport: { width, height },
    deviceScaleFactor: scale,
  });
  const tab = await context.newPage();
  await tab.setContent(html);
  await tab.evaluate(() => Promise.all([...document.images].map((image) => image.decode())));
  const picture = await tab.screenshot(shot);
  await context.close();
  return picture;
}

/** A PNG's pixels, read back by the browser that drew it. */
async function pixels(png, width, height) {
  const tab = await browser.newPage();
  const data = await tab.evaluate(
    async ([source, w, h]) => {
      const image = new Image();
      image.src = source;
      await image.decode();
      const canvas = Object.assign(document.createElement("canvas"), { width: w, height: h });
      const context = canvas.getContext("2d");
      context.drawImage(image, 0, 0);
      return Array.from(context.getImageData(0, 0, w, h).data);
    },
    [`data:image/png;base64,${png.toString("base64")}`, width, height],
  );
  await tab.close();
  return data;
}

try {
  // A photograph, drawn at twice its size, so a fine JPEG: a fifth of the
  // PNG's bytes in the download.
  const background = await render(dmg, DMG.width, DMG.height, 2, { type: "jpeg", quality: 92 });
  writeFileSync(out("dmg-background.jpg"), at144(background));
  for (const [html, width, height, file] of [
    [sidebar, 164, 314, "nsis-sidebar.bmp"],
    [header, 150, 57, "nsis-header.bmp"],
  ]) {
    const png = await render(html, width, height, 1, { type: "png" });
    writeFileSync(out(file), bitmap(width, height, await pixels(png, width, height)));
  }
} finally {
  await browser.close();
}
