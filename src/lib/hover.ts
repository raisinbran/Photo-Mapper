// Decides which photo the hover card is about. The pointer can slide from one marker to a
// neighbour without ever leaving the layer, so the hit photo is tracked on every move. The card
// follows the photo under the pointer at once: the requirements allow no hover delay.

export type HoverTarget = { id: number; shift: number; /** Pixels the card sits higher than the photo's dot, for a picture drawn above it. */ lift: number };

export class HoverTracker {
  private current: HoverTarget | null = null;
  private dismissed = false;

  constructor(
    private show: (t: HoverTarget) => void,
    private hide: () => void,
  ) {}

  /** The pointer is over this photo. `shift` is the world copy under the pointer, in degrees. */
  move(id: number, shift: number, lift = 0) {
    if (this.current && this.current.id === id && this.current.shift === shift && this.current.lift === lift)
      return;
    const had = this.current !== null && !this.dismissed;
    this.current = { id, shift, lift };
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

/**
 * Where the card goes. `lift` is how far above the dot the card is wanted (a picture's height and
 * gap); with room above, the card sits there. Without room it goes below: for a dot, just under
 * the dot; for a picture, just under the picture's lower edge, never over the picture.
 */
export function hoverCardAnchor(dotY: number, lift: number, need: number, gap = 8): { y: number; below: boolean } {
  const above = dotY - lift;
  if (above >= need) return { y: above, below: false };
  // The card's top sits 14px under y; a picture's lower edge is `gap` above the dot.
  return lift === 0 ? { y: dotY, below: true } : { y: dotY - gap - 14 + 6, below: true };
}
