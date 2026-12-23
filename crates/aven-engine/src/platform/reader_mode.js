// Reader mode's page side: the article of the page alone, over the page.
//
// Runs in a world of its own, so the page can neither read nor replace it,
// with `Readability` and `isProbablyReaderable` in scope. What Readability
// finds is data: every element shown is made here, from the list below, and
// nothing is ever parsed as markup. The page itself is not touched. One
// element is added at its end, holding a closed shadow root and a modal
// dialog that covers the page, and leaving takes that element away.
globalThis.avenReader = (() => {
  "use strict";

  // A page past these is not worked through: it would hold the page still.
  const MAX_ELEMENTS = 30_000;
  const MAX_TEXT = 4_000_000;
  // Spent looking, before the best found so far is good enough.
  const MAX_LOOKING_MS = 2_500;
  // Readability's own measure of an article, and the least worth showing.
  const ENOUGH_TEXT = 500;
  const LEAST_TEXT = 140;
  // Paragraphs this long, out of sight, are part of the story and no advert.
  const STORY_TEXT = 600;
  const MAX_DEPTH = 200;
  const MAX_ADDRESS = 8_192;
  const MAX_INLINE_IMAGE = 4_000_000;
  const HTML = "http://www.w3.org/1999/xhtml";

  const KEPT = new Set(
    (
      "a abbr b bdi bdo blockquote br caption cite code col colgroup dd del dfn div dl dt em " +
      "figcaption figure h1 h2 h3 h4 h5 h6 hr i img ins kbd li mark ol p pre q rp rt ruby s samp " +
      "small strong sub sup table tbody td tfoot th thead time tr u ul var wbr"
    ).split(" "),
  );
  // Kept as plain blocks, so what stands in them stays apart.
  const BLOCKS = new Set(
    (
      "address article aside center details fieldset footer header hgroup legend main nav section " +
      "summary"
    ).split(" "),
  );
  // Left out with everything in them. Any other element is taken away and
  // what it holds is kept.
  const DROPPED = new Set(
    (
      "script style noscript template iframe frame frameset object embed applet audio video canvas " +
      "map area input button select textarea option datalist progress meter dialog link meta base " +
      "title head slot"
    ).split(" "),
  );

  // Never drawn by nature, and some of them are read for what the page is.
  const NEVER_DRAWN = new Set(
    (
      "html head body title meta link base style script noscript template param source track area " +
      "datalist rp"
    ).split(" "),
  );

  const text = (value, most) => String(value ?? "").trim().slice(0, most);

  /** A web address, or for a picture its own data; nothing else. */
  function address(value, picture) {
    const given = String(value ?? "").trim();
    if (
      picture &&
      given.length <= MAX_INLINE_IMAGE &&
      /^data:image\/(?:png|jpe?g|gif|webp|avif|bmp|svg\+xml)[;,]/i.test(given)
    )
      return given;
    if (!given || given.length > MAX_ADDRESS) return null;
    try {
      const url = new URL(given, document.baseURI);
      return url.protocol === "https:" || url.protocol === "http:" ? url.href : null;
    } catch {
      return null;
    }
  }

  /** The largest picture of a `srcset`. */
  function largest(srcset) {
    let best = null;
    let most = -1;
    for (const candidate of String(srcset ?? "")
      .slice(0, 65_536)
      .split(/,\s+/)) {
      const [source, size] = candidate.trim().split(/\s+/);
      const found = address(source, true);
      const weight = Number.parseFloat(size) || 1;
      if (found && weight > most) {
        best = found;
        most = weight;
      }
    }
    return best;
  }

  function whole(value, least, most) {
    // A share, as in `width="100%"`, is no number of pixels.
    if (!/^\s*-?\d{1,7}\s*$/.test(value ?? "")) return null;
    const number = Number.parseInt(value, 10);
    return number >= least && number <= most ? number : null;
  }

  function number(from, into, name, least, most) {
    const value = whole(from.getAttribute(name), least, most);
    if (value !== null) into.setAttribute(name, String(value));
  }

  function picture(from) {
    const sources = from.closest("picture")?.querySelectorAll("source[srcset]") ?? [];
    const source =
      address(from.getAttribute("src"), true) ??
      largest(from.getAttribute("srcset")) ??
      [...sources].map((one) => largest(one.getAttribute("srcset"))).find(Boolean);
    // A picture this small is there to count readers.
    const tiny = ["width", "height"].some((side) => {
      const size = whole(from.getAttribute(side), 0, 100_000);
      return size !== null && size < 3;
    });
    if (!source || tiny) return null;
    const image = document.createElement("img");
    image.alt = text(from.getAttribute("alt"), 1_000);
    number(from, image, "width", 1, 20_000);
    number(from, image, "height", 1, 20_000);
    image.loading = "lazy";
    image.decoding = "async";
    image.src = source;
    return image;
  }

  /** What `from` keeps of its own attributes. */
  function dress(from, into, name, places) {
    const dir = from.getAttribute("dir")?.toLowerCase();
    if (dir === "ltr" || dir === "rtl" || dir === "auto") into.dir = dir;
    const lang = from.getAttribute("lang");
    if (lang && /^[a-z0-9-]{1,35}$/i.test(lang)) into.lang = lang;
    // Where the article's own links to itself lead; never set on the page.
    if (from.id) places.set(from.id, into);
    if (name === "a") {
      const target = address(from.getAttribute("href"), false);
      if (target) into.setAttribute("href", target);
      const named = from.getAttribute("name");
      if (named) places.set(named, into);
    } else if (name === "td" || name === "th") {
      number(from, into, "colspan", 1, 100);
      number(from, into, "rowspan", 1, 1_000);
      const scope = from.getAttribute("scope")?.toLowerCase();
      if (name === "th" && ["row", "col", "rowgroup", "colgroup"].includes(scope))
        into.setAttribute("scope", scope);
    } else if (name === "col" || name === "colgroup") {
      number(from, into, "span", 1, 100);
    } else if (name === "ol") {
      number(from, into, "start", -1_000_000, 1_000_000);
      if (from.hasAttribute("reversed")) into.setAttribute("reversed", "");
    } else if (name === "li") {
      number(from, into, "value", -1_000_000, 1_000_000);
    } else if (name === "abbr") {
      const title = text(from.getAttribute("title"), 500);
      if (title) into.title = title;
    }
  }

  /** Builds what `from` holds again inside `into`. */
  function rebuild(from, into, places, depth) {
    for (const node of from.childNodes) {
      if (node.nodeType === Node.TEXT_NODE) {
        into.append(node.data);
        continue;
      }
      if (node.nodeType !== Node.ELEMENT_NODE || node.namespaceURI !== HTML) continue;
      const name = node.localName;
      if (DROPPED.has(name)) continue;
      if (depth > MAX_DEPTH) {
        into.append(node.textContent ?? "");
        continue;
      }
      if (name === "img") {
        const image = picture(node);
        if (image) into.append(image);
        continue;
      }
      if (!KEPT.has(name) && !BLOCKS.has(name)) {
        rebuild(node, into, places, depth + 1);
        continue;
      }
      const made = document.createElement(KEPT.has(name) ? name : "div");
      dress(node, made, name, places);
      rebuild(node, made, places, depth + 1);
      if (name === "table") {
        // Its own scroller: a wide table never widens the column.
        const wide = document.createElement("div");
        wide.className = "wide";
        wide.tabIndex = 0;
        wide.append(made);
        into.append(wide);
      } else {
        into.append(made);
      }
    }
  }

  const isPage = () => document.documentElement?.namespaceURI === HTML && document.body !== null;

  /** Whether an element holds paragraphs of its own, not titles that link away. */
  function holdsStory(element) {
    let length = 0;
    for (const paragraph of [element, ...element.querySelectorAll("p")]) {
      if (paragraph.localName !== "p" || paragraph.closest("a")) continue;
      length += paragraph.textContent.trim().length;
      if (length >= STORY_TEXT) return true;
    }
    return false;
  }

  /** The places, in document order, of what the page keeps out of sight: an
   *  advert the blocker put away, a closed menu. Not the rest of a story that
   *  waits behind "Read more". Asked of the page itself, since a copy of it
   *  has no style left to tell. */
  function outOfSight() {
    const places = [];
    let above = null;
    let place = -1;
    for (const element of document.querySelectorAll("*")) {
      place += 1;
      if (above?.contains(element) || element.checkVisibility()) continue;
      if (NEVER_DRAWN.has(element.localName)) continue;
      if (getComputedStyle(element).display !== "none" || holdsStory(element)) continue;
      above = element;
      places.push(place);
    }
    return places;
  }

  /** The article, or the word for why there is none. */
  function find() {
    if (!isPage()) return "nothing";
    if (
      document.getElementsByTagName("*").length > MAX_ELEMENTS ||
      (document.body.textContent?.length ?? 0) > MAX_TEXT
    )
      return "too-large";
    const until = performance.now() + MAX_LOOKING_MS;
    const hidden = outOfSight();
    // What the page shows; all it holds only when that is nothing to read, as
    // in a page that has not shown its article yet.
    const seen = look(hidden, until);
    if (!hidden.length || (seen?.length ?? 0) >= LEAST_TEXT) return seen ?? "nothing";
    return look([], until) ?? seen ?? "nothing";
  }

  /** The best article found without the elements at the `left` places. */
  function look(left, until) {
    let best = null;
    // Everything Readability leaves out first, then less and less of it, in
    // its own order. Each look needs a copy of its own, since it takes the
    // copy apart, and a copy has no window: nothing in it loads or runs.
    for (const flags of [7, 6, 4, 0]) {
      const copy = document.cloneNode(true);
      const every = left.length ? copy.querySelectorAll("*") : [];
      for (const place of left) every[place].remove();
      for (const unread of copy.querySelectorAll("noscript")) unread.remove();
      const looking = new Readability(copy, {
        // Under any length: it never starts over by itself.
        charThreshold: -1,
        maxElemsToParse: MAX_ELEMENTS,
        serializer: (element) => element,
      });
      looking._flags = flags;
      const found = looking.parse();
      if (found && found.length > (best?.length ?? 0)) best = found;
      if ((best?.length ?? 0) >= ENOUGH_TEXT || performance.now() > until) break;
    }
    return best;
  }

  function published(value) {
    const at = new Date(String(value ?? ""));
    if (Number.isNaN(at.getTime())) return null;
    const time = document.createElement("time");
    time.dateTime = at.toISOString();
    time.textContent = at.toLocaleDateString(undefined, { dateStyle: "long" });
    return time;
  }

  const FORM = `
    :host { all: initial !important; display: contents !important; }
    dialog {
      --ground: #fff; --ink: #1c1c1e; --soft: #5f6066; --line: #d9d9de; --fill: #f3f3f5;
      --link: #0b57b7;
      color-scheme: only light;
      box-sizing: border-box; position: fixed; inset: 0; margin: 0; border: 0;
      inline-size: 100%; block-size: 100%; max-inline-size: none; max-block-size: none;
      padding: 56px 24px 96px; overflow: auto; overscroll-behavior: contain;
      background: var(--ground); color: var(--ink);
      font: 400 var(--size, 19px) / 1.65 "Segoe UI Variable Text", "Segoe UI", system-ui, sans-serif;
      text-align: start; overflow-wrap: break-word;
    }
    dialog::backdrop { background: var(--ground); }
    dialog[data-theme="sepia"] {
      --ground: #f6ecd9; --ink: #43331f; --soft: #77634a; --line: #dfcfb2; --fill: #eee0c6;
      --link: #8a4b10;
    }
    dialog[data-theme="dark"] {
      --ground: #18181b; --ink: #e4e4e7; --soft: #a1a1aa; --line: #3b3b41; --fill: #26262a;
      --link: #8ab8ff;
      color-scheme: dark;
    }
    article { max-inline-size: var(--column, 66ch); margin-inline: auto; outline: none; }
    header { margin-block-end: 2em; padding-block-end: 1.25em; border-block-end: 1px solid var(--line); }
    header p { margin: 0; color: var(--soft); font-size: 0.8em; }
    header h1 { margin-block: 0.3em 0.4em; }
    h1, h2, h3, h4, h5, h6 { margin-block: 1.6em 0.5em; line-height: 1.25; font-weight: 650; }
    h1 { font-size: 1.75em; } h2 { font-size: 1.4em; } h3 { font-size: 1.2em; }
    h4, h5, h6 { font-size: 1em; }
    p, ul, ol, dl, pre, figure, blockquote, .wide { margin-block: 0 1em; margin-inline: 0; }
    ul, ol { padding-inline-start: 1.6em; }
    dd { margin-inline-start: 1.6em; }
    a { color: var(--link); text-underline-offset: 0.15em; }
    a:focus-visible, button:focus-visible, .wide:focus-visible {
      outline: 2px solid var(--link); outline-offset: 2px; border-radius: 3px;
    }
    img { max-inline-size: 100%; block-size: auto; vertical-align: middle; border-radius: 4px; }
    figure > img, figure > div > img { display: block; margin-inline: auto; }
    figcaption, caption, small { color: var(--soft); font-size: 0.82em; }
    figcaption { margin-block-start: 0.5em; text-align: center; }
    blockquote { padding-inline-start: 1em; border-inline-start: 3px solid var(--line); color: var(--soft); }
    code, kbd, samp, pre { font-family: "Cascadia Code", Consolas, ui-monospace, monospace; font-size: 0.88em; }
    :not(pre) > code, kbd, samp { padding: 0.1em 0.3em; border-radius: 4px; background: var(--fill); }
    pre { overflow: auto; padding: 0.9em 1em; border-radius: 8px; background: var(--fill); line-height: 1.5; tab-size: 2; }
    .wide { overflow: auto; }
    table { border-collapse: collapse; font-size: 0.9em; }
    th, td { padding: 0.4em 0.7em; border: 1px solid var(--line); text-align: start; vertical-align: top; }
    th { background: var(--fill); font-weight: 600; }
    hr { margin-block: 2em; border: 0; border-block-start: 1px solid var(--line); }
    mark { background: #ffe58a; color: #1c1c1e; }
    button {
      position: fixed; inset-block-start: 12px; inset-inline-end: 20px;
      display: grid; place-items: center; inline-size: 36px; block-size: 36px; padding: 0;
      border: 1px solid var(--line); border-radius: 50%; background: var(--ground); color: var(--ink);
      font: 400 20px / 1 system-ui, sans-serif; cursor: pointer;
    }
    button:hover { background: var(--fill); }
  `;

  /** What is shown now: its parts, and how to undo it. */
  let shown = null;

  const systemDark = () => matchMedia("(prefers-color-scheme: dark)");

  function wear(dialog, look) {
    const auto = systemDark().matches ? "dark" : "light";
    dialog.dataset.theme = look.theme === "auto" ? auto : look.theme;
    dialog.style.setProperty("--size", `${look.size}px`);
    dialog.style.setProperty("--column", `${look.width}ch`);
  }

  function close() {
    if (!shown) return;
    const { host, dialog, leaving, bar } = shown;
    shown = null;
    leaving.abort();
    const at = document.adoptedStyleSheets.indexOf(bar);
    if (at >= 0) document.adoptedStyleSheets.splice(at, 1);
    // Closed before it is taken away: the browser then gives the page its
    // focus back.
    if (dialog.open) dialog.close();
    host.remove();
  }

  /** The page's address moved on without a load. */
  const followed = (from) => () => {
    if (location.href !== from) close();
  };

  function open(look, words) {
    const found = find();
    if (typeof found === "string") return found;

    const places = new Map();
    const article = document.createElement("article");
    rebuild(found.content, article, places, 0);
    const length = (article.textContent ?? "").replace(/\s+/g, " ").trim().length;
    if (length < LEAST_TEXT) return "nothing";

    const header = document.createElement("header");
    const line = (...parts) => {
      const kept = parts.filter(Boolean);
      if (!kept.length) return;
      const row = document.createElement("p");
      kept.forEach((part, at) => row.append(...(at ? [" · ", part] : [part])));
      header.append(row);
    };
    line(text(found.siteName, 200) || location.hostname);
    const title = document.createElement("h1");
    title.textContent = text(found.title || document.title, 1_000);
    if (title.textContent) header.append(title);
    line(text(found.byline, 300), published(found.publishedTime));
    article.prepend(header);
    if (["ltr", "rtl"].includes(found.dir)) article.dir = found.dir;
    if (/^[a-z0-9-]{1,35}$/i.test(found.lang ?? "")) article.lang = found.lang;
    // Focus starts on the text, so the keys that scroll do at once.
    article.tabIndex = -1;

    const leave = document.createElement("button");
    leave.type = "button";
    leave.textContent = "×";
    leave.title = words.close;
    leave.setAttribute("aria-label", words.close);

    const dialog = document.createElement("dialog");
    dialog.setAttribute("aria-label", title.textContent || location.hostname);
    dialog.append(leave, article);

    const host = document.createElement("div");
    const root = host.attachShadow({ mode: "closed" });
    const form = new CSSStyleSheet();
    form.replaceSync(FORM);
    root.adoptedStyleSheets = [form];
    root.append(dialog);

    const leaving = new AbortController();
    const until = { signal: leaving.signal };
    // The page's own scroll bar shows beside the dialog, which cannot cover
    // it: it takes the color of the ground. Hiding it would lay the page out
    // again.
    const bar = new CSSStyleSheet();
    let worn = look;
    const dress = (next) => {
      worn = next;
      wear(dialog, next);
      if (!dialog.open) return;
      const ground = getComputedStyle(dialog).backgroundColor;
      bar.replaceSync(`:root { scrollbar-color: ${ground} ${ground} !important; }`);
    };
    dress(look);
    systemDark().addEventListener("change", () => dress(worn), until);
    leave.addEventListener("click", close, until);
    dialog.addEventListener("close", close, until);
    root.addEventListener(
      "click",
      (event) => {
        const link = event.target instanceof Element ? event.target.closest("a[href]") : null;
        if (!link || event.button !== 0 || event.ctrlKey || event.shiftKey || event.metaKey) return;
        const target = new URL(link.href);
        const here = new URL(location.href);
        if (!target.hash || target.href.split("#")[0] !== here.href.split("#")[0]) return;
        let name = target.hash.slice(1);
        try {
          name = decodeURIComponent(name);
        } catch {
          // Written as it is.
        }
        const place = places.get(name);
        if (!place) return;
        // Within the article: go there, and leave the page's address alone.
        event.preventDefault();
        place.scrollIntoView({ block: "start" });
      },
      until,
    );
    // What the person does here is not for the page's own listeners.
    for (const kind of ["click", "auxclick", "keydown", "keyup", "keypress", "wheel", "pointerdown"])
      root.addEventListener(kind, (event) => event.stopPropagation(), { ...until, passive: true });
    globalThis.navigation?.addEventListener("currententrychange", followed(location.href), until);
    addEventListener("pagehide", close, until);

    document.documentElement.append(host);
    dialog.showModal();
    dress(worn);
    document.adoptedStyleSheets.push(bar);
    article.focus({ preventScroll: true });
    shown = { host, dialog, article, leaving, bar, dress };
    return "open";
  }

  const isOpen = () => {
    // The page may have taken the element away: then nothing is shown.
    if (shown && !(shown.host.isConnected && shown.dialog.open)) close();
    return shown !== null;
  };

  return Object.freeze({
    isOpen,
    close,
    open: (look, words) => (isOpen() ? "open" : open(look, words)),
    wear: (look) => isOpen() && shown.dress(look),
    /** The article as it reads, for reading aloud. */
    text: () => (isOpen() ? shown.article.innerText : ""),
  });
})();
