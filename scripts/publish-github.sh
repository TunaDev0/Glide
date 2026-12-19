#!/bin/bash
# Build the disk image, validate both update paths and optionally publish a new tag.
set -euo pipefail
cd "$(dirname "$0")/.."
[[ $# == 0 || ( $# == 1 && "$1" == --prepare ) ]] || exit 2
version=$(node -p "require('./package.json').version")
root="releases/$version"
repo="${GLIDE_GITHUB_REPO:-TunaDev0/Glide}"
app="$root/Glide.app"
: "${GLIDE_MAC_SIGN_IDENTITY:?Developer ID Application required}"
: "${GLIDE_NOTARY_PROFILE:?Set a notarytool Keychain profile}"
[[ "$(cat "$root/source-commit")" == "$(git rev-parse HEAD)" ]] || { echo "Rebuild from HEAD."; exit 1; }
[[ -z "$(git status --porcelain)" ]] || { echo "Commit changes first."; exit 1; }
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
for zip in Glide Glide-update; do
  ditto -x -k "$root/$zip.zip" "$work/$zip"
  bundle="$work/$zip/Glide.app"
  codesign --verify --deep --strict "$bundle"
  xcrun stapler validate "$bundle"
  spctl --assess --type execute --verbose "$bundle"
done
diff -qr "$app" "$work/Glide/Glide.app"
files=(Glide.dmg Glide.zip macos.glide macos.manifest)
platforms=(macos)
windows="Windows installer in preparation."
if [[ "${GLIDE_INCLUDE_WINDOWS:-0}" == 1 ]]; then
  files+=(Glide-Setup.exe windows.glide windows.manifest)
  platforms+=(windows)
  windows="Windows 10/11 x64: Glide-Setup.exe (unsigned NSIS installer)."
  cmp "$app/Contents/Resources/windows.glide" "$root/windows.glide"
fi
cmp "$app/Contents/Resources/macos.glide" "$root/macos.glide"
node scripts/check-release.mjs "${platforms[@]}"
mkdir "$work/image"
ditto "$app" "$work/image/Glide.app"
ln -s /Applications "$work/image/Applications"
hdiutil create -volname Glide -srcfolder "$work/image" -ov -format UDZO "$root/Glide.dmg" >/dev/null
scripts/notarize.sh "$root/Glide.dmg"
hdiutil verify "$root/Glide.dmg" >/dev/null
(cd "$root" && shasum -a 256 "${files[@]}" > SHA256SUMS.txt && shasum -a 256 -c SHA256SUMS.txt)
notes="$root/RELEASE_NOTES.md"
cat > "$root/PLATFORMS.md" <<NOTES
- macOS 12+ on Apple Silicon and Intel. Developer ID signed and notarized by Apple.
- $windows
- Signed updates over GitHub Releases and the local network.
NOTES
if [[ -s "$notes" ]]; then cat "$notes" >> "$root/PLATFORMS.md"; fi
if [[ ${1:-} == --prepare ]]; then echo "Prepared $root without publishing."; exit 0; fi
[[ "$(gh api "repos/$repo/commits/main" --jq .sha)" == "$(git rev-parse HEAD)" ]] || exit 1
assets=()
for file in "${files[@]}" SHA256SUMS.txt; do assets+=("$root/$file"); done
# GitHub creates the tag at this exact commit. Never overwrite an existing version.
tags=$(git ls-remote --tags "https://github.com/$repo.git" "refs/tags/v$version")
[[ -z "$tags" ]] || { echo "Tag v$version exists."; exit 1; }
gh release create "v$version" "${assets[@]}" --repo "$repo" --target "$(git rev-parse HEAD)" \
  --title "Glide $version — public beta" --notes-file "$root/PLATFORMS.md" --latest
gh release view "v$version" --repo "$repo" --json url,assets --jq '{url,assets:[.assets[].name]}'
