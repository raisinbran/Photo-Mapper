/** Index a navigation key moves to, or null for keys the list does not handle. */
export function nextIndex(key: string, current: number, length: number, page: number): number | null {
  if (length === 0) return null;
  const from = current < 0 ? -1 : current;
  const target: Record<string, number> = {
    ArrowDown: from + 1,
    ArrowUp: current < 0 ? 0 : from - 1,
    PageDown: from + page,
    PageUp: current < 0 ? 0 : from - page,
    Home: 0,
    End: length - 1,
  };
  if (!(key in target)) return null;
  return Math.min(length - 1, Math.max(0, target[key]));
}

/** The active option may be referenced only while its row is in the DOM. */
export function activeDescendant(selected: number, first: number, last: number): number | null {
  return selected >= first && selected < last ? selected : null;
}
