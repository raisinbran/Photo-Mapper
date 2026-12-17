// Times the map's hover card for Settings > Diagnostics (issue 169, the R06 hover check). While
// recording, each card that opens is timed from the pointer event that reached the photo to the
// first animation frame after its picture has loaded and decoded. The frame time is when that
// frame starts; when the screen physically shows it is not visible to the page.
import { untrack } from 'svelte';
import { percentile } from './geo';

/** Each list keeps at most this many times; recording stops by itself when one is full. */
export const MAX_SAMPLES = 5000;

export type HoverTimes = { count: number; p50Ms: number; p95Ms: number; maxMs: number };

export function summarize(times: number[]): HoverTimes | null {
  if (times.length === 0) return null;
  return {
    count: times.length,
    p50Ms: percentile(times, 50),
    p95Ms: percentile(times, 95),
    // A loop, not Math.max(...times), which throws once a list passes the engine's argument limit.
    maxMs: times.reduce((max, t) => (t > max ? t : max), -Infinity),
  };
}

export class HoverTiming {
  recording = $state(false);
  /** The card's picture was already in memory when the card opened. */
  cached = $state<number[]>([]);
  /** The picture was read after the card opened. */
  loaded = $state<number[]>([]);
  /** Cards that closed before their picture showed. */
  leftEarly = $state(0);
  /** Cards with no picture to time: several photos at one spot, no preview, not loaded, or not decoded. */
  noPicture = $state(0);
  private pending: { id: number; at: number } | null = null;

  /** Clears earlier results and starts recording. */
  start() {
    this.cached = [];
    this.loaded = [];
    this.leftEarly = 0;
    this.noPicture = 0;
    this.pending = null;
    this.recording = true;
  }

  stop() {
    this.recording = false;
    this.pending = null;
  }

  /** A card opened for this photo; `at` is the pointer event's time stamp. */
  begin(id: number, at: number) {
    if (!this.recording) return;
    this.end();
    this.pending = { id, at };
  }

  /** The card closed. It can close from inside the map's effects, so nothing here is tracked by them. */
  end() {
    if (!this.pending) return;
    this.pending = null;
    untrack(() => (this.leftEarly += 1));
  }

  /** The card's picture is on screen as of the frame starting at `at`. */
  shown(id: number, cached: boolean, at: number) {
    if (this.pending?.id !== id) return;
    const ms = Math.max(0, at - this.pending.at);
    this.pending = null;
    untrack(() => {
      const list = cached ? this.cached : this.loaded;
      list.push(ms);
      if (list.length >= MAX_SAMPLES) this.stop();
    });
  }

  /** The card for this photo shows no picture, so there is nothing to time. */
  none(id: number) {
    if (this.pending?.id !== id) return;
    this.pending = null;
    untrack(() => (this.noPicture += 1));
  }
}

/** The one timer the map writes to and Settings reads. */
export const hoverTiming = new HoverTiming();
