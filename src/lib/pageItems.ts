/** What a person can add to every page, each optional, as the Publish view holds it. */
import type { CaptionCorner, HighlightSpot, HighlightStyle, LogoSize, MapSide, PageItems, Slot } from './api';
import { dateFormats } from './dates.svelte';

/** Where a kept logo goes, or empty to leave it off. */
export type LogoSide = '' | 'left' | 'right';

export type ItemSettings = {
  count: boolean;
  dateRange: boolean;
  printDate: boolean;
  /** "2026-12-25" from the date field, or empty to leave it off. */
  revised: string;
  /** The line under the map. */
  caption: string;
  /** The box of notes on the map. */
  notes: string;
  corner: CaptionCorner;
  /** Where each kept logo goes, in their slots. */
  logos: LogoSide[];
  logoSize: LogoSize;
  /** Counts choices of logo file. */
  logoVersion: number;
  places: PageItems['places'];
  pictures: boolean;
  /** Numbered markers on the map and numbered photo pages after it. */
  photoPages: boolean;
  /** The photos starred in the list for this print, kept for the session. */
  highlights: number[];
  highlightStyle: HighlightStyle;
  highlightSide: MapSide;
  keepClear: boolean;
  /** A photo's own style and the place the person dragged it to. */
  highlightSpots: HighlightSpot[];
};

export const defaultItems = (): ItemSettings => ({
  count: true,
  dateRange: false,
  printDate: false,
  revised: '',
  caption: '',
  notes: '',
  corner: 'topLeft',
  logos: ['', '', ''],
  logoSize: 'medium',
  logoVersion: 0,
  places: { count: 'left', dateRange: 'left', printed: 'left', revised: 'left' },
  pictures: true,
  photoPages: false,
  highlights: [],
  highlightStyle: 'off',
  highlightSide: 'right',
  keepClear: true,
  highlightSpots: [],
});

/** Most photos a page highlights; the composer refuses more. */
export const MAX_HIGHLIGHTS = 12;

/** The composer's limits, in characters. */
export const CAPTION_MAX = 250;
export const NOTES_MAX = 500;

export const LOGO_SIZES: { value: LogoSize; label: string }[] = [
  { value: 'small', label: 'Small (up to ¼ in)' },
  { value: 'medium', label: 'Medium (up to ⅓ in)' },
  { value: 'large', label: 'Large (up to 7/16 in)' },
];

export const CORNERS: { value: CaptionCorner; label: string }[] = [
  { value: 'topLeft', label: 'Top left' },
  { value: 'topRight', label: 'Top right' },
  { value: 'bottomLeft', label: 'Bottom left' },
];

export const SLOTS: { value: Slot; label: string }[] = [
  { value: 'left', label: 'Bottom left' },
  { value: 'centre', label: 'Bottom centre' },
  { value: 'right', label: 'Bottom right' },
  { value: 'topCentre', label: 'Top centre' },
  { value: 'topRight', label: 'Top right' },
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
    notes: s.notes.trim() ? { text: s.notes, corner: s.corner } : null,
    caption: s.caption.trim() ? s.caption : null,
    logos: s.logos.flatMap((side, slot) => (side ? [{ slot, side, version: s.logoVersion }] : [])),
    logoSize: s.logoSize,
    places: { ...s.places },
    pictures: s.pictures,
    photoPages: s.photoPages,
    highlights: [...s.highlights],
    highlightStyle: s.highlightStyle,
    highlightSide: s.highlightSide,
    keepClear: s.keepClear,
    highlightSpots: s.highlightSpots.map((x) => ({ ...x })),
    dateFormat: dateFormats.publish,
  };
}
