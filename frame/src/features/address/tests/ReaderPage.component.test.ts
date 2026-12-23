import { afterEach, expect, inject, test } from "vitest";
import { userEvent } from "vitest/browser";

// The reader's own page side, run in a real document: what native evaluates
// in a world of its own is the same three scripts.
declare module "vitest" {
  export interface ProvidedContext {
    readerScripts: string[];
  }
}
type Look = { size: number; width: number; theme: string };
type Reader = {
  isOpen(): boolean;
  close(): void;
  open(look: Look, words: { close: string }): string;
  wear(look: Look): void;
  text(): string;
};
type Page = Window & typeof globalThis & { avenReader: Reader; stolen?: boolean };

const LOOK: Look = { size: 19, width: 66, theme: "light" };
const PIXEL = "data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7";
const LONG = "The river rose all night, and by morning the lower fields were gone. ".repeat(6);

let frame: HTMLIFrameElement | undefined;
afterEach(() => {
  frame?.remove();
  frame = undefined;
});

async function shown(body: string, head = "") {
  frame = document.createElement("iframe");
  frame.style.cssText = "width: 800px; height: 500px";
  const loaded = new Promise<void>((resolve) => {
    frame!.onload = () => resolve();
  });
  // Nothing here may reach a network: the names do not exist.
  frame.srcdoc = `<!doctype html><html lang="en"><head><base href="https://news.invalid/story/">${head}</head><body>${body}</body></html>`;
  document.body.append(frame);
  await loaded;
  const win = frame.contentWindow as Page;
  // The root is closed to everyone but its maker: the test looks on as it is made.
  let root: ShadowRoot | null = null;
  const attach = win.Element.prototype.attachShadow;
  win.Element.prototype.attachShadow = function (init) {
    return (root = attach.call(this, init));
  };
  const before = win.document.documentElement.outerHTML;
  // As native does it, and not as an element the page would hold.
  (win as unknown as { eval(code: string): void }).eval(inject("readerScripts").join("\n"));
  const reader = win.avenReader;
  return {
    win,
    before,
    reader,
    open: (look = LOOK) => reader.open(look, { close: "Close Reader" }),
    article: () => root!.querySelector("article")!,
    dialog: () => root!.querySelector("dialog")!,
    root: () => root!,
  };
}

const STORY = `
  <nav><a href="/">Home</a><a href="/sport">Sport</a></nav>
  <article>
    <h1>The river rose</h1>
    <p class="byline">By <span rel="author">Ada Reed</span></p>
    <p onclick="stolen = true" style="color: red" class="lead" id="lead">${LONG}</p>
    <p>${LONG}<a href="more" onmouseover="stolen = true">Read more</a>
       <a href="javascript:stolen = true">Trick</a> <a href="#lead">Back to the start</a></p>
    <figure><img src="${PIXEL}" width="40" height="30" alt="The river" onerror="stolen = true">
      <figcaption>The river at dawn</figcaption></figure>
    <pre><code>let level = 4;</code></pre>
    <table><tr><th scope="col">Day</th><th scope="col">Level</th></tr><tr><td>Monday</td><td>4</td></tr></table>
    <script>stolen = true && false</script>
    <iframe src="about:blank"></iframe>
    <form><input value="Subscribe"><button>Subscribe now</button></form>
    <p>${LONG}</p>
  </article>
  <aside class="sidebar ad">Buy this mattress</aside>
  <footer>Cookie settings</footer>`;
const HEAD = `<title>The river rose - News</title>
  <meta property="og:site_name" content="The Daily Bank">
  <meta name="author" content="Ada Reed">
  <meta property="article:published_time" content="2026-03-07T09:00:00Z">`;

test("shows the article alone, with its author, date, pictures, links, code and tables", async () => {
  const { open, article, dialog } = await shown(STORY, HEAD);
  expect(open()).toBe("open");
  expect(dialog().open).toBe(true);
  const text = article().innerText;
  for (const kept of [
    "The river rose",
    "Ada Reed",
    "The Daily Bank",
    "2026",
    "lower fields were gone",
    "The river at dawn",
    "let level = 4;",
    "Monday",
  ])
    expect(text, kept).toContain(kept);
  for (const left of ["Sport", "mattress", "Cookie settings", "Subscribe"])
    expect(text, left).not.toContain(left);
  expect(article().querySelector("img")!.src).toBe(PIXEL);
  expect(article().querySelector("th")!.scope).toBe("col");
  expect(article().querySelector("pre code")).not.toBeNull();
});

const PROMO = "Mega deal today only, buy this mattress before midnight and sleep better. ".repeat(
  3,
);
const WITH_PROMO = STORY.replace("<figure>", `<p class="promo">${PROMO}</p><figure>`);

test("leaves out what the page does not show, such as an advert put away by the blocker", async () => {
  const visible = await shown(WITH_PROMO, HEAD);
  visible.open();
  expect(visible.article().innerText).toContain("Mega deal");
  frame!.remove();

  const { win, before, reader, open, article } = await shown(WITH_PROMO, HEAD);
  // As the blocker hides it: a sheet of its own, and nothing on the element.
  const filter = new (win as typeof globalThis & Window).CSSStyleSheet();
  filter.replaceSync(".promo { display: none !important }");
  win.document.adoptedStyleSheets.push(filter);
  expect(open()).toBe("open");
  expect(article().innerText).not.toContain("Mega deal");
  expect(reader.text()).not.toContain("Mega deal");
  expect(article().innerText).toContain("lower fields were gone");
  expect(article().innerText).toContain("The Daily Bank");
  expect(article().querySelector("img")!.src).toBe(PIXEL);
  reader.close();
  expect(win.document.documentElement.outerHTML).toBe(before);
});

test("keeps the rest of a story that waits behind a Read more button", async () => {
  const rest = `<div class="rest"><p>${LONG}</p><p>The bridge held until noon. ${LONG}</p>
    <p class="promo">${PROMO}</p></div>`;
  const { open, article } = await shown(
    STORY.replace("</article>", `${rest}</article>`),
    `${HEAD}<style>.rest { display: none } .promo { display: none !important }</style>`,
  );
  open();
  expect(article().innerText).toContain("The bridge held until noon.");
  expect(article().innerText).not.toContain("Mega deal");
});

test("an article the page has not shown yet can still be read", async () => {
  // In plain blocks, which nothing tells from an advert's.
  const blocks = STORY.replace(/<(\/?)p\b/gu, "<$1div");
  const { open, article } = await shown(blocks, `${HEAD}<style>article { display: none }</style>`);
  expect(open()).toBe("open");
  expect(article().innerText).toContain("lower fields were gone");
});

test("carries over no script, style, handler or address that runs", async () => {
  const { open, article, win } = await shown(STORY, HEAD);
  open();
  const ours = new Set(["wide"]);
  for (const element of article().querySelectorAll("*")) {
    expect(["SCRIPT", "STYLE", "IFRAME", "FORM", "INPUT", "BUTTON"]).not.toContain(element.tagName);
    for (const { name, value } of element.attributes) {
      expect(name.startsWith("on"), name).toBe(false);
      expect(["style", "id", "srcset"]).not.toContain(name);
      if (name === "class") expect(ours.has(value)).toBe(true);
      if (name === "href") expect(value).toMatch(/^https?:/u);
    }
  }
  const links = [...article().querySelectorAll("a")];
  expect(links.find((link) => link.textContent === "Read more")!.href).toBe(
    "https://news.invalid/story/more",
  );
  expect(links.find((link) => link.textContent === "Trick")?.hasAttribute("href") ?? false).toBe(
    false,
  );
  article().querySelector<HTMLElement>("p")!.click();
  expect(win.stolen).toBeFalsy();
});

test("leaves the page as it was, where it was", async () => {
  const { win, reader, before, open } = await shown(
    `${STORY}<div style="height: 3000px"></div>`,
    HEAD,
  );
  win.scrollTo(0, 700);
  open();
  expect(reader.isOpen()).toBe(true);
  reader.close();
  expect(reader.isOpen()).toBe(false);
  expect(win.document.documentElement.outerHTML).toBe(before);
  expect(win.scrollY).toBe(700);
  // And it opens again.
  expect(open()).toBe("open");
});

test("Escape and its own button leave it", async () => {
  const { reader, open, root, win } = await shown(STORY, HEAD);
  open();
  win.focus();
  await userEvent.keyboard("{Escape}");
  await expect.poll(() => reader.isOpen()).toBe(false);
  open();
  const button = root().querySelector("button")!;
  expect(button.getAttribute("aria-label")).toBe("Close Reader");
  button.click();
  expect(reader.isOpen()).toBe(false);
});

test("an address that changes without a load closes it, a jump inside the article does not", async () => {
  const { reader, open, article, win } = await shown(STORY, HEAD);
  open();
  const from = win.location.href;
  [...article().querySelectorAll("a")]
    .find((link) => link.textContent === "Back to the start")
    ?.click();
  expect(win.location.href).toBe(from);
  expect(reader.isOpen()).toBe(true);
  win.location.hash = "elsewhere";
  await expect.poll(() => reader.isOpen()).toBe(false);
});

test("wears the look it is given, and a new one while it shows", async () => {
  const { reader, open, article, dialog, win } = await shown(STORY, HEAD);
  open({ size: 24, width: 52, theme: "sepia" });
  const style = () => win.getComputedStyle(article());
  expect(style().fontSize).toBe("24px");
  expect(dialog().dataset.theme).toBe("sepia");
  const narrow = article().getBoundingClientRect().width;
  reader.wear({ size: 24, width: 40, theme: "dark" });
  expect(dialog().dataset.theme).toBe("dark");
  expect(article().getBoundingClientRect().width).toBeLessThan(narrow);
});

test("the page's scroll bar takes the reader's color, and its own back", async () => {
  const { win, reader, open } = await shown(`${STORY}<div style="height: 3000px"></div>`, HEAD);
  // A page may dress itself the same way: its own sheets stay.
  const own = new (win as typeof globalThis & Window).CSSStyleSheet();
  own.replaceSync(":root { scrollbar-color: red blue }");
  win.document.adoptedStyleSheets.push(own);
  const bar = () => win.getComputedStyle(win.document.documentElement).scrollbarColor;
  const width = win.document.documentElement.clientWidth;
  const before = bar();
  open({ ...LOOK, theme: "sepia" });
  expect(bar()).toBe("rgb(246, 236, 217) rgb(246, 236, 217)");
  reader.wear({ ...LOOK, theme: "dark" });
  expect(bar()).toBe("rgb(24, 24, 27) rgb(24, 24, 27)");
  // The page is not laid out again for it.
  expect(win.document.documentElement.clientWidth).toBe(width);
  reader.close();
  expect(bar()).toBe(before);
  expect(win.document.adoptedStyleSheets).toEqual([own]);
});

test("what is read aloud is the article, and nothing once it is closed", async () => {
  const { reader, open } = await shown(STORY, HEAD);
  expect(reader.text()).toBe("");
  open();
  expect(reader.text()).toContain("lower fields were gone");
  expect(reader.text()).not.toContain("mattress");
  reader.close();
  expect(reader.text()).toBe("");
});

test("a page with nothing to read says so and stays untouched", async () => {
  for (const body of ["", "<p>Hello</p>", "<form><input><button>Sign in</button></form>"]) {
    const { win, reader, before, open } = await shown(body);
    expect(open()).toBe("nothing");
    expect(reader.isOpen()).toBe(false);
    expect(win.document.documentElement.outerHTML).toBe(before);
    frame!.remove();
  }
});

test("a page past the bounds is not worked through", async () => {
  const { win, before, open } = await shown(`${STORY}${"<i></i>".repeat(30_001)}`, HEAD);
  const started = performance.now();
  expect(open()).toBe("too-large");
  expect(performance.now() - started).toBeLessThan(500);
  expect(win.document.documentElement.outerHTML).toBe(before);
});
