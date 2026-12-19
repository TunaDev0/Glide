#!/bin/bash
# Keep credentials and final signing on the maintainer's Mac.
set -euo pipefail
cd "$(dirname "$0")/.."
repo=${GLIDE_GITHUB_REPO:-TunaDev0/Glide}
sha=$(git rev-parse HEAD)
version=$(node -p "require('./package.json').version")
root="releases/$version"
case "${1:-}" in
  --test) mode=test ;;
  --prepare|--publish) mode=$1 ;;
  *) echo 'Usage: scripts/desktop-release.sh --test|--prepare|--publish [run-id]' >&2; exit 2 ;;
esac
if [[ "$mode" != test ]]; then
  : "${GLIDE_MAC_SIGN_IDENTITY:?Set your Developer ID Application identity}"
  : "${GLIDE_NOTARY_PROFILE:?Set your notarytool Keychain profile}"
  [[ -s .glide-signing/release.pem && "$GLIDE_MAC_SIGN_IDENTITY" != "-" ]] || { echo "Missing release signing identity"; exit 1; }
  [[ -z "$(git status --porcelain)" ]] || { echo 'Commit the release sources first.'; exit 1; }
  [[ "$(gh api "repos/$repo/commits/main" --jq .sha)" == "$sha" ]] || { echo 'Release from the current main commit.'; exit 1; }
  latest=$(gh api "repos/$repo/releases/latest" --jq .tag_name)
  node -e '
    const [previous,next]=process.argv.slice(1)
    if(!/^v[0-9]+\.[0-9]+\.[0-9]+$/.test(previous) || !/^[0-9]+\.[0-9]+\.[0-9]+$/.test(next))
      throw Error("Expected major.minor.patch versions")
    const old=previous.slice(1).split(".").map(Number)
    const delta=next.split(".").map((n,i)=>Number(n)-old[i])
    if(!(delta.find(n=>n!==0)>0))throw Error("Bump the version beyond "+previous)
  ' "$latest" "$version"
  [[ ! -e "$root" ]] || { echo "Preserving existing $root. Use a fresh release directory."; exit 1; }
  node -e '
    const version=require("./package.json").version
    const cargo=require("node:child_process").execFileSync("cargo",["metadata","--no-deps","--locked","--format-version","1"])
    if (JSON.parse(cargo).packages.some(pkg=>pkg.version!==version) || require("./src-tauri/tauri.conf.json").version!==version)
      throw Error("Match the npm, Rust and Tauri versions before packaging")
  '
  xcrun notarytool history --keychain-profile "$GLIDE_NOTARY_PROFILE" >/dev/null
fi
run=${2:-}
if [[ -z "$run" ]]; then
  run=$(gh api --method POST "repos/$repo/actions/workflows/desktop.yml/dispatches" \
    -H 'X-GitHub-Api-Version: 2026-03-10' -f ref=main --jq .workflow_run_id)
fi
[[ "$run" =~ ^[0-9]+$ ]] || { echo 'Supply the numeric GitHub Actions run ID.'; exit 1; }
metadata=$(gh api "repos/$repo/actions/runs/$run" --jq '[.path,.head_sha,.head_repository.full_name,.event] | join(" ")')
case "$metadata" in
  ".github/workflows/desktop.yml $sha $repo push"|".github/workflows/desktop.yml $sha $repo workflow_dispatch") ;;
  *) echo "Unexpected source for run $run: $metadata" >&2; exit 1 ;;
esac
gh run watch "$run" --repo "$repo" --exit-status --compact --interval 15
[[ "$(gh api "repos/$repo/actions/runs/$run" --jq .conclusion)" == success ]] || exit 1
dest="releases/ci/$run"
mkdir -p "$dest"
for artifact in windows-x64 macos-universal-test; do
  gh run download "$run" --repo "$repo" --dir "$dest/$artifact" --name "$artifact"
done
installer="$dest/windows-x64/Glide-Setup.exe"
zip="$dest/macos-universal-test/Glide-test.zip"
unzip -tq "$zip"
file "$installer" | grep 'PE32'
shasum -a 256 "$installer" "$zip"
if [[ "$mode" == test ]]; then exit 0; fi
mkdir -p "$root"
cp "$installer" "$root/Glide-Setup.exe"
node scripts/release.mjs windows "$root/Glide-Setup.exe"
cp releases/windows.{glide,manifest} "$root/"
export GLIDE_INCLUDE_WINDOWS=1
npm ci
rustup target add aarch64-apple-darwin x86_64-apple-darwin
scripts/package-mac.sh
if [[ "$mode" == --publish ]]; then
  scripts/publish-github.sh
else
  scripts/publish-github.sh --prepare
fi
