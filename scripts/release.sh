#!/bin/zsh
# Only run when ready to submit the signed application to Apple.
set -euo pipefail
cd "${0:A:h}/.."
: "${ONZY_SIGN_ID:?Zadejte celý název identity Developer ID Application.}"
: "${ONZY_NOTARY_PROFILE:?Zadejte název profilu notarytool v Klíčence.}"
[[ "$ONZY_SIGN_ID" == "Developer ID Application: "* ]] || exit 1
security find-identity -v -p codesigning | grep -Fq "\"$ONZY_SIGN_ID\"" || {
    echo 'Podpisová identita není dostupná.' >&2
    exit 1
}
xcrun --find notarytool >/dev/null
xcrun --find stapler >/dev/null
scripts/test.sh
work=$(mktemp -d "${TMPDIR:-/private/tmp}/onzy-release.XXXXXXXX")
ONZY_DISTRIBUTION=1 ONZY_OUTPUT="$work" scripts/build-app.sh
apps=("$work"/OnZy\ *.app(N/))
(( ${#apps} == 1 )) || { echo "Očekávám jeden balíček OnZy." >&2; exit 1; }
app="$apps[1]"
version=$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")
sign=(codesign --force --options runtime --timestamp --sign "$ONZY_SIGN_ID")
"${sign[@]}" "$app/Contents/MacOS/onzy_media.so"
"${sign[@]}" --entitlements scripts/OnZy.entitlements "$app"
codesign --verify --deep --strict "$app"
ditto -c -k --keepParent --norsrc "$app" "$work/submission.zip"
xcrun notarytool submit "$work/submission.zip" --keychain-profile "$ONZY_NOTARY_PROFILE" --wait
xcrun stapler staple "$app"
zip="OnZy-$version.zip"
ditto -c -k --keepParent "$app" "$work/$zip"
ditto -x -k "$work/$zip" "$work/check"
checked="$work/check/${app:t}"
codesign --verify --deep --strict "$checked"
xcrun stapler validate "$checked"
spctl --assess --type execute --verbose=2 "$checked"
mkdir -p dist/release
mv "$work/$zip" "dist/release/$zip"
cd dist/release
shasum -a 256 "$zip" > "$zip.sha256"
echo "Ověřeno: dist/release/$zip"
