import { useEffect, useRef, useState } from "react";
import { Button, Toggle } from "../components/ui";
import { PermissionChecklist } from "../components/PermissionChecklist";
import { useI18n } from "../lib/i18n";
import { allPermissionsGranted, PERMISSION_META, type PermissionKey } from "../lib/types";
import type { ViewProps } from "./types";

function Crossing({name}: {name:string}) {
  return <div className="crossing" aria-hidden="true">
    <svg viewBox="0 0 360 200" fill="none">
      <rect x="14" y="46" width="146" height="97" rx="9" fill="#0d0f13" stroke="#8fa8f0" strokeWidth="3"/>
      <rect x="181" y="26" width="168" height="110" rx="9" fill="#0d0f13" stroke="#e39a78" strokeWidth="3"/>
      <path stroke="#3a3f4b" strokeWidth="5" strokeLinecap="round" d="M236 159h58M87 160h0"/>
      <path stroke="#3a3f4b" strokeWidth="3" d="M265 136v23"/>
      <path stroke="url(#trail)" strokeWidth="3" strokeLinecap="round" d="M60 96H196"/>
      <defs><linearGradient id="trail" x1="60" x2="196" gradientUnits="userSpaceOnUse"><stop stopColor="#c9f43f" stopOpacity="0"/><stop offset="1" stopColor="#c9f43f"/></linearGradient></defs>
      <path className="traveler" fill="#c9f43f" stroke="#0d0f13" strokeWidth="2" strokeLinejoin="round" d="M0 0l32-13-12 33-5-11-9 10-5-5 10-10z"/>
    </svg>
    <strong>{name}</strong>
  </div>
}

type Props=Pick<ViewProps,"snapshot"|"actions"> & {finish:(guide:boolean)=>void};
export function Setup({snapshot,actions,finish}:Props){
  const {lang,t}=useI18n();
  const say=(it:string,en:string)=>lang==="it"?it:en;
  const [step,setStep]=useState(0);
  const [draft,setDraft]=useState(snapshot.settings);
  const [busy,setBusy]=useState(false);
  const [error,setError]=useState(false);
  const title=useRef<HTMLHeadingElement>(null);
  const permissions=snapshot.self.permissions;
  const granted=allPermissionsGranted(permissions);
  const name=draft.deviceName.trim();
  const invalid=!name || name.length>40;
  const titles=[say("Come si chiama questo computer?","Name this computer"),say("Come vuoi usare Glide?","How do you use Glide?"),say("Mouse e tastiera","Mouse and keyboard")];
  useEffect(()=>{ title.current?.focus(); },[step]);
  useEffect(()=>{
    if(step!==2)return;
    const refresh=()=>void actions.refreshPermissions().catch(()=>setError(true));
    window.addEventListener("focus",refresh);
    return ()=>window.removeEventListener("focus",refresh);
  },[step,actions]);
  async function run(task:()=>Promise<unknown>){
    setError(false);setBusy(true);
    try{await task()}catch{setError(true)}finally{setBusy(false)}
  }
  function next(){
    if(busy||invalid)return;
    if(step===0){setStep(1);return}
    if(step===2){
      if(granted)finish(true);
      else void run(()=>actions.refreshPermissions());
      return;
    }
    void run(async()=>{
      const {clipboardSync,gesturesEnabled,launchAtLogin,language}=draft;
      const values={deviceName:name,clipboardSync,gesturesEnabled,launchAtLogin,language};
      const patch=Object.fromEntries(
        Object.entries(values).filter(([key,value])=>snapshot.settings[key as keyof typeof values]!==value)
      );
      if(Object.keys(patch).length) await actions.updateSettings(patch);
      setStep(2);
    });
  }
  const open=(key:PermissionKey)=>void run(()=>actions.openPermissionSettings(PERMISSION_META[key].pane));
  return <div className="setup">
    <aside><Crossing name={name}/>
      <h2>{say("Un mouse, più schermi","One mouse, multiple screens")}</h2>
      <p>{say("Sposta il puntatore oltre il bordo per usare mouse e tastiera sull’altro computer.","Move past the edge of your screen to use your mouse and keyboard on the other computer.")}</p>
    </aside>
    <form onSubmit={e=>{e.preventDefault();next()}}>
      <div className="setup-top">
        <span>{say("Configurazione","Setup")} · {step+1}/5</span>
        <Button type="button" variant="ghost" disabled={busy} onClick={()=>finish(false)}>{say("Esci dalla guida","Exit setup")}</Button>
      </div>
      <progress value={step+1} max={5} aria-label={say("Configurazione","Setup")}/>
      <section key={step}>
        <h1 tabIndex={-1} ref={title}>{titles[step]}</h1>
        {step===0 && <>
          <p>{say("Usa un nome che riconoscerai quando apri Glide sull’altro computer.","Choose a name you will recognize in Glide on the other computer.")}</p>
          <label>{t("settings.nameLabel")}
            <input value={draft.deviceName} aria-invalid={invalid} onChange={e=>setDraft({...draft,deviceName:e.target.value})}/>
          </label>
          {invalid&&<span role="alert">{t(name?"settings.nameTooLong":"settings.nameRequired")}</span>}
          <label>{say("Lingua","Language")}
            <select value={draft.language??"system"} onChange={e=>setDraft({...draft,language:e.target.value})}>
              <option value="system">{say("Lingua di sistema","System language")}</option><option value="it">Italiano</option><option value="en">English</option>
            </select>
          </label>
        </>}
        {step===1 && ([["clipboardSync","clipboard"],["gesturesEnabled","gestures"],["launchAtLogin","launch"]] as const).map(([field,key])=>
          <div className="setup-pref" key={field}>
            <div><strong>{t(`settings.${key}`)}</strong><p>{t(`settings.${key}Desc`)}</p></div>
            <Toggle disabled={busy} label={t(`settings.${key}`)} checked={draft[field]} onChange={v=>setDraft({...draft,[field]:v})}/>
          </div>)}
        {step===2 && <>
          <p>{granted?say("I permessi sono attivi. Apri Glide anche sull’altro computer e usa la stessa rete.","Permissions are ready. Open Glide on the other computer on the same network."):say("Abilita Glide nelle impostazioni di macOS, poi torna qui per verificare.","Enable Glide in macOS settings, then return here to verify.")}</p>
          {snapshot.self.platform!=="windows"&&<PermissionChecklist variant="compact" permissions={permissions} onOpen={open} onDragApp={()=>void actions.dragApp().catch(()=>undefined)}/>}
        </>}
        {error&&<p role="alert">{say("Operazione non riuscita. Riprova.","Couldn’t complete this step. Try again.")}</p>}
      </section>
      <footer>
        {step>0&&<Button type="button" variant="ghost" disabled={busy} onClick={()=>{setError(false);setStep(step-1)}}>{t("settings.back")}</Button>}
        <Button type="submit" variant="primary" size="lg" disabled={busy||invalid}>{busy?"…":step===2?(granted?say("Continua","Continue"):say("Verifica permessi","Check permissions")):step===1?say("Salva e continua","Save and continue"):say("Avanti","Next")}</Button>
      </footer>
    </form>
  </div>
}
