/* Lightweight Italian/English localization. No dependencies, IT is the fallback. */

import { Fragment, createContext, useContext, useEffect, useMemo, type ReactNode } from "react";
import type { Notice } from "./types";

export type Lang = "it" | "en";
export type LanguagePref = "system" | "it" | "en";

const it = {
  // Window + phases
  "app.preview": "Anteprima",
  "app.openSettings": "Apri impostazioni",
  "app.closeSettings": "Chiudi impostazioni",
  "app.transportBanner": "Il servizio locale di Glide non risponde. Riprova tra qualche istante.",
  "app.dismissMessage": "Chiudi messaggio",
  "phase.loading": "Avvio",
  "phase.searching": "Ricerca",
  "phase.pairing": "Associazione",
  "phase.permissions": "Autorizzazioni",
  "phase.ready": "Connesso",
  "phase.remote": "Controllo attivo",
  "phase.paused": "In pausa",
  "phase.reconnecting": "Riconnessione",
  "phase.error": "Problema",

  // Devices
  "device.thisMac": "Questo Mac",
  "device.thisPc": "Questo PC",
  "device.otherMac": "Altro Mac",
  "device.otherPc": "Altro PC",

  // Loading
  "loading.title": "Avvio di Glide…",
  "loading.lede": "Preparo la ricerca dei computer nelle vicinanze.",

  // Searching
  "searching.back": "Indietro",
  "searching.title": "Trova gli altri computer",
  "searching.lede":
    "Apri Glide sugli altri computer connessi alla stessa rete.",
  "searching.permBannerTitle": "Autorizzazioni da completare su questo computer",
  "searching.permBannerBody":
    "Mancano {0} di 3 autorizzazioni: senza, il controllo remoto non potrà partire.",
  "searching.openSettings": "Apri Impostazioni",
  "searching.pairedAria": "Computer associati",
  "searching.yourComputers": "I tuoi computer",
  "searching.connected": "Connesso",
  "searching.nearby": "Nelle vicinanze",
  "searching.unreachable": "Non raggiungibile",
  "searching.active": "Attivo",
  "searching.connect": "Connetti",
  "searching.waiting": "In attesa…",
  "searching.discoveredAria": "Computer trovati in rete",
  "searching.others": "Altri computer",
  "searching.available": "Computer disponibili",
  "searching.scanning": "Ricerca in corso…",
  "searching.paused": "Ricerca in pausa",
  "searching.emptyOthersTitle": "Nessun altro computer da associare",
  "searching.emptyTitle": "Nessun computer trovato, per ora",
  "searching.emptyText":
    "Se il computer non appare, verifica che Glide possa accedere alla rete locale.",
  "searching.pair": "Associa",
  "searching.footVisible": "Visibile come {0} · Computer associati · {1}",
  "searching.secure": "Solo rete locale",
  "searching.stopSearch": "Interrompi ricerca",
  "searching.restartSearch": "Riavvia ricerca",

  // Pairing
  "pairing.title": "Conferma l'associazione",
  "pairing.lede":
    "Stai collegando questo computer con {0}. Verifica che il codice qui sotto sia identico sull'altro schermo, poi conferma su entrambi i computer.",
  "pairing.codeLabel": "Codice di verifica",
  "pairing.codeAria": "Codice di verifica: {0}",
  "pairing.expired": "Codice scaduto",
  "pairing.expiresIn": "Scade tra {0}",
  "pairing.confirmed": "Confermato",
  "pairing.toConfirm": "Da confermare",
  "pairing.waitingConfirm": "In attesa di conferma",
  "pairing.confirm": "Conferma associazione",
  "pairing.reject": "Rifiuta",
  "pairing.inProgress": "Associazione in corso…",
  "pairing.waitingPeer": "In attesa che {0} confermi…",
  "pairing.cancel": "Annulla associazione",
  "pairing.foot":
    "Connessione cifrata con TLS 1.3 · il codice deriva da questa sessione e non viene mai inviato in rete.",

  // Permissions
  "permissions.titleStart": "Manca poco per iniziare",
  "permissions.title": "Consenti a Glide di controllare questo computer",
  "permissions.lede":
    "Il sistema protegge mouse e tastiera. Concedi le tre autorizzazioni qui sotto: servono a Glide per leggere i tuoi comandi e inviarli all'altro computer. Potrai revocarle quando vuoi dalle Impostazioni di Sistema.",
  "permissions.progressAria": "{0} autorizzazioni su 3 concesse",
  "permissions.progressLabel": "{0} di 3 concesse",
  "permissions.note":
    "Dopo aver attivato un'autorizzazione, torna in Glide: lo stato si aggiorna da solo e il controllo parte appena tutte e tre sono concesse. Se il sistema non rileva subito una modifica, riavvia Glide.",
  "permissions.retry": "Riprova ora",
  "permissions.restart": "Riavvia Glide",
  "permissions.cancel": "Annulla",
  "permissionChecklist.granted": "Concesso",
  "permissionChecklist.open": "Apri",
  "permission.accessibility.label": "Accessibilità",
  "permission.accessibility.description":
    "Permette a Glide di controllare il mouse e la tastiera di questo computer quando lo usi dall'altro.",
  "permission.accessibility.systemName": "Privacy e sicurezza › Accessibilità",
  "permission.inputMonitoring.label": "Monitoraggio input",
  "permission.inputMonitoring.description":
    "Permette di leggere mouse e tastiera per inoltrare i comandi all'altro computer quando il cursore attraversa il bordo.",
  "permission.inputMonitoring.systemName": "Privacy e sicurezza › Monitoraggio input",
  "permission.postEvents.label": "Invio eventi",
  "permission.postEvents.description":
    "Permette di simulare mouse e tastiera quando stai controllando questo computer dall'altro.",
  "permission.postEvents.systemName": "Privacy e sicurezza › Accessibilità",

  // Ready
  "ready.title": "Disposizione schermi",
  "ready.lede":
    "Posiziona i computer come sono sulla tua scrivania, poi attraversa il bordo dello schermo per passare da uno all'altro. Mouse, tastiera e appunti li seguiranno.",
  "ready.localPermTitle": "Autorizzazioni mancanti su questo computer",
  "ready.localPermBody": "Completa la configurazione per poter controllare gli altri computer.",
  "ready.complete": "Completa",
  "ready.peersPermTitle": "Autorizzazioni mancanti su {0}",
  "ready.peersPermBody": "Apri Glide su quel computer e completa la configurazione.",
  "ready.start": "Inizia controllo remoto",
  "ready.disconnect": "Disconnetti",
  "ready.reset": "Ripristina",
  "ready.resetTitle": "Ripristina la disposizione predefinita",
  "ready.add": "Aggiungi computer",
  "ready.controlTitle": "Consenti a {0} di controllare questo computer",
  "ready.controlBody": "Consenti il controllo solo se riconosci questo computer.",
  "ready.controlAllow": "Consenti controllo",
  "ready.emergencyBefore": "Per interrompere il controllo in qualsiasi momento:",
  "key.option": "Opzione",

  // Remote
  "remote.pausedTitle": "Sessione in pausa",
  "remote.controlling": "Stai controllando {0}",
  "remote.active": "Controllo attivo",
  "remote.controlled": "{0} sta controllando questo computer",
  "remote.pausedLede":
    "Mouse e tastiera sono tornati locali. La sessione resta aperta: riprendi quando vuoi.",
  "remote.controllingLede":
    "Attraversa il bordo dello schermo verso un altro computer per portare lì mouse e tastiera. Rientra dallo stesso lato per tornare qui.",
  "remote.controlledLede":
    "Glide sta inoltrando mouse e tastiera dall'altro computer. Per riprendere il controllo muovi il mouse o premi un tasto: torna subito a te.",
  "remote.input": "Input",
  "remote.inputPaused": "In pausa",
  "remote.inputActive": "Attivo",
  "remote.inputListening": "In ascolto",
  "remote.clipboard": "Appunti",
  "remote.clipboardSynced": "Sincronizzati",
  "remote.clipboardOff": "Disattivati",
  "remote.duration": "Durata",
  "remote.resume": "Riprendi sessione",
  "remote.pause": "Pausa",
  "remote.end": "Termina sessione",
  "remote.emergencyBefore": "Arresto di emergenza:",
  "remote.emergencyAfter": "riporta subito il controllo su questo computer.",

  // Reconnecting
  "reconnect.title": "Riconnessione in corso…",
  "reconnect.lede":
    "La connessione con {0} è caduta. Glide sta tentando di ristabilirla automaticamente, senza bisogno di fare nulla.",
  "reconnect.remoteFallback": "il computer remoto",
  "reconnect.attempt": "Tentativo {0} di {1}",
  "reconnect.next": "Prossimo tentativo tra {0}",
  "reconnect.trying": "Tentativo in corso…",
  "reconnect.retry": "Riprova ora",
  "reconnect.end": "Termina",

  // Error
  "error.title": "Collegamento non riuscito",
  "error.code": "Codice",
  "error.device": "Dispositivo",
  "error.tipWifi": "Verifica che entrambi i computer siano sulla stessa rete Wi-Fi.",
  "error.tipOpen": "Controlla che Glide sia aperto sull'altro computer.",
  "error.tipRetry": "Se hai cambiato rete, riprova tra qualche secondo.",
  "error.retry": "Riprova",
  "error.backToSearch": "Torna alla ricerca",
  "error.CONNECTION_FAILED":
    "Non è stato possibile ristabilire il collegamento con l'altro computer.",

  // Settings
  "settings.aria": "Impostazioni",
  "settings.back": "Torna indietro",
  "settings.title": "Impostazioni",
  "settings.done": "Fatto",
  "settings.nameLabel": "Nome visibile agli altri computer",
  "settings.save": "Salva",
  "settings.nameRequired": "Inserisci un nome per il dispositivo.",
  "settings.nameTooLong": "Il nome può contenere al massimo 40 caratteri.",
  "settings.model": "Modello",
  "settings.screen": "Schermo",
  "settings.identifier": "Identificativo",
  "settings.copyId": "Copia identificativo",
  "settings.copied": "Copiato",
  "settings.pairedComputers": "Computer associati",
  "settings.forgetConfirmAria": "Conferma rimozione di {0}",
  "settings.forgetConfirmText":
    "Dimenticare {0}? Per usarlo di nuovo dovrai ripetere l'associazione con codice.",
  "settings.forgetYes": "Sì, dimentica",
  "settings.cancel": "Annulla",
  "settings.forget": "Dimentica dispositivo",
  "settings.noPeers":
    "Nessun computer associato. Avvia un'associazione dalla schermata principale.",
  "settings.permissions": "Autorizzazioni",
  "settings.allGranted": "Tutte concesse",
  "settings.missingCount": "{0} da concedere",
  "settings.recheck": "Ricontrolla",
  "settings.restart": "Riavvia Glide",
  "settings.permHint": "Dopo ogni modifica, il sistema può richiedere di riavviare Glide.",
  "settings.preferences": "Preferenze",
  "settings.clipboard": "Sincronizza appunti",
  "settings.clipboardDesc": "Condividi il testo copiato tra i computer.",
  "settings.gestures": "Gesture trackpad",
  "settings.gesturesDesc":
    "Scroll con inerzia, pizzica per zoomare, Mission Control e Scrivanie sull'altro Mac.",
  "settings.launch": "Avvia all'accesso",
  "settings.launchDesc": "Apri Glide in background quando accedi al computer.",
  "settings.language": "Lingua",
  "settings.languageDesc":
    "Lingua dell'interfaccia. «Sistema» segue quella del computer.",
  "settings.languageSystem": "Sistema",
  "settings.languageIt": "Italiano",
  "settings.languageEn": "English",
  "updates.title": "Aggiornamenti e log",
  "updates.hint": "Tu decidi quando scaricare e riavviare. I pacchetti sono firmati e arrivano da GitHub o dai computer associati.",
  "updates.ready": "Disponibile {0}",
  "updates.pending": "Glide {0} è pronto per il riavvio.",
  "updates.transfer": "Ricezione aggiornamento · {0}%",
  "updates.invalid": "Pacchetto non valido. Controlla i log.",
  "updates.error": "Operazione non riuscita. Riprova.",
  "updates.retry": "Installazione di Glide {0} non riuscita. Riprova quando vuoi.",
  "updates.logs": "Apri log",
  "updates.availableTitle": "Glide {0} è disponibile",
  "updates.availableBody": "Scarica l’aggiornamento. Al termine potrai riavviare e installarlo.",
  "updates.download": "Scarica aggiornamento",
  "updates.downloading": "Scaricamento aggiornamento…",
  "updates.readyTitle": "Aggiornamento scaricato",
  "updates.readyBody": "Glide {0} è pronto. Riavvia Glide per installare l’aggiornamento.",
  "updates.restart": "Riavvia e aggiorna",
  "updates.waiting": "Metti in pausa il controllo e termina la configurazione per riavviare Glide.",
  "updates.verifying": "Download e verifica del pacchetto in corso.",
  "updates.restarting": "Riavvio in corso…",
  "updates.later": "Più tardi",
  "updates.dismiss": "Nascondi aggiornamento",
  "settings.footer": "Glide {0} · solo rete locale, TLS 1.3",
  "settings.quit": "Esci da Glide",

  // Layout canvas
  "canvas.aria": "Disposizione dei computer",
  "canvas.selfSuffix": " (questo computer)",
  "canvas.tileAria": "{0}{1}, posizione {2}, {3}{4}{5}",
  "canvas.tileScreen": ", schermo {0}",
  "canvas.tileHint": ", usa le frecce per spostare",
  "canvas.tileTitle": "Trascina o usa le frecce per spostare",
  "canvas.connected": "Connesso",
  "canvas.offline": "Non connesso",
  "canvas.screenTitle": "Schermo {0}",
  "canvas.monitors": "{0} schermi",
  "canvas.tileMonitors": ", {0} schermi",
  "canvas.monitorPrimary": "principale",
  "canvas.hint":
    "Trascina per allineare · Alt/⌥ per muovere liberamente · Maiusc + frecce per regolare",
  "canvas.hintShort": "Trascina per spostare · frecce per spostare",

  // Toast
  "toast.dismiss": "Chiudi avviso",

  // Browser preview backend
  "demo.openPermissionSettings": "Anteprima: qui si aprirebbero le Impostazioni di Sistema.",
  "demo.restartApp": "Anteprima: l'app verrebbe riavviata.",
  "demo.quit": "Anteprima: l'app verrebbe chiusa.",
  "demo.nameUpdated": "Nome del dispositivo aggiornato.",

  // Format helpers
  "format.roleControlled": "Controllato",
  "format.roleController": "Controllo",
  "format.sideLeft": "sinistro",
  "format.sideRight": "destro",
  "format.dirLeft": "sinistro",
  "format.dirRight": "destro",
  "format.dirUp": "superiore",
  "format.dirDown": "inferiore",

  // Backend notices (localized via key; `message` is the fallback)
  "notice.certMismatch":
    "Il certificato del computer remoto non corrisponde a quello associato.",
  "notice.controlAborted": "Controllo remoto interrotto.",
  "notice.controlInterrupted": "Controllo interrotto.",
  "notice.controlledByOther":
    "Questo computer è controllato dall'altro: muovi il mouse per riprendere il controllo.",
  "notice.controlReturned": "Controllo restituito a questo computer.",
  "notice.forgetSaveFailed": "Impossibile rimuovere il dispositivo.",
  "notice.deviceForgotten": "Dispositivo dimenticato.",
  "notice.deviceGone": "Il dispositivo non è più nelle vicinanze.",
  "notice.deviceUnreachable": "Il dispositivo non è raggiungibile in questo momento.",
  "notice.disconnected": "Disconnesso.",
  "notice.discoveryError": "Scoperta di rete non disponibile: {0}",
  "notice.emergencyStop": "Controllo interrotto (Ctrl + Opzione + Esc).",
  "notice.enterDenied.missingPermissions":
    "Autorizzazioni mancanti su questo computer. Aprilo e completa la configurazione.",
  "notice.layoutReset": "Disposizione ripristinata.",
  "notice.nameRequired": "Inserisci un nome per il dispositivo.",
  "notice.nameTooLong": "Il nome può contenere al massimo 40 caratteri.",
  "notice.noActiveConnection": "Nessuna connessione attiva.",
  "notice.pairingCancelled": "Associazione annullata.",
  "notice.pairingComplete": "Associazione completata con {0}.",
  "notice.pairingExpired": "Il codice di associazione è scaduto. Avvia una nuova associazione.",
  "notice.pairingFailed":
    "Impossibile raggiungere il dispositivo. Verifica che Glide sia aperto sull'altro computer.",
  "notice.pairingInProgress": "Completa prima l'associazione in corso.",
  "notice.pairingSaveFailed": "Impossibile salvare l’associazione.",
  "notice.pairingInterrupted": "Connessione interrotta durante l'associazione.",
  "notice.pairingRejectedByPeer": "L'altro computer ha rifiutato l'associazione.",
  "notice.pairingRejectedByYou": "Hai rifiutato l'associazione.",
  "notice.peerNotResponding": "L'altro computer non ha risposto in tempo. Riprova.",
  "notice.permissionsGranted": "Autorizzazioni concesse.",
  "notice.permissionsStillMissing":
    "Mancano ancora delle autorizzazioni: aprili nelle Impostazioni di Sistema.",
  "notice.reconnected": "Riconnesso a {0}.",
  "notice.sessionDenied.busyDevice":
    "{0}: Questo computer è già controllato da un altro dispositivo.",
  "notice.sessionDenied.busyPeer": "{0}: Un altro computer sta già controllando.",
  "notice.sessionDenied.missingPermissions":
    "{0}: Autorizzazioni mancanti su questo computer. Aprilo e completa la configurazione.",
  "notice.sessionDenied.controlNotAllowed":
    "{0}: Il controllo remoto non è ancora consentito su quel computer.",
  "notice.controlRequest": "{0} chiede di controllare questo computer.",
  "notice.controlSaveFailed": "Impossibile salvare il permesso di controllo.",
  "notice.controlAllowed": "Controllo consentito da {0}.",
  "notice.pairingIdentityMismatch": "Il computer raggiunto non è quello selezionato.",
  "notice.unpairedAttempt": "Tentativo di connessione da {0} non associato.",
};

export type TranslationKey = keyof typeof it;

const en: Record<TranslationKey, string> = {
  "app.preview": "Preview",
  "app.openSettings": "Open settings",
  "app.closeSettings": "Close settings",
  "app.transportBanner": "Glide's local service isn't responding. Try again in a moment.",
  "app.dismissMessage": "Dismiss message",
  "phase.loading": "Starting",
  "phase.searching": "Searching",
  "phase.pairing": "Pairing",
  "phase.permissions": "Permissions",
  "phase.ready": "Connected",
  "phase.remote": "Control active",
  "phase.paused": "Paused",
  "phase.reconnecting": "Reconnecting",
  "phase.error": "Issue",

  "device.thisMac": "This Mac",
  "device.thisPc": "This PC",
  "device.otherMac": "Other Mac",
  "device.otherPc": "Other PC",

  "loading.title": "Starting Glide…",
  "loading.lede": "Looking for nearby computers.",

  "searching.back": "Back",
  "searching.title": "Find the other computers",
  "searching.lede":
    "Open Glide on the other computers on this network.",
  "searching.permBannerTitle": "Permissions to complete on this computer",
  "searching.permBannerBody":
    "{0} of 3 permissions missing: remote control can't start without them.",
  "searching.openSettings": "Open Settings",
  "searching.pairedAria": "Paired computers",
  "searching.yourComputers": "Your computers",
  "searching.connected": "Connected",
  "searching.nearby": "Nearby",
  "searching.unreachable": "Unreachable",
  "searching.active": "Active",
  "searching.connect": "Connect",
  "searching.waiting": "Waiting…",
  "searching.discoveredAria": "Computers found on the network",
  "searching.others": "Other computers",
  "searching.available": "Available computers",
  "searching.scanning": "Searching…",
  "searching.paused": "Search paused",
  "searching.emptyOthersTitle": "No other computers to pair",
  "searching.emptyTitle": "No computers found yet",
  "searching.emptyText":
    "If the computer doesn’t appear, check that Glide has access to the local network.",
  "searching.pair": "Pair",
  "searching.footVisible": "Visible as {0} · Paired computers · {1}",
  "searching.secure": "Local network only",
  "searching.stopSearch": "Stop searching",
  "searching.restartSearch": "Restart search",

  "pairing.title": "Confirm pairing",
  "pairing.lede":
    "You're connecting this computer with {0}. Check that the code below matches the one on the other screen, then confirm on both computers.",
  "pairing.codeLabel": "Verification code",
  "pairing.codeAria": "Verification code: {0}",
  "pairing.expired": "Code expired",
  "pairing.expiresIn": "Expires in {0}",
  "pairing.confirmed": "Confirmed",
  "pairing.toConfirm": "To confirm",
  "pairing.waitingConfirm": "Waiting for confirmation",
  "pairing.confirm": "Confirm pairing",
  "pairing.reject": "Decline",
  "pairing.inProgress": "Pairing…",
  "pairing.waitingPeer": "Waiting for {0} to confirm…",
  "pairing.cancel": "Cancel pairing",
  "pairing.foot":
    "Connection encrypted with TLS 1.3 · the code derives from this session and is never sent over the network.",

  "permissions.titleStart": "Almost ready to start",
  "permissions.title": "Allow Glide to control this computer",
  "permissions.lede":
    "The system protects mouse and keyboard. Grant the three permissions below: Glide needs them to read your input and send it to the other computer. You can revoke them anytime in System Settings.",
  "permissions.progressAria": "{0} of 3 permissions granted",
  "permissions.progressLabel": "{0} of 3 granted",
  "permissions.note":
    "After enabling a permission, come back to Glide: the status updates on its own and control starts as soon as all three are granted. If the system doesn't pick up a change right away, restart Glide.",
  "permissions.retry": "Try again now",
  "permissions.restart": "Restart Glide",
  "permissions.cancel": "Cancel",
  "permissionChecklist.granted": "Granted",
  "permissionChecklist.open": "Open",
  "permission.accessibility.label": "Accessibility",
  "permission.accessibility.description":
    "Lets Glide control this computer's mouse and keyboard when you use it from the other computer.",
  "permission.accessibility.systemName": "Privacy & Security › Accessibility",
  "permission.inputMonitoring.label": "Input Monitoring",
  "permission.inputMonitoring.description":
    "Lets Glide read mouse and keyboard input to forward commands to the other computer when the pointer crosses the edge.",
  "permission.inputMonitoring.systemName": "Privacy & Security › Input Monitoring",
  "permission.postEvents.label": "Post Events",
  "permission.postEvents.description":
    "Lets Glide simulate mouse and keyboard input when you're controlling this computer from the other one.",
  "permission.postEvents.systemName": "Privacy & Security › Accessibility",

  "ready.title": "Screen layout",
  "ready.lede":
    "Arrange the computers the way they sit on your desk, then cross the screen edge to move from one to another. Mouse, keyboard and clipboard follow along.",
  "ready.localPermTitle": "Missing permissions on this computer",
  "ready.localPermBody": "Finish setup to be able to control the other computers.",
  "ready.complete": "Complete",
  "ready.peersPermTitle": "Missing permissions on {0}",
  "ready.peersPermBody": "Open Glide on that computer and finish setup.",
  "ready.start": "Start remote control",
  "ready.disconnect": "Disconnect",
  "ready.reset": "Reset layout",
  "ready.resetTitle": "Restore the default layout",
  "ready.add": "Add computer",
  "ready.controlTitle": "Allow {0} to control this computer",
  "ready.controlBody": "Allow control only if you recognize this computer.",
  "ready.controlAllow": "Allow control",
  "ready.emergencyBefore": "To stop control at any time:",
  "key.option": "Option",

  "remote.pausedTitle": "Session paused",
  "remote.controlling": "You're controlling {0}",
  "remote.active": "Control active",
  "remote.controlled": "{0} is controlling this computer",
  "remote.pausedLede":
    "Mouse and keyboard are local again. The session stays open: resume whenever you like.",
  "remote.controllingLede":
    "Cross the screen edge toward another computer to carry mouse and keyboard there. Come back from the same side to return here.",
  "remote.controlledLede":
    "Glide is forwarding mouse and keyboard input from the other computer. To take back control, move the mouse or press a key: it returns to you immediately.",
  "remote.input": "Input",
  "remote.inputPaused": "Paused",
  "remote.inputActive": "Active",
  "remote.inputListening": "Listening",
  "remote.clipboard": "Clipboard",
  "remote.clipboardSynced": "Synced",
  "remote.clipboardOff": "Off",
  "remote.duration": "Duration",
  "remote.resume": "Resume session",
  "remote.pause": "Pause",
  "remote.end": "End session",
  "remote.emergencyBefore": "Emergency stop:",
  "remote.emergencyAfter": "immediately returns control to this computer.",

  "reconnect.title": "Reconnecting…",
  "reconnect.lede":
    "The connection with {0} dropped. Glide is trying to restore it automatically, no action needed.",
  "reconnect.remoteFallback": "the remote computer",
  "reconnect.attempt": "Attempt {0} of {1}",
  "reconnect.next": "Next attempt in {0}",
  "reconnect.trying": "Attempting now…",
  "reconnect.retry": "Try again now",
  "reconnect.end": "End",

  "error.title": "Connection failed",
  "error.code": "Code",
  "error.device": "Device",
  "error.tipWifi": "Make sure both computers are on the same Wi-Fi network.",
  "error.tipOpen": "Check that Glide is open on the other computer.",
  "error.tipRetry": "If you changed networks, try again in a few seconds.",
  "error.retry": "Try again",
  "error.backToSearch": "Back to search",
  "error.CONNECTION_FAILED":
    "Couldn't re-establish the connection with the other computer.",

  "settings.aria": "Settings",
  "settings.back": "Go back",
  "settings.title": "Settings",
  "settings.done": "Done",
  "settings.nameLabel": "Name visible to other computers",
  "settings.save": "Save",
  "settings.nameRequired": "Enter a name for the device.",
  "settings.nameTooLong": "The name can be at most 40 characters.",
  "settings.model": "Model",
  "settings.screen": "Display",
  "settings.identifier": "Identifier",
  "settings.copyId": "Copy identifier",
  "settings.copied": "Copied",
  "settings.pairedComputers": "Paired computers",
  "settings.forgetConfirmAria": "Confirm removing {0}",
  "settings.forgetConfirmText":
    "Forget {0}? To use it again you'll need to pair it with a code.",
  "settings.forgetYes": "Yes, forget",
  "settings.cancel": "Cancel",
  "settings.forget": "Forget device",
  "settings.noPeers": "No paired computers. Start pairing from the main screen.",
  "settings.permissions": "Permissions",
  "settings.allGranted": "All granted",
  "settings.missingCount": "{0} to grant",
  "settings.recheck": "Check again",
  "settings.restart": "Restart Glide",
  "settings.permHint": "After each change, the system may ask you to restart Glide.",
  "settings.preferences": "Preferences",
  "settings.clipboard": "Sync clipboard",
  "settings.clipboardDesc": "Share copied text between the computers.",
  "settings.gestures": "Trackpad gestures",
  "settings.gesturesDesc":
    "Inertial scroll, pinch to zoom, Mission Control and Spaces on the other Mac.",
  "settings.launch": "Launch at login",
  "settings.launchDesc": "Open Glide in the background when you log in.",
  "settings.language": "Language",
  "settings.languageDesc": "Interface language. “System” follows the computer's language.",
  "settings.languageSystem": "System",
  "settings.languageIt": "Italiano",
  "settings.languageEn": "English",
  "updates.title": "Updates and logs",
  "updates.hint": "You choose when to download and restart. Packages are signed and arrive from GitHub or paired computers.",
  "updates.ready": "{0} available",
  "updates.pending": "Glide {0} is ready to restart.",
  "updates.transfer": "Receiving update · {0}%",
  "updates.invalid": "Invalid package. Check the logs.",
  "updates.error": "The operation failed. Try again.",
  "updates.retry": "Glide {0} could not be installed. Try again when you are ready.",
  "updates.logs": "Open logs",
  "updates.availableTitle": "Glide {0} is available",
  "updates.availableBody": "Download the update. When it finishes, you can restart and install it.",
  "updates.download": "Download update",
  "updates.downloading": "Downloading update…",
  "updates.readyTitle": "Update downloaded",
  "updates.readyBody": "Glide {0} is ready. Restart Glide to install the update.",
  "updates.restart": "Restart and update",
  "updates.waiting": "Pause remote control and finish setup to restart Glide.",
  "updates.verifying": "Downloading and verifying the package.",
  "updates.restarting": "Restarting…",
  "updates.later": "Later",
  "updates.dismiss": "Dismiss update",
  "settings.footer": "Glide {0} · local network only, TLS 1.3",
  "settings.quit": "Quit Glide",

  "canvas.aria": "Computer layout",
  "canvas.selfSuffix": " (this computer)",
  "canvas.tileAria": "{0}{1}, position {2}, {3}{4}{5}",
  "canvas.tileScreen": ", screen {0}",
  "canvas.tileHint": ", use the arrow keys to move",
  "canvas.tileTitle": "Drag or use the arrow keys to move",
  "canvas.connected": "Connected",
  "canvas.offline": "Not connected",
  "canvas.screenTitle": "Screen {0}",
  "canvas.monitors": "{0} screens",
  "canvas.tileMonitors": ", {0} screens",
  "canvas.monitorPrimary": "primary",
  "canvas.hint":
    "Drag to align · Alt/⌥ to move freely · Shift + arrows to fine-tune",
  "canvas.hintShort": "Drag to move · arrow keys to move",

  "toast.dismiss": "Dismiss notice",

  "demo.openPermissionSettings": "Preview: this would open System Settings.",
  "demo.restartApp": "Preview: the app would restart.",
  "demo.quit": "Preview: the app would quit.",
  "demo.nameUpdated": "Device name updated.",

  "format.roleControlled": "Controlled",
  "format.roleController": "Controlling",
  "format.sideLeft": "left",
  "format.sideRight": "right",
  "format.dirLeft": "left",
  "format.dirRight": "right",
  "format.dirUp": "upper",
  "format.dirDown": "lower",

  "notice.certMismatch": "The remote computer's certificate doesn't match the paired one.",
  "notice.controlAborted": "Remote control stopped.",
  "notice.controlInterrupted": "Control interrupted.",
  "notice.controlledByOther":
    "This computer is being controlled by the other one: move the mouse to take back control.",
  "notice.controlReturned": "Control returned to this computer.",
  "notice.forgetSaveFailed": "Could not forget the device.",
  "notice.deviceForgotten": "Device forgotten.",
  "notice.deviceGone": "The device is no longer nearby.",
  "notice.deviceUnreachable": "The device can't be reached right now.",
  "notice.disconnected": "Disconnected.",
  "notice.discoveryError": "Network discovery unavailable: {0}",
  "notice.emergencyStop": "Control stopped (Ctrl + Option + Esc).",
  "notice.enterDenied.missingPermissions":
    "Missing permissions on this computer. Open Glide and finish setup.",
  "notice.layoutReset": "Layout restored.",
  "notice.nameRequired": "Enter a name for the device.",
  "notice.nameTooLong": "The name can be at most 40 characters.",
  "notice.noActiveConnection": "No active connection.",
  "notice.pairingCancelled": "Pairing cancelled.",
  "notice.pairingComplete": "Pairing completed with {0}.",
  "notice.pairingExpired": "The pairing code expired. Start a new pairing.",
  "notice.pairingFailed":
    "Couldn't reach the device. Check that Glide is open on the other computer.",
  "notice.pairingInProgress": "Finish the current pairing first.",
  "notice.pairingSaveFailed": "Could not save the pairing.",
  "notice.pairingInterrupted": "Connection interrupted during pairing.",
  "notice.pairingRejectedByPeer": "The other computer declined pairing.",
  "notice.pairingRejectedByYou": "You declined pairing.",
  "notice.peerNotResponding": "The other computer didn't respond in time. Try again.",
  "notice.permissionsGranted": "Permissions granted.",
  "notice.permissionsStillMissing":
    "Some permissions are still missing: open them in System Settings.",
  "notice.reconnected": "Reconnected to {0}.",
  "notice.sessionDenied.busyDevice":
    "{0}: This computer is already being controlled by another device.",
  "notice.sessionDenied.busyPeer": "{0}: Another computer is already in control.",
  "notice.sessionDenied.missingPermissions":
    "{0}: Missing permissions on this computer. Open Glide and finish setup.",
  "notice.sessionDenied.controlNotAllowed":
    "{0}: Remote control is not allowed on that computer yet.",
  "notice.controlRequest": "{0} is asking to control this computer.",
  "notice.controlSaveFailed": "Could not save control permission.",
  "notice.controlAllowed": "Control allowed from {0}.",
  "notice.pairingIdentityMismatch": "The computer that answered is not the one you selected.",
  "notice.unpairedAttempt": "Connection attempt from unpaired {0}.",
};

const DICTIONARIES: Record<Lang, Record<string, string>> = { it, en };

export function resolveLanguage(
  preference: string | null | undefined,
  navigatorLanguage?: string,
): Lang {
  if (preference === "it" || preference === "en") return preference;
  const system = (
    navigatorLanguage ??
    (typeof navigator !== "undefined" ? navigator.language : "it")
  ).toLowerCase();
  if (system.startsWith("en")) return "en";
  return "it";
}

export function hasTranslation(key: string): boolean {
  return Object.prototype.hasOwnProperty.call(it, key);
}

export function translate(
  lang: Lang,
  key: string,
  params: (string | number)[] = [],
): string {
  const template = DICTIONARIES[lang][key] ?? it[key as TranslationKey] ?? key;
  return interpolate(template, params);
}

export function interpolate(template: string, params: (string | number)[] = []): string {
  if (params.length === 0) return template;
  return template.replace(/\{(\d+)\}/g, (match, index: string) => {
    const value = params[Number(index)];
    return value === undefined ? match : String(value);
  });
}

/** Builds a JSX fragment from a template with `{0}`, `{1}`, … placeholders. */
export function rich(template: string, values: ReactNode[]): ReactNode {
  const parts = template.split(/(\{\d+\})/g);
  return parts.map((part, index) => {
    const match = /^\{(\d+)\}$/.exec(part);
    if (match) {
      const value = values[Number(match[1])];
      return <Fragment key={index}>{value}</Fragment>;
    }
    return part;
  });
}

/** Localizes a backend notice when its key is known, else keeps its text. */
export function noticeText(notice: Notice, lang: Lang): string {
  if (notice.key && hasTranslation(notice.key)) {
    return translate(lang, notice.key, notice.params ?? []);
  }
  return notice.message;
}

/** Localizes a known error message by code, falling back to the backend text. */
export function errorText(message: string, code: string, lang: Lang): string {
  if (code === "CONNECTION_FAILED") {
    return translate(lang, "error.CONNECTION_FAILED");
  }
  return message;
}

export interface I18nValue {
  lang: Lang;
  t: (key: string, params?: (string | number)[]) => string;
}

const defaultValue: I18nValue = {
  lang: "it",
  t: (key, params) => translate("it", key, params),
};

const I18nContext = createContext<I18nValue>(defaultValue);

export function I18nProvider({
  pref,
  children,
}: {
  pref: string | null | undefined;
  children: ReactNode;
}) {
  const lang = resolveLanguage(pref);
  useEffect(() => {
    if (typeof document !== "undefined") {
      document.documentElement.lang = lang;
    }
  }, [lang]);
  const value = useMemo<I18nValue>(
    () => ({ lang, t: (key, params) => translate(lang, key, params) }),
    [lang],
  );
  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n(): I18nValue {
  return useContext(I18nContext);
}
