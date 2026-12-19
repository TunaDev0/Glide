# Compilare Glide per Windows

Questa guida produce `Glide.exe` e l'installer per Windows.
Serve circa 15 minuti, solo la prima volta.

## 1. Cosa serve

- Windows 10 o 11 a 64 bit.
- **Microsoft Edge WebView2 Runtime**: quasi sempre già presente. Se manca, scaricalo da
  https://developer.microsoft.com/microsoft-edge/webview2/ (sezione "Evergreen Bootstrapper").
- **Node.js LTS** (versione 20 o successiva): https://nodejs.org/
- **Rust** tramite rustup: https://rustup.rs/ — durante l'installazione accetta la toolchain
  `stable-x86_64-pc-windows-msvc`.
- **Visual Studio Build Tools** con il carico "Sviluppo di applicazioni desktop con C++"
  (serve il compilatore MSVC, il Windows SDK e il tool `rc.exe` delle risorse Windows):
  https://visualstudio.microsoft.com/it/downloads/#build-tools-for-visual-studio-2022

Dopo l'installazione apri **una nuova finestra** di PowerShell, così `cargo` e `npm` sono nel PATH.

## 2. Copia i sorgenti

Prendi `Glide-Windows-src.zip` e decomprimilo dove preferisci,
ad esempio in `C:\glide-app`. La cartella deve contenere `package.json`, `Cargo.toml`, `src`, `src-tauri` e `crates`.

Con i prerequisiti installati, fai doppio clic su `Build-Windows.cmd` e apri il setup nella cartella che compare. In alternativa esegui manualmente i due passaggi seguenti.

## 3. Installa le dipendenze JavaScript

```powershell
cd C:\glide-app
npm install
```

## 4. Compila l'app

```powershell
npm run tauri -- build --bundles nsis
```

Al termine trovi (dalla radice `C:\glide-app`):

- l'eseguibile: `target\release\glide.exe`
- l'installer: `target\release\bundle\nsis\Glide_1.5.3_x64-setup.exe`

Puoi installare dall'installer (consigliato) oppure copiare `glide.exe` e avviarlo direttamente.

## 5. Primo avvio

1. Avvia Glide: compare la finestra e l'icona nella tray.
2. Se il firewall di Windows chiede l'accesso alla rete, consenti su **reti private** (serve per
   trovare gli altri computer e per il traffico TLS locale).
3. Su Windows **non servono autorizzazioni di privacy** come su macOS: la schermata
   "Autorizzazioni" non apparirà.
4. Apri Glide su entrambi i computer, scegli **Associa** e conferma lo stesso codice a 6 cifre. Usa **Aggiungi computer** per ogni altro abbinamento. Glide non impone un numero massimo di associazioni.
5. Trascina le tessere per disporre i computer. Tieni premuto Alt per evitare l’aggancio, oppure usa Maiusc e le frecce per piccole regolazioni. **Ripristina** recupera la disposizione predefinita.
6. Il cursore conserva la stessa percentuale lungo il bordo in entrambe le direzioni. Quando più computer condividono un lato, Glide divide il bordo in sezioni uguali, ordinate secondo la disposizione. Attraversare la sezione al 75% del bordo porta al 75% del bordo del computer scelto.

## 6. Monitor multipli

Ogni schermo collegato compare nella disposizione con le sue **dimensioni reali**, così vedi
subito anche il secondo monitor del PC. Il puntatore attraversa tutti i monitor di ogni computer:

- i bordi **interni** tra due schermi dello stesso PC restano liberi: ci passi sopra come sempre;
- il passaggio all'altro computer avviene solo sul **bordo esterno** del desktop, dalla parte in cui
  si trova l'altro computer nella disposizione;
- per tornare indietro attraversa il bordo da cui sei entrato, **da qualsiasi monitor** del PC controllato.

## 7. Note sul funzionamento Mac ↔ Windows

- **Tasti**: il layout fisico resta invariato: `Cmd` su Mac equivale al tasto `Win` su Windows
  (quindi apre il menu Start), `Control` equivale a `Ctrl`, `Alt` equivale a `Opzione` e `Shift` a `Shift`.
  Quindi per Copia/Incolla su Windows usa `Ctrl+C` / `Ctrl+V`; su Mac continui a usare `Cmd+C` / `Cmd+V`.
- **Gesture**: su Windows le gesture di sistema arrivano come scorciatoie equivalenti:
  desktop virtuali con `Win+Ctrl+Freccia`, visualizzazione attività con `Win+Tab`, desktop con `Win+D`,
  indietro/avanti con `Alt+Freccia`, zoom con `Ctrl +` / `Ctrl -`.
- **Arresto di emergenza**: `Ctrl+Opzione+Esc` sul Mac, `Ctrl+Alt+Esc` su Windows.

## 8. Se qualcosa non va

- `cargo: linker link.exe not found` → manca Visual Studio Build Tools con il carico C++.
- `failed to run custom build command for glide` o `RC.EXE` / Windows Resource → manca il Windows SDK.
  Apri Visual Studio Installer, Build Tools, Modifica, scheda "Singoli componenti", installa
  "Windows 11 SDK" (o "Windows 10 SDK") e riapri PowerShell.
- La finestra non si apre → manca WebView2 Runtime.
- I computer non si vedono → controlla che tutti siano sulla stessa rete Wi-Fi e che il firewall
  consenta a Glide il traffico privato in entrata e in uscita.
- Per ricominciare da zero, elimina la cartella dati: `%APPDATA%\com.Glide\Glide`.
