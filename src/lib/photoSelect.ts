// Which photos are selected on the Photos page, and how clicks and arrow keys change that.

export type Selection = {
  ids: ReadonlySet<number>;
  /** Where a Shift range starts. */
  anchor: number | null;
  /** The photo the keyboard is on and the details panel shows. */
  focus: number | null;
};

export const noSelection: Selection = { ids: new Set(), anchor: null, focus: null };

export type Modifiers = { toggle: boolean; range: boolean };

/** `order` is the ids as the grid lists them now. */
export function pick(s: Selection, order: readonly number[], id: number, m: Modifiers): Selection {
  const from = s.anchor === null ? -1 : order.indexOf(s.anchor);
  if (m.range && from >= 0) {
    const to = order.indexOf(id);
    const range = order.slice(Math.min(from, to), Math.max(from, to) + 1);
    return { ids: new Set(m.toggle ? [...s.ids, ...range] : range), anchor: s.anchor, focus: id };
  }
  if (m.toggle) {
    const ids = new Set(s.ids);
    if (!ids.delete(id)) ids.add(id);
    return { ids, anchor: id, focus: id };
  }
  return { ids: new Set([id]), anchor: id, focus: id };
}

export const selectAll = (order: readonly number[]): Selection => ({
  ids: new Set(order),
  anchor: order[0] ?? null,
  focus: order[0] ?? null,
});

/** Drops photos that are no longer listed, so no action reaches a photo out of sight. */
export function prune(s: Selection, order: readonly number[]): Selection {
  const listed = new Set(order);
  const ids = new Set([...s.ids].filter((id) => listed.has(id)));
  const keep = (id: number | null) => (id !== null && listed.has(id) ? id : null);
  const anchor = keep(s.anchor);
  const focus = keep(s.focus);
  if (ids.size === s.ids.size && anchor === s.anchor && focus === s.focus) return s;
  return { ids, anchor, focus };
}

/** Index an arrow or paging key moves to in a grid, or null for keys the grid does not handle. */
export function gridIndex(key: string, current: number, length: number, columns: number, rows: number): number | null {
  if (length === 0) return null;
  const step: Record<string, number> = {
    ArrowLeft: -1,
    ArrowRight: 1,
    ArrowUp: -columns,
    ArrowDown: columns,
    PageUp: -columns * rows,
    PageDown: columns * rows,
    Home: -length,
    End: length,
  };
  if (!(key in step)) return null;
  if (current < 0) return key === 'End' ? length - 1 : 0;
  const next = current + step[key];
  // Up on the first row and Down on the last stay put rather than jumping sideways.
  if ((key === 'ArrowUp' && next < 0) || (key === 'ArrowDown' && next >= length)) return current;
  return Math.min(length - 1, Math.max(0, next));
}
