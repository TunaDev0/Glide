import type { LayoutDeviceView } from "./types";

export const CELL_W = 148;
export const CELL_H = 108;
const SNAP_PX = 7;

export function clampCell(value: number) {
  return Math.round(Math.max(-100000, Math.min(100000, value)) * 1000) / 1000;
}

function axis(origin: number, delta: number, scale: number, peers: number[], free: boolean) {
  const raw = clampCell(origin + delta / scale);
  if (free || delta === 0) return { value: raw, snapped: false };

  // Include the drag origin so a small orthogonal wobble preserves a custom row.
  const anchors = [origin, ...peers.flatMap(v => [v, v - 1, v + 1]), Math.round(raw)];
  const nearest = anchors.reduce((a, b) => Math.abs(b - raw) < Math.abs(a - raw) ? b : a);
  const snapped = Math.abs(nearest - raw) * scale <= SNAP_PX;
  return { value: snapped ? clampCell(nearest) : raw, snapped };
}

export function deskTarget(layout: LayoutDeviceView[], drag: {
  id: string; originX: number; originY: number; dx: number; dy: number; free: boolean;
}) {
  const others = layout.filter(device => device.deviceId !== drag.id);
  const x = axis(drag.originX, drag.dx, CELL_W, others.map(d => d.x), drag.free);
  const y = axis(drag.originY, drag.dy, CELL_H, others.map(d => d.y), drag.free);
  return { x: x.value, y: y.value, alignedX: x.snapped, alignedY: y.snapped };
}
