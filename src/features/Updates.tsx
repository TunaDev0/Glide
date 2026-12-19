import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { Button } from "../components/ui";
import { backendKind } from "../lib/ipc";
import { useI18n } from "../lib/i18n";

interface Status {
  macos: string | null;
  windows: string | null;
  progress: number | null;
  available: string | null;
  invalid: boolean;
  failed?: boolean;
}

export function useUpdates() {
  const [status, setStatus] = useState<Status | null>(null);
  useEffect(() => {
    if (backendKind !== "tauri") return;
    let active = true;
    const poll = () => invoke<Status>("glide_update_status")
      .then(next => { if (active) setStatus(next); })
      .catch(() => { if (active) setStatus(null); });
    void poll();
    const timer = window.setInterval(poll, 3000);
    return () => { active = false; window.clearInterval(timer); };
  }, []);
  return status;
}

export function Updates({ status }: { status?: Status | null }) {
  const { t } = useI18n();
  const [error, setError] = useState(false);
  const [busy, setBusy] = useState(false);
  if (backendKind !== "tauri") return null;
  async function openLogs() {
    setBusy(true);
    setError(false);
    try {
      await invoke("glide_open_logs");
    } catch { setError(true); }
    finally { setBusy(false); }
  }
  return <section className="sheet-section">
    <h3>{t("updates.title")}</h3>
    <p className="sheet-hint">{t("updates.hint")}</p>
    {status && <p className="pref-desc">macOS {status.macos ?? "—"} · Windows {status.windows ?? "—"}</p>}
    {status?.progress != null && <p role="status">{t("updates.transfer", [status.progress])}</p>}
    {status?.available && <p className="pref-desc" role="status">
      {t(status.failed ? "updates.retry" : "updates.pending", [status.available])}
    </p>}
    {status?.invalid && <p role="alert">{t("updates.invalid")}</p>}
    {error && <p role="alert">{t("updates.error")}</p>}
    <div className="perm-foot">
      <Button variant="ghost" size="sm" disabled={busy} onClick={() => void openLogs()}>{t("updates.logs")}</Button>
    </div>
  </section>;
}
