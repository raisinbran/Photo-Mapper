import { describe, expect, it } from "vitest";
import { HoverTracker, worldShift } from "./hover";

function make() {
  const log: string[] = [];
  const t = new HoverTracker(
    (x) => log.push(`show ${x.id}@${x.shift}`),
    () => log.push("hide"),
  );
  return { t, log };
}

describe("HoverTracker", () => {
  it("shows a photo at once, and only once however often the pointer moves on it", () => {
    const { t, log } = make();
    t.move(1, 0);
    t.move(1, 0);
    t.move(1, 0);
    expect(log).toEqual(["show 1@0"]);
  });
  it("switches straight to a neighbour the pointer slides onto", () => {
    const { t, log } = make();
    t.move(1, 0);
    t.move(2, 0);
    expect(log).toEqual(["show 1@0", "hide", "show 2@0"]);
  });
  it("hides when the pointer leaves or the map changes, and shows again on return", () => {
    const { t, log } = make();
    t.move(1, 0);
    t.leave();
    t.leave();
    t.move(1, 0);
    expect(log).toEqual(["show 1@0", "hide", "show 1@0"]);
  });
  it("treats another world copy of the same photo as a new target", () => {
    const { t, log } = make();
    t.move(1, 0);
    t.move(1, 360);
    expect(log).toEqual(["show 1@0", "hide", "show 1@360"]);
  });
  it("stays hidden after Escape until the pointer reaches a different photo", () => {
    const { t, log } = make();
    t.move(1, 0);
    t.dismiss();
    t.dismiss();
    t.move(1, 0);
    expect(log).toEqual(["show 1@0", "hide"]);
    t.move(2, 0);
    expect(log).toEqual(["show 1@0", "hide", "show 2@0"]);
  });
  it("shows the same photo again after Escape followed by leaving and returning", () => {
    const { t, log } = make();
    t.move(1, 0);
    t.dismiss();
    t.leave();
    t.move(1, 0);
    expect(log).toEqual(["show 1@0", "hide", "show 1@0"]);
  });
});

describe("worldShift", () => {
  it("is zero on the home copy and a whole turn on another", () => {
    expect(worldShift(-122.4, -122.4)).toBe(0);
    expect(worldShift(237.6, -122.4)).toBe(360);
    expect(worldShift(-482.4, -122.4)).toBe(-360);
  });
});
