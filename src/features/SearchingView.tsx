import { Workspace } from "../components/Workspace";
import { useEffect, useRef, useState } from "react";
import { DeviceAvatar } from "../components/DeviceAvatar";
import { AlertTriangleIcon, BackIcon, LockIcon, MonitorIcon } from "../components/Icons";
import { Button } from "../components/ui";
import { screenSize } from "../lib/format";
import { rich, useI18n } from "../lib/i18n";
import { platformLabel } from "../lib/types";
import type { Phase } from "../lib/types";
import { missingPermissionKeys } from "../lib/types";
import type { ViewProps } from "./types";

type SearchingPhase = Extract<Phase, { kind: "searching" }>;

export function SearchingView({ snapshot, actions, onOpenSettings }: ViewProps) {
  const { t } = useI18n();
  const phase = snapshot.phase as SearchingPhase;
  const { devices, scanning } = phase;
  const paired = snapshot.devices;
  const missing = missingPermissionKeys(snapshot.self.permissions);
  const pairing = snapshot.pending.includes("pairing");
  const [busyId, setBusyId] = useState<string | null>(null);
  const timer = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (timer.current) window.clearTimeout(timer.current);
    };
  }, []);

  const connect = (deviceId: string) => {
    setBusyId(deviceId);
    void actions.pairWith(deviceId).catch(() => undefined);
    if (timer.current) window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setBusyId(null), 8000);
  };

  const unpaired = devices.filter((device) => !device.paired && !paired.some(peer => peer.deviceId === device.deviceId));
  const canGoBack = snapshot.devices.some((device) => device.connected);

  const metaLine = (platform: string, width: number | undefined, height: number | undefined, extra?: string) =>
    [platformLabel(platform), screenSize(width, height), extra].filter(Boolean).join(" · ");

  return (
    <Workspace snapshot={snapshot} connection={(id)=>{
      const peer=paired.find(d=>d.deviceId===id);
      if(!peer || peer.connected) return null;
      return peer.reachable ?
        <Button size="sm" loading={busyId===id} onClick={()=>connect(id)}>{t("searching.connect")}</Button>
        : <span className="paired-wait">{t("searching.waiting")}</span>;
    }}>
    <div className="view view--searching view--wide">
      <header className="view-head">
        <div className="searching-title-row">
          {canGoBack && (
            <Button variant="ghost" size="sm" icon={<BackIcon size={14} />} onClick={() => void actions.closeBrowse()}>
              {t("searching.back")}
            </Button>
          )}
          <h1>{t("searching.title")}</h1>
        </div>
        <p className="lede">{t("searching.lede")}</p>
      </header>

      {missing.length > 0 && (
        <div className="banner banner--warn">
          <AlertTriangleIcon size={17} className="banner-icon" />
          <div className="banner-body">
            <strong>{t("searching.permBannerTitle")}</strong>
            <span>{t("searching.permBannerBody", [missing.length])}</span>
          </div>
          <Button variant="secondary" size="sm" onClick={() => onOpenSettings("permissions")}>
            {t("searching.openSettings")}
          </Button>
        </div>
      )}

      <div className="discovery-grid solo">
      <section className="discover" aria-label={t("searching.discoveredAria")}>
        <div className="section-row">
          <h2 className="section-title">
            {paired.length > 0 ? t("searching.others") : t("searching.available")}
            {unpaired.length > 0 && <span className="count-badge">{unpaired.length}</span>}
          </h2>
          <span className={`scan-state ${scanning ? "is-scanning" : ""}`}>
            <span className="scan-pulse" aria-hidden="true" />
            {scanning ? t("searching.scanning") : t("searching.paused")}
          </span>
        </div>

        {unpaired.length === 0 ? (
          <div className="empty">
            <div className={scanning ? "radar" : "radar stopped"} aria-hidden="true">
              <span className="radar-ring radar-ring--1" />
              <span className="radar-ring radar-ring--2" />
              <span className="radar-ring radar-ring--3" />
              <span className="radar-core">
                <MonitorIcon size={20} />
              </span>
            </div>
            <h3 className="empty-title">
              {paired.length > 0
                ? t("searching.emptyOthersTitle")
                : t("searching.emptyTitle")}
            </h3>
            <p className="empty-text">{t("searching.emptyText")}</p>
          </div>
        ) : (
          <ul className="device-list">
            {unpaired.map((device) => (
              <li key={device.deviceId} className="device-row">
                <DeviceAvatar name={device.name} size={36} />
                <div className="device-info">
                  <span className="device-name">{device.name}</span>
                  <span className="device-meta">
                    {metaLine(device.platform, device.screenWidth, device.screenHeight)}
                  </span>
                </div>
                <Button
                  variant="secondary"
                  size="sm"
                  loading={busyId === device.deviceId || pairing}
                  onClick={() => connect(device.deviceId)}
                >
                  {t("searching.pair")}
                </Button>
              </li>
            ))}
          </ul>
        )}
      </section>

      </div>
      <footer className="view-foot searching-foot">
        <span className="foot-note">
          {rich(t("searching.footVisible"), [
            <strong key="self">«{snapshot.self.name}»</strong>,
            snapshot.devices.length,
          ])}
        </span>
        <div className="foot-actions">
          <span className="foot-secure">
            <LockIcon size={12} /> {t("searching.secure")}
          </span>
          {scanning ? (
            <Button variant="ghost" size="sm" onClick={() => void actions.stopSearch()}>
              {t("searching.stopSearch")}
            </Button>
          ) : (
            <Button variant="ghost" size="sm" onClick={() => void actions.startSearch()}>
              {t("searching.restartSearch")}
            </Button>
          )}
        </div>
      </footer>
    </div>
    </Workspace>
  );
}
