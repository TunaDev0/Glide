import { Workspace } from "./components/Workspace";
import { Setup } from "./features/Setup";
import { useCallback, useEffect, useState } from "react";
import { Brand } from "./components/Brand";
import { GearIcon, XIcon } from "./components/Icons";
import { IconButton } from "./components/ui";
import { Toast } from "./components/Toast";
import { ErrorView } from "./features/ErrorView";
import { LoadingView } from "./features/LoadingView";
import { PairingView } from "./features/PairingView";
import { PermissionsView } from "./features/PermissionsView";
import { ReadyView } from "./features/ReadyView";
import { ReconnectingView } from "./features/ReconnectingView";
import { RemoteView } from "./features/RemoteView";
import { SearchingView } from "./features/SearchingView";
import { useUpdates } from "./features/Updates";
import { UpdatePrompt } from "./features/UpdatePrompt";
import { SettingsView } from "./features/SettingsView";
import type { ViewProps } from "./features/types";
import { backendKind } from "./lib/ipc";
import { I18nProvider, useI18n, type TranslationKey } from "./lib/i18n";
import { useGlide } from "./lib/useGlide";
import type { Phase } from "./lib/types";

const PHASE_META: Record<Phase["kind"], { labelKey: TranslationKey; tone: string }> = {
  loading: { labelKey: "phase.loading", tone: "neutral" },
  searching: { labelKey: "phase.searching", tone: "accent" },
  pairing: { labelKey: "phase.pairing", tone: "accent" },
  permissions: { labelKey: "phase.permissions", tone: "warn" },
  ready: { labelKey: "phase.ready", tone: "ok" },
  remote: { labelKey: "phase.remote", tone: "live" },
  paused: { labelKey: "phase.paused", tone: "warn" },
  reconnecting: { labelKey: "phase.reconnecting", tone: "warn" },
  error: { labelKey: "phase.error", tone: "danger" },
};

function PhaseView(props: ViewProps) {
  switch (props.snapshot.phase.kind) {
    case "loading":
      return <Workspace snapshot={props.snapshot}><LoadingView /></Workspace>;
    case "searching":
      return <SearchingView {...props} />;
    case "pairing":
      return <Workspace snapshot={props.snapshot}><PairingView {...props} /></Workspace>;
    case "permissions":
      return <Workspace snapshot={props.snapshot}><PermissionsView {...props} /></Workspace>;
    case "ready":
      return <ReadyView {...props} />;
    case "remote":
    case "paused":
      return <RemoteView {...props} />;
    case "reconnecting":
      return <Workspace snapshot={props.snapshot}><ReconnectingView {...props} /></Workspace>;
    case "error":
      return <Workspace snapshot={props.snapshot}><ErrorView {...props} /></Workspace>;
  }
}

function AppFrame({ snapshot, transportError, actions }: ReturnType<typeof useGlide>) {
  const { t, lang } = useI18n();
  const [setup,setSetup]=useState<"auto"|"edit"|"guide"|"done">("auto");
  const setupKey="glide:setup:"+snapshot?.self.deviceId;
  const phase = snapshot?.phase.kind ?? "loading";
  const canEdit=["searching","ready","reconnecting"].includes(phase);
  let seen=false;
  try {seen=localStorage.getItem(setupKey)==="done"}catch{}
  const editing=canEdit && (setup==="edit" || (setup==="auto" && phase==="searching" && !snapshot?.devices.length && !seen));
  const guided=setup==="guide" && (canEdit||phase==="pairing"||phase==="permissions");
  const finish=(guide:boolean)=>{
    try{localStorage.setItem(setupKey,"done")}catch{}
    setSetup(guide?"guide":"done");
  };
  useEffect(()=>{
    if(phase==="remote"||phase==="paused"||(setup==="auto"&&snapshot?.devices.length)){
      setSetup("done");
      try{localStorage.setItem(setupKey,"done")}catch{}
    }
  },[phase,setup,setupKey,snapshot?.devices.length]);
  const updates = useUpdates();
  const [settingsOpen, setSettingsOpen] = useState(
    () => new URLSearchParams(window.location.search).get("settings") === "1",
  );
  const [settingsSection, setSettingsSection] = useState<"permissions" | null>(null);
  const [dismissedTransport, setDismissedTransport] = useState<string | null>(null);

  const openSettings = useCallback((section?: "permissions") => {
    setSettingsSection(section ?? null);
    setSettingsOpen(true);
  }, []);

  const closeSettings = useCallback(() => {
    setSettingsOpen(false);
    setSettingsSection(null);
  }, []);

  useEffect(() => {
    const handler = (event: KeyboardEvent) => {
      if (!editing && event.metaKey && event.key === ",") {
        event.preventDefault();
        setSettingsOpen((open) => !open);
        setSettingsSection(null);
      }
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, [editing]);

  const tone = PHASE_META[phase].tone;
  const notice = snapshot?.notice ?? null;
  const showTransport = transportError !== null && transportError !== dismissedTransport;

  return (
    <div className="app" data-phase={phase}>
      <header className="titlebar" data-tauri-drag-region>
        <div className="titlebar-left">
          <Brand />
          {backendKind === "demo" && <span className="demo-chip">{t("app.preview")}</span>}
        </div>
        <div className="titlebar-right">
          {(updates?.ready || updates?.available) && !updates.downloading && !updates.restarting && !editing && !settingsOpen && (
            <button type="button" className="tag tag--ok" onClick={() => openSettings()}>
              {updates.ready ? t("updates.readyTitle") : t("updates.ready", [updates.available!])}
            </button>
          )}
          {snapshot && !editing && !settingsOpen && (
            <span className={`phase-label phase-label--${tone}`}>
              <span className="phase-dot" aria-hidden="true" />
              {t(PHASE_META[phase].labelKey)}
            </span>
          )}
          {settingsOpen ? (
            <IconButton label={t("app.closeSettings")} onClick={closeSettings}>
              <XIcon size={16} />
            </IconButton>
          ) : editing ? null : (
            <IconButton
              label={t("app.openSettings")}
              onClick={() => openSettings()}
              disabled={!snapshot}
            >
              <GearIcon size={16} />
            </IconButton>
          )}
        </div>
      </header>

      {showTransport && (
        <div className="transport-banner" role="alert">
          <span>{t("app.transportBanner")}</span>
          <IconButton
            label={t("app.dismissMessage")}
            size="sm"
            onClick={() => setDismissedTransport(transportError)}
          >
            <XIcon size={13} />
          </IconButton>
        </div>
      )}

      <main className="content">
        <div className="phase-anim" key={settingsOpen ? "settings" : editing ? "setup" : phase}>
          {settingsOpen && snapshot ? (
            <Workspace snapshot={snapshot}>
            <SettingsView
              snapshot={snapshot}
              actions={actions}
              onClose={closeSettings}
              initialSection={settingsSection}
              onSetup={canEdit ? ()=>{closeSettings();setSetup("edit")} : undefined}
              updates={updates}
            />
            </Workspace>
          ) : snapshot && editing ? (
            <Setup snapshot={snapshot} actions={actions} finish={finish}/>
          ) : snapshot ? (
            <>
            {guided && <div className="guide-line">
              <strong>{phase==="ready"?"5/5":"4/5"}</strong>
              <span>{phase==="ready"?(lang==="it"?"Disponi gli schermi come sulla scrivania, poi avvia il controllo.":"Match the screens to your desk, then start control."):
              phase==="pairing"?(lang==="it"?"Verifica il codice su entrambi i computer.":"Check the code on both computers."):
              phase==="permissions"?t("phase.permissions"):
              (lang==="it"?"Apri Glide sull’altro computer e collegalo alla stessa rete.":"Open Glide on the other computer on the same network.")}</span>
              <button onClick={()=>finish(false)}>{phase==="ready"?t("settings.done"):lang==="it"?"Esci dalla guida":"Exit setup"}</button>
            </div>}
            <PhaseView snapshot={snapshot} actions={actions} onOpenSettings={openSettings} />
            </>
          ) : (
            <LoadingView />
          )}
        </div>
      </main>

      <UpdatePrompt status={editing || settingsOpen ? null : updates} />

      {notice && (
        <Toast
          key={notice.id}
          notice={notice}
          onDismiss={(id) => {
            void actions.dismissNotice(id).catch(() => undefined);
          }}
        />
      )}
    </div>
  );
}

export default function App() {
  const glide = useGlide();
  const languagePref = glide.snapshot?.settings?.language ?? "system";
  return (
    <I18nProvider pref={languagePref}>
      <AppFrame {...glide} />
    </I18nProvider>
  );
}
