import { useEffect, useRef, useId, useMemo, useState } from "react";
import type { LayoutDeviceView } from "../lib/types";
import { formatResolution, thisDeviceLabel } from "../lib/format";
import { deviceMonitors, layoutMonitors, primaryMonitor } from "../lib/monitors";
import { useI18n } from "../lib/i18n";
import { GripIcon, MonitorIcon, MoveIcon, WindowsIcon } from "./Icons";

import { CELL_W, CELL_H, clampCell, deskTarget } from "../lib/desk";

const TILE_W = 132;
const TILE_H = 92;
const MONITOR_W = 116;
const MONITOR_H = 46;

interface LayoutCanvasProps {
  layout: LayoutDeviceView[];
  selfId: string;
  interactive?: boolean;
  selectedId?: string;
  onSelect?: (id:string)=>void;
  activeId?: string | null;
  onMove?: (deviceId: string, x: number, y: number) => void;
}

interface DragState {
  id: string;
  pointerId: number;
  startX: number;
  startY: number;
  originX: number;
  originY: number;
  dx: number;
  dy: number;
  free: boolean;
}

export function LayoutCanvas({
  layout,
  selfId,
  interactive = false,
  activeId = null, selectedId, onSelect,
  onMove,
}: LayoutCanvasProps) {
  const { t, lang } = useI18n();
  const [drag, setDrag] = useState<DragState | null>(null);
  const board = useRef<HTMLDivElement>(null);
  const large = !!onSelect;
  const [zoom,setZoom]=useState(()=>{
    try {
      const value=Number(sessionStorage.getItem("desk.zoom"));
      if(value>=.75 && value<=2) return value;
    } catch {}
    return 1.25;
  });
  useEffect(()=>{
    if(large) try {sessionStorage.setItem("desk.zoom",String(zoom))} catch {}
  },[zoom,large]);
  const scale = large ? zoom : 1;
  useEffect(()=>{
    if(!selectedId || drag) return;
    board.current?.querySelector<HTMLElement>(".is-selected")?.scrollIntoView({block:"nearest",inline:"nearest"});
  },[selectedId,scale,!!drag]);
  const project = (d:DragState)=>deskTarget(layout,{...d,dx:d.dx/scale,dy:d.dy/scale});
  const target = drag && project(drag);
  const hintId = useId();

  const bounds = useMemo(() => {
    const xs = layout.map((device) => device.x);
    const ys = layout.map((device) => device.y);
    const minX = Math.min(0, ...xs);
    const minY = Math.min(0, ...ys);
    const maxX = Math.max(0, ...xs);
    const maxY = Math.max(0, ...ys);
    return { minX, minY, maxX, maxY };
  }, [layout]);

  const width = (bounds.maxX - bounds.minX + 1) * CELL_W;
  const height = (bounds.maxY - bounds.minY + 1) * CELL_H;

  const cellFor = (x: number, y: number) => ({
    left: (x - bounds.minX) * CELL_W + (CELL_W - TILE_W) / 2,
    top: (y - bounds.minY) * CELL_H + (CELL_H - TILE_H) / 2,
  });

  const finishDrag = (device: LayoutDeviceView, event: React.PointerEvent) => {
    if (!drag || drag.id !== device.deviceId || drag.pointerId !== event.pointerId) return;
    const final = project({
      ...drag, dx: event.clientX - drag.startX, dy: event.clientY - drag.startY, free: event.altKey,
    });
    setDrag(null);
    if (final.x !== device.x || final.y !== device.y) onMove?.(device.deviceId, final.x, final.y);
  };

  const preview = target && cellFor(target.x, target.y);

  return (
    <div className="desk-wrap">
      {large && <div className="map-zoom">
        <button aria-label={lang==="it"?"Riduci":"Zoom out"} disabled={zoom<=.75} onClick={()=>setZoom(zoom-.25)}>−</button>
        <button aria-label={lang==="it"?"Scala originale":"Actual size"} onClick={()=>setZoom(1)}>{zoom*100}%</button>
        <button aria-label={lang==="it"?"Ingrandisci":"Zoom in"} disabled={zoom>=2} onClick={()=>setZoom(zoom+.25)}>+</button>
      </div>}
      <div className="desk-scroll" ref={board}>
        <div
          className={`desk ${interactive ? "is-editable" : ""}`}
          style={{ width, height, zoom:scale }}
          role="group"
          aria-label={t("canvas.aria")}
        >
          {preview && target?.alignedX && (
            <span aria-hidden="true" className="desk-guide vertical" style={{ left: preview.left + TILE_W / 2 }} />
          )}
          {preview && target?.alignedY && (
            <span aria-hidden="true" className="desk-guide horizontal" style={{ top: preview.top + TILE_H / 2 }} />
          )}
          {layout.map((device,index) => {
            const base = cellFor(device.x, device.y);
            const dragging = drag?.id === device.deviceId;
            const live = activeId === device.deviceId;
            const style: React.CSSProperties = {
              left: dragging && preview ? preview.left : base.left,
              top: dragging && preview ? preview.top : base.top,
              transform: dragging ? "none" : undefined,
              zIndex: dragging ? 5 : live ? 3 : 1,
            };
            const name = device.isSelf ? thisDeviceLabel(device.platform, lang) : device.name;
            const monitors = deviceMonitors(device);
            const primary = primaryMonitor(monitors);
            const resolution = primary ? formatResolution(primary.width, primary.height) : null;
            const geometry = layoutMonitors(monitors, large ? 124 : MONITOR_W, large ? 63 : MONITOR_H);
            const ariaLabel =
              t("canvas.tileAria", [
                name,
                device.isSelf ? t("canvas.selfSuffix") : "",
                device.x,
                device.y,
                resolution ? t("canvas.tileScreen", [resolution]) : "",
                interactive ? t("canvas.tileHint") : "",
              ]) + (monitors.length > 1 ? t("canvas.tileMonitors", [monitors.length]) : "");
            return (
              <button
                key={device.deviceId}
                type="button"
                onFocus={()=>onSelect?.(device.deviceId)}
                onClick={()=>onSelect?.(device.deviceId)}
                className={`desk-tile ${selectedId===device.deviceId?"is-selected":""} ${device.platform==="windows"?"is-win":""} ${device.isSelf ? "is-self" : ""} ${live ? "is-live" : ""} ${
                  device.connected ? "" : "is-offline"
                } ${dragging ? "is-dragging" : ""}`}
                style={style}
                disabled={!interactive && !onSelect}
                aria-label={ariaLabel}
                aria-describedby={interactive ? hintId : undefined}
                title={interactive ? t("canvas.tileTitle") : undefined}
                onPointerDown={(event) => {
                  if (!interactive || drag || event.button !== 0) return;
                  event.preventDefault();
                  onSelect?.(device.deviceId);
                  event.currentTarget.setPointerCapture(event.pointerId);
                  setDrag({
                    id: device.deviceId,
                    pointerId: event.pointerId,
                    startX: event.clientX,
                    startY: event.clientY,
                    originX: device.x,
                    originY: device.y,
                    dx: 0,
                    dy: 0,
                    free: event.altKey,
                  });
                }}
                onPointerMove={(event) => {
                  if (!drag || drag.id !== device.deviceId || event.pointerId !== drag.pointerId) return;
                  setDrag({ ...drag, free: event.altKey, dx: event.clientX - drag.startX, dy: event.clientY - drag.startY });
                }}
                onPointerUp={(event) => finishDrag(device, event)}
                onPointerCancel={() => setDrag(null)}
                onLostPointerCapture={() => {
                  if (drag?.id === device.deviceId) setDrag(null);
                }}
                onKeyDown={(event) => {
                  if (!interactive || !onMove) return;
                  const deltas: Record<string, [number, number]> = {
                    ArrowLeft: [-1, 0],
                    ArrowRight: [1, 0],
                    ArrowUp: [0, -1],
                    ArrowDown: [0, 1],
                  };
                  const delta = deltas[event.key];
                  if (!delta) return;
                  event.preventDefault();
                  const step = event.shiftKey ? 0.05 : 1;
                  onMove(
                    device.deviceId,
                    clampCell(device.x + delta[0] * step),
                    clampCell(device.y + delta[1] * step),
                  );
                }}
              >
                {interactive && (
                  <span className="desk-tile-grip" aria-hidden="true">
                    <GripIcon size={12} />
                  </span>
                )}
                <span
                  className={`desk-monitors ${monitors.length === 0 ? "is-unknown" : ""}`}
                  style={{ width: geometry.width || undefined, height: geometry.height || undefined }}
                >
                  {geometry.boxes.length > 0 ? (
                    geometry.boxes.map((box) => (
                      <span
                        key={box.monitor.id}
                        data-monitor-id={box.monitor.id}
                        className={`desk-monitor ${box.monitor.primary ? "is-primary" : ""}`}
                        style={{
                          left: box.left,
                          top: box.top,
                          width: box.width,
                          height: box.height,
                        }}
                        title={`${formatResolution(box.monitor.width, box.monitor.height)}${
                          box.monitor.primary ? ` · ${t("canvas.monitorPrimary")}` : ""
                        }`}
                        aria-hidden="true"
                      />
                    ))
                  ) : (
                    <MonitorIcon size={22} aria-hidden="true" />
                  )}
                </span>
                {large ? <b className="screen-number" aria-hidden="true">{index+1}</b> :
                <span className="desk-tile-main">
                  <span className="desk-tile-icon" aria-hidden="true">
                    {device.platform === "windows" ? (
                      <WindowsIcon size={14} />
                    ) : (
                      <MonitorIcon size={14} />
                    )}
                  </span>
                  <span className="desk-tile-name">{name}</span>
                </span>}
                <span className="desk-tile-meta">
                  {resolution && (
                    <span className="desk-tile-res" title={t("canvas.screenTitle", [resolution])}>
                      {resolution}
                    </span>
                  )}
                  {monitors.length > 1 && (
                    <span className="desk-tile-count">{t("canvas.monitors", [monitors.length])}</span>
                  )}
                </span>
                <span
                  className={`desk-tile-dot ${device.connected ? "is-on" : ""}`}
                  aria-hidden="true"
                  title={device.connected ? t("canvas.connected") : t("canvas.offline")}
                />
              </button>
            );
          })}
        </div>
      </div>
      {interactive && (
        <p className="desk-hint" id={hintId}>
          <MoveIcon size={13} />
          <span>{t("canvas.hint")}</span>
        </p>
      )}
      <span className="sr-only" aria-hidden="true">{selfId}</span>
    </div>
  );
}
