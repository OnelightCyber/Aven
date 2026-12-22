<script lang="ts">
  import { onDestroy, tick, untrack } from "svelte";
  import * as screenshotRequest from "$session/screenshot-request.svelte";
  import { holdChromeModal } from "$domain/surface";
  import * as notices from "$session/notice.svelte";
  import * as m from "$shared/i18n/messages";
  import {
    commands,
    type ScreenshotAnswerV1,
    type ScreenshotAreaV1,
    type ScreenshotKeepV1,
    type ScreenshotKeptV1,
    type ScreenshotTakenV1,
  } from "$shared/ipc/bindings";
  import Button from "$shared/ui/Button";
  import { refusal } from "../lib/refusal";
  import { between, inPicture, middle, moved, sized, type Box, type Point } from "../lib/selection";

  // The page is a native view above the interface, so its picture is taken
  // first; then the page is held off, and its picture stands exactly where
  // it was while the person chooses a part. Native keeps the picture itself:
  // what is sent back is a rectangle.
  let dialog = $state<HTMLDialogElement>();
  let stage = $state<HTMLElement>();
  let sheet = $state<HTMLElement>();
  let mark = $state<HTMLElement>();
  let shot = $state.raw<ScreenshotTakenV1 | null>(null);
  let box = $state.raw<Box | null>(null);
  let taking = $state(false);
  let keeping = $state<ScreenshotKeepV1 | null>(null);
  let failure = $state<string | null>(null);
  /** Where a drag began over the picture, and where the pointer is now. */
  let drag = $state.raw<{ from: Point; at: Point } | null>(null);
  let release: (() => void) | null = null;
  /** Told apart so an answer that comes after the person left is let go. */
  let round = 0;

  const STEP = 10;
  const ARROWS: Record<string, Point> = {
    ArrowLeft: { x: -1, y: 0 },
    ArrowRight: { x: 1, y: 0 },
    ArrowUp: { x: 0, y: -1 },
    ArrowDown: { x: 0, y: 1 },
  };

  const uid = $props.id();
  let part = $derived(
    shot && box ? inPicture(box, shown(), { width: shot.width, height: shot.height }) : null,
  );

  function shown() {
    return { width: sheet?.clientWidth ?? 1, height: sheet?.clientHeight ?? 1 };
  }

  function letGo(id: string) {
    void commands.screenshotDrop(id).catch(() => {});
  }

  /** A picture that is there to be shown, or why there is none; null once
   *  nobody waits for it. */
  async function take(area: ScreenshotAreaV1): Promise<ScreenshotAnswerV1 | null> {
    const mine = ++round;
    const failed: ScreenshotAnswerV1 = { type: "refused", reason: "failed" };
    let answer = await commands.screenshotTake(area).catch(() => failed);
    if (answer.type === "taken") {
      const { id, address } = answer;
      const image = new Image();
      image.src = address;
      try {
        await image.decode();
      } catch {
        letGo(id);
        answer = failed;
      }
      if (mine !== round) letGo(id);
    }
    return mine === round ? answer : null;
  }

  async function begin() {
    const answer = await take("visible");
    if (!answer) return;
    if (answer.type === "refused") {
      notices.show(refusal(answer.reason), "picture");
      finish();
      return;
    }
    shot = answer;
    release = holdChromeModal();
    await tick();
    if (!shot || !dialog) return;
    dialog.showModal();
    stage?.focus({ preventScroll: true });
  }

  async function takeWhole() {
    if (taking || keeping) return;
    taking = true;
    failure = null;
    // The browser draws only a page that is on screen.
    release?.();
    release = null;
    const answer = await take("whole");
    taking = false;
    if (!answer) return;
    release = holdChromeModal();
    if (answer.type === "refused") failure = refusal(answer.reason);
    else {
      shot = answer;
      box = null;
    }
    await tick();
    stage?.scrollTo({ top: 0 });
    stage?.focus({ preventScroll: true });
  }

  async function keep(way: ScreenshotKeepV1) {
    if (!shot || taking || keeping) return;
    keeping = way;
    failure = null;
    const failed: ScreenshotKeptV1 = { type: "refused", reason: "failed" };
    const answer = await commands.screenshotFinish(shot.id, part, way).catch(() => failed);
    keeping = null;
    if (answer.type === "refused") {
      // Still kept, so it can be tried again, unless it is gone.
      if (shot && answer.reason !== "gone") failure = refusal(answer.reason);
      else {
        notices.show(refusal(answer.reason), "picture");
        finish();
      }
      return;
    }
    notices.show(
      answer.type === "copied" ? m.screenshot_copied() : m.screenshot_saved(),
      "picture",
    );
    finish();
  }

  /** Puts everything away, whichever way it ended. */
  function finish() {
    round += 1;
    if (dialog?.open) dialog.close();
    if (shot) letGo(shot.id);
    shot = null;
    box = null;
    drag = null;
    failure = null;
    taking = false;
    release?.();
    release = null;
    screenshotRequest.done();
  }

  $effect(() => {
    if (screenshotRequest.pending()) untrack(() => void begin());
  });
  onDestroy(finish);

  function over(event: PointerEvent): Point {
    const edge = sheet!.getBoundingClientRect();
    return { x: event.clientX - edge.left, y: event.clientY - edge.top };
  }

  function down(event: PointerEvent) {
    if (event.button !== 0 || taking || keeping || !sheet) return;
    event.preventDefault();
    stage?.focus({ preventScroll: true });
    sheet.setPointerCapture(event.pointerId);
    const at = over(event);
    drag = { from: at, at };
    box = null;
  }

  function move(event: PointerEvent) {
    if (!drag) return;
    drag = { ...drag, at: over(event) };
    box = between(drag.from, drag.at, shown());
  }

  function view(): Box {
    const size = shown();
    return {
      x: 0,
      y: stage?.scrollTop ?? 0,
      width: size.width,
      height: Math.min(size.height, stage?.clientHeight ?? size.height),
    };
  }

  function key(event: KeyboardEvent) {
    if (taking || keeping || event.isComposing) return;
    const arrow = ARROWS[event.key];
    if (arrow) {
      event.preventDefault();
      const by = event.ctrlKey ? 1 : STEP;
      const step = { x: arrow.x * by, y: arrow.y * by };
      if (!box) box = middle(view());
      else box = (event.shiftKey ? sized : moved)(box, step, shown());
      void tick().then(() => mark?.scrollIntoView({ block: "nearest" }));
    } else if (event.key === "Enter") {
      event.preventDefault();
      void keep("copy");
    }
  }

  function shortcut(event: KeyboardEvent) {
    if (!event.ctrlKey || event.shiftKey || event.altKey || event.isComposing) return;
    const way = { c: "copy", s: "save" }[event.key.toLowerCase()] as ScreenshotKeepV1 | undefined;
    if (!way) return;
    event.preventDefault();
    void keep(way);
  }
</script>

<dialog
  bind:this={dialog}
  class="screenshot"
  aria-labelledby={`${uid}-title`}
  onclose={finish}
  onkeydown={shortcut}
>
  {#if shot}
    <h2 id={`${uid}-title`} class="sr-only">{m.screenshot_title()}</h2>
    <div
      class="place"
      style:--left="{shot.left ?? 0}px"
      style:--top="{shot.top ?? 0}px"
      style:--width="{shot.shown_width ?? 0}px"
      style:--height="{shot.shown_height ?? 0}px"
    >
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_no_noninteractive_tabindex (the arrow keys and Enter are its keyboard) -->
      <div
        class="stage"
        bind:this={stage}
        role="application"
        tabindex="0"
        aria-label={m.screenshot_title()}
        aria-describedby={`${uid}-hint`}
        onkeydown={key}
      >
        <!-- svelte-ignore a11y_no_static_element_interactions (the stage around it has the keyboard) -->
        <div
          class="sheet"
          bind:this={sheet}
          style:aspect-ratio="{shot.width} / {shot.height}"
          onpointerdown={down}
          onpointermove={move}
          onpointerup={() => (drag = null)}
          onpointercancel={() => (drag = null)}
        >
          <img src={shot.address} alt="" draggable="false" />
          {#if box}<span
              bind:this={mark}
              class="mark"
              aria-hidden="true"
              style:left="{box.x}px"
              style:top="{box.y}px"
              style:width="{box.width}px"
              style:height="{box.height}px"
            ></span>{/if}
        </div>
      </div>
      <div class="bar" data-drawing={drag ? "" : undefined}>
        {#if failure}<p class="failure" role="alert">{failure}</p>
        {:else if shot.cut}<p role="status">{m.screenshot_cut()}</p>{/if}
        <p id={`${uid}-hint`} class="hint">{m.screenshot_hint()}</p>
        <div class="choices">
          <span class="size" role="status"
            >{taking
              ? m.screenshot_taking()
              : m.screenshot_size({
                  width: part?.width ?? shot.width,
                  height: part?.height ?? shot.height,
                })}</span
          >
          <Button disabled={!!keeping} pending={taking} onclick={() => void takeWhole()}
            >{m.screenshot_whole()}</Button
          >
          <Button onclick={finish}>{m.action_cancel()}</Button>
          <Button
            disabled={taking || !!keeping}
            pending={keeping === "save"}
            onclick={() => void keep("save")}>{m.screenshot_save()}</Button
          >
          <Button
            variant="primary"
            disabled={taking || !!keeping}
            pending={keeping === "copy"}
            onclick={() => void keep("copy")}>{m.screenshot_copy()}</Button
          >
        </div>
      </div>
    </div>
  {/if}
</dialog>

<style>
  /* The whole window, with nothing drawn: only the picture and its bar show,
     and the interface around them is inert. */
  .screenshot {
    inline-size: 100vw;
    block-size: 100vh;
    max-inline-size: none;
    max-block-size: none;
    margin: 0;
    padding: 0;
    overflow: hidden;
    border: 0;
    color: var(--color-text);
    background: transparent;
  }

  .screenshot::backdrop {
    background: transparent;
  }

  /* The page's own place. A window made smaller meanwhile keeps it in view. */
  .place {
    position: absolute;
    left: min(var(--left), 100vw - 240px);
    top: min(var(--top), 100vh - 160px);
    inline-size: min(var(--width), 100vw - var(--left));
    block-size: min(var(--height), 100vh - var(--top));
    min-inline-size: 240px;
    min-block-size: 160px;
  }

  .stage {
    position: absolute;
    inset: 0;
    overflow: hidden auto;
    border-radius: var(--radius-row);
    background: var(--color-canvas);
    outline: none;
    cursor: crosshair;
    user-select: none;
  }

  .stage:focus-visible {
    box-shadow: 0 0 0 2px var(--color-ring);
  }

  .sheet {
    position: relative;
    overflow: clip;
    inline-size: 100%;
    touch-action: none;
  }

  img {
    display: block;
    inline-size: 100%;
    block-size: 100%;
    pointer-events: none;
  }

  /* What is left out is dimmed by the shadow around what is kept: dark in
     both appearances, since a page has its own colors. */
  .mark {
    position: absolute;
    box-sizing: border-box;
    border: 1px solid var(--color-ring);
    box-shadow: 0 0 0 100vmax var(--screenshot-veil);
    pointer-events: none;
  }

  .bar {
    position: absolute;
    inset-inline: 0;
    inset-block-end: 16px;
    display: grid;
    gap: 8px;
    inline-size: fit-content;
    max-inline-size: calc(100% - 24px);
    max-block-size: calc(100% - 24px);
    margin-inline: auto;
    padding: 12px;
    overflow-y: auto;
    border: 1px solid var(--color-border-strong);
    border-radius: var(--radius-panel);
    background: var(--color-raised);
    box-shadow: var(--shadow-overlay);
  }

  /* The corner being drawn may be under it. */
  .bar[data-drawing] {
    visibility: hidden;
  }

  p {
    margin: 0;
    font-size: var(--text-label);
  }

  .hint {
    color: var(--color-muted);
  }

  .failure {
    color: var(--color-danger);
  }

  .choices {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
  }

  .size {
    flex: 1;
    color: var(--color-muted);
    font-size: var(--text-label);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
</style>
