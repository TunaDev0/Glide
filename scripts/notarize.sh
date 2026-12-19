#!/bin/bash
# Keep Apple credentials in the local Keychain. Never send them to CI.
set -euo pipefail
artifact=${1:?Expected an app bundle or disk image}
profile=${GLIDE_NOTARY_PROFILE:?Set the notarytool Keychain profile}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
case "$artifact" in
  *.app)
    codesign --verify --deep --strict "$artifact"
    codesign -dv --verbose=4 "$artifact" 2>&1 | grep '^Authority=Developer ID Application:'
    ditto -c -k --keepParent "$artifact" "$tmp/Glide.zip"
    upload="$tmp/Glide.zip"
    ;;
  *.dmg)
    codesign --force --timestamp --sign "${GLIDE_MAC_SIGN_IDENTITY:?}" "$artifact"
    codesign --verify --strict "$artifact"
    upload="$artifact"
    ;;
  *) exit 2 ;;
esac
xcrun notarytool submit "$upload" --keychain-profile "$profile" --wait --output-format json > "$tmp/result.json"
python3 - "$tmp/result.json" <<'PY'
import json,sys
report=json.load(open(sys.argv[1]))
print("Apple notarization", report.get("id"), report.get("status"))
if report.get("status") != "Accepted":
    sys.exit("Notarization failed. Inspect the submission with xcrun notarytool log.")
PY
xcrun stapler staple "$artifact"
xcrun stapler validate "$artifact"
if [[ "$artifact" == *.app ]]; then
  spctl --assess --type execute --verbose "$artifact"
else
  spctl --assess --type open --context context:primary-signature --verbose "$artifact"
fi
