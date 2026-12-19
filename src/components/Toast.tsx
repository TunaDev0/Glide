import type { Notice } from "../lib/types";
import { noticeText, useI18n } from "../lib/i18n";
import { AlertCircleIcon, AlertTriangleIcon, CheckCircleIcon, InfoIcon, XIcon } from "./Icons";
import { IconButton } from "./ui";

const ICONS: Record<Notice["tone"], typeof InfoIcon> = {
  success: CheckCircleIcon,
  info: InfoIcon,
  warning: AlertTriangleIcon,
  error: AlertCircleIcon,
};

export function Toast({ notice, onDismiss }: { notice: Notice; onDismiss: (id: string) => void }) {
  const { lang, t } = useI18n();
  const Glyph = ICONS[notice.tone] ?? InfoIcon;
  return (
    <div
      className={`toast toast--${notice.tone}`}
      role={notice.tone === "error" || notice.tone === "warning" ? "alert" : "status"}
      aria-live={notice.tone === "error" ? "assertive" : "polite"}
      key={notice.id}
    >
      <Glyph size={18} className="toast-icon" />
      <span className="toast-message">{noticeText(notice, lang)}</span>
      <IconButton
        label={t("toast.dismiss")}
        size="sm"
        className="toast-close"
        onClick={() => onDismiss(notice.id)}
      >
        <XIcon size={15} />
      </IconButton>
    </div>
  );
}
