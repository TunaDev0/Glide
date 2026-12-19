#!/bin/bash
# Run from the workspace root after npm install and rustup target add for both architectures.
set -euo pipefail
identity="${GLIDE_MAC_SIGN_IDENTITY:--}"
if [[ -n "${GLIDE_NOTARY_PROFILE:-}" && "$identity" == "-" ]]; then
  echo "Notarization requires GLIDE_MAC_SIGN_IDENTITY." >&2
  exit 1
fi
if [[ "$identity" == "-" ]]; then
  echo "WARNING: ad hoc test build. macOS may require new privacy grants." >&2
fi
sign_bundle() {
  if [[ "$identity" == "-" ]]; then
    codesign --force --sign - "$1"
  else
    codesign --force --options runtime --timestamp --sign "$identity" "$1"
  fi
}
version=$(node -p "require('./package.json').version")
if [[ ${1:-} != --bundle-only ]]; then
  npm run build
  cargo build --locked --release -p glide --features tauri/custom-protocol --target aarch64-apple-darwin --target x86_64-apple-darwin
fi
root="releases/$version"
app="$root/Glide.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
# Build the small signed payload first. Never package a previous seed recursively.
rm -f "$app/Contents/Resources/macos.glide" "$app/Contents/Resources/windows.glide"
cp src-tauri/icons/icon.icns "$app/Contents/Resources/"
python3 - "$app" "$version" <<'PY'
import plistlib,sys,json
from pathlib import Path
config=json.loads(Path('src-tauri/tauri.conf.json').read_text())
assert config['version']==sys.argv[2]
info=plistlib.loads(Path('src-tauri/Info.plist').read_bytes())
info.update(CFBundleDisplayName='Glide',CFBundleName='Glide',CFBundleExecutable='glide',
    CFBundleIconFile='icon.icns',CFBundleIdentifier=config['identifier'],CFBundlePackageType='APPL',
    CFBundleShortVersionString=config['version'],CFBundleVersion=config['version'],
    CFBundleInfoDictionaryVersion='6.0',LSMinimumSystemVersion=config['bundle']['macOS']['minimumSystemVersion'],
    LSApplicationCategoryType='public.app-category.utilities')
(Path(sys.argv[1])/'Contents/Info.plist').write_bytes(plistlib.dumps(info))
PY
lipo -create target/{aarch64,x86_64}-apple-darwin/release/glide -output "$app/Contents/MacOS/glide"
archs=$(lipo -archs "$app/Contents/MacOS/glide")
[[ "$archs" == *arm64* && "$archs" == *x86_64* ]]
sign_bundle "$app"
codesign --verify --deep --strict "$app"
if [[ -n "${GLIDE_NOTARY_PROFILE:-}" ]]; then
  scripts/notarize.sh "$app"
fi
ditto -c -k --keepParent "$app" "$root/Glide-update.zip"
unzip -tq "$root/Glide-update.zip"
node scripts/release.mjs macos "$root/Glide-update.zip"
cp releases/macos.glide releases/macos.manifest "$root/"
cp "$root/macos.glide" "$app/Contents/Resources/"
if [[ "${GLIDE_INCLUDE_WINDOWS:-0}" == 1 ]]; then
  cp "$root/windows.glide" "$app/Contents/Resources/"
fi
# The copy installed by hand can immediately distribute the signed payload.
sign_bundle "$app"
codesign --verify --deep --strict "$app"
if [[ -n "${GLIDE_NOTARY_PROFILE:-}" ]]; then
  scripts/notarize.sh "$app"
fi
ditto -c -k --keepParent "$app" "$root/Glide.zip"
unzip -tq "$root/Glide.zip"
git rev-parse HEAD > "$root/source-commit"
