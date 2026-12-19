import { useState, type ReactNode } from "react";
import { useI18n } from "../lib/i18n";
import { platformLabel, type Snapshot } from "../lib/types";
import { LayoutCanvas } from "./LayoutCanvas";

interface FrameProps {
  snapshot: Snapshot;
  children: ReactNode;
  className?: string;
  selected?: string;
  select?: (id: string) => void;
  controls?: ReactNode;
  connection?: (id: string) => ReactNode;
}

export function Workspace({ snapshot, children, className="", selected, select, controls, connection }: FrameProps) {
  const { t, lang } = useI18n();
  const devices = [...snapshot.layout];
  for (const peer of snapshot.devices) {
    if (!devices.some(d=>d.deviceId===peer.deviceId)) {
      devices.push({...peer, isSelf:false, x:0, y:0});
    }
  }
  return <div className={`view workspace ${className}`}>
    <aside className="roster">
      <h2>{t("searching.yourComputers")}</h2>
      <div className="roster-list">
        {devices.map((device,i)=>{
          const peer = snapshot.devices.find(d=>d.deviceId===device.deviceId);
          const state = device.isSelf ? (lang==="it"?"Questo computer":"This computer")
            : (peer?.connected ?? device.connected) ? t("canvas.connected")
            : peer?.reachable ? t("searching.nearby") : t("canvas.offline");
          const row = <>
            <b>{i+1}</b>
            <span>
              <strong>{device.isSelf?snapshot.self.name:device.name}</strong>
              <small>{platformLabel(device.platform)} · {state}</small>
            </span>
          </>;
          return select && i<snapshot.layout.length ?
            <button type="button" className="roster-item" key={device.deviceId}
              aria-pressed={selected===device.deviceId} onClick={()=>select(device.deviceId)}>{row}</button>
            : <div key={device.deviceId} className="roster-entry">
              <div className="roster-item">{row}</div>
              {peer && connection?.(device.deviceId)}
            </div>;
        })}
      </div>
      {controls}
    </aside>
    {children}
  </div>;
}

interface DeskProps extends Pick<FrameProps,"snapshot"|"controls"|"children"> {
  title: string;
  tool?: ReactNode;
  activeId?: string;
  paused?: boolean;
  onMove?: (id:string,x:number,y:number)=>void;
  hint?: string;
}

export function Desk({snapshot, title, tool, activeId, paused, onMove, hint, controls, children}: DeskProps) {
  const [picked, select] = useState<string>();
  const current = picked && snapshot.layout.some(d=>d.deviceId===picked) ? picked : activeId ?? snapshot.self.deviceId;
  return <Workspace snapshot={snapshot} className={onMove?"view--ready":paused?"view--remote is-paused":"view--remote"}
    selected={current} select={select} controls={controls}>
    <section className="map-panel">
      <header><h1>{title}</h1>{tool}</header>
      <LayoutCanvas layout={snapshot.layout} selfId={snapshot.self.deviceId}
        interactive={!!onMove} selectedId={current} onSelect={select} activeId={activeId} onMove={onMove}/>
      {hint && <p className="session-hint">{hint}</p>}
      {children}
    </section>
  </Workspace>;
}

export function Shortcut({snapshot}:{snapshot:Snapshot}) {
  const {lang,t}=useI18n();
  return <div className="shortcut">{lang==="it"?"Interrompi":"Stop control"}
    <kbd>Ctrl</kbd><kbd>{snapshot.self.platform==="windows"?"Alt":t("key.option")}</kbd><kbd>Esc</kbd>
  </div>;
}
