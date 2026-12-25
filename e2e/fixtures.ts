// Synthetic points only: invented names and coordinates, not imported photos.
export type FixturePoint = {
  id: number;
  label: string;
  lon: number | null;
  lat: number | null;
  flagged: boolean;
  missing: boolean;
  rev: string | null;
  camera: string | null;
  taken: string | null;
};

function pt(id: number, lon: number | null, lat: number | null, camera: string | null, taken: string | null, extra: Partial<FixturePoint> = {}): FixturePoint {
  return { id, label: `SYN_${String(id).padStart(4, '0')}.jpg`, lon, lat, flagged: false, missing: false, rev: `rev${id}`, camera, taken, ...extra };
}

/** Points 4 and 5 share one exact spot, so the map shows them as a stack. */
export const POINTS: FixturePoint[] = [
  pt(1, -82.33, 29.65, 'Synthetic Cam A', '2024-03-01'),
  pt(2, -82.32, 29.66, 'Synthetic Cam A', '2024-03-05'),
  pt(3, -82.3, 29.64, 'Synthetic Cam B', '2024-04-10'),
  pt(4, -82.28, 29.67, 'Synthetic Cam B', '2024-04-11'),
  pt(5, -82.28, 29.67, 'Synthetic Cam B', null),
  pt(6, null, null, 'Synthetic Cam A', '2024-05-01'),
];

export const COUNTS = { total: 6, located: 5, absent: 1, invalid: 0, missing: 0 };

export type MockOptions = {
  /** 'coast': tiles that are empty except the zoom 8 USGS picture. */
  tiles?: 'coast';
  points?: FixturePoint[];
  /** How long each thumbnail read takes, so reads queue up as on a real disk. */
  thumbnailDelayMs?: number;
  /** Commands that reject with this message instead of answering. */
  failures?: Record<string, string>;
  /** Folder conflicts the export preview reports. */
  exportConflicts?: { id: number; name: string; kind: 'different'; existingBytes: number; newBytes: number }[];
  /** Saved sheet sets, as list_print_sets answers. */
  printSets?: unknown[];
  /** An export the app was stopped in the middle of, as app_info reports it at start. */
  interruptedExport?: { folder: string | null; checked: string; possibleLeftovers: string[] };
  /** The online-map setting the library holds; off by default. */
  onlineMaps?: 'off' | 'all';
  /** Drawings in the library, as list_drawings answers. */
  drawings?: unknown[];
  /** Projects and tags, as list_groups answers. */
  groups?: { id: number; kind: 'project' | 'tag'; name: string; photoIds: number[] }[];
};
