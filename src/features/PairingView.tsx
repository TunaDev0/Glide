import { DeviceAvatar } from "../components/DeviceAvatar";
import { ArrowLeftRightIcon, CheckIcon, ClockIcon, LockIcon } from "../components/Icons";
import { Button, Spinner } from "../components/ui";
import { formatCountdown, otherDeviceLabel, splitCode, thisDeviceLabel } from "../lib/format";
import { rich, useI18n } from "../lib/i18n";
import { useNow } from "../lib/useNow";
import type { Phase } from "../lib/types";
import type { ViewProps } from "./types";

type PairingPhase = Extract<Phase, { kind: "pairing" }>;

function CodeGroup({ digits, offset }: { digits: string; offset: number }) {
  return (
    <span className="code-group">
      {digits.split("").map((digit, index) => (
        <span className="code-tile" key={index} style={{ animationDelay: `${(offset + index) * 45}ms` }}>
          {digit}
        </span>
      ))}
    </span>
  );
}

export function PairingView({ snapshot, actions }: ViewProps) {
  const { t, lang } = useI18n();
  const phase = snapshot.phase as PairingPhase;
  const { invite } = phase;
  const now = useNow(250);
  const [first, second] = splitCode(invite.code);
  const remaining = Math.max(0, invite.expiresAt - now);
  const total = Math.max(1, invite.expiresAt - invite.createdAt);
  const progress = Math.max(0, Math.min(100, (remaining / total) * 100));
  const urgent = remaining < 15_000;
  const expired = remaining === 0;
  const localConfirmed = invite.localDecision === "confirmed";
  const peerConfirmed = invite.peerConfirmed;
  const localLabel = thisDeviceLabel(snapshot.self.platform, lang);
  const peerLabel = otherDeviceLabel(invite.peer.platform, lang);

  return (
    <div className="view view--pairing">
      <header className="view-head view-head--center">
        <h1>{t("pairing.title")}</h1>
        <p className="lede">
          {rich(t("pairing.lede"), [<strong key="peer">{invite.peer.name}</strong>])}
        </p>
      </header>

      <div className="pair-peers" aria-hidden="true">
        <div className="pair-peer">
          <DeviceAvatar name={snapshot.self.name} size={38} tone="local" />
          <div className="pair-peer-text">
            <span className="pair-peer-role">{localLabel}</span>
            <span className="pair-peer-name">{snapshot.self.name}</span>
          </div>
        </div>
        <div className="pair-bridge">
          <ArrowLeftRightIcon size={17} />
        </div>
        <div className="pair-peer pair-peer--right">
          <div className="pair-peer-text">
            <span className="pair-peer-role">{peerLabel}</span>
            <span className="pair-peer-name">{invite.peer.name}</span>
          </div>
          <DeviceAvatar name={invite.peer.name} size={38} />
        </div>
      </div>

      <div className={`code-card ${urgent ? "is-urgent" : ""} ${expired ? "is-expired" : ""}`}>
        <span className="code-label">{t("pairing.codeLabel")}</span>
        <div
          className="code-digits"
          role="group"
          aria-label={t("pairing.codeAria", [invite.code.split("").join(" ")])}
        >
          <CodeGroup digits={first} offset={0} />
          <span className="code-dash" aria-hidden="true" />
          <CodeGroup digits={second} offset={3} />
        </div>
        <div className="code-meta">
          <ClockIcon size={14} />
          {expired ? (
            <span>{t("pairing.expired")}</span>
          ) : (
            <span>
              {rich(t("pairing.expiresIn"), [
                <strong key="time">{formatCountdown(remaining)}</strong>,
              ])}
            </span>
          )}
        </div>
        <div className="code-progress" aria-hidden="true">
          <span className="code-progress-fill" style={{ width: `${progress}%` }} />
        </div>
      </div>

      <div className="pair-states">
        <div className={`pair-state ${localConfirmed ? "is-done" : ""}`}>
          <span className="pair-state-icon" aria-hidden="true">
            {localConfirmed ? <CheckIcon size={15} /> : <span className="live-dot is-on" />}
          </span>
          <div className="pair-state-text">
            <span className="pair-state-label">{localLabel}</span>
            <strong>{localConfirmed ? t("pairing.confirmed") : t("pairing.toConfirm")}</strong>
          </div>
        </div>
        <div className={`pair-state ${peerConfirmed ? "is-done" : ""}`}>
          <span className="pair-state-icon" aria-hidden="true">
            {peerConfirmed ? <CheckIcon size={15} /> : <Spinner size="sm" />}
          </span>
          <div className="pair-state-text">
            <span className="pair-state-label">{invite.peer.name}</span>
            <strong>
              {peerConfirmed ? t("pairing.confirmed") : t("pairing.waitingConfirm")}
            </strong>
          </div>
        </div>
      </div>

      <div className="pair-actions">
        {!localConfirmed ? (
          <>
            <Button
              variant="primary"
              size="lg"
              icon={<CheckIcon size={18} />}
              disabled={expired}
              onClick={() => void actions.respondPairing(invite.inviteId, "confirm")}
            >
              {t("pairing.confirm")}
            </Button>
            <Button
              variant="ghost"
              size="lg"
              onClick={() => void actions.respondPairing(invite.inviteId, "reject")}
            >
              {t("pairing.reject")}
            </Button>
          </>
        ) : (
          <>
            <div className="pair-waiting">
              <Spinner size="sm" />
              <span>
                {peerConfirmed
                  ? t("pairing.inProgress")
                  : t("pairing.waitingPeer", [invite.peer.name])}
              </span>
            </div>
            <Button variant="ghost" onClick={() => void actions.cancelPairing()}>
              {t("pairing.cancel")}
            </Button>
          </>
        )}
      </div>

      <p className="pair-foot">
        <LockIcon size={13} /> {t("pairing.foot")}
      </p>
    </div>
  );
}
