# Glide

One mouse, keyboard and clipboard across up to three computers on the same local network. Glide is a Rust + Tauri 2 desktop app with a React/TypeScript interface, native macOS and Windows input bridges, real multi-monitor layouts, TLS pairing and signed updates.

**Public beta:** macOS 12+ (Apple Silicon and Intel). The Windows backend is present; the verified Windows installer is still in preparation.

- Website: https://tunadev0.github.io/glide-site/
- Download: https://github.com/TunaDev0/glide-app/releases/latest
- Windows build guide: [docs/BUILD-WINDOWS.md](docs/BUILD-WINDOWS.md)
- Update system: [docs/UPDATES.md](docs/UPDATES.md)

## What it does

- Discovers and pairs computers on the LAN with a six-digit confirmation code.
- Forms a full mesh of up to three computers; each one can control the others.
- Moves pointer, keyboard, clipboard and supported trackpad gestures across screen edges.
- Shows every physical monitor at its real relative size and position.
- Crosses only the outer desktop boundary, leaving boundaries between local monitors free.
- Encrypts peer traffic with TLS and verifies paired identities.
- Checks GitHub Releases and relays signed update packages to paired computers without requiring a cloud control service.

## Install the macOS beta

Download `Glide.dmg` from the [latest release](https://github.com/TunaDev0/glide-app/releases/latest), open it and drag Glide to Applications. The beta is ad-hoc signed and is not notarized by Apple. Right-click Glide and choose Open; if macOS still blocks it, run:

```sh
xattr -dr com.apple.quarantine /Applications/Glide.app
```

Grant **Accessibility** and **Input Monitoring**, then allow local-network access. macOS may request these permissions again after an update.

## Build locally

Requirements: Node.js 22+, Rust stable, and the Tauri 2 prerequisites for your platform.

```sh
npm install
npm run dev
npm run tauri -- build
```

For the universal macOS release used by the project:

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
scripts/package-mac.sh
```

Set `GLIDE_MAC_SIGN_IDENTITY` to a Developer ID Application identity for a production-signed build. Without it, the script makes an ad-hoc test build.

## Test

```sh
npm test
npx tsc --noEmit
cargo test --workspace
```

Windows native code must also be compiled and checked on Windows; see [docs/BUILD-WINDOWS.md](docs/BUILD-WINDOWS.md).

## Security and release signing

Peer traffic stays on the local network. Update downloads use HTTPS, an Ed25519-signed manifest and a SHA-256-verified payload. The public verification key is `src-tauri/src/release.pub`.

Never commit `.glide-signing/`, `releases/`, identity files, application data or other secrets. Keep `.glide-signing/release.pem` private and backed up separately. Apple/Microsoft code signing and Glide's Ed25519 release signature are separate trust mechanisms.

## License

MIT — see [LICENSE](LICENSE).
