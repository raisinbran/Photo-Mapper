// Decides which photo the hover card is about. The pointer can slide from one marker to a
// neighbour without ever leaving the layer, so the hit photo is tracked on every move: the card
// restarts its pause only when the photo under the pointer changes.

export type HoverTarget = { id: number; shift: number };

export class HoverTracker {
  private current: HoverTarget | null = null;
  private timer: ReturnType<typeof setTimeout> | undefined;

  constructor(
    private delayMs: number,
    private show: (t: HoverTarget) => void,
    private hide: () => void,
  ) {}

  /** The pointer is over this photo. `shift` is the world copy under the pointer, in degrees. */
  move(id: number, shift: number) {
    if (this.current && this.current.id === id && this.current.shift === shift) return;
    this.reset();
    const target = { id, shift };
    this.current = target;
    this.timer = setTimeout(() => {
      if (this.current === target) this.show(target);
    }, this.delayMs);
  }

  /** The pointer left the markers, pressed, or the map changed under it. */
  leave() {
    this.reset();
  }

  private reset() {
    clearTimeout(this.timer);
    this.timer = undefined;
    const had = this.current !== null;
    this.current = null;
    if (had) this.hide();
  }
}

/** Whole world copies between a rendered marker and its stored longitude. */
export function worldShift(pointerLng: number, storedLng: number): number {
  return Math.round((pointerLng - storedLng) / 360) * 360;
}
