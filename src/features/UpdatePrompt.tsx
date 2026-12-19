import { invoke } from "@tauri-apps/api/core";
import { useState } from "react";
import { Button } from "../components/ui";
import { backendKind } from "../lib/ipc";
import { useI18n } from "../lib/i18n";

export interface UpdateStatus {
  macos: string | null;
  windows: string | null;
  /** Advertised version, waiting for the user's approval. */
  available: string | null;
  downloading: boolean;
  /** Verified package waiting for an explicit restart. */
  ready: string | null;
  progress: number | null;
  invalid: boolean;
  failed?: boolean;
  downloadFailed?: boolean;
  restarting?: boolean;
  waiting?: boolean;
}

interface UpdatePromptProps {
  status?: UpdateStatus | null;
  inline?: boolean;
}

/** Non-modal update toast. Downloads and restarts only after explicit consent. */
export function UpdatePrompt({ status, inline = false }: UpdatePromptProps) {
  const { t } = useI18n();
  const [dismissed, setDismissed] = useState<string | null>(null);
  const [busy, setBusy] = useState<UpdateStatus | null>(null);
  const [error, setError] = useState<string | null>(null);

  if (backendKind !== "tauri" || !status) return null;
  const version = status.ready ?? status.available;
  const state = status.restarting ? "restarting" : status.downloading ? "downloading" : status.ready ? "ready" : "available";
  const key = [state, version, status.failed, status.downloadFailed].join(":");
  if (!version && !status.downloading) return null;
  if (!inline && dismissed === key) return null;

  const act = async () => {
    if (busy === status || !version) return;
    setBusy(status);
    setError(null);
    try {
      await invoke(status.ready ? "glide_update_restart" : "glide_update_download", { version });
    } catch {
      setBusy(null);
      setError(key);
    }
  };

  return (
    <aside
      className={`update-prompt ${inline ? "update-prompt--inline" : ""}`}
      aria-label={t("updates.title")}
      aria-live="polite"
      data-state={state}
    >
      {status.restarting ? (
        <strong role="status">{t(status.waiting ? "updates.waiting" : "updates.restarting")}</strong>
      ) : status.downloading ? (
        <>
          <strong>{t("updates.downloading")}</strong>
          <p role="status">{status.progress == null ? t("updates.verifying") : t("updates.transfer", [status.progress])}</p>
          <progress max={100} value={status.progress ?? undefined} aria-label={t("updates.downloading")} />
        </>
      ) : version && (
        <>
          <strong>{status.ready ? t("updates.readyTitle") : t("updates.availableTitle", [version])}</strong>
          <p>{status.ready ? t("updates.readyBody", [version]) : t("updates.availableBody")}</p>
          {status.failed && <p role="alert">{t("updates.retry", [version])}</p>}
          {(error === key || status.downloadFailed) && <p role="alert">{t("updates.error")}</p>}
          <div className="update-actions">
            <Button variant="primary" size="sm" loading={busy === status} onClick={() => void act()}>
              {t(status.ready ? "updates.restart" : "updates.download")}
            </Button>
            {!inline && <Button variant="ghost" size="sm" disabled={busy === status} onClick={() => setDismissed(key)}>
              {t("updates.later")}
            </Button>}
          </div>
        </>
      )}
    </aside>
  );
}
