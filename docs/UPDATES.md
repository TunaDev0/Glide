# Aggiornare Glide: GitHub e rete locale

## Canale GitHub Releases

Le build release controllano `https://github.com/TunaDev0/glide-app/releases/latest/download/macos.manifest` (o `windows.manifest` su Windows) dopo l’avvio e poi ogni sei ore. Se il manifest firmato indica una versione più recente, Glide scarica il pacchetto `macos.glide` o `windows.glide` dalla release con lo stesso numero di versione. Il download usa solo HTTPS; la firma Ed25519 e l’hash SHA-256 vengono verificati prima della cache e di nuovo prima dell’installazione.

La release deve essere **latest**: non usare il flag GitHub “pre-release”, perché gli URL `/releases/latest/download` non la includono. La parola “beta” va nel titolo e nelle note, non nel flag. Il controllo Internet serve solo agli aggiornamenti: mouse, tastiera, appunti e associazioni continuano a funzionare sulla rete locale senza Internet.

Per pubblicare dal Mac di sviluppo:

```sh
scripts/package-mac.sh
scripts/publish-github.sh
```

Lo script verifica ZIP, app, manifest e payload, crea `Glide.dmg` e `SHA256SUMS.txt`, quindi crea o aggiorna la release `v<versione>` su `TunaDev0/glide-app`. Prima committa la versione nei sorgenti: lo script pubblica il tag dalla revisione `HEAD`, così anche “Source code” contiene l’app completa. Per un’altra organizzazione imposta `GLIDE_GITHUB_REPO`. Quando esiste un installer Windows verificato, firma prima `node scripts/release.mjs windows /percorso/Glide_<versione>_x64-setup.exe`; i file `windows.glide` e `windows.manifest` vengono inclusi automaticamente.

## Distribuzione senza Internet

Il canale peer-to-peer resta attivo. Un computer che ha già scaricato e verificato una release la propone ai computer associati; i pacchetti viaggiano nelle stesse connessioni TLS delle altre sessioni. I due canali usano la stessa cache e la stessa firma, quindi non vengono installati duplicati o versioni meno recenti.

## Prima installazione

Una sola volta, installa Glide 1.3.0 su ogni computer. Su Mac estrai Glide.zip, esci da Glide dal menu dell’app e sostituisci Glide.app in Applicazioni. Su Windows estrai lo ZIP dei sorgenti e avvia Build-Windows.cmd con i [prerequisiti Windows](BUILD-WINDOWS.md). Esegui il setup nella cartella che si apre. Conserva la cartella dati con le associazioni esistenti.

## Distribuzione

Dalla 1.3.0 apri la nuova app Mac distribuita in Glide.zip su un solo computer. Glide importa i pacchetti firmati inclusi e li inoltra ai computer associati connessi. Non occorre scegliere cartelle. Ogni sistema installa solo una versione più recente per la propria piattaforma. Per aggiornare Windows serve anche il pacchetto Windows firmato.

Termina le sessioni di controllo e gli abbinamenti. Dopo cinque secondi di inattività Glide prepara l’aggiornamento e ricontrolla lo stato prima di installarlo. Sul Mac serve una copia scrivibile sullo stesso volume dei dati. Glide conserva la copia precedente e si riavvia. Su Windows Glide avvia il setup silenzioso con riavvio dell’app. Il sistema può richiedere autorizzazioni. Se la preparazione o l’avvio falliscono, Glide riprova dopo cinque minuti.

## Pubblicare una versione dal Mac di sviluppo

Incrementa la stessa versione in Cargo.toml, package.json, src-tauri/tauri.conf.json e aggiorna Cargo.lock. Esegui i test e compila con scripts/package-mac.sh. Per Windows compila sulla macchina Windows e riporta il setup x64 di questa versione sul Mac. Firma esclusivamente artefatti verificati della versione indicata in package.json. Il comando usa quella versione come etichetta.

```sh
node scripts/release.mjs windows "/percorso/Glide_1.3.0_x64-setup.exe"
scripts/package-mac.sh
```

Per una release solo Mac esegui il secondo comando. Lo script include anche releases/windows.glide se presente. Distribuisci Glide.zip. Usa lo stesso firmatario per tutte le versioni. Conserva una copia protetta di .glide-signing/release.pem. Non inviare questa chiave o la cartella di lavoro completa. La chiave pubblica src-tauri/src/release.pub deve restare nei sorgenti. La firma di distribuzione Glide è distinta dalla firma di sistema Apple o Microsoft.

## Log

Apri Impostazioni → Apri log su entrambi i dispositivi. Confronta glide.log ed eventualmente previous.log usando il timestamp Unix in millisecondi. Cerca enter request, enter_request, enter granted, enter_grant, on_takeover, abort, enter timeout e disconnected. Un timeout di ingresso e una chiusura del collegamento sono eventi separati. I file ruotano a circa 1 MiB ciascuno. Condividi solo i log, mai identity.json o state.json.

## Firma macOS e aggiornamenti

Per la distribuzione imposta GLIDE_MAC_SIGN_IDENTITY sull’identità Developer ID Application del portachiavi e mantieni lo stesso team e identificatore nelle release successive. Senza questa variabile lo script crea una build di test ad hoc. macOS può richiedere nuovamente i permessi anche al primo passaggio a Developer ID. La firma del pacchetto di rete rimane separata.

Dalla 1.4.1 è possibile mettere in pausa il controllo per consentire il riavvio. I log del mittente mostrano l’inizio e la fine dell’invio. Sul destinatario cerca transfer_ms e waiting for per distinguere il trasferimento dall’attesa di una sessione libera.
