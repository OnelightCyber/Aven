// Shows a page in another language once the person asks. It finds the texts
// near what is on screen, hands them out in small lots, and puts back what
// comes in their place: as text, never as markup, so an answer can change
// words and nothing else. It runs in Aven's own world, keeps what each text
// was, and gives it back when the person wants the original.
(() => {
  "use strict";
  if (globalThis.__avenTranslate) return;

  const MAX_LENGTH = 4_000;
  // The first lot is short, so that the page answers soon.
  const FIRST_CHARACTERS = 1_200;
  const LOT_CHARACTERS = 3_000;
  const LOT_TEXTS = 60;
  // One page is not read without end: a feed can go on for ever.
  const MAX_CHARACTERS = 200_000;
  // A text the page keeps changing, such as a clock, is let be.
  const MAX_TIMES = 3;
  const SETTLE_MS = 200;
  const SKIP =
    "script, style, noscript, template, code, pre, kbd, samp, var, textarea, select, svg, math, [translate=no], .notranslate, [contenteditable]:not([contenteditable=false])";
  const LETTERS = /\p{L}{2}/u;

  let run = null;

  const wants = (node) => {
    const parent = node.parentElement;
    return (
      parent !== null &&
      run.changed.get(node)?.shown !== node.data &&
      node.data.length <= MAX_LENGTH &&
      LETTERS.test(node.data) &&
      (run.times.get(node) ?? 0) < MAX_TIMES &&
      !parent.closest(SKIP)
    );
  };
  /** The nearest element around a text that has a place on screen. */
  const placeOf = (node) => {
    let place = node.parentElement;
    while (place && getComputedStyle(place).display === "contents")
      place = place.parentElement;
    return place;
  };
  const wait = (node) => {
    if (!wants(node)) return 0;
    const place = placeOf(node);
    if (!place) return 0;
    const texts = run.waiting.get(place);
    if (texts) texts.add(node);
    else {
      run.waiting.set(place, new Set([node]));
      run.near.observe(place);
    }
    return 1;
  };
  const waitIn = (root) => {
    if (root.nodeType === Node.TEXT_NODE) return wait(root);
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    let found = 0;
    while (walker.nextNode()) found += wait(walker.currentNode);
    return found;
  };

  /** The space around a text belongs to the page's layout, not to the words,
   *  and each text is one line on its way. */
  const wordsOf = (text) => text.trim().replace(/\s+/g, " ");
  const show = (node, original, translated) => {
    const [, before, after] = /^(\s*)[\s\S]*?(\s*)$/.exec(original);
    const shown = before + translated + after;
    run.changed.set(node, { original, shown });
    run.times.set(node, (run.times.get(node) ?? 0) + 1);
    if (shown !== original) node.data = shown;
  };

  /** What is near the screen now and not known yet, as one lot. */
  const lot = () => {
    const nodes = [];
    const words = new Map();
    const limit = run.sent === 0 ? FIRST_CHARACTERS : LOT_CHARACTERS;
    let size = 0;
    while (run.ready.length > 0 && words.size < LOT_TEXTS && size < limit) {
      const node = run.ready.shift();
      if (!node.isConnected || !wants(node)) continue;
      const original = node.data;
      const text = wordsOf(original);
      const known = run.known.get(text);
      if (known !== undefined) {
        show(node, original, known);
        continue;
      }
      nodes.push({ node, original, text });
      if (words.has(text)) continue;
      words.set(text, words.size);
      size += text.length;
    }
    if (words.size === 0) return null;
    run.sent += size;
    run.lots += 1;
    run.out.set(run.lots, { nodes, words });
    return { id: run.lots, texts: [...words.keys()] };
  };
  /** Answers whoever waits for a lot, when there is one or none will come. */
  const answer = () => {
    if (!run.asking) return;
    // Said once: whoever asks again waits until this run or the page ends.
    if (run.full) return;
    run.full = run.sent >= MAX_CHARACTERS;
    const next = run.full ? { id: 0, texts: [] } : lot();
    if (next === null) return;
    const { asking } = run;
    run.asking = null;
    asking(next);
  };

  const begin = (token) => {
    const mine = {
      token,
      changed: new Map(),
      times: new WeakMap(),
      known: new Map(),
      waiting: new Map(),
      ready: [],
      out: new Map(),
      lots: 0,
      sent: 0,
      full: false,
      asking: null,
      settling: 0,
      fresh: new Set(),
    };
    // A screen's worth ahead is ready before it is scrolled to. What is
    // hidden, such as a closed menu, counts as near once it is shown.
    mine.near = new IntersectionObserver(
      (entries) => {
        for (const { isIntersecting, target } of entries) {
          if (!isIntersecting) continue;
          mine.near.unobserve(target);
          for (const node of mine.waiting.get(target) ?? [])
            mine.ready.push(node);
          mine.waiting.delete(target);
        }
        if (mine === run) answer();
      },
      { rootMargin: "25% 0px 100% 0px" },
    );
    mine.watcher = new MutationObserver((records) => {
      for (const record of records) {
        if (record.type === "characterData") mine.fresh.add(record.target);
        for (const node of record.addedNodes) mine.fresh.add(node);
      }
      if (mine.fresh.size === 0 || mine.settling) return;
      mine.settling = setTimeout(() => {
        mine.settling = 0;
        const roots = [...mine.fresh];
        mine.fresh.clear();
        if (mine !== run) return;
        // What left the page is let go with what is known about it.
        for (const node of mine.changed.keys())
          if (!node.isConnected) mine.changed.delete(node);
        for (const place of mine.waiting.keys())
          if (!place.isConnected) {
            mine.near.unobserve(place);
            mine.waiting.delete(place);
          }
        for (const root of roots) if (root.isConnected) waitIn(root);
      }, SETTLE_MS);
    });
    return mine;
  };

  const stop = () => {
    const last = run;
    if (!last) return false;
    last.watcher.disconnect();
    last.near.disconnect();
    clearTimeout(last.settling);
    last.asking?.(null);
    for (const [node, texts] of last.changed)
      if (node.data === texts.shown) node.data = texts.original;
    run = null;
    return true;
  };

  Object.defineProperty(globalThis, "__avenTranslate", {
    value: Object.freeze({
      /** Begins, and says how many texts there are. Nothing on another site
       *  than the one the person agreed to: the tab may have moved since. */
      start(token, origin) {
        if (location.origin !== origin) return null;
        stop();
        if (!document.body) return 0;
        run = begin(token);
        const found = waitIn(document.body);
        run.watcher.observe(document.body, {
          subtree: true,
          childList: true,
          characterData: true,
        });
        return found;
      },
      /** The next lot, once there is one. None when this run is over; a lot
       *  with no number when the page has had its share. */
      next(token) {
        if (run?.token !== token || run.asking) return null;
        return new Promise((resolve) => {
          run.asking = resolve;
          answer();
        });
      },
      /** Shows what a lot became. A text without an answer stays as it is. */
      put(token, id, texts) {
        const given = run?.token === token ? run.out.get(id) : undefined;
        if (!given || !Array.isArray(texts)) return false;
        run.out.delete(id);
        for (const [text, index] of given.words)
          if (typeof texts[index] === "string")
            run.known.set(text, texts[index]);
        for (const { node, original, text } of given.nodes) {
          const translated = run.known.get(text);
          // The page may have changed the text meanwhile.
          if (translated === undefined || node.data !== original) continue;
          show(node, original, translated);
        }
        return true;
      },
      stop,
    }),
    writable: false,
    configurable: false,
  });
})();
