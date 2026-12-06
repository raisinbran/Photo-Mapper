// Decides which photo the hover card is about. The pointer can slide from one marker to a
// neighbour without ever leaving the layer, so the hit photo is tracked on every move. The card
// follows the photo under the pointer at once: the requirements allow no hover delay.

export type HoverTarget = { id: number; shift: number };

export class HoverTracker {
  private current: HoverTarget | null = null;
  private dismissed = false;

  constructor(
    private show: (t: HoverTarget) => void,
    private hide: () => void,
  ) {}

  /** The pointer is over this photo. `shift` is the world copy under the pointer, in degrees. */
  move(id: number, shift: number) {
    if (this.current && this.current.id === id && this.current.shift === shift)
      return;
    const had = this.current !== null && !this.dismissed;
    this.current = { id, shift };
    this.dismissed = false;
    if (had) this.hide();
    this.show(this.current);
  }

  /** Escape: hide the card, and keep it hidden until the pointer reaches a different photo. */
  dismiss() {
    if (!this.current || this.dismissed) return;
    this.dismissed = true;
    this.hide();
  }

  /** The pointer left the markers, pressed, or the map changed under it. */
  leave() {
    const had = this.current !== null && !this.dismissed;
    this.current = null;
    this.dismissed = false;
    if (had) this.hide();
  }
}

/** Whole world copies between a rendered marker and its stored longitude. */
export function worldShift(pointerLng: number, storedLng: number): number {
  return Math.round((pointerLng - storedLng) / 360) * 360;
}
