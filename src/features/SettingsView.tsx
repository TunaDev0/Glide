import { useEffect, useRef, useState } from "react";
import { Updates, type useUpdates } from "./Updates";
import { DeviceAvatar } from "../components/DeviceAvatar";
import {
  BackIcon,
  CheckIcon,
  CopyIcon,
  LockIcon,
  PowerIcon,
  RefreshIcon,
  ShieldIcon,
} from "../components/Icons";
import { PermissionChecklist } from "../components/PermissionChecklist";
import { Button, IconButton, Toggle } from "../components/ui";
import type { GlideApi } from "../lib/ipc";
import {
  formatResolution,
  modelLabel,
  screenSize,
  shortDeviceId,
  thisDeviceLabel,
} from "../lib/format";
import { rich, useI18n } from "../lib/i18n";
import { deviceMonitors, monitorResolutions } from "../lib/monitors";
import type { PermissionKey, Snapshot } from "../lib/types";
import { PERMISSION_META, allPermissionsGranted, missingPermissionKeys, platformLabel } from "../lib/types";

interface SettingsViewProps {
  onSetup?:()=>void;
  updates?: ReturnType<typeof useUpdates>;
  snapshot: Snapshot;
  actions: GlideApi;
  onClose: () => void;
  initialSection?: "permissions" | null;
}

type NameError = "required" | "tooLong" | null;

export function SettingsView({ onSetup, updates, snapshot, actions, onClose, initialSection = null }: SettingsViewProps) {
  const { t, lang } = useI18n();
  const permsRef = useRef<HTMLDivElement | null>(null);
  const [draftName, setDraftName] = useState(snapshot.settings.deviceName);
  const [nameError, setNameError] = useState<NameError>(null);
  const [savingName, setSavingName] = useState(false);
  const [busyPerm, setBusyPerm] = useState<PermissionKey | null>(null);
  const [checking, setChecking] = useState(false);
  const [confirmForget, setConfirmForget] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const [prefBusy, setPrefBusy] = useState<string | null>(null);

  useEffect(() => {
    setDraftName(snapshot.settings.deviceName);
  }, [snapshot.settings.deviceName]);

  useEffect(() => {
    if (initialSection === "permissions") {
      permsRef.current?.scrollIntoView({ block: "nearest" });
    }
    const handler = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, [initialSection, onClose]);

  const saveName = (event: React.FormEvent) => {
    event.preventDefault();
    const trimmed = draftName.trim();
    if (!trimmed) {
      setNameError("required");
      return;
    }
    if (trimmed.length > 40) {
      setNameError("tooLong");
      return;
    }
    setNameError(null);
    if (trimmed === snapshot.settings.deviceName) return;
    setSavingName(true);
    void actions
      .updateSettings({ deviceName: trimmed })
      .catch(() => undefined)
      .finally(() => setSavingName(false));
  };

  const copyId = () => {
    const text = snapshot.self.deviceId;
    if (!navigator.clipboard?.writeText) return;
    void navigator.clipboard.writeText(text).then(() => {
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1600);
    }).catch(() => undefined);
  };

  const openPermission = (key: PermissionKey) => {
    setBusyPerm(key);
    window.setTimeout(() => setBusyPerm((current) => (current === key ? null : current)), 1400);
    void actions.openPermissionSettings(PERMISSION_META[key].pane).catch(() => undefined);
  };

  const refreshPermissions = () => {
    setChecking(true);
    void actions
      .refreshPermissions()
      .catch(() => undefined)
      .finally(() => window.setTimeout(() => setChecking(false), 500));
  };

  const togglePref = (key: "clipboardSync" | "launchAtLogin" | "gesturesEnabled", next: boolean) => {
    setPrefBusy(key);
    void actions
      .updateSettings({ [key]: next })
      .catch(() => undefined)
      .finally(() => setPrefBusy(null));
  };

  const changeLanguage = (next: string) => {
    setPrefBusy("language");
    void actions
      .updateSettings({ language: next })
      .catch(() => undefined)
      .finally(() => setPrefBusy(null));
  };

  const selfMissing = missingPermissionKeys(snapshot.self.permissions);
  const allGranted = allPermissionsGranted(snapshot.self.permissions);
  const peers = snapshot.devices;
  const nameDirty = draftName.trim() !== snapshot.settings.deviceName;
  const languagePref = snapshot.settings.language ?? "system";
  const languageValue = languagePref === "it" || languagePref === "en" ? languagePref : "system";
  const selfScreens = monitorResolutions(deviceMonitors(snapshot.self));
  const nameErrorText =
    nameError === "required"
      ? t("settings.nameRequired")
      : nameError === "tooLong"
        ? t("settings.nameTooLong")
        : null;

  return (
    <div className="view view--settings" role="region" aria-label={t("settings.aria")}>
      <header className="settings-head">
        <IconButton label={t("settings.back")} onClick={onClose}>
          <BackIcon size={17} />
        </IconButton>
        <h1>{t("settings.title")}</h1>
        <span className="spacer" />
        {onSetup && <Button variant="secondary" onClick={onSetup}>{lang==="it"?"Configurazione guidata":"Setup assistant"}</Button>}
        <Button variant="primary" size="sm" onClick={onClose}>
          {t("settings.done")}
        </Button>
      </header>

      <div className="settings-grid">
        <div className="settings-col">
          <Updates status={updates} />
          <section className="sheet-section">
            <h3>{thisDeviceLabel(snapshot.self.platform, lang)}</h3>
            <form className="name-form" onSubmit={saveName}>
              <label className="field-label" htmlFor="device-name">
                {t("settings.nameLabel")}
              </label>
              <div className="name-input-row">
                <input
                  id="device-name"
                  className={`text-input ${nameError ? "has-error" : ""}`}
                  value={draftName}
                  maxLength={60}
                  spellCheck={false}
                  autoComplete="off"
                  onChange={(event) => {
                    setDraftName(event.target.value);
                    setNameError(null);
                  }}
                  aria-invalid={nameError ? true : undefined}
                  aria-describedby={nameError ? "device-name-error" : undefined}
                />
                <Button
                  type="submit"
                  variant="primary"
                  size="sm"
                  loading={savingName}
                  disabled={!nameDirty}
                  icon={<CheckIcon size={14} />}
                >
                  {t("settings.save")}
                </Button>
              </div>
              {nameErrorText && (
                <p className="field-error" id="device-name-error" role="alert">
                  {nameErrorText}
                </p>
              )}
            </form>
            <dl className="meta-list">
              <div className="meta-row">
                <dt>{t("settings.model")}</dt>
                <dd>{modelLabel(snapshot.self.model)}</dd>
              </div>
              <div className="meta-row">
                <dt>{t("settings.screen")}</dt>
                <dd>
                  {selfScreens.length > 0
                    ? selfScreens.join(" + ")
                    : formatResolution(snapshot.self.screenWidth, snapshot.self.screenHeight)}
                </dd>
              </div>
              <div className="meta-row">
                <dt>{t("settings.identifier")}</dt>
                <dd className="id-row">
                  <span className="mono">{shortDeviceId(snapshot.self.deviceId)}</span>
                  <IconButton label={t("settings.copyId")} size="sm" onClick={copyId}>
                    {copied ? <CheckIcon size={13} /> : <CopyIcon size={13} />}
                  </IconButton>
                  {copied && <span className="copied-note">{t("settings.copied")}</span>}
                </dd>
              </div>
            </dl>
          </section>

          <section className="sheet-section">
            <h3>{t("settings.pairedComputers")}</h3>
            {peers.length > 0 ? (
              peers.map((peer) => {
                const resolution = screenSize(peer.screenWidth, peer.screenHeight);
                const screens = deviceMonitors(peer);
                const meta = [
                  modelLabel(peer.model),
                  platformLabel(peer.platform),
                  resolution,
                  screens.length > 1 ? t("canvas.monitors", [screens.length]) : null,
                ]
                  .filter(Boolean)
                  .join(" · ");
                return (
                  <div key={peer.deviceId} className="peer-block">
                    <div className="peer-row">
                      <DeviceAvatar name={peer.name} size={32} />
                      <div className="peer-text">
                        <span className="pref-title">{peer.name}</span>
                        <span className="pref-desc">{meta}</span>
                      </div>
                    </div>
                    {confirmForget === peer.deviceId ? (
                      <div
                        className="forget-confirm"
                        role="group"
                        aria-label={t("settings.forgetConfirmAria", [peer.name])}
                      >
                        <p>
                          {rich(t("settings.forgetConfirmText"), [
                            <strong key="peer">{peer.name}</strong>,
                          ])}
                        </p>
                        <div className="forget-actions">
                          <Button
                            variant="danger"
                            size="sm"
                            onClick={() => {
                              setConfirmForget(null);
                              void actions.forgetDevice(peer.deviceId).catch(() => undefined);
                            }}
                          >
                            {t("settings.forgetYes")}
                          </Button>
                          <Button variant="ghost" size="sm" onClick={() => setConfirmForget(null)}>
                            {t("settings.cancel")}
                          </Button>
                        </div>
                      </div>
                    ) : (
                      <Button
                        variant="ghost"
                        size="sm"
                        className="forget-link"
                        onClick={() => setConfirmForget(peer.deviceId)}
                      >
                        {t("settings.forget")}
                      </Button>
                    )}
                  </div>
                );
              })
            ) : (
              <p className="sheet-empty">{t("settings.noPeers")}</p>
            )}
          </section>
        </div>

        <div className="settings-col">
          <section className="sheet-section" ref={permsRef} id="settings-permissions">
            <div className="sheet-section-head">
              <h3>{t("settings.permissions")}</h3>
              {allGranted ? (
                <span className="tag tag--ok">
                  <CheckIcon size={11} /> {t("settings.allGranted")}
                </span>
              ) : (
                <span className="tag tag--warn">
                  {t("settings.missingCount", [selfMissing.length])}
                </span>
              )}
            </div>
            <PermissionChecklist
              permissions={snapshot.self.permissions}
              onOpen={openPermission}
              busyKey={busyPerm}
              onDragApp={snapshot.self.platform!=="windows"?()=>void actions.dragApp().catch(()=>undefined):undefined}
              variant="compact"
            />
            {!allGranted && (
              <div className="perm-foot">
                <Button
                  variant="ghost"
                  size="sm"
                  loading={checking}
                  icon={<RefreshIcon size={13} />}
                  onClick={refreshPermissions}
                >
                  {t("settings.recheck")}
                </Button>
                <Button
                  variant="ghost"
                  size="sm"
                  icon={<PowerIcon size={13} />}
                  onClick={() => void actions.restartApp()}
                >
                  {t("settings.restart")}
                </Button>
              </div>
            )}
            <p className="sheet-hint">
              <ShieldIcon size={13} /> {t("settings.permHint")}
            </p>
          </section>

          <section className="sheet-section">
            <h3>{t("settings.preferences")}</h3>
            <div className="pref-row">
              <div className="pref-text">
                <span className="pref-title">{t("settings.clipboard")}</span>
                <span className="pref-desc">{t("settings.clipboardDesc")}</span>
              </div>
              <Toggle
                label={t("settings.clipboard")}
                checked={snapshot.settings.clipboardSync}
                disabled={prefBusy === "clipboardSync"}
                onChange={(next) => togglePref("clipboardSync", next)}
              />
            </div>
            <div className="pref-row">
              <div className="pref-text">
                <span className="pref-title">{t("settings.gestures")}</span>
                <span className="pref-desc">{t("settings.gesturesDesc")}</span>
              </div>
              <Toggle
                label={t("settings.gestures")}
                checked={snapshot.settings.gesturesEnabled}
                disabled={prefBusy === "gesturesEnabled"}
                onChange={(next) => togglePref("gesturesEnabled", next)}
              />
            </div>
            <div className="pref-row">
              <div className="pref-text">
                <span className="pref-title">{t("settings.launch")}</span>
                <span className="pref-desc">{t("settings.launchDesc")}</span>
              </div>
              <Toggle
                label={t("settings.launch")}
                checked={snapshot.settings.launchAtLogin}
                disabled={prefBusy === "launchAtLogin"}
                onChange={(next) => togglePref("launchAtLogin", next)}
              />
            </div>
            <div className="pref-row">
              <div className="pref-text">
                <label className="pref-title" htmlFor="language-select">
                  {t("settings.language")}
                </label>
                <span className="pref-desc">{t("settings.languageDesc")}</span>
              </div>
              <select
                id="language-select"
                className="select-input"
                value={languageValue}
                disabled={prefBusy === "language"}
                onChange={(event) => changeLanguage(event.target.value)}
              >
                <option value="system">{t("settings.languageSystem")}</option>
                <option value="it">{t("settings.languageIt")}</option>
                <option value="en">{t("settings.languageEn")}</option>
              </select>
            </div>
          </section>
        </div>
      </div>

      <footer className="settings-foot">
        <span className="sheet-hint">
          <LockIcon size={13} /> {t("settings.footer", [snapshot.version])}
        </span>
        <Button variant="ghost" size="sm" icon={<PowerIcon size={14} />} onClick={() => void actions.quit()}>
          {t("settings.quit")}
        </Button>
      </footer>
    </div>
  );
}
