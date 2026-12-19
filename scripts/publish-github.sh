#!/bin/bash
# Build and publish a signed GitHub release. Run from the repository root.
# Prerelease flags are deliberately avoided: /releases/latest/download is the
# stable URL used by the Glide updater and by the public landing page.
set -euo pipefail
version=$(node -p "require('./package.json').version")
root="releases/$version"
repo="${GLIDE_GITHUB_REPO:-TunaDev0/glide-app}"
app="$root/Glide.app"
for file in "$root/Glide.zip" "$root/macos.glide" "$root/macos.manifest"; do
  [[ -s "$file" ]] || { echo "Missing $file. Run scripts/package-mac.sh first." >&2; exit 1; }
done
unzip -tq "$root/Glide.zip" >/dev/null
codesign --verify --deep --strict "$app"
python3 - "$root" "$version" <<'PY'
import hashlib, pathlib, sys
root = pathlib.Path(sys.argv[1])
version = sys.argv[2]
package = root / 'macos.glide'
manifest = (root / 'macos.manifest').read_text().strip()
body, signature = manifest.rsplit(' ', 1)
fields = body.split(' ')
assert len(fields) == 5 and fields[0] == 'glide-v1'
assert fields[1] == 'macos' and fields[2] == version
assert len(signature) == 128
raw = package.read_bytes()
header, payload = raw.split(b'\n', 1)
assert header.decode() == manifest
assert int(fields[3]) == len(payload)
assert fields[4] == hashlib.sha256(payload).hexdigest()
PY
work="$root/dmg"
rm -rf "$work"
mkdir -p "$work"
ditto "$app" "$work/Glide.app"
ln -s /Applications "$work/Applications"
hdiutil create -volname Glide -srcfolder "$work" -ov -format UDZO "$root/Glide.dmg" >/dev/null
hdiutil verify "$root/Glide.dmg" >/dev/null
rm -rf "$work"
(
  cd "$root"
  shasum -a 256 Glide.dmg Glide.zip macos.glide macos.manifest > SHA256SUMS.txt
  if [[ -f windows.glide && -f windows.manifest ]]; then
    shasum -a 256 windows.glide windows.manifest >> SHA256SUMS.txt
  fi
)
notes="$root/RELEASE_NOTES.md"
if [[ ! -f "$notes" ]]; then
  cat > "$notes" <<EOF
# Glide $version — public macOS beta

- Universal macOS 12+ app for Apple Silicon and Intel.
- Mouse, keyboard, clipboard and multi-monitor control on the local network.
- Signed updates through GitHub Releases and peer-to-peer relay.

The beta is ad-hoc signed and is not notarized by Apple. See the installation instructions on https://tunadev0.github.io/glide-site/.

Windows installer: in preparation.
EOF
fi
# The release tag must contain the application source, not just release assets.
# Commit the version bump first; the tag is pushed before the GitHub release.
if git rev-parse --is-inside-work-tree >/dev/null 2>&1; then
  if ! git diff --quiet || ! git diff --cached --quiet; then
    echo "Commit the source and version bump before publishing." >&2
    exit 1
  fi
  git push origin "HEAD:refs/tags/v$version"
fi
assets=("$root/Glide.dmg" "$root/Glide.zip" "$root/macos.glide" "$root/macos.manifest" "$root/SHA256SUMS.txt")
if [[ -f "$root/windows.glide" && -f "$root/windows.manifest" ]]; then
  assets+=("$root/windows.glide" "$root/windows.manifest")
fi
if gh release view "v$version" --repo "$repo" >/dev/null 2>&1; then
  gh release upload "v$version" "${assets[@]}" --repo "$repo" --clobber
  gh release edit "v$version" --repo "$repo" --title "Glide $version — public beta" --notes-file "$notes" --latest
else
  gh release create "v$version" "${assets[@]}" --repo "$repo" --title "Glide $version — public beta" --notes-file "$notes" --latest
fi
gh release view "v$version" --repo "$repo" --json url,assets,isPrerelease --jq '{url,isPrerelease,assets:[.assets[].name]}'
gh api "repos/$repo/releases/latest" --jq '"latest=" + .tag_name'
