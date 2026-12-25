<script lang="ts">
  /** Work under way with no known share done: a soft segment sweeps along a labelled bar. */
  let { label }: { label: string } = $props();
</script>

<div class="progress" role="progressbar" aria-label={label}>
  <span class="fill" aria-hidden="true"></span>
  <span class="text" aria-hidden="true">{label}</span>
</div>

<style>
  .progress {
    position: relative;
    width: min(240px, 80%);
    height: 20px;
    overflow: hidden;
    border-radius: var(--radius-control);
    background: var(--color-card);
    box-shadow: var(--shadow-overlay);
  }
  .fill {
    position: absolute;
    top: 0;
    bottom: 0;
    left: 0;
    width: 40%;
    border-radius: var(--radius-control);
    background: color-mix(in srgb, var(--color-accent) 35%, transparent);
    animation: sweep 1.2s ease-in-out infinite;
  }
  .text {
    position: relative;
    display: block;
    text-align: center;
    font-size: var(--text-xs);
    line-height: 20px;
    color: var(--color-text);
  }
  /* Left to right, then again from the left; never back and forth. */
  @keyframes sweep {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(250%);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .fill {
      animation: none;
    }
  }
</style>
