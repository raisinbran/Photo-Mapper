<!-- The map's own zoom buttons and compass, in the app's colours. The compass needle follows the
     map's turn; click it for north up, or drag it (or use the arrow keys on it) to turn the map. -->
<script lang="ts">
  import { dragTurn } from './turn';
  import { tooltipRight } from './tooltip';

  type Props = {
    /** Degrees the map is turned. */
    bearing: number;
    /** Why the map can't be turned now, or null when it can. */
    locked: string | null;
    onzoom: (step: 1 | -1) => void;
    /** Turn the map to this bearing; `ease` for a jump the eye should follow. */
    onturn: (bearing: number, ease: boolean) => void;
  };
  let { bearing, locked, onzoom, onturn }: Props = $props();

  const KEY_STEP = 15;
  let drag: ReturnType<typeof dragTurn> | null = null;
  /** True once a press has turned the map, so its click does not also turn it back. */
  let turned = false;

  function down(e: PointerEvent & { currentTarget: HTMLButtonElement }) {
    turned = false;
    if (locked || e.button !== 0) return;
    const r = e.currentTarget.getBoundingClientRect();
    drag = dragTurn({ x: r.left + r.width / 2, y: r.top + r.height / 2 }, { x: e.clientX, y: e.clientY }, bearing);
    e.currentTarget.setPointerCapture(e.pointerId);
  }

  function move(e: PointerEvent) {
    const to = drag?.({ x: e.clientX, y: e.clientY });
    if (to === undefined || to === null) return;
    turned = true;
    onturn(to, false);
  }

  function key(e: KeyboardEvent) {
    if (locked || (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight')) return;
    e.preventDefault();
    onturn(bearing + (e.key === 'ArrowLeft' ? -KEY_STEP : KEY_STEP), true);
  }
</script>

<div class="map-controls">
  <div class="group">
    <button type="button" aria-label="Zoom in" use:tooltipRight={'Zoom in'} onclick={() => onzoom(1)}>
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg>
    </button>
    <button type="button" aria-label="Zoom out" use:tooltipRight={'Zoom out'} onclick={() => onzoom(-1)}>
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12h14" /></svg>
    </button>
  </div>
  <span class="group" use:tooltipRight={locked ?? 'Drag to turn, click for north'}>
    <button
      type="button"
      aria-label="Compass: turn north up"
      disabled={locked !== null}
      onpointerdown={down}
      onpointermove={move}
      onpointerup={() => (drag = null)}
      onpointercancel={() => (drag = null)}
      onkeydown={key}
      onclick={() => {
        if (!turned) onturn(0, true);
      }}
    >
      <svg class="needle" viewBox="0 0 24 24" aria-hidden="true" style:transform="rotate({-bearing}deg)">
        <path class="north" d="M12 2 16 12H8Z" />
        <path class="south" d="M12 22 8 12h8Z" />
      </svg>
    </button>
  </span>
</div>

<style>
  .map-controls {
    position: absolute;
    top: 10px;
    left: 10px;
    z-index: 1;
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  .group {
    display: flex;
    flex-direction: column;
    border: 1px solid var(--color-border);
    border-radius: var(--radius-control);
    background: var(--color-card);
    box-shadow: var(--shadow-overlay);
  }
  button {
    display: grid;
    place-items: center;
    width: var(--control-height);
    height: var(--control-height);
    padding: 0;
    border: 0;
    border-radius: var(--radius-control);
    background: none;
    color: var(--color-text);
    cursor: pointer;
    touch-action: none;
  }
  button:hover:enabled {
    background: var(--color-control-hover);
  }
  button:disabled {
    color: var(--color-text-muted);
    opacity: 0.5;
    cursor: default;
  }
  button + button {
    border-top: 1px solid var(--color-border);
  }
  svg {
    width: 16px;
    height: 16px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
  }
  .needle {
    width: 20px;
    height: 20px;
    stroke: none;
  }
  .north {
    fill: var(--color-danger);
  }
  .south {
    fill: var(--color-text-muted);
  }
</style>
