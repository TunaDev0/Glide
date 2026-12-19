import { Desk, Shortcut } from "../components/Workspace";
import { ClipboardIcon, ClockIcon, MouseIcon, PauseIcon, PlayIcon, StopIcon } from "../components/Icons";
import { Button } from "../components/ui";
import { formatDuration } from "../lib/format";
import { useI18n } from "../lib/i18n";
import { useNow } from "../lib/useNow";
import type { Phase } from "../lib/types";
import type { ViewProps } from "./types";

type ActivePhase = Extract<Phase, { kind: "remote" | "paused" }>;

export function RemoteView({ snapshot, actions }: ViewProps) {
  const { t } = useI18n();
  const phase = snapshot.phase as ActivePhase;
  const paused = phase.kind === "paused";
  const { session } = phase;
  const peer = session.peer;
  const controlling = session.role === "controller";
  const now = useNow(1000);
  const startedAt = session.streamStartedAt ?? session.connectedAt;
  const elapsed = formatDuration((now - startedAt) / 1000);

  const title = paused
    ? t("remote.pausedTitle")
    : controlling
      ? session.insidePeer
        ? t("remote.controlling", [peer.name])
        : t("remote.active")
      : t("remote.controlled", [peer.name]);

  const lede = paused
    ? t("remote.pausedLede")
    : controlling
      ? t("remote.controllingLede")
      : t("remote.controlledLede");

  const activeId = controlling
    ? session.insidePeer
      ? peer.deviceId
      : snapshot.self.deviceId
    : snapshot.self.deviceId;

  const inputLabel = paused
    ? t("remote.inputPaused")
    : session.inputActive
      ? t("remote.inputActive")
      : t("remote.inputListening");

  return (
    <Desk snapshot={snapshot} title={title} activeId={paused ? undefined : activeId}
      paused={paused} hint={lede}
      controls={<>
      <div className="status-strip">
        <div className="status-cell">
          <MouseIcon size={16} />
          <div>
            <span>{t("remote.input")}</span>
            <strong>
              <span className={`live-dot ${!paused && session.inputActive ? "is-on" : paused ? "is-paused" : ""}`} />
              {inputLabel}
            </strong>
          </div>
        </div>
        <div className="status-cell">
          <ClipboardIcon size={16} />
          <div>
            <span>{t("remote.clipboard")}</span>
            <strong>
              {snapshot.settings.clipboardSync
                ? t("remote.clipboardSynced")
                : t("remote.clipboardOff")}
            </strong>
          </div>
        </div>
        <div className="status-cell">
          <ClockIcon size={16} />
          <div>
            <span>{t("remote.duration")}</span>
            <strong className="mono">{elapsed}</strong>
          </div>
        </div>
      </div>

        <Button variant="danger" icon={<StopIcon size={14}/>} onClick={()=>void actions.endSession()}>
          {t("remote.end")}
        </Button>
      </>}>
      <footer>
        <Shortcut snapshot={snapshot}/>
        {paused ? (
          <Button
            variant="primary"
            size="lg"
            icon={<PlayIcon size={16} />}
            onClick={() => void actions.resumeRemote()}
          >
            {t("remote.resume")}
          </Button>
        ) : (
          <Button
            variant="primary"
            size="lg"
            icon={<PauseIcon size={15} />}
            onClick={() => void actions.pauseRemote()}
          >
            {t("remote.pause")}
          </Button>
        )}
      </footer>
    </Desk>
  );
}
