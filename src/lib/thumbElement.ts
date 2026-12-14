// The small picture drawn above a photo's dot. It is decorative for assistive technology (the list
// and the dot give the same access), but a pointer can hover it for the larger preview or click it
// to select the photo.

export type ThumbHandlers = {
  enter: () => void;
  leave: () => void;
  select: () => void;
};

export function buildThumbElement(url: string, h: ThumbHandlers): { el: HTMLDivElement; img: HTMLImageElement } {
  const el = document.createElement('div');
  el.className = 'pm-thumb';
  el.setAttribute('aria-hidden', 'true');
  const img = document.createElement('img');
  img.alt = '';
  img.src = url;
  el.append(img);
  el.addEventListener('mouseenter', h.enter);
  el.addEventListener('mouseleave', h.leave);
  el.addEventListener('click', (e) => {
    // The map's own click handling must not also run for this click.
    e.stopPropagation();
    h.select();
  });
  return { el, img };
}

/** Whole worlds, in degrees, between a photo's stored longitude and the copy its picture is drawn on. */
export const thumbShift = (storedLon: number, drawnLon: number): number => drawnLon - storedLon;

/** True when a pointer event started on a picture (or inside it), whose own enter and leave then own the hover. */
export function overThumbnail(target: EventTarget | null): boolean {
  return target instanceof Element && target.closest('.pm-thumb') !== null;
}

/**
 * Which picture, if any, owns the hover card right now. Plain fields, not reactive state, so that
 * reading it while the map's data is replaced does not subscribe that work to hover changes.
 */
export class ThumbHoverOwner {
  private id: number | null = null;

  enter(id: number): void {
    this.id = id;
  }

  /** The pointer left the picture, or moved onto a dot, cluster or empty map. */
  release(): void {
    this.id = null;
  }

  /** The picture `id` is going away: true, once, if its hover card has to go with it. */
  dropped(id: number): boolean {
    if (this.id !== id) return false;
    this.id = null;
    return true;
  }
}

export type MoveActions = {
  /** The pointer is over a picture: nothing to do, its own enter and leave decide. */
  overPicture(): void;
  cluster(hit: { clusterId: number; count: number; lon: number; lat: number }): void;
  point(id: number): void;
  nothing(): void;
};

/** Routes one map pointer move to exactly one hover owner. */
export function routeMove(
  overPicture: boolean,
  hit: { kind: 'cluster'; clusterId: number; count: number; lon: number; lat: number } | { kind: 'point'; id: number } | null,
  a: MoveActions,
): void {
  if (overPicture) a.overPicture();
  else if (hit?.kind === 'cluster') a.cluster(hit);
  else if (hit?.kind === 'point') a.point(hit.id);
  else a.nothing();
}
