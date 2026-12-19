# Aggiornare Glide: GitHub e rete locale

## Canale GitHub Releases

Le build release controllano `https://github.com/TunaDev0/Glide/releases/latest/download/macos.manifest` (o `windows.manifest` su Windows) dopo l’avvio e poi ogni sei ore. Se il manifest firmato indica una versione più recente, Glide mostra un avviso. Solo dopo un clic su **Scarica aggiornamento** scarica il pacchetto `macos.glide` o `windows.glide` dalla release con lo stesso numero di versione. Il download usa solo HTTPS; la firma Ed25519 e l’hash SHA-256 vengono verificati prima della cache e di nuovo prima dell’installazione.

La release deve essere **latest**: non usare il flag GitHub “pre-release”, perché gli URL `/releases/latest/download` non la includono. La parola “beta” va nel titolo e nelle note, non nel flag. Il controllo Internet serve solo agli aggiornamenti: mouse, tastiera, appunti e associazioni continuano a funzionare sulla rete locale senza Internet.

Per creare gli installer dal Mac e pubblicare una nuova versione segui la [guida alle release](RELEASE.md). Le build di prova di GitHub Actions rimangono separate dalle release pubbliche.

## Distribuzione senza Internet

Il canale peer-to-peer resta attivo. Un computer che ha già scaricato e verificato una release la propone ai computer associati; il trasferimento parte solo dopo la conferma sul computer destinatario e usa le stesse connessioni TLS delle altre sessioni. I due canali usano la stessa cache e la stessa firma, quindi non vengono installati duplicati o versioni meno recenti.

## Prima installazione

Installa la versione più recente di Glide su ogni computer. Su Mac estrai Glide.zip, esci da Glide dal menu dell’app e sostituisci Glide.app in Applicazioni. Su Windows estrai lo ZIP dei sorgenti e avvia Build-Windows.cmd con i [prerequisiti Windows](BUILD-WINDOWS.md). Esegui il setup nella cartella che si apre. Conserva la cartella dati con le associazioni esistenti.

## Distribuzione

Dalla 1.3.0 apri la nuova app Mac distribuita in Glide.zip su un solo computer. Glide importa i pacchetti firmati inclusi e li inoltra ai computer associati connessi. Non occorre scegliere cartelle. Ogni sistema installa solo una versione più recente per la propria piattaforma. Per aggiornare Windows serve anche il pacchetto Windows firmato.

Dopo il download e la verifica, Glide mostra **Aggiornamento scaricato**. Puoi scegliere **Più tardi** in entrambe le fasi e riprendere da **Impostazioni → Aggiornamenti e log**. Solo dopo **Riavvia e aggiorna** e cinque secondi di inattività Glide prepara l’aggiornamento e ricontrolla lo stato prima di installarlo. Sul Mac serve una copia scrivibile sullo stesso volume dei dati. Glide conserva la copia precedente e si riavvia. Su Windows Glide avvia il setup silenzioso con riavvio dell’app. Il sistema può richiedere autorizzazioni. Se la preparazione o l’avvio falliscono, Glide mostra un errore e attende un nuovo consenso.

## Pubblicare una versione dal Mac di sviluppo

Usa `scripts/desktop-release.sh --test` per ottenere gli artefatti di prova, `--prepare` per preparare i pacchetti firmati e autenticati sul Mac, oppure `--publish` per creare anche la release pubblica. Prima di pubblicare, incrementa la versione e verifica entrambi gli installer. La procedura completa è in [RELEASE.md](RELEASE.md).

## Log

Apri Impostazioni → Apri log su entrambi i dispositivi. Confronta glide.log ed eventualmente previous.log usando il timestamp Unix in millisecondi. Cerca enter request, enter_request, enter granted, enter_grant, on_takeover, abort, enter timeout e disconnected. Un timeout di ingresso e una chiusura del collegamento sono eventi separati. I file ruotano a circa 1 MiB ciascuno. Condividi solo i log, mai identity.json o state.json.

## Firma macOS e aggiornamenti

Per la distribuzione imposta GLIDE_MAC_SIGN_IDENTITY sull’identità Developer ID Application del portachiavi e mantieni lo stesso team e identificatore nelle release successive. Senza questa variabile lo script crea una build di test ad hoc. macOS può richiedere nuovamente i permessi anche al primo passaggio a Developer ID. La firma del pacchetto di rete rimane separata.

Dalla 1.4.1 è possibile mettere in pausa il controllo per consentire il riavvio. I log del mittente mostrano l’inizio e la fine dell’invio. Sul destinatario cerca transfer_ms e waiting for per distinguere il trasferimento dall’attesa di una sessione libera.
