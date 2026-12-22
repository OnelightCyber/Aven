<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { holdChromeModal } from "$domain/surface";
  import { pictureSource, scene } from "$shared/sky";
  import type { LaunchOrder } from "../lib/launch.worker";
  import { LAUNCH, openingAt } from "../lib/plan";

  /**
   * The name forming out of the sky's own dots as the window shows, the way
   * the welcome draws it. It is laid out before the window is revealed and
   * runs once `running` says the window is on screen. Pages are native views
   * above the chrome, so they are held off the screen while it plays, then let
   * through. A click or a key ends it at once.
   */
  let { running, onfade, ondone }: { running: boolean; onfade: () => void; ondone: () => void } =
    $props();

  let width = $state(window.innerWidth);
  let height = $state(window.innerHeight);
  const density = window.devicePixelRatio || 1;
  // More than two device pixels a pixel shows in no dot this small.
  const fine = Math.min(2, density);
  let sky = $derived(scene());
  const opening = openingAt(window.innerWidth, window.innerHeight, density);
  // A window that takes its size only as it shows carries the scene with it.
  let grow = $derived(
    opening
      ? Math.max(1, (width * 1.04) / opening.page.width, (height * 1.04) / opening.page.height)
      : 1,
  );

  let skyCanvas = $state<HTMLCanvasElement>();
  let airCanvas = $state<HTMLCanvasElement>();
  let fading = $state(false);
  let release: (() => void) | null = holdChromeModal();
  let thread: Worker | null = null;
  const timers: ReturnType<typeof setTimeout>[] = [];
  let ended = false;

  const order = (message: LaunchOrder, moved: (OffscreenCanvas | ImageBitmap)[] = []) =>
    thread?.postMessage(message, moved);

  function fade() {
    if (fading) return;
    fading = true;
    onfade();
  }

  function end() {
    if (ended) return;
    ended = true;
    fade();
    leave();
    ondone();
  }

  function leave() {
    for (const timer of timers) clearTimeout(timer);
    thread?.terminate();
    thread = null;
    release?.();
    release = null;
  }

  onMount(() => {
    if (!opening || !skyCanvas || !airCanvas) return end();
    try {
      thread = new Worker(new URL("../lib/launch.worker.ts", import.meta.url), { type: "module" });
      // Without its thread there is nothing to see, so nothing is waited for.
      thread.addEventListener("error", end, { once: true });
      const ink = getComputedStyle(airCanvas).getPropertyValue("--sky-ink").trim() || "#fff";
      const canvases = [skyCanvas, airCanvas].map((canvas) => canvas.transferControlToOffscreen());
      order(
        {
          kind: "stage",
          opening,
          sky: canvases[0]!,
          air: canvases[1]!,
          density: fine,
          ink,
        },
        canvases,
      );
    } catch {
      return end();
    }
  });

  // Again when a space puts its own theme on before the window shows.
  $effect(() => {
    const wanted = sky;
    void (async () => {
      const image = new Image();
      image.src = pictureSource(wanted);
      await image.decode();
      const picture = await createImageBitmap(image);
      image.src = "";
      if (thread && wanted === sky) order({ kind: "picture", scene: wanted, picture }, [picture]);
      else picture.close();
    })().catch(() => {
      // The name still forms, over the sky's own paper.
    });
  });

  $effect(() => {
    if (!running || ended) return;
    order({ kind: "play" });
    timers.push(setTimeout(fade, LAUNCH.fadeAt), setTimeout(end, LAUNCH.doneAt));
    window.addEventListener("pointerdown", end, true);
    window.addEventListener("keydown", end, true);
    return () => {
      window.removeEventListener("pointerdown", end, true);
      window.removeEventListener("keydown", end, true);
    };
  });

  onDestroy(leave);
</script>

<svelte:window bind:innerWidth={width} bind:innerHeight={height} />

<div class="launch" class:fading aria-hidden="true" data-sky={sky} style:--fade="{LAUNCH.fade}ms">
  {#if opening}
    <div
      class="page"
      style:width="{opening.page.width}px"
      style:height="{opening.page.height}px"
      style:scale={grow}
    >
      <canvas
        class="sky"
        bind:this={skyCanvas}
        width={opening.sky.frame.columns}
        height={opening.sky.frame.rows}
        style:width="{opening.sky.width}px"
        style:height="{opening.sky.height}px"
      ></canvas>
      <canvas
        class="air"
        bind:this={airCanvas}
        width={Math.ceil(opening.air.w * fine)}
        height={Math.ceil(opening.air.h * fine)}
        style:left="{opening.air.x}px"
        style:top="{opening.air.y}px"
        style:width="{opening.air.w}px"
        style:height="{opening.air.h}px"
      ></canvas>
    </div>
  {/if}
</div>

<style>
  /* Above everything the window draws; the page itself is held off. */
  .launch {
    position: fixed;
    inset: 0;
    z-index: 2147483000;
    display: grid;
    place-content: center;
    overflow: hidden;
    background: var(--sky-paper);
  }

  .page {
    position: relative;
  }

  canvas {
    position: absolute;
  }

  /* One dot of the print is a whole number of device pixels. */
  .sky {
    inset-block-start: 0;
    inset-inline-start: 0;
    image-rendering: pixelated;
  }

  /* Opacity and scale only: the compositor plays it beside the startup work. */
  .fading {
    animation: fade var(--fade) cubic-bezier(0.4, 0, 1, 1) both;
  }

  @keyframes fade {
    to {
      opacity: 0;
      scale: 1.02;
    }
  }
</style>
