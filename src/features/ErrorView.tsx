import { AlertCircleIcon, RefreshIcon } from "../components/Icons";
import { Button } from "../components/ui";
import { errorText, useI18n } from "../lib/i18n";
import type { Phase } from "../lib/types";
import type { ViewProps } from "./types";

type ErrorPhase = Extract<Phase, { kind: "error" }>;

export function ErrorView({ snapshot, actions }: ViewProps) {
  const { lang, t } = useI18n();
  const phase = snapshot.phase as ErrorPhase;
  const { error, canRetry } = phase;
  const peer = snapshot.devices[0];

  return (
    <div className="view view--error">
      <div className="error-mark" aria-hidden="true">
        <AlertCircleIcon size={30} />
      </div>
      <header className="view-head view-head--center">
        <h1>{t("error.title")}</h1>
        <p className="lede">{errorText(error.message, error.code, lang)}</p>
      </header>

      <div className="error-details">
        <div className="error-detail-row">
          <span>{t("error.code")}</span>
          <strong className="mono">{error.code}</strong>
        </div>
        {peer && (
          <div className="error-detail-row">
            <span>{t("error.device")}</span>
            <strong>{peer.name}</strong>
          </div>
        )}
      </div>

      <ul className="error-tips">
        <li>{t("error.tipWifi")}</li>
        <li>{t("error.tipOpen")}</li>
        <li>{t("error.tipRetry")}</li>
      </ul>

      <div className="actions actions--center">
        {canRetry && (
          <Button
            variant="primary"
            size="lg"
            icon={<RefreshIcon size={17} />}
            onClick={() => void actions.retryNow()}
          >
            {t("error.retry")}
          </Button>
        )}
        <Button variant="secondary" size="lg" onClick={() => void actions.dismissError()}>
          {t("error.backToSearch")}
        </Button>
      </div>
    </div>
  );
}
