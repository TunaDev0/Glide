import { describe, expect, it } from "vitest";
import { deviceMonitors, layoutMonitors, monitorResolutions, primaryMonitor } from "./monitors";
import type { MonitorView } from "./types";

const PRIMARY: MonitorView = {
  id: 1,
  x: 0,
  y: 0,
  width: 1920,
  height: 1080,
  pixelWidth: 1920,
  pixelHeight: 1080,
  primary: true,
};
const SECOND: MonitorView = {
  id: 2,
  x: 1920,
  y: -180,
  width: 2560,
  height: 1440,
  pixelWidth: 2560,
  pixelHeight: 1440,
  primary: false,
};

describe("deviceMonitors", () => {
  it("falls back to the legacy single screen size", () => {
    const fallback = deviceMonitors({ screenWidth: 1728, screenHeight: 1117 });
    expect(fallback).toHaveLength(1);
    expect(fallback[0].primary).toBe(true);
    expect(fallback[0].width).toBe(1728);
    expect(primaryMonitor(fallback)?.height).toBe(1117);
    expect(deviceMonitors({})).toHaveLength(0);
    expect(primaryMonitor([])).toBeNull();
  });

  it("prefers the advertised monitor list over the legacy size", () => {
    const list = deviceMonitors({ monitors: [PRIMARY, SECOND], screenWidth: 1920, screenHeight: 1080 });
    expect(list).toHaveLength(2);
    expect(primaryMonitor(list)?.id).toBe(1);
    expect(monitorResolutions(list)).toEqual(["1920 × 1080", "2560 × 1440"]);
  });
});

describe("layoutMonitors", () => {
  it("keeps the real relative position and aspect ratio of each display", () => {
    const geometry = layoutMonitors([PRIMARY, SECOND], 116, 46);
    expect(geometry.boxes).toHaveLength(2);
    const [first, second] = geometry.boxes;
    // The shared scale comes from the widest/tallest span of the whole desk.
    expect(first.width / first.height).toBeCloseTo(1920 / 1080, 1);
    expect(second.width / second.height).toBeCloseTo(2560 / 1440, 1);
    // The secondary display sits to the right and slightly above the primary.
    expect(second.left).toBeGreaterThan(first.left);
    expect(second.top).toBeLessThan(first.top);
    // Everything fits the tile.
    expect(geometry.width).toBeLessThanOrEqual(116.001);
    expect(geometry.height).toBeLessThanOrEqual(46.001);
    expect(second.left + second.width).toBeLessThanOrEqual(geometry.width + 0.001);
  });

  it("centers a single display and handles an empty list", () => {
    const single = layoutMonitors([PRIMARY], 116, 46);
    expect(single.boxes[0].left).toBe(0);
    expect(single.boxes[0].top).toBe(0);
    expect(single.width).toBeCloseTo(single.boxes[0].width, 5);
    expect(layoutMonitors([], 116, 46)).toEqual({ boxes: [], width: 0, height: 0 });
  });

  it("supports monitors to the left of the primary (negative origins)", () => {
    const left = { ...SECOND, x: -2560, y: 0 };
    const geometry = layoutMonitors([PRIMARY, left], 116, 46);
    const primaryBox = geometry.boxes[0];
    const leftBox = geometry.boxes[1];
    expect(leftBox.left).toBe(0);
    expect(primaryBox.left).toBeGreaterThan(0);
    expect(primaryBox.top).toBe(leftBox.top);
  });
});
