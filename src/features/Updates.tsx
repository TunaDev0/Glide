import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { Button } from "../components/ui";
import { backendKind } from "../lib/ipc";
import { useI18n } from "../lib/i18n";
import { UpdatePrompt, type UpdateStatus } from "./UpdatePrompt";

export function useUpdates() {
  const [status, setStatus] = useState<UpdateStatus | null>(null);
  useEffect(() => {
    if (backendKind !== "tauri") return;
    let active = true;
    let timer: number;
    async function poll() {
      try {
        const next = await invoke<UpdateStatus>("glide_update_status");
        if (active) setStatus(next);
      } catch {
        // Keep the last confirmed state while the native bridge reconnects.
      }
      if (active) timer = window.setTimeout(poll, 1000);
    }
    void poll();
    return () => { active = false; window.clearTimeout(timer); };
  }, []);
  return status;
}

export function Updates({ status }: { status?: UpdateStatus | null }) {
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
    <UpdatePrompt status={status} inline />
    {status && <p className="pref-desc">macOS {status.macos ?? "—"} · Windows {status.windows ?? "—"}</p>}
    {status?.invalid && <p role="alert">{t("updates.invalid")}</p>}
    {error && <p role="alert">{t("updates.error")}</p>}
    <div className="perm-foot">
      <Button variant="ghost" size="sm" disabled={busy} onClick={() => void openLogs()}>{t("updates.logs")}</Button>
    </div>
  </section>;
}
