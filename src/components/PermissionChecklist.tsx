import type { PermissionKey, Permissions } from "../lib/types";
import { PERMISSION_ORDER } from "../lib/types";
import { useI18n } from "../lib/i18n";
import { Button } from "./ui";
import { CheckIcon, MonitorIcon } from "./Icons";

interface PermissionChecklistProps {
  permissions: Permissions;
  onOpen: (key: PermissionKey) => void;
  variant?: "full" | "compact";
  busyKey?: PermissionKey | null;
  onDragApp?: () => void;
}

export function PermissionChecklist({
  permissions,
  onOpen,
  variant = "full",
  busyKey = null,
  onDragApp,
}: PermissionChecklistProps) {
  const { t } = useI18n();
  const missing = PERMISSION_ORDER.some((key) => !permissions[key]);
  return (
    <>
    <ul className={`perm-list perm-list--${variant}`}>
      {PERMISSION_ORDER.map((key, index) => {
        const granted = permissions[key];
        return (
          <li key={key} className={`perm-row ${granted ? "is-granted" : "is-missing"}`}>
            <span className="perm-badge" aria-hidden="true">
              {granted ? <CheckIcon size={16} /> : <span className="perm-badge-num">{index + 1}</span>}
            </span>
            <div className="perm-body">
              <div className="perm-head">
                <span className="perm-title">{t(`permission.${key}.label`)}</span>
                {granted && (
                  <span className="tag tag--ok">
                    <CheckIcon size={12} /> {t("permissionChecklist.granted")}
                  </span>
                )}
              </div>
              {variant === "full" && (
                <p className="perm-desc">{t(`permission.${key}.description`)}</p>
              )}
              {variant === "full" && !granted && (
                <p className="perm-path">{t(`permission.${key}.systemName`)}</p>
              )}
              {variant === "compact" && !granted && (
                <p className="perm-path">{t(`permission.${key}.systemName`)}</p>
              )}
            </div>
            {!granted && (
              <Button
                variant="secondary"
                size="sm"
                className="perm-action"
                loading={busyKey === key}
                onClick={() => onOpen(key)}
              >
                {t("permissionChecklist.open")}
              </Button>
            )}
          </li>
        );
      })}
    </ul>
    {onDragApp && missing && (
      <div className="perm-drag" role="img" aria-label={t("permissionChecklist.drag")}
        onMouseDown={(e) => { if (e.button === 0) onDragApp(); }}>
        <span className="perm-drag-icon" aria-hidden="true"><MonitorIcon size={18} /></span>
        <strong>Glide</strong>
        <span>{t("permissionChecklist.drag")}</span>
      </div>
    )}
    </>
  );
}
