/** What a sheet set remembers, to and from the Publish view's own state. */
import type { SetView } from './api';
import { noFilters, type Filters } from './filters';
import type { ItemSettings } from './pageItems';

export function captureView(title: string, filters: Filters, basemap: string, imagery: boolean, items: ItemSettings): SetView {
  const { camera, from, to, undated, tags, search, area } = filters;
  const { count, dateRange, printDate, revised, caption, notes, corner, logos, logoSize, places, pictures, photoPages, highlightStyle, highlightSide, keepClear, highlights, highlightSpots } = items;
  return {
    title,
    basemap,
    imagery,
    filters: { camera, from, to, undated, tags: [...tags], search, area: area && { ...area } },
    items: {
      count,
      dateRange,
      printDate,
      revised,
      caption,
      notes,
      corner,
      logos: logos.map((l) => l || 'off'),
      logoSize,
      places: { ...places },
      pictures,
      photoPages,
      highlightStyle,
      highlightSide,
      keepClear,
      highlights: [...highlights],
      highlightSpots: highlightSpots.map((s) => ({ ...s })),
    },
  };
}

/** The set's filters; its project is the project filter. */
export function viewFilters(view: SetView | null, project: number | null, now: Filters): Filters {
  if (!view) return project === null ? now : { ...now, project };
  return { ...noFilters, ...view.filters, project };
}

export function viewItems(view: SetView, now: ItemSettings): ItemSettings {
  const { logos, ...rest } = view.items;
  return {
    ...now,
    ...rest,
    places: { ...rest.places },
    highlights: [...(rest.highlights ?? [])],
    highlightSpots: (rest.highlightSpots ?? []).map((x) => ({ ...x })),
    // One for each kept logo, off where the set says nothing.
    logos: now.logos.map((_, i) => (logos[i] === 'left' || logos[i] === 'right' ? logos[i] : '')),
  };
}
