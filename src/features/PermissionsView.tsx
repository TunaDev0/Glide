import { useState } from "react";
import { InfoIcon, RefreshIcon } from "../components/Icons";
import { PermissionChecklist } from "../components/PermissionChecklist";
import { Button } from "../components/ui";
import { useI18n } from "../lib/i18n";
import type { Phase, PermissionKey } from "../lib/types";
import { PERMISSION_META, missingPermissionKeys } from "../lib/types";
import type { ViewProps } from "./types";

type PermissionsPhase = Extract<Phase, { kind: "permissions" }>;

export function PermissionsView({ snapshot, actions }: ViewProps) {
  const { t } = useI18n();
  const phase = snapshot.phase as PermissionsPhase;
  const [busyKey, setBusyKey] = useState<PermissionKey | null>(null);
  const [checking, setChecking] = useState(false);
  const missing = missingPermissionKeys(snapshot.self.permissions);
  const granted = 3 - missing.length;

  const open = (key: PermissionKey) => {
    setBusyKey(key);
    window.setTimeout(() => setBusyKey((current) => (current === key ? null : current)), 1400);
    void actions.openPermissionSettings(PERMISSION_META[key].pane).catch(() => undefined);
  };

  const recheck = () => {
    setChecking(true);
    void actions
      .refreshPermissions()
      .catch(() => undefined)
      .finally(() => window.setTimeout(() => setChecking(false), 500));
  };

  return (
    <div className="view view--permissions">
      <header className="view-head view-head--center">
        <h1>
          {phase.resume === "startRemote"
            ? t("permissions.titleStart")
            : t("permissions.title")}
        </h1>
        <p className="lede">{t("permissions.lede")}</p>
      </header>

      <div
        className="perm-progress"
        aria-label={t("permissions.progressAria", [granted])}
      >
        {[0, 1, 2].map((index) => (
          <span key={index} className={`perm-progress-seg ${index < granted ? "is-filled" : ""}`} />
        ))}
        <span className="perm-progress-label">{t("permissions.progressLabel", [granted])}</span>
      </div>

      <PermissionChecklist
        permissions={snapshot.self.permissions}
        onOpen={open}
        busyKey={busyKey}
        onDragApp={snapshot.self.platform!=="windows"?()=>void actions.dragApp().catch(()=>undefined):undefined}
        variant="full"
      />

      <div className="note">
        <InfoIcon size={15} />
        <p>{t("permissions.note")}</p>
      </div>

      <div className="actions actions--center">
        <Button
          variant="primary"
          size="lg"
          loading={checking}
          icon={<RefreshIcon size={17} />}
          onClick={recheck}
        >
          {t("permissions.retry")}
        </Button>
        <Button variant="secondary" size="lg" onClick={() => void actions.restartApp()}>
          {t("permissions.restart")}
        </Button>
        <Button variant="ghost" size="lg" onClick={() => void actions.cancelPermissions()}>
          {t("permissions.cancel")}
        </Button>
      </div>
    </div>
  );
}
