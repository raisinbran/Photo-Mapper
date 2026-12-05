// The renderer's only route to the native side. Each name here needs a matching permission in
// src-tauri/capabilities/default.json.
import { invoke } from '@tauri-apps/api/core';

export type Anchor = { id: number; label: string; lon: number; lat: number; flagged: boolean };

export type AppInfo = {
  appVersion: string;
  sqliteVersion: string;
  schemaVersion: number;
  fixtureOnly: boolean;
  isolatedProfile: boolean;
  bench: boolean;
  backendReadyMs: number;
};

export type Metrics = {
  readyMs: number;
  frames: number;
  p50Ms: number;
  p95Ms: number;
  maxMs: number;
  webgl2: boolean;
  rendered: number;
  sentMs: number;
};

export const api = {
  appInfo: () => invoke<AppInfo>('app_info'),
  listAnchors: () => invoke<Anchor[]>('list_anchors'),
  setFlag: (id: number, flagged: boolean) => invoke<void>('set_flag', { id, flagged }),
  reportMetrics: (metrics: Metrics) => invoke<void>('report_metrics', { metrics }),
};
