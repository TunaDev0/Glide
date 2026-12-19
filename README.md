<div align="center">
  <img src="src-tauri/icons/icon-256.png" width="76" height="76" alt="">
  <h1>Glide</h1>
  <p><strong>One mouse. One keyboard. Up to three computers.</strong></p>
  <p>Move across a screen edge to switch computers. Your keyboard follows the pointer.<br>
  Share copied text over your local network, even when the internet is down.</p>
  <p>
    <a href="https://github.com/TunaDev0/Glide/releases/latest/download/Glide.dmg"><strong>Download for macOS ↓</strong></a>
    &nbsp; · &nbsp; <a href="https://github.com/TunaDev0/Glide/releases/latest/download/Glide-Setup.exe"><strong>Download for Windows ↓</strong></a>
    &nbsp; · &nbsp; <a href="https://tunadev0.github.io/glide-site/">Try the interactive demo</a>
    &nbsp; · &nbsp; <a href="https://github.com/TunaDev0/Glide/releases/latest">Release notes</a>
  </p>
  <p><a href="https://tunadev0.github.io/glide-site/"><img src="docs/glide-desk.svg" width="100%" alt="A pointer crosses from a laptop to a desktop display and back. Open the interactive Glide demo."></a></p>
  <p><strong>Public beta</strong> · macOS 12+ · Apple Silicon and Intel · Windows 10/11 x64 · <a href="LICENSE">MIT license</a></p>
</div>

Glide is an open-source software KVM for computers you can see from your desk. Each computer keeps its own display. Glide sends input and optional clipboard text directly between paired devices. It needs no account, cloud relay or video stream.

> [!IMPORTANT]
> The Mac beta is **ad-hoc signed and not notarized by Apple**. Review the [release files](https://github.com/TunaDev0/Glide/releases/latest) before installing. The **Windows Public Beta** installer is unsigned and may trigger Microsoft Defender SmartScreen.

[Get started](#get-started) · [Multiple monitors](#multiple-monitors) · [Troubleshooting](#troubleshooting) · [Security](#security-and-updates) · [Build from source](#build-from-source)

## Get started

### 1. Install on each computer

**Windows 10/11 x64** · [Download Glide-Setup.exe](https://github.com/TunaDev0/Glide/releases/latest/download/Glide-Setup.exe) and compare its SHA-256 hash with the [Windows checksum](https://github.com/TunaDev0/Glide/releases/latest/download/Glide-Setup.exe.sha256). Run the setup, open Glide and name your PC. The [desktop workflow](https://github.com/TunaDev0/Glide/actions/workflows/desktop.yml) tests installation and checks the installed x64 binary. Physical Mac-to-PC control still needs testing.

**macOS 12+** · Apple Silicon and Intel

Download the [universal DMG](https://github.com/TunaDev0/Glide/releases/latest/download/Glide.dmg) or [ZIP archive](https://github.com/TunaDev0/Glide/releases/latest/download/Glide.zip). Open the disk image or extract the archive, then drag **Glide** into **Applications** on each Mac.

<details>
<summary>Check the DMG against the published SHA-256 checksum</summary>

Save [SHA256SUMS.txt](https://github.com/TunaDev0/Glide/releases/latest/download/SHA256SUMS.txt) from the same release alongside `Glide.dmg` in Downloads. In Terminal, run

```sh
cd ~/Downloads
grep '  Glide.dmg$' SHA256SUMS.txt | shasum -a 256 -c -
```

Look for `Glide.dmg: OK`. If the check fails, stop and confirm that both files came from the same release. A matching checksum confirms the download matches the published file. Apple notarization is a separate check.

</details>

Open Glide and give each Mac a recognizable name. If macOS displays a warning, review [Apple’s guidance for opening apps safely](https://support.apple.com/en-us/102445). Grant **Accessibility** and **Input Monitoring** on each Mac and allow local network access when prompted.

### 2. Pair and arrange

1. Connect the computers to the same trusted local network. Choose **Add computer** if you have already finished setup.
2. Compare the six-digit codes on both screens. Choose **Confirm pairing** on both computers only if the codes match.
3. In **Screen layout**, drag the computers into the same positions as on your desk. You can also focus a tile and use the arrow keys.
4. Choose **Start remote control**. Open a blank document on the other computer, move across the shared edge, click the document and type a few letters.

### 3. Switch back

Cross back through the edge you entered from. You can also move the receiving computer’s physical mouse to reclaim control.

> [!TIP]
> **Emergency stop** — press <kbd>Ctrl</kbd> + <kbd>Option</kbd> + <kbd>Esc</kbd> on macOS or <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>Esc</kbd> on Windows.

## Multiple monitors

Imagine a MacBook on the left, its external monitor in the middle and a Mac mini with its own display on the right.

| Where the pointer moves | What happens |
| --- | --- |
| MacBook → external monitor | macOS moves the pointer between its own displays. |
| External monitor → Mac mini | Glide hands mouse and keyboard control to the Mac mini. |
| Mac mini → left edge | Control returns to the MacBook. |

Glide uses each display’s relative size and position. Only exposed outer edges switch computers. Pair a third computer and any of the three can take the lead.

[Arrange a virtual desk in your browser](https://tunadev0.github.io/glide-site/#monitors) · [Compare software KVM, hardware KVM and remote desktop](https://tunadev0.github.io/glide-site/software-kvm/)

## Troubleshooting

| Symptom | First thing to check |
| --- | --- |
| The other computer never appears | Check local network access on both machines. Guest Wi-Fi may isolate devices or block UDP discovery. |
| The code expired or the numbers differ | Decline the request, start pairing again and compare both screens. |
| Control stopped working after an update | Recheck Accessibility and Input Monitoring on each Mac. macOS may request permission again. |
| The pointer crosses on the wrong side | Check the arrangement in **Screen layout**. Use **Reset layout** to start over. |
| Typing works but paste does not | Check **Settings → Sync clipboard** on both computers. Glide shares text. Leave it off to keep copied text local. |

Still stuck? [Open an issue](https://github.com/TunaDev0/Glide/issues/new) with the Glide version, OS versions, display arrangement and steps to reproduce. Omit pairing codes, clipboard contents and private keys.

## Security and updates

- **Discovery and pairing.** Glide discovers peers using UDP broadcast on the LAN. Confirming the code pairs their identities. Subsequent sessions use mutually authenticated TLS.
- **Input and clipboard.** Paired computers communicate directly. Pair only devices you trust. Mouse, keyboard and text sharing keep working without internet access.
- **Updates.** A release build can download an update from GitHub over HTTPS or receive it from a paired computer. Both paths verify an Ed25519-signed manifest and the package’s SHA-256 hash before installation. Choose **Download update** to start the transfer. After verification, choose **Restart and update** or **Later**. You can resume either step from **Settings → Updates and logs**. Glide waits for the desk to be idle before restarting.

The [update verification key](src-tauri/src/release.pub) is separate from Apple and Microsoft code signing. See the [update protocol](docs/UPDATES.md) (Italian) and [release tooling](scripts/release.mjs).

## Build from source

Install Node.js 22.12 or later, Rust stable and the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/) for your platform.

```sh
git clone https://github.com/TunaDev0/Glide.git
cd Glide
npm ci
npm run tauri -- dev
```

The last command starts Vite and opens the native desktop app. To work on the interface alone, run `npm run dev` instead and open [localhost:1420](http://127.0.0.1:1420). The browser preview uses simulated devices and cannot control another computer.

| Goal | Command |
| --- | --- |
| Check TypeScript | `npm run typecheck` |
| Run frontend tests | `npm test` |
| Run Rust workspace tests | `cargo test --workspace` |
| Build the macOS app and disk image | `npm run tauri -- build` |

**Building Windows from a Mac?** Run `scripts/desktop-release.sh --test` from the latest main checkout with GitHub CLI authenticated. GitHub Actions builds on native Windows and macOS runners. [Get the installers and review the release checklist](docs/RELEASE.md).

**Compiling locally on Windows 10/11 x64** requires WebView2, MSVC and the Windows SDK. On Windows, run [Build-Windows.cmd](Build-Windows.cmd) or follow the [Windows build guide](docs/BUILD-WINDOWS.md) (Italian). Compile and test native Windows changes on Windows.

<details>
<summary>Repository map</summary>

| Path | Responsibility |
| --- | --- |
| [src](src) | React and TypeScript interface, translations and browser demo |
| [src-tauri/src](src-tauri/src) | Tauri commands, runtime, settings and application state |
| [crates/glide-core](crates/glide-core) | Shared types, display geometry and protocol limits |
| [crates/glide-net](crates/glide-net) | LAN discovery, peer identities and TLS |
| [crates/glide-mac](crates/glide-mac) · [crates/glide-win](crates/glide-win) | Native input and platform integration |
| [scripts](scripts) | Packaging, update signing and release publishing |

</details>

<details>
<summary>Maintainers · Package a universal macOS release</summary>

The release script needs the private key matching the checked-in public key. For a local development build, use the Tauri commands above.

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
scripts/package-mac.sh
```

Set `GLIDE_MAC_SIGN_IDENTITY` to a Developer ID Application identity for distribution signing. Without it, the script signs the app ad hoc. Keep `.glide-signing/release.pem` private and backed up. Never commit signing material, generated releases, device identities or application data.

</details>

## License

Glide is distributed under the [MIT License](LICENSE).
