// The pins on the map as DOM elements: made, updated and removed as the layout or the view changes.
// Kept apart from MapView so it can be tested without a map.

import type { Pin } from './pins';

export type PinEntry = {
  el: HTMLDivElement;
  img: HTMLImageElement;
  badge: HTMLSpanElement;
};

/** A pin's element. Decorative for assistive technology: the photo list gives the same access. */
export function buildPinElement(): PinEntry {
  const el = document.createElement('div');
  el.className = 'pm-pin';
  el.setAttribute('aria-hidden', 'true');
  const frame = document.createElement('div');
  frame.className = 'pm-pin-frame';
  const img = document.createElement('img');
  img.alt = '';
  img.draggable = false;
  img.hidden = true;
  const badge = document.createElement('span');
  badge.className = 'pm-pin-count';
  frame.append(img, badge);
  el.append(frame);
  return { el, img, badge };
}

/** Puts the pin's count, picture and selection on its element. */
export function fillPinElement(e: PinEntry, pin: Pin, url: string | undefined, selectedId: number | null): void {
  const count = pin.members.length;
  e.badge.textContent = count > 1 ? String(count) : '';
  e.badge.hidden = count === 1;
  if (url && e.img.getAttribute('src') !== url) e.img.src = url;
  e.img.hidden = !e.img.getAttribute('src');
  e.el.classList.toggle('selected', pin.members.some((m) => m.id === selectedId));
}

export type PinLayerOps<E> = {
  create(pin: Pin): E;
  update(entry: E, pin: Pin): void;
  remove(entry: E): void;
};

/** Keeps one element per pin shown, keyed by its pictured photo, so a pin that stays is not redrawn anew. */
export class PinLayer<E> {
  private entries = new Map<number, { entry: E; pin: Pin }>();

  constructor(private ops: PinLayerOps<E>) {}

  show(pins: Pin[]): void {
    const wanted = new Set(pins.map((p) => p.id));
    for (const [id, { entry }] of this.entries) {
      if (wanted.has(id)) continue;
      this.ops.remove(entry);
      this.entries.delete(id);
    }
    for (const pin of pins) {
      const have = this.entries.get(pin.id);
      if (have) {
        have.pin = pin;
        this.ops.update(have.entry, pin);
      } else this.entries.set(pin.id, { entry: this.ops.create(pin), pin });
    }
  }

  get shown(): Pin[] {
    return [...this.entries.values()].map((e) => e.pin);
  }

  pin(id: number): Pin | undefined {
    return this.entries.get(id)?.pin;
  }

  entry(id: number): E | undefined {
    return this.entries.get(id)?.entry;
  }

  clear(): void {
    this.show([]);
  }
}
