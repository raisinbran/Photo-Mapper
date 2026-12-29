<script lang="ts">
  /**
   * Work under way, as a labelled bar. With a `fraction` it fills from the left with the share
   * done, while a soft streak of light crosses the filled part, so a slow job never looks frozen.
   * With no share known a soft segment sweeps along it instead.
   */
  let { label, text = label, fraction }: {
    label: string;
    /** What the bar shows, if not its label. */
    text?: string;
    /** From 0 to 1, null before the first report, or left out for work that reports no share. */
    fraction?: number | null;
  } = $props();

  const percent = $derived(fraction == null ? null : Math.min(1, Math.max(0, fraction)) * 100);
</script>

<div
  class="progress"
  class:measured={fraction !== undefined}
  role="progressbar"
  aria-label={label}
  aria-valuemin={percent === null ? undefined : 0}
  aria-valuemax={percent === null ? undefined : 100}
  aria-valuenow={percent === null ? undefined : Math.floor(percent)}
  aria-valuetext={percent === null ? undefined : `${text} ${Math.floor(percent)}%`}
>
  <!-- An empty bar has no filled part to show life in, so it sweeps until some work is done. -->
  {#if percent}
    <span class="share" style:width={`${percent}%`} aria-hidden="true"></span>
  {:else}
    <span class="fill" aria-hidden="true"></span>
  {/if}
  <span class="text" aria-hidden="true">{text}</span>
  {#if percent}
    <!-- The same text again in the filled part's own text colour, cut to that part. -->
    <span class="text on-share" style:clip-path={`inset(0 ${100 - percent}% 0 0)`} aria-hidden="true">{text}</span>
  {/if}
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
  .progress.measured {
    flex: 1 1 0;
    width: auto;
    min-width: 136px;
    background: var(--color-progress-track);
    box-shadow: none;
  }
  .measured .text {
    overflow: hidden;
    white-space: nowrap;
    font-weight: 600;
    color: var(--color-on-track);
  }
  .share {
    position: absolute;
    top: 0;
    bottom: 0;
    left: 0;
    overflow: hidden;
    border-radius: var(--radius-control);
    background: var(--color-accent);
    transition: width 0.3s ease;
  }
  /* The light moves as a background position, not a transform: the Mac app's web view keeps a
     transform's percentages at the width the filled part began with, so it never crossed it. The
     picture is three parts wide with the light in the middle one, and goes from just off the left
     edge to just off the right. */
  .share::after {
    content: '';
    position: absolute;
    inset: 0;
    background: linear-gradient(90deg, transparent 33.333%, var(--color-sheen), transparent 66.667%) no-repeat;
    background-size: 300% 100%;
    background-position-x: 100%;
    animation: sheen 2s ease-in-out infinite;
  }
  .measured .on-share {
    position: absolute;
    inset: 0;
    color: var(--color-on-accent);
    transition: clip-path 0.3s ease;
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
  @keyframes sheen {
    to {
      background-position-x: 0;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .fill {
      animation: none;
    }
    .share::after {
      display: none;
    }
  }
</style>
