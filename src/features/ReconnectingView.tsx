import { DeviceAvatar } from "../components/DeviceAvatar";
import { RefreshIcon, StopIcon } from "../components/Icons";
import { Button } from "../components/ui";
import { formatCountdown } from "../lib/format";
import { rich, useI18n } from "../lib/i18n";
import { useNow } from "../lib/useNow";
import type { Phase } from "../lib/types";
import type { ViewProps } from "./types";

type ReconnectPhase = Extract<Phase, { kind: "reconnecting" }>;

export function ReconnectingView({ snapshot, actions }: ViewProps) {
  const { t } = useI18n();
  const phase = snapshot.phase as ReconnectPhase;
  const peers = phase.peers;
  const peer = peers.find((candidate) => candidate.reconnect) ?? peers[0];
  const reconnect = peer?.reconnect ?? null;
  const now = useNow(250);
  const remaining = reconnect ? Math.max(0, reconnect.retryAt - now) : 0;
  const attempt = reconnect?.attempt ?? 0;
  const max = reconnect?.maxAttempts ?? 40;
  const progress = max > 0 ? Math.min(100, (attempt / max) * 100) : 0;
  const peerName = peer?.name ?? t("reconnect.remoteFallback");

  return (
    <div className="view view--reconnecting">
      <header className="view-head view-head--center">
        <h1>{t("reconnect.title")}</h1>
        <p className="lede">
          {rich(t("reconnect.lede"), [<strong key="peer">{peerName}</strong>])}
        </p>
      </header>

      <div className="reconnect-visual" aria-hidden="true">
        <span className="reconnect-orbit reconnect-orbit--a" />
        <span className="reconnect-orbit reconnect-orbit--b" />
        <span className="reconnect-node reconnect-node--local">
          <DeviceAvatar name={snapshot.self.name} size={34} tone="local" />
        </span>
        <span className="reconnect-node reconnect-node--remote">
          <DeviceAvatar name={peerName} size={34} />
        </span>
      </div>

      <div className="reconnect-meter">
        <div className="reconnect-row">
          <span>
            {rich(t("reconnect.attempt"), [
              <strong key="attempt">{Math.max(1, attempt)}</strong>,
              max,
            ])}
          </span>
          <span className="reconnect-next">
            {remaining > 0
              ? t("reconnect.next", [formatCountdown(remaining)])
              : t("reconnect.trying")}
          </span>
        </div>
        <div className="code-progress" aria-hidden="true">
          <span className="code-progress-fill" style={{ width: `${progress}%` }} />
        </div>
      </div>

      <div className="actions actions--center">
        <Button
          variant="primary"
          size="lg"
          icon={<RefreshIcon size={17} />}
          onClick={() => void actions.retryNow()}
        >
          {t("reconnect.retry")}
        </Button>
        <Button
          variant="secondary"
          size="lg"
          icon={<StopIcon size={15} />}
          onClick={() => void actions.endSession()}
        >
          {t("reconnect.end")}
        </Button>
      </div>
    </div>
  );
}
