import { Desk, Shortcut } from "../components/Workspace";
import { PlayIcon, PlusIcon, StopIcon, SwapIcon, ShieldIcon } from "../components/Icons";
import { Button } from "../components/ui";
import { useI18n } from "../lib/i18n";
import { allPermissionsGranted, missingPermissionKeys } from "../lib/types";
import type { ViewProps } from "./types";

export function ReadyView({ snapshot, actions, onOpenSettings }: ViewProps) {
  const { t } = useI18n();
  const localMissing = missingPermissionKeys(snapshot.self.permissions);
  const peersMissing = snapshot.devices.filter(
    peer => peer.permissions && !allPermissionsGranted(peer.permissions),
  );
  const pendingControl = snapshot.devices.filter(peer => peer.allowControl === false);
  return (
    <Desk snapshot={snapshot} title={t("ready.title")}
      onMove={(deviceId,x,y)=>void actions.setLayout(deviceId,x,y)}
      controls={<>
        <Button variant="secondary" icon={<PlusIcon size={16}/>} onClick={()=>void actions.browse()}>
          {t("ready.add")}
        </Button>
        <Button variant="ghost" icon={<StopIcon size={14}/>} onClick={()=>void actions.endSession()}>
          {t("ready.disconnect")}
        </Button>
      </>}
      tool={<Button variant="ghost" icon={<SwapIcon size={15}/>} onClick={()=>void actions.resetLayout()} title={t("ready.resetTitle")}>
        {t("ready.reset")}
      </Button>}>
        {pendingControl.map(peer => <div className="peer-warning" role="status" key={peer.deviceId}>
          <strong>{t("ready.controlTitle", [peer.name])}</strong>
          <span>{t("ready.controlBody")}</span>
          <Button variant="primary" onClick={()=>void actions.allowControl(peer.deviceId)}>
            {t("ready.controlAllow")}
          </Button>
        </div>)}
        {peersMissing.length>0 && <div className="peer-warning" role="status">
          <strong>{t("ready.peersPermTitle",[peersMissing.map(p=>p.name).join(", ")])}</strong>
          <span>{t("ready.peersPermBody")}</span>
        </div>}
        <footer>
          {localMissing.length ? <>
            <div className="access-note">
              <strong>{t("ready.localPermTitle")}</strong>
              <span>{localMissing.map(key=>t(`permission.${key}.label`)).join(" · ")}</span>
            </div>
            <Button variant="primary" size="lg" icon={<ShieldIcon size={16}/>} onClick={()=>onOpenSettings("permissions")}>
              {t("searching.openSettings")}
            </Button>
          </> : <>
            <Shortcut snapshot={snapshot}/>
            <Button variant="primary" size="lg" icon={<PlayIcon size={16}/>} onClick={()=>void actions.startRemote()}>
              {t("ready.start")}
            </Button>
          </>}
        </footer>
    </Desk>
  );
}
