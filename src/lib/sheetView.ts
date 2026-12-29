/** What a sheet set remembers, to and from the Publish view's own state. */
import type { SetView } from './api';
import { noFilters, type Filters } from './filters';
import type { ItemSettings } from './pageItems';

export function captureView(title: string, filters: Filters, basemap: string, imagery: boolean, items: ItemSettings): SetView {
  const { camera, from, to, undated, tags, search, area } = filters;
  const { count, dateRange, printDate, revised, caption, corner, logo, places, pictures } = items;
  return {
    title,
    basemap,
    imagery,
    filters: { camera, from, to, undated, tags: [...tags], search, area: area && { ...area } },
    items: { count, dateRange, printDate, revised, caption, corner, logo: logo || 'off', places: { ...places }, pictures },
  };
}

/** The set's filters; its project is the project filter. */
export function viewFilters(view: SetView | null, project: number | null, now: Filters): Filters {
  if (!view) return project === null ? now : { ...now, project };
  return { ...noFilters, ...view.filters, project };
}

export function viewItems(view: SetView, now: ItemSettings): ItemSettings {
  const { logo, ...rest } = view.items;
  return { ...now, ...rest, places: { ...rest.places }, logo: logo === 'off' ? '' : logo };
}
