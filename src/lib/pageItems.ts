/** What a person can add to every page, each optional, as the Publish view holds it. */
import type { CaptionCorner, PageItems, Slot } from './api';
import { dateFormats } from './dates.svelte';

export type ItemSettings = {
  count: boolean;
  dateRange: boolean;
  printDate: boolean;
  /** "2026-12-25" from the date field, or empty to leave it off. */
  revised: string;
  caption: string;
  corner: CaptionCorner;
  /** Where the logo goes, or empty to leave it off. */
  logo: '' | 'left' | 'right';
  /** Counts choices of logo file. */
  logoVersion: number;
  places: PageItems['places'];
  pictures: boolean;
};

export const defaultItems = (): ItemSettings => ({
  count: true,
  dateRange: false,
  printDate: false,
  revised: '',
  caption: '',
  corner: 'topLeft',
  logo: '',
  logoVersion: 0,
  places: { count: 'left', dateRange: 'left', printed: 'left', revised: 'left' },
  pictures: true,
});

/** The composer's limit for the caption, in characters. */
export const CAPTION_MAX = 500;

export const CORNERS: { value: CaptionCorner; label: string }[] = [
  { value: 'topLeft', label: 'Top left' },
  { value: 'topRight', label: 'Top right' },
  { value: 'bottomLeft', label: 'Bottom left' },
];

export const SLOTS: { value: Slot; label: string }[] = [
  { value: 'left', label: 'Left' },
  { value: 'centre', label: 'Centre' },
  { value: 'right', label: 'Right' },
];

/** The computer's local date, as a date field writes it. */
export function today(now = new Date()): string {
  const two = (n: number) => String(n).padStart(2, '0');
  return `${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())}`;
}

export function pageItems(s: ItemSettings, now = new Date()): PageItems {
  return {
    count: s.count,
    dateRange: s.dateRange,
    printed: s.printDate ? today(now) : null,
    revised: s.revised || null,
    caption: s.caption.trim() ? { text: s.caption, corner: s.corner } : null,
    logo: s.logo ? { side: s.logo, version: s.logoVersion } : null,
    places: { ...s.places },
    pictures: s.pictures,
    dateFormat: dateFormats.publish,
  };
}
