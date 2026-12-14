// Decides which map cluster the hover card is about. Its photos are read asynchronously, so a card
// is shown only if the pointer is still on the cluster that asked for it.

/** How many photos a cluster card pictures. Previews load one at a time, so this is a budget for the card's size and work, not a count of free cache slots. */
export const CLUSTER_PREVIEW_MAX = 3;

export type ClusterTarget = {
  clusterId: number;
  /** Photos in the cluster. A cluster that gains or loses photos is a different card. */
  count: number;
  /** Where the cluster is drawn, in the stored world copy. */
  lon: number;
  lat: number;
  /** World copy under the pointer, in degrees. */
  shift: number;
};

export class ClusterHover {
  private current: ClusterTarget | null = null;
  private shown = false;
  private dismissed = false;
  /** Bumped on every change of target, so a late answer for an old one is ignored. */
  private turn = 0;

  constructor(
    private load: (t: ClusterTarget) => Promise<number[]>,
    private show: (t: ClusterTarget, ids: number[]) => void,
    private hide: () => void,
  ) {}

  /** The pointer is over this cluster. */
  move(t: ClusterTarget) {
    const c = this.current;
    if (c && c.clusterId === t.clusterId && c.count === t.count && c.shift === t.shift) return;
    this.reset();
    this.current = t;
    const mine = this.turn;
    this.load(t).then(
      (ids) => {
        if (mine !== this.turn || this.dismissed || ids.length === 0) return;
        this.shown = true;
        this.show(t, ids);
      },
      () => {
        // No card is better than a wrong one.
      },
    );
  }

  /** Escape: hide the card, and keep it hidden until the pointer reaches a different cluster. */
  dismiss() {
    if (!this.current || this.dismissed) return;
    this.dismissed = true;
    this.turn++;
    this.hideIfShown();
  }

  /** The pointer left the cluster, pressed, or the map changed under it. */
  leave() {
    this.reset();
    this.current = null;
  }

  private reset() {
    this.turn++;
    this.dismissed = false;
    this.hideIfShown();
  }

  private hideIfShown() {
    if (!this.shown) return;
    this.shown = false;
    this.hide();
  }
}

/** The ids of up to `CLUSTER_PREVIEW_MAX` photos from rendered or source features, skipping any without a numeric id. */
export function leafIds(leaves: { properties?: Record<string, unknown> | null }[]): number[] {
  const ids: number[] = [];
  for (const l of leaves) {
    const id = l.properties?.id;
    if (typeof id === 'number' && !ids.includes(id)) ids.push(id);
    if (ids.length === CLUSTER_PREVIEW_MAX) break;
  }
  return ids;
}

/** Keeps a card of `half` pixels each side inside a map `width` pixels wide. */
export function clampCardX(x: number, half: number, width: number): number {
  if (width < 2 * half) return width / 2;
  return Math.min(Math.max(x, half), width - half);
}

export type HoverHit =
  | { kind: 'cluster'; clusterId: number; count: number; lon: number; lat: number }
  | { kind: 'point'; id: number }
  | null;

/**
 * The one marker a hover is about, from the rendered features under the pointer, topmost first.
 * Cluster circles and photo circles can overlap, and only the topmost may own a card.
 */
export function pickHover(
  features: { layer?: { id?: string }; properties?: Record<string, unknown> | null; geometry?: unknown }[],
): HoverHit {
  for (const f of features) {
    const props = f.properties ?? {};
    const coords = (f.geometry as { coordinates?: number[] } | undefined)?.coordinates;
    if (f.layer?.id === 'clusters') {
      const { cluster_id, point_count } = props;
      if (typeof cluster_id === 'number' && typeof point_count === 'number' && coords && coords.length >= 2)
        return { kind: 'cluster', clusterId: cluster_id, count: point_count, lon: coords[0], lat: coords[1] };
    } else if (f.layer?.id === 'points') {
      if (typeof props.id === 'number') return { kind: 'point', id: props.id };
    }
  }
  return null;
}
