<script lang="ts">
  /**
   * The arc that turns while something loads, filling the box it is put in.
   * It is stroked like the icons, which the window has drawn already: a
   * gradient cut out by a mask had the graphics driver build a program of its
   * own, and the whole window stood still for some 150 ms the first time one
   * appeared.
   */
</script>

<svg viewBox="0 0 24 24" fill="none" stroke="currentcolor" aria-hidden="true" data-loading-ring>
  <circle cx="12" cy="12" r="11" />
  <path d="M12 1a11 11 0 0 1 11 11" />
</svg>

<style>
  svg {
    display: block;
    inline-size: 100%;
    block-size: 100%;
    stroke-linecap: round;
    stroke-width: 1.5px;
    animation: loading-ring 0.9s linear infinite;
  }

  circle {
    stroke-opacity: 0.2;
  }

  @keyframes loading-ring {
    to {
      rotate: 1turn;
    }
  }

  /* Still, and whole: no part of it points anywhere. */
  @media (prefers-reduced-motion: reduce) {
    svg {
      animation: none;
    }

    circle {
      stroke-opacity: 0.6;
    }

    path {
      display: none;
    }
  }
</style>
