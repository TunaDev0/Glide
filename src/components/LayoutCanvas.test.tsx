import { fireEvent, render, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { LayoutCanvas } from "./LayoutCanvas";
import { deskTarget } from "../lib/desk";
import type { LayoutDeviceView } from "../lib/types";

const layout: LayoutDeviceView[] = [
  {deviceId: "a", name: "Mac", platform: "macos", x: 0, y: 0, isSelf: true, connected: true},
  {deviceId: "b", name: "Studio", platform: "windows", x: 1, y: 0, isSelf: false, connected: true},
];
const drag = { id: "b", originX: 1, originY: 0, dx: 4, dy: 54, free: false };

it("snaps only the nearby axis and allows a full override", () => {
  expect(deskTarget(layout, drag)).toMatchObject({ x: 1, y: 0.5, alignedX: true, alignedY: false });
  expect(deskTarget(layout, { ...drag, free: true })).toMatchObject({ x: 1.027, y: 0.5 });
  expect(deskTarget(layout, { ...drag, dx: 8 }).x).toBe(1.054);
});

it("aligns with another computer off the grid and preserves negative fractions", () => {
  const others = [{ ...layout[0], y: -0.375 }];
  expect(deskTarget(others, { ...drag, dy: -44 }).y).toBe(-0.375);
  expect(deskTarget(others, { ...drag, dy: -54 }).y).toBe(-0.5);
  expect(deskTarget(others, { ...drag, dy: -2160 }).y).toBe(-20);
});

it("keeps the preview position on drop and supports fine keyboard movement", () => {
  const onMove = vi.fn();
  render(<LayoutCanvas layout={layout} selfId="a" interactive onMove={onMove} />);
  const tile = screen.getByRole("button", { name: /Studio/ });
  tile.setPointerCapture = vi.fn();
  const start = {pointerId: 1, clientX: 100, clientY: 100, button: 0};
  const end = {...start, clientX: 104, clientY: 154};
  fireEvent.pointerDown(tile, start);
  fireEvent.pointerMove(tile, end);
  expect(tile.style.top).toBe("62px");
  fireEvent.pointerUp(tile, end);
  expect(onMove).toHaveBeenCalledWith("b", 1, 0.5);
  fireEvent.keyDown(tile, {key:"ArrowDown", shiftKey:true});
  expect(onMove).toHaveBeenCalledWith("b", 1, 0.05);
  fireEvent.pointerDown(tile, start);
  fireEvent.pointerCancel(tile, end);
  expect(onMove).toHaveBeenCalledTimes(2);
});
