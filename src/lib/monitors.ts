/** Multi-monitor geometry for the desk canvas, mirroring the native bridges. */

import type { MonitorView } from "./types";

export interface MonitorOwner {
  monitors?: MonitorView[];
  screenWidth?: number;
  screenHeight?: number;
}

/** Every display of a computer, with the legacy single-size fallback. */
export function deviceMonitors(device: MonitorOwner): MonitorView[] {
  const list = (device.monitors ?? []).filter((monitor) => monitor.width > 0 && monitor.height > 0);
  if (list.length > 0) return list;
  const width = device.screenWidth ?? 0;
  const height = device.screenHeight ?? 0;
  if (width <= 0 || height <= 0) return [];
  return [
    {
      id: 0,
      x: 0,
      y: 0,
      width,
      height,
      pixelWidth: width,
      pixelHeight: height,
      primary: true,
    },
  ];
}

export function primaryMonitor(monitors: MonitorView[]): MonitorView | null {
  if (monitors.length === 0) return null;
  return monitors.find((monitor) => monitor.primary) ?? monitors[0];
}

export interface MonitorBox {
  monitor: MonitorView;
  left: number;
  top: number;
  width: number;
  height: number;
}

export interface MonitorLayout {
  boxes: MonitorBox[];
  width: number;
  height: number;
}

/**
 * Scales a computer's displays into a tile, keeping their real relative sizes
 * and positions: a second monitor sits exactly where it sits on the real desk.
 */
export function layoutMonitors(
  monitors: MonitorView[],
  maxWidth: number,
  maxHeight: number,
): MonitorLayout {
  if (monitors.length === 0) return { boxes: [], width: 0, height: 0 };
  const minX = Math.min(...monitors.map((monitor) => monitor.x));
  const minY = Math.min(...monitors.map((monitor) => monitor.y));
  const maxX = Math.max(...monitors.map((monitor) => monitor.x + monitor.width));
  const maxY = Math.max(...monitors.map((monitor) => monitor.y + monitor.height));
  const spanX = Math.max(1, maxX - minX);
  const spanY = Math.max(1, maxY - minY);
  const scale = Math.min(maxWidth / spanX, maxHeight / spanY);
  const boxes = monitors.map((monitor) => ({
    monitor,
    left: (monitor.x - minX) * scale,
    top: (monitor.y - minY) * scale,
    width: Math.max(6, monitor.width * scale),
    height: Math.max(6, monitor.height * scale),
  }));
  return { boxes, width: spanX * scale, height: spanY * scale };
}

/** "1920 × 1080" for each display, primary first. Used in Settings. */
export function monitorResolutions(monitors: MonitorView[]): string[] {
  const sorted = [...monitors].sort((a, b) => Number(b.primary) - Number(a.primary));
  return sorted.map((monitor) => `${Math.round(monitor.width)} × ${Math.round(monitor.height)}`);
}
