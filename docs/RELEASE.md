# Build Glide from a Mac

The [Desktop builds workflow](https://github.com/TunaDev0/Glide/actions/workflows/desktop.yml) runs on native Windows and macOS machines. Each runner installs from the npm lockfile, type-checks the UI, runs Vitest and runs the Rust workspace tests. Windows builds a 64-bit NSIS setup, installs it in a temporary directory and checks the installed executable architecture. macOS builds a universal app and checks both architectures. Test artifacts expire after seven days.

## Get test files

In a checkout of the latest main commit, authenticate GitHub CLI and run

```sh
scripts/desktop-release.sh --test
```

To reuse a run, append the numeric run ID. The script checks the workflow, repository and commit before downloading to `releases/ci/<run-id>/`. The two files are `windows-x64/Glide-Setup.exe` and `macos-universal-test/Glide-test.zip`. This step does not use signing credentials, publish a tag or update anyone’s installation.

The CI builds are for testing. The Windows setup lacks an Authenticode signature and may trigger SmartScreen. Before distributing, test two real machines on the same LAN. Verify pairing, crossing in both directions, clipboard sync on and off, emergency stop, and relaunch with the saved layout. Verify the update path separately with two different versions.

## Configure the release Mac once

1. Install Xcode, Node.js 22.12+, Rust stable and GitHub CLI. Use an Apple Developer Program account and install a **Developer ID Application** certificate with its private key in your login keychain.
2. Run `security find-identity -v -p codesigning` and copy the matching identity. Run `xcrun notarytool store-credentials Glide-notary` and follow the prompts. Keep credentials in Keychain.
3. Restore the existing project update key at `.glide-signing/release.pem`. It must match `src-tauri/src/release.pub`. Never upload the private key to the repository or the build runners.
4. Export the following variables in your release shell, replacing the example identity.

```sh
export GLIDE_MAC_SIGN_IDENTITY='Developer ID Application: Example (TEAMID)'
export GLIDE_NOTARY_PROFILE='Glide-notary'
```

## Ship a new version

Update the workspace, npm and Tauri versions together, including both lockfiles. Commit and push the new version to main. Use a fresh release directory. Choose one of these commands.

| Command | Result |
| --- | --- |
| `scripts/desktop-release.sh --prepare` | Run CI, sign and notarize locally, prepare both platforms under `releases/<version>/`. No GitHub release. |
| `scripts/desktop-release.sh --publish` | Perform the same steps, create a new tag at the tested commit and publish the release as latest. |

To publish after inspecting a prepared build, use `GLIDE_INCLUDE_WINDOWS=1 scripts/publish-github.sh` from the same commit. This recreates and notarizes the disk image. The tag must be new. A release marked latest reaches the in-app updater.

The Mac rebuild runs locally so the private keys stay on your machine. The smaller update app and the final app with embedded updates are separately signed, notarized and stapled before ZIP creation. The disk image gets its own Developer ID signature and ticket. The Ed25519 signatures authenticate the update packages, independently of Apple notarization and Windows Authenticode.

If notarization fails, inspect the submission with `xcrun notarytool log <id> --keychain-profile Glide-notary`. Preserve failed build directories outside the version path before retrying. Never reuse an already published version.

[Apple notarization documentation](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution)
