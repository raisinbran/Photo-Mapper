/** How dates are written on screen and in PDFs. Stored dates stay `YYYY-MM-DD`. */
export const DATE_FORMATS = ['YYYY/MM/DD', 'YYYY-MM-DD', 'MM/DD/YYYY', 'MM/DD/YY', 'DD/MM/YYYY', 'Mmm D, YYYY'] as const;
export type DateFormat = (typeof DATE_FORMATS)[number];
export const DEFAULT_DATE_FORMAT: DateFormat = 'YYYY/MM/DD';

/** A format as people read it; `Mmm D, YYYY` is only the stored name. */
export const formatName = (format: DateFormat): string => (format === 'Mmm D, YYYY' ? 'MMM DD, YYYY' : format);

const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
/** `library` is the Map and Photos pages; `publish` is the Publish page and its PDFs. */
export type DatePlace = 'library' | 'publish';

const key = (place: DatePlace) => `pm.dateFormat.${place}`;
function load(place: DatePlace): DateFormat {
  const saved = typeof localStorage === 'undefined' ? null : localStorage.getItem(key(place));
  return DATE_FORMATS.find((f) => f === saved) ?? DEFAULT_DATE_FORMAT;
}

export const dateFormats = $state({ library: load('library'), publish: load('publish') });

export function setDateFormat(place: DatePlace, format: DateFormat) {
  dateFormats[place] = format;
  localStorage.setItem(key(place), format);
}

/** Writes a `YYYY-MM-DD` date in `format`; other text is returned as it is. */
export function formatDate(iso: string, format: DateFormat): string {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(iso);
  if (!m) return iso;
  const [, y, mo, d] = m;
  switch (format) {
    case 'YYYY/MM/DD':
      return `${y}/${mo}/${d}`;
    case 'YYYY-MM-DD':
      return iso;
    case 'MM/DD/YYYY':
      return `${mo}/${d}/${y}`;
    case 'MM/DD/YY':
      return `${mo}/${d}/${y.slice(2)}`;
    case 'DD/MM/YYYY':
      return `${d}/${mo}/${y}`;
    case 'Mmm D, YYYY':
      return `${MONTHS[Number(mo) - 1]} ${d}, ${y}`;
  }
}

/**
 * Reads a typed date as `YYYY-MM-DD`, or `null` when it is not a real one. A year-first date is
 * accepted in every format. A two-digit year from 70 up is in the 1900s.
 */
export function parseDate(text: string, format: DateFormat): string | null {
  const t = text.trim();
  let y: string, mo: number, d: string;
  let m: RegExpExecArray | null;
  if ((m = /^(\d{4})[-/](\d{1,2})[-/](\d{1,2})$/.exec(t))) {
    [y, mo, d] = [m[1], Number(m[2]), m[3]];
  } else if (format === 'Mmm D, YYYY') {
    if (!(m = /^([a-z]{3})[a-z]*\.? +(\d{1,2}),? +(\d{4})$/i.exec(t))) return null;
    const name = m[1].toLowerCase();
    [y, mo, d] = [m[3], MONTHS.findIndex((n) => n.toLowerCase() === name) + 1, m[2]];
  } else if (format === 'MM/DD/YY') {
    if (!(m = /^(\d{1,2})[-/](\d{1,2})[-/](\d{2}|\d{4})$/.exec(t))) return null;
    [y, mo, d] = [m[3].length === 4 ? m[3] : `${Number(m[3]) >= 70 ? 19 : 20}${m[3]}`, Number(m[1]), m[2]];
  } else if (format === 'MM/DD/YYYY' || format === 'DD/MM/YYYY') {
    if (!(m = /^(\d{1,2})[-/](\d{1,2})[-/](\d{4})$/.exec(t))) return null;
    const dayFirst = format === 'DD/MM/YYYY';
    [y, mo, d] = [m[3], Number(m[dayFirst ? 2 : 1]), m[dayFirst ? 1 : 2]];
  } else {
    return null;
  }
  const day = Number(d);
  const date = new Date(Date.UTC(2000, mo - 1, day));
  date.setUTCFullYear(Number(y), mo - 1, day);
  if (Number(y) < 1 || date.getUTCMonth() !== mo - 1 || date.getUTCDate() !== day) return null;
  return `${y}-${String(mo).padStart(2, '0')}-${String(day).padStart(2, '0')}`;
}
