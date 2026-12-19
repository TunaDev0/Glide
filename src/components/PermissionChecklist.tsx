import type { PermissionKey, Permissions } from "../lib/types";
import { PERMISSION_ORDER } from "../lib/types";
import { useI18n } from "../lib/i18n";
import { Button } from "./ui";
import { CheckIcon } from "./Icons";

interface PermissionChecklistProps {
  permissions: Permissions;
  onOpen: (key: PermissionKey) => void;
  variant?: "full" | "compact";
  busyKey?: PermissionKey | null;
}

export function PermissionChecklist({
  permissions,
  onOpen,
  variant = "full",
  busyKey = null,
}: PermissionChecklistProps) {
  const { t } = useI18n();
  return (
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
  );
}
